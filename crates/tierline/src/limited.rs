//! Run a command with a time limit, and stop it and everything it started when it is over.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, ExitStatus};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use clap::Args;
use tierline_core::budget::{KILL_FACTOR, fair_share};

use crate::commands::{Failure, not_blank};
use crate::load;
use crate::output;
use crate::tail::{Capture, Tail};
use crate::tree::{command_lines, seconds_from_env, steps_of};
use crate::waits::Waits;

/// The exit code of a stopped run, as `timeout(1)` uses it.
const STOPPED_CODE: u8 = 124;
const POLL: Duration = Duration::from_millis(50);
/// How often the load and the running steps are looked at.
const SAMPLE: Duration = Duration::from_millis(500);
/// Seconds between INT, TERM and KILL; `TIERLINE_GRACE` sets another.
const GRACE: f64 = 5.0;

/// What a caller that knows more than `dev-flow.toml`, or times one run in several steps, adds to `time`.
#[derive(Debug, Default, Args)]
pub(crate) struct Caller {
    /// The limit in seconds, instead of the one of dev-flow.toml (`load-fair` still comes from there).
    #[arg(long, value_name = "S", value_parser = over_zero)]
    pub limit: Option<f64>,
    /// Counted seconds that earlier steps of the same run used: they count against the limit and the stop.
    #[arg(long, value_name = "S", value_parser = from_zero)]
    pub spent: Option<f64>,
    /// Never stop the run; say once that it is over twice its limit.
    #[arg(long)]
    pub warn_only: bool,
    /// Once this file exists, never stop the run, as with --warn-only.
    #[arg(long = "keep-if-exists", value_name = "FILE")]
    pub keep: Option<PathBuf>,
    /// When a process of the run has TEXT in its command line, the limit is at least S from then on (repeatable).
    #[arg(long = "long", value_name = "TEXT=S", value_parser = long_mark)]
    pub longs: Vec<(String, f64)>,
    /// Once true, stop the command: another one of the same run failed.
    #[arg(skip)]
    pub cancel: Option<Arc<AtomicBool>>,
    /// Write the output to a log and show it with a prefix.
    #[arg(skip)]
    pub capture: Option<Capture>,
    /// The folder the command runs in; `None` is the caller's own.
    #[arg(skip)]
    pub dir: Option<PathBuf>,
}

fn from_zero(text: &str) -> Result<f64, &'static str> {
    text.parse()
        .ok()
        .filter(|seconds: &f64| seconds.is_finite() && *seconds >= 0.0)
        .ok_or("not a number of seconds")
}

fn over_zero(text: &str) -> Result<f64, &'static str> {
    from_zero(text)
        .ok()
        .filter(|&seconds| seconds > 0.0)
        .ok_or("not a number of seconds above 0")
}

/// `TEXT=S`, split at the last `=`.
fn long_mark(text: &str) -> Result<(String, f64), &'static str> {
    let (mark, seconds) = text.rsplit_once('=').ok_or("not TEXT=S")?;
    Ok((not_blank(mark)?, over_zero(seconds)?))
}

/// Who ended the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// It ended by itself.
    Own,
    /// The limit stopped it.
    Limit,
    /// Stopped because another command of the run failed.
    Cancelled,
}

/// What a limited run ended with.
#[derive(Debug)]
pub(crate) struct Done {
    pub code: u8,
    pub end: End,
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
    /// The limit at the end: the given one, or a longer one of a `--long` mark that was seen.
    pub limit: f64,
    /// A `--long` mark was seen.
    pub long_seen: bool,
}

/// The time a run has used, sample by sample.
struct Clock<'a> {
    caller: &'a Caller,
    given: f64,
    /// The longest limit of the --long marks seen.
    long: Option<f64>,
    /// The --keep-if-exists file was seen.
    kept: bool,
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
    fn new(caller: &'a Caller, limit: f64, load_fair: bool, waits: &'a Waits) -> Self {
        let mut clock = Self {
            caller,
            given: limit,
            long: None,
            kept: false,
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

    /// The limit now: the given one, or a longer one of a mark.
    fn limit(&self) -> f64 {
        self.long.map_or(self.given, |long| long.max(self.given))
    }

    /// The counted seconds above which the run is over twice its limit. After earlier steps a run still gets its
    /// first look, so that a wait it starts with is seen.
    fn kill_after(&self) -> f64 {
        let whole = self.limit() * KILL_FACTOR;
        self.caller
            .spent
            .map_or(whole, |spent| (whole - spent).max(SAMPLE.as_secs_f64()))
    }

    /// Count up to `wall` seconds since the start.
    fn advance(&mut self, wall: f64) {
        self.counted = (wall - self.wall).mul_add(self.share, self.counted);
        self.wall = wall;
    }

    /// Give the time since the last look to the steps running now, or take it off the count when the run waits now;
    /// then read the load again. Returns whether the run waits.
    fn look(&mut self, child: &std::process::Child) -> bool {
        let spent = self.wall - self.looked;
        self.looked = self.wall;
        self.kept = self.kept || self.caller.keep.as_ref().is_some_and(|file| file.exists());
        if !self.caller.longs.is_empty() {
            let lines = command_lines(child);
            for (mark, seconds) in &self.caller.longs {
                if lines.iter().any(|line| line.contains(mark.as_str())) {
                    self.long = Some(self.long.map_or(*seconds, |long| long.max(*seconds)));
                }
            }
        }
        // a log is cheap to read and the process table is not: on a loaded machine a scan takes longer than SAMPLE,
        // and samples that far apart count more of a wait as run time
        let names = if self.waits.open_in_a_log() {
            None
        } else {
            steps_of(child, &self.waits.queued())
        };
        let waiting = names.is_none();
        if let Some(names) = names {
            for name in names {
                *self.steps.entry(name).or_default() += spent;
            }
        } else {
            self.waited += spent;
            self.counted = self.counted_then;
        }
        self.counted_then = self.counted;
        self.load();
        waiting
    }

    fn slowest(&self) -> Option<(String, f64)> {
        self.steps
            .iter()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(step, seconds)| (step.clone(), *seconds))
    }

    /// Why a run over twice its limit is not to be stopped, `None` when it is to be.
    fn kept_because(&mut self, child: &std::process::Child) -> Option<String> {
        if self.caller.warn_only {
            return Some("--warn-only".to_owned());
        }
        let file = self.caller.keep.as_ref()?;
        self.kept = self.kept || platform::exists_while_paused(child, file);
        self.kept.then(|| {
            let file = tierline_core::text::printable(&file.display().to_string());
            format!("{file} exists")
        })
    }

    fn done(self, code: u8, end: End, took: Duration) -> Done {
        Done {
            slowest: self.slowest(),
            limit: self.limit(),
            long_seen: self.long.is_some(),
            code,
            end,
            took,
            wall: self.wall,
            counted: self.counted,
            waited: self.waited,
            load_unknown: self.load_unknown,
        }
    }
}

/// Run `argv`, stopping it once it is over twice the `limit` of the tier `name`, unless `caller` says to keep it.
/// With `load_fair` a second of a loaded machine counts for less ([`fair_share`]), and what `waits` calls a wait
/// counts for nothing.
pub(crate) fn run(
    argv: &[String],
    name: &str,
    limit: f64,
    caller: &Caller,
    load_fair: bool,
    waits: &Waits,
    variables: &[(&str, Option<String>)],
) -> Result<Done, Failure> {
    let Some((program, rest)) = argv.split_first() else {
        return Err(Failure::usage("no command after `--`"));
    };
    let signals = platform::Signals::watch()?;
    let mut clock = Clock::new(caller, limit, load_fair, waits);
    let mut warned = false;
    let mut command: Command = platform::command(program, rest)?;
    let mut tail = capture(&mut command, caller)?;
    if let Some(dir) = &caller.dir {
        command.current_dir(dir);
    }
    for (name, value) in variables {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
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
        if let Some(tail) = &mut tail {
            tail.show(ended.is_some());
        }
        if let Some(status) = ended {
            return Ok(clock.done(code_of(status), End::Own, started.elapsed()));
        }
        signals.forward(&child);
        if caller
            .cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::SeqCst))
        {
            let grace = seconds_from_env("TIERLINE_GRACE", GRACE);
            platform::stop(&mut child, grace).map_err(cannot_wait)?;
            show_rest(tail.as_mut());
            return Ok(clock.done(STOPPED_CODE, End::Cancelled, started.elapsed()));
        }
        let over = !warned && clock.counted > clock.kill_after();
        let waiting =
            (over || clock.wall - clock.looked >= SAMPLE.as_secs_f64()) && clock.look(&child);
        // a look can find that the run waits, and take the time since the last one off again, or a longer limit
        if !warned && !waiting && clock.counted > clock.kill_after() {
            if let Some(why) = clock.kept_because(&child) {
                warned = true;
                let slowest = slowest_text(clock.slowest());
                output::error(&format!(
                    "warning: over twice the {name} time limit of {} s, not stopped ({why}); slowest step: {slowest}",
                    clock.limit()
                ));
                continue;
            }
            let grace = seconds_from_env("TIERLINE_GRACE", GRACE);
            platform::stop(&mut child, grace).map_err(cannot_wait)?;
            show_rest(tail.as_mut());
            return Ok(clock.done(STOPPED_CODE, End::Limit, started.elapsed()));
        }
        std::thread::sleep(POLL);
    }
}

/// Show what a stopped command wrote after the last look, its unfinished last line too.
fn show_rest(tail: Option<&mut Tail>) {
    if let Some(tail) = tail {
        tail.show(true);
    }
}

/// Send what `command` writes to the log of the caller, when there is one.
fn capture(command: &mut Command, caller: &Caller) -> Result<Option<Tail>, Failure> {
    let Some(capture) = &caller.capture else {
        return Ok(None);
    };
    let failed =
        |error: std::io::Error| Failure::usage(format!("{}: {error}", capture.log.display()));
    let (log, tail) = capture.open().map_err(failed)?;
    command.stderr(log.try_clone().map_err(failed)?).stdout(log);
    Ok(Some(tail))
}

/// The interrupt signals of a run made of several commands, seen apart from the ones `run` passes on.
pub(crate) struct Interrupts(platform::Signals);

impl Interrupts {
    pub(crate) fn watch() -> Result<Self, Failure> {
        platform::Signals::watch().map(Self)
    }

    /// Whether this process got INT, TERM or HUP since it watches.
    pub(crate) fn caught(&self) -> bool {
        self.0.caught()
    }
}

/// The slowest step of a message.
pub(crate) fn slowest_text(slowest: Option<(String, f64)>) -> String {
    slowest.map_or_else(
        || "unknown".to_owned(),
        |(step, seconds)| {
            let text = format!("{step} ({seconds:.1} s)");
            tierline_core::text::printable(&text)
        },
    )
}

fn code_of(status: ExitStatus) -> u8 {
    platform::code(status).map_or(1, |code| u8::try_from(code).unwrap_or(1))
}

#[cfg(unix)]
pub(crate) use platform::in_new_session;

#[cfg(unix)]
mod platform {
    use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
    use std::path::Path;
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

        pub(super) fn caught(&self) -> bool {
            self.0
                .iter()
                .any(|(seen, _)| seen.load(Ordering::SeqCst) != 0)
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

    /// Whether `file` exists, asked with the run paused, so that no step it guards starts between the answer and
    /// what follows: without the file the run stays paused, and [`stop`] lets it go on with its first signal pending.
    pub(super) fn exists_while_paused(child: &Child, file: &Path) -> bool {
        let mut tree = Tree::of(child);
        tree.signal(Signal::STOP);
        let there = file.exists();
        if there {
            tree.signal(Signal::CONT);
        }
        there
    }

    /// INT, then TERM, then KILL to the group and every descendant, `grace` apart, until nothing is left.
    pub(super) fn stop(child: &mut Child, grace: Duration) -> std::io::Result<()> {
        let group = Pid::from_child(child);
        let mut tree = Tree::of(child);
        for signal in [Signal::INT, Signal::TERM, Signal::KILL] {
            tree.signal(signal);
            // a run paused for the guard question goes on with the signal already there
            tree.signal(Signal::CONT);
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
    use std::path::Path;
    use std::process::{Child, Command, ExitStatus};
    use std::time::Duration;

    use crate::commands::Failure;

    pub(super) struct Signals;

    impl Signals {
        pub(super) fn watch() -> Result<Self, Failure> {
            Ok(Self)
        }

        pub(super) fn forward(&self, _child: &Child) {}

        pub(super) fn caught(&self) -> bool {
            false
        }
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

    pub(super) fn exists_while_paused(_child: &Child, file: &Path) -> bool {
        file.exists()
    }

    /// Without process groups only the command itself is stopped.
    pub(super) fn stop(child: &mut Child, _grace: Duration) -> std::io::Result<()> {
        child.kill()?;
        child.wait().map(|_| ())
    }
}

#[cfg(all(test, target_os = "linux"))]
#[expect(
    clippy::unwrap_used,
    reason = "a process that cannot be started or read fails its test"
)]
mod tests {
    use std::os::unix::process::CommandExt as _;
    use std::path::Path;
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    use super::platform;

    fn sleeper() -> Child {
        Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap()
    }

    /// Whether the process is stopped, once it had time to get a signal.
    fn paused(child: &Child) -> bool {
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            let stat = std::fs::read_to_string(format!("/proc/{}/stat", child.id())).unwrap();
            let stopped = stat
                .rsplit_once(") ")
                .is_some_and(|(_, rest)| rest.starts_with('T'));
            if stopped || Instant::now() > end {
                return stopped;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_run_without_the_guard_file_stays_paused_until_it_is_stopped() {
        let mut child = sleeper();
        assert!(!platform::exists_while_paused(
            &child,
            Path::new("/nonexistent")
        ));
        assert!(paused(&child), "it went on before the stop");
        platform::stop(&mut child, Duration::from_secs(5)).unwrap();
        assert!(child.try_wait().unwrap().is_some());

        let mut child = sleeper();
        assert!(platform::exists_while_paused(&child, Path::new("/")));
        assert!(!paused(&child), "a kept run goes on");
        platform::stop(&mut child, Duration::from_secs(5)).unwrap();
    }
}
