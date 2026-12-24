//! A command run with a time limit; over it, the command and every process below it are killed.

use std::io::{self, Read};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(20);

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

/// `Command::output` with a time limit.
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
    use rustix::process::{Pid, Signal, kill_process};

    // Listed before the first signal: a process whose parent is gone is no longer found below the child.
    for pid in below(Pid::from_child(child).as_raw_nonzero().get()) {
        if let Some(pid) = Pid::from_raw(pid) {
            // what is already gone needs no signal
            let _gone = kill_process(pid, Signal::KILL).is_err();
        }
    }
    child.wait().map(|_| ())
}

#[cfg(not(unix))]
fn kill(child: &mut Child) -> io::Result<()> {
    child.kill()?;
    child.wait().map(|_| ())
}

/// `root` and every process below it.
#[cfg(unix)]
fn below(root: i32) -> Vec<i32> {
    let parents = parents();
    let mut wanted = vec![root];
    let mut index = 0;
    while let Some(&pid) = wanted.get(index) {
        index += 1;
        for &(child, parent) in &parents {
            if parent == pid && !wanted.contains(&child) {
                wanted.push(child);
            }
        }
    }
    wanted
}

/// (pid, parent) of every process: from `/proc`, else from `ps` (macOS).
#[cfg(unix)]
fn parents() -> Vec<(i32, i32)> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        let Ok(done) = Command::new("ps").args(["-A", "-o", "pid=,ppid="]).output() else {
            return Vec::new();
        };
        return String::from_utf8_lossy(&done.stdout)
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?))
            })
            .collect();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            // after the command name in parentheses: state, parent
            let (_, fields) = stat.rsplit_once(')')?;
            Some((pid, fields.split_whitespace().nth(1)?.parse().ok()?))
        })
        .collect()
}
