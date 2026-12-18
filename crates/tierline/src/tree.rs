//! The processes below a child, also those that left its process group, and a command run with a time limit.

use std::io::{self, Read};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(20);

/// The seconds an environment variable names, else `default`.
pub(crate) fn seconds_from_env(name: &str, default: f64) -> Duration {
    std::env::var(name)
        .ok()
        .and_then(|text| text.parse::<f64>().ok())
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .unwrap_or_else(|| Duration::from_secs_f64(default))
}

fn read_all(pipe: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            // what was read before an error is still the output
            let _partial = pipe.read_to_end(&mut bytes).is_err();
        }
        // nobody listens any more after the time limit
        let _unheard = send.send(bytes).is_err();
    });
    receive
}

/// `Command::output` with a time limit; over it, the command and what it started are killed.
pub(crate) fn output_within(command: &mut Command, limit: Duration) -> io::Result<Output> {
    let end = Instant::now() + limit;
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = read_all(child.stdout.take());
    let stderr = read_all(child.stderr.take());
    let left = || end.saturating_duration_since(Instant::now());
    let pipes = stdout
        .recv_timeout(left())
        .and_then(|out| stderr.recv_timeout(left()).map(|err| (out, err)));
    if let Ok((stdout, stderr)) = pipes {
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            if left().is_zero() {
                break;
            }
            std::thread::sleep(POLL);
        }
    }
    kill(&mut child)?;
    Err(io::Error::new(io::ErrorKind::TimedOut, "timed out"))
}

#[cfg(unix)]
fn kill(child: &mut Child) -> io::Result<()> {
    Tree::of(child).signal(rustix::process::Signal::KILL);
    child.wait().map(|_| ())
}

#[cfg(not(unix))]
fn kill(child: &mut Child) -> io::Result<()> {
    child.kill()?;
    child.wait().map(|_| ())
}

#[cfg(unix)]
pub(crate) use unix::{Tree, command_lines, steps_of};

/// Without a process table no command line is seen.
#[cfg(not(unix))]
pub(crate) fn command_lines(_child: &Child) -> Vec<String> {
    Vec::new()
}

/// Without a process table no step is named and no queued process is found.
#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature matches the unix function, where the run can be waiting"
)]
pub(crate) fn steps_of(
    _child: &Child,
    _queued: &std::collections::HashSet<i32>,
) -> Option<std::collections::BTreeSet<String>> {
    Some(std::collections::BTreeSet::new())
}

#[cfg(unix)]
mod unix {
    use std::collections::{BTreeSet, HashMap, HashSet};
    use std::process::{Child, Command};

    use rustix::process::{Pid, Signal, kill_process, kill_process_group};
    use tierline_core::steps::{self, Proc};

    /// pid -> (parent, command line)
    type Table = HashMap<i32, (i32, String)>;

    /// From `/proc`, else from `ps` (macOS).
    fn processes() -> Table {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return from_ps();
        };
        entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
                let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
                // after the command name in parentheses: state, parent
                let (_, fields) = stat.rsplit_once(')')?;
                let parent = fields.split_whitespace().nth(1)?.parse().ok()?;
                let args = std::fs::read(entry.path().join("cmdline")).ok()?;
                Some((pid, (parent, String::from_utf8_lossy(&args).into_owned())))
            })
            .collect()
    }

    fn from_ps() -> Table {
        let Ok(done) = Command::new("ps")
            .args(["-A", "-o", "pid=,ppid=,args="])
            .output()
        else {
            return Table::new();
        };
        String::from_utf8_lossy(&done.stdout)
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                let pid = words.next()?.parse().ok()?;
                let parent = words.next()?.parse().ok()?;
                // NUL between the arguments, as in `/proc/<pid>/cmdline`
                Some((pid, (parent, words.collect::<Vec<_>>().join("\0"))))
            })
            .collect()
    }

    /// The names of the steps running below `child` now; `None` when the run waits in a queue ([`steps::running`]).
    pub(crate) fn steps_of(child: &Child, queued: &HashSet<i32>) -> Option<BTreeSet<String>> {
        let table: HashMap<i32, Proc> = processes()
            .into_iter()
            .map(|(pid, (parent, line))| {
                let args = line
                    .split('\0')
                    .filter(|arg| !arg.is_empty())
                    .map(str::to_owned)
                    .collect();
                (pid, Proc { parent, args })
            })
            .collect();
        steps::running(
            Pid::from_child(child).as_raw_nonzero().get(),
            &table,
            queued,
        )
    }

    /// The command lines of `child` and every process below it, the arguments joined by spaces.
    pub(crate) fn command_lines(child: &Child) -> Vec<String> {
        Tree::of(child)
            .seen
            .into_values()
            .map(|line| line.trim_end_matches('\0').replace('\0', " "))
            .collect()
    }

    /// A child and every process seen below it.
    #[derive(Debug)]
    pub(crate) struct Tree {
        root: Pid,
        /// pid -> command line when first seen, so that a reused pid is left alone.
        seen: HashMap<i32, String>,
    }

    impl Tree {
        pub(crate) fn of(child: &Child) -> Self {
            let mut tree = Self {
                root: Pid::from_child(child),
                seen: HashMap::new(),
            };
            tree.look(&processes());
            tree
        }

        fn look(&mut self, table: &Table) {
            let mut wanted: Vec<i32> = vec![self.root.as_raw_nonzero().get()];
            wanted.extend(
                self.seen
                    .iter()
                    .filter(|(pid, args)| table.get(pid).is_some_and(|(_, now)| now == *args))
                    .map(|(pid, _)| *pid),
            );
            let mut index = 0;
            while let Some(&pid) = wanted.get(index) {
                index += 1;
                if let Some((_, args)) = table.get(&pid) {
                    self.seen.entry(pid).or_insert_with(|| args.clone());
                }
                for (&child, &(parent, _)) in table {
                    if parent == pid && !wanted.contains(&child) {
                        wanted.push(child);
                    }
                }
            }
        }

        fn living(&self, table: &Table) -> Vec<Pid> {
            self.seen
                .iter()
                .filter(|(pid, args)| table.get(pid).is_some_and(|(_, now)| now == *args))
                .filter_map(|(&pid, _)| Pid::from_raw(pid))
                .collect()
        }

        /// Signal the child's group and every process of the tree.
        pub(crate) fn signal(&mut self, signal: Signal) {
            let table = processes();
            self.look(&table);
            // what is already gone needs no signal
            let _gone = kill_process_group(self.root, signal).is_err();
            for pid in self.living(&table) {
                let _gone = kill_process(pid, signal).is_err();
            }
        }

        /// Whether a process seen before still runs.
        pub(crate) fn alive(&self) -> bool {
            !self.living(&processes()).is_empty()
        }
    }
}
