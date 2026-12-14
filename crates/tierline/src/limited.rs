//! Run a command with a time limit, and stop it and everything it started when it is over.

use std::collections::BTreeMap;
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

use tierline_core::budget::fair_share;

use crate::commands::Failure;
use crate::load;
use crate::tree::{seconds_from_env, steps_of};
use crate::waits::Waits;

/// The exit code of a stopped run, as `timeout(1)` uses it.
const STOPPED_CODE: u8 = 124;
const POLL: Duration = Duration::from_millis(50);
/// How often the load and the running steps are looked at.
const SAMPLE: Duration = Duration::from_millis(500);
/// Seconds between INT, TERM and KILL; `TIERLINE_GRACE` sets another.
const GRACE: f64 = 5.0;

/// What a limited run ended with.
#[derive(Debug)]
pub(crate) struct Done {
    pub code: u8,
    pub stopped: bool,
    /// Wall time, with what stopping took.
    pub took: Duration,
    /// Wall time until the command ended or was to be stopped.
    pub wall: f64,
    /// The seconds counted against the limit: `wall`, less the waits, and less on a loaded machine with `load-fair`.
    pub counted: f64,
    /// The wall seconds the run waited.
    pub waited: f64,
    /// `load-fair` was asked for and the load could not be read, at least once.
    pub load_unknown: bool,
    /// The step that ran longest and its wall seconds.
    pub slowest: Option<(String, f64)>,
}

/// The time a run has used, sample by sample.
struct Clock<'a> {
    load_fair: bool,
    waits: &'a Waits,
    share: f64,
    wall: f64,
    counted: f64,
    waited: f64,
    load_unknown: bool,
    /// When the load and the steps were last looked at, in wall seconds, and what was counted then.
    looked: f64,
    counted_then: f64,
    steps: BTreeMap<String, f64>,
}

impl<'a> Clock<'a> {
    fn new(load_fair: bool, waits: &'a Waits) -> Self {
        let mut clock = Self {
            load_fair,
            waits,
            share: 1.0,
            wall: 0.0,
            counted: 0.0,
            waited: 0.0,
            load_unknown: false,
            looked: 0.0,
            counted_then: 0.0,
            steps: BTreeMap::new(),
        };
        clock.load();
        clock
    }

    fn load(&mut self) {
        self.share = 1.0;
        if self.load_fair {
            match load::read() {
                Some((load, cpus)) => self.share = fair_share(load, cpus),
                None => self.load_unknown = true,
            }
        }
    }

    /// Count up to `wall` seconds since the start.
    fn advance(&mut self, wall: f64) {
        self.counted = (wall - self.wall).mul_add(self.share, self.counted);
        self.wall = wall;
    }

    /// Give the time since the last look to the steps running now, or take it off the count when the run waits now;
    /// then read the load again.
    fn look(&mut self, child: &std::process::Child) {
        let spent = self.wall - self.looked;
        self.looked = self.wall;
        match steps_of(child, &self.waits.queued()) {
            Some(names) if !self.waits.open_in_a_log() => {
                for name in names {
                    *self.steps.entry(name).or_default() += spent;
                }
            }
            _ => {
                self.waited += spent;
                self.counted = self.counted_then;
            }
        }
        self.counted_then = self.counted;
        self.load();
    }

    fn done(self, code: u8, stopped: bool, took: Duration) -> Done {
        Done {
            code,
            stopped,
            took,
            wall: self.wall,
            counted: self.counted,
            waited: self.waited,
            load_unknown: self.load_unknown,
            slowest: self.steps.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)),
        }
    }
}

/// Run `argv`, stopping it once more than `kill_after` seconds are counted. With `load_fair` a second of a loaded
/// machine counts for less ([`fair_share`]), and what `waits` calls a wait counts for nothing.
pub(crate) fn run(
    argv: &[String],
    kill_after: f64,
    load_fair: bool,
    waits: &Waits,
) -> Result<Done, Failure> {
    let Some((program, rest)) = argv.split_first() else {
        return Err(Failure::usage("no command after `--`"));
    };
    let signals = platform::Signals::watch()?;
    let mut clock = Clock::new(load_fair, waits);
    let mut command: Command = platform::command(program, rest)?;
    let started = Instant::now();
    let mut child = command.spawn().map_err(|error| Failure {
        message: format!("{program}: {error}"),
        code: 127,
    })?;
    let cannot_wait = |error: std::io::Error| Failure {
        message: format!("cannot wait for {program}: {error}"),
        code: 1,
    };
    loop {
        let ended = child.try_wait().map_err(cannot_wait)?;
        clock.advance(started.elapsed().as_secs_f64());
        if let Some(status) = ended {
            return Ok(clock.done(code_of(status), false, started.elapsed()));
        }
        signals.forward(&child);
        if clock.counted > kill_after || clock.wall - clock.looked >= SAMPLE.as_secs_f64() {
            clock.look(&child);
        }
        // a look can find that the run waits, and take the time since the last one off again
        if clock.counted > kill_after {
            let grace = seconds_from_env("TIERLINE_GRACE", GRACE);
            platform::stop(&mut child, grace).map_err(cannot_wait)?;
            return Ok(clock.done(STOPPED_CODE, true, started.elapsed()));
        }
        std::thread::sleep(POLL);
    }
}

fn code_of(status: ExitStatus) -> u8 {
    platform::code(status).map_or(1, |code| u8::try_from(code).unwrap_or(1))
}

#[cfg(unix)]
pub(crate) use platform::in_new_session;

#[cfg(unix)]
mod platform {
    use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
    use std::process::{Child, Command, ExitStatus};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use rustix::process::{
        Pid, Signal, kill_process, kill_process_group, setsid, test_kill_process_group,
    };
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

    use super::POLL;
    use crate::commands::Failure;
    use crate::tree::Tree;

    const FORWARDED: [(i32, Signal, &str); 3] = [
        (SIGHUP, Signal::HUP, "HUP"),
        (SIGINT, Signal::INT, "INT"),
        (SIGTERM, Signal::TERM, "TERM"),
    ];

    /// Whether this process was started with the signal ignored (`nohup`). A shell started now inherits that, so
    /// it survives signalling itself; there is no safe call that reads the disposition.
    fn ignored(name: &str) -> bool {
        // omma:ignore rust-command-shell the script is fixed text; `name` is one of the three signal names above
        Command::new("sh")
            .args(["-c", &format!("kill -s {name} $$; exit 0")])
            .status()
            .is_ok_and(|status| status.success())
    }

    /// The signals this process got and has not passed on yet.
    pub(super) struct Signals(Vec<(Arc<AtomicUsize>, Signal)>);

    impl Signals {
        /// An ignored signal is not watched: a handler would be reset to the default in the child.
        pub(super) fn watch() -> Result<Self, Failure> {
            FORWARDED
                .into_iter()
                .filter(|(_, _, name)| !ignored(name))
                .map(|(number, signal, _)| {
                    let seen = Arc::new(AtomicUsize::new(0));
                    signal_hook::flag::register_usize(number, Arc::clone(&seen), 1)
                        .map(|_| (seen, signal))
                        .map_err(|error| Failure {
                            message: format!("cannot watch signals: {error}"),
                            code: 1,
                        })
                })
                .collect::<Result<_, _>>()
                .map(Self)
        }

        /// The child has its own session, so the caller's signals have to be passed on.
        pub(super) fn forward(&self, child: &Child) {
            for (seen, signal) in &self.0 {
                if seen.swap(0, Ordering::SeqCst) != 0 {
                    let pid = Pid::from_child(child);
                    // before `setsid` there is no group yet; what is already gone needs no signal
                    if kill_process_group(pid, *signal).is_err() {
                        let _gone = kill_process(pid, *signal).is_err();
                    }
                }
            }
        }
    }

    /// This binary again, which starts a session and then becomes the command: with no controlling terminal a
    /// read from the terminal fails at once instead of hanging.
    pub(super) fn command(program: &str, args: &[String]) -> Result<Command, Failure> {
        let own = std::env::current_exe().map_err(|error| Failure {
            message: format!("cannot find this binary: {error}"),
            code: 1,
        })?;
        // omma:ignore rust-command-dynamic `own` is the path of this binary itself
        let mut command = Command::new(own);
        command.args(["new-session", "--", program]).args(args);
        Ok(command)
    }

    /// Start a session and replace this process with the command; returns only when that fails.
    pub(crate) fn in_new_session(argv: &[String]) -> Failure {
        let Some((program, rest)) = argv.split_first() else {
            return Failure::usage("no command after `--`");
        };
        if let Err(error) = setsid() {
            return Failure {
                message: format!("cannot start a session: {error}"),
                code: 1,
            };
        }
        // omma:ignore rust-command-dynamic running the command the caller typed after `--` is what `time` does
        let error = Command::new(program).args(rest).exec();
        Failure {
            message: format!("{program}: {error}"),
            code: 127,
        }
    }

    pub(super) fn code(status: ExitStatus) -> Option<i32> {
        status
            .code()
            .or_else(|| status.signal().map(|signal| 128 + signal))
    }

    /// INT, then TERM, then KILL to the group and every descendant, `grace` apart, until nothing is left.
    pub(super) fn stop(child: &mut Child, grace: Duration) -> std::io::Result<()> {
        let group = Pid::from_child(child);
        let mut tree = Tree::of(child);
        for signal in [Signal::INT, Signal::TERM, Signal::KILL] {
            tree.signal(signal);
            let end = Instant::now() + grace;
            while Instant::now() < end {
                if child.try_wait()?.is_some()
                    && test_kill_process_group(group).is_err()
                    && !tree.alive()
                {
                    return Ok(());
                }
                std::thread::sleep(POLL);
            }
        }
        child.wait().map(|_| ())
    }
}

#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    clippy::unused_self,
    reason = "the signatures match the unix module, where they can fail and read what was caught"
)]
mod platform {
    use std::process::{Child, Command, ExitStatus};
    use std::time::Duration;

    use crate::commands::Failure;

    pub(super) struct Signals;

    impl Signals {
        pub(super) fn watch() -> Result<Self, Failure> {
            Ok(Self)
        }

        pub(super) fn forward(&self, _child: &Child) {}
    }

    pub(super) fn command(program: &str, args: &[String]) -> Result<Command, Failure> {
        // omma:ignore rust-command-dynamic running the command the caller typed after `--` is what `time` does
        let mut command = Command::new(program);
        command.args(args);
        Ok(command)
    }

    pub(super) fn code(status: ExitStatus) -> Option<i32> {
        status.code()
    }

    /// Without process groups only the command itself is stopped.
    pub(super) fn stop(child: &mut Child, _grace: Duration) -> std::io::Result<()> {
        child.kill()?;
        child.wait().map(|_| ())
    }
}
