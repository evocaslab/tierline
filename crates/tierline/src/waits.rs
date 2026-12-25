//! What says that a timed run is waiting: marker lines in log files and tickets in queue folders.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use clap::Args;

use crate::commands::not_blank;

/// The wait flags of `time`.
#[derive(Debug, Default, Args)]
pub(crate) struct Waits {
    /// A log whose marker lines say when the run waits (repeatable): it waits while the last --wait-open text of
    /// any such log comes after its last --wait-done text.
    #[arg(long = "wait-log", value_name = "FILE", requires_all = ["open", "done"])]
    logs: Vec<PathBuf>,
    /// The text that opens a wait in a --wait-log.
    #[arg(long = "wait-open", value_name = "TEXT", requires = "logs", value_parser = not_blank)]
    open: Option<String>,
    /// The text that ends a wait in a --wait-log.
    #[arg(long = "wait-done", value_name = "TEXT", requires = "logs", value_parser = not_blank)]
    done: Option<String>,
    /// A folder of queue tickets, files named `...-<pid>` (repeatable; a `*` part is every subfolder): the run waits
    /// while a ticket is of one of its processes and it runs nothing beside that one but `tee` or `cat`.
    #[arg(long = "wait-queue", value_name = "DIR")]
    queues: Vec<PathBuf>,
}

impl Waits {
    /// Whether any wait flag is given.
    pub(crate) fn given(&self) -> bool {
        !self.logs.is_empty() || !self.queues.is_empty()
    }

    /// Whether a log's last marker says that the run waits. A log that cannot be read says nothing.
    pub(crate) fn open_in_a_log(&self) -> bool {
        let (Some(open), Some(done)) = (&self.open, &self.done) else {
            return false;
        };
        self.logs.iter().any(|path| {
            std::fs::read(path).is_ok_and(|bytes| {
                let text = String::from_utf8_lossy(&bytes);
                // only what follows the last done text counts: the open text may be a part of it
                let rest = text
                    .rfind(done.as_str())
                    .and_then(|at| text.get(at + done.len()..));
                rest.unwrap_or(&text).contains(open.as_str())
            })
        })
    }

    /// The process ids that hold a ticket now.
    pub(crate) fn queued(&self) -> HashSet<i32> {
        self.queues
            .iter()
            .flat_map(|queue| folders(queue))
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name();
                let (_, pid) = name.to_str()?.rsplit_once('-')?;
                pid.parse().ok()
            })
            .collect()
    }
}

/// The folders `pattern` names now: a part that is exactly `*` stands for every entry there.
fn folders(pattern: &Path) -> Vec<PathBuf> {
    pattern
        .components()
        .fold(vec![PathBuf::new()], |found, part| {
            if part != Component::Normal("*".as_ref()) {
                return found.into_iter().map(|path| path.join(part)).collect();
            }
            found
                .into_iter()
                .filter_map(|path| {
                    let here = if path.as_os_str().is_empty() {
                        Path::new(".")
                    } else {
                        &path
                    };
                    let entries = std::fs::read_dir(here).ok()?;
                    Some(
                        entries
                            .filter_map(Result::ok)
                            .map(|entry| path.join(entry.file_name()))
                            .collect::<Vec<_>>(),
                    )
                })
                .flatten()
                .collect()
        })
}

#[cfg(test)]
mod tests {
    use super::Waits;

    /// Whether `text` in a log means waiting, with these two markers.
    fn open(text: &str, open: &str, done: &str) -> bool {
        let dir = tempfile::tempdir().ok();
        let log = dir.as_ref().map(|dir| dir.path().join("log"));
        let written = log
            .as_ref()
            .is_some_and(|log| std::fs::write(log, text).is_ok());
        assert!(written, "no log to read");
        Waits {
            logs: log.into_iter().collect(),
            open: Some(open.to_owned()),
            done: Some(done.to_owned()),
            queues: Vec::new(),
        }
        .open_in_a_log()
    }

    #[test]
    fn an_open_text_inside_the_done_text_opens_no_wait() {
        assert!(open("waiting\n", "waiting", "done waiting"));
        assert!(!open("waiting\ndone waiting\n", "waiting", "done waiting"));
        assert!(open(
            "waiting\ndone waiting\nwaiting\n",
            "waiting",
            "done waiting"
        ));
    }
}
