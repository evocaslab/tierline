//! The `[run.locks]` of `run` across checkouts: one file lock for each name under the git folder that the
//! worktrees of a repo share. The system drops the lock of a run that dies, so none is left behind.

use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tierline_core::check::Checkout as _;
use tierline_core::text::printable;

use crate::checkout::Disk;
use crate::commands::Failure;
use crate::output;

/// The pause between two tries for a lock that another run holds.
const PAUSE: Duration = Duration::from_millis(200);

/// The named locks of a repo, and the folder their files are in.
pub(crate) struct Locks {
    groups: BTreeMap<String, Vec<String>>,
    folder: PathBuf,
}

/// The locks of one call; they are free again when this is dropped.
pub(crate) struct Held {
    _files: Vec<File>,
    /// The seconds spent waiting for them.
    pub(crate) waited_s: f64,
}

/// Who asks for a lock: what a run that waits for it is told.
pub(crate) struct Holder<'a> {
    pub(crate) tier: &'a str,
    /// `None` when the call runs a whole stage.
    pub(crate) hook: Option<&'a str>,
}

impl Locks {
    pub(crate) fn of(disk: &Disk, groups: BTreeMap<String, Vec<String>>) -> Result<Self, Failure> {
        let mut folder = PathBuf::new();
        if !groups.is_empty() {
            let (code, out) = disk.git(&["rev-parse", "--git-common-dir"]);
            if code != 0 {
                return Err(Failure::usage("git rev-parse --git-common-dir failed"));
            }
            folder = disk
                .root
                .join(out.trim_end_matches('\n'))
                .join("tierline/locks");
            std::fs::create_dir_all(&folder)
                .map_err(|error| Failure::usage(format!("{}: {error}", folder.display())))?;
        }
        Ok(Self { groups, folder })
    }

    /// Take every lock of the call, waiting for runs that hold one; a call whose hook cannot be named takes all.
    /// `None` when `give_up` said so during a wait.
    ///
    /// The files are taken in one order, so two runs cannot each hold what the other waits for. Names that end up in
    /// one file are one lock.
    pub(crate) fn hold(
        &self,
        holder: &Holder<'_>,
        checkout: &str,
        give_up: impl Fn() -> bool,
    ) -> Result<Option<Held>, Failure> {
        let names = self.groups.iter().filter(|(_, ids)| {
            holder
                .hook
                .is_none_or(|hook| ids.iter().any(|id| id == hook))
        });
        let mut locks = BTreeMap::new();
        for (name, _) in names {
            let stem: String = name
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || "-_.".contains(c) {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            locks.entry(stem).or_insert(name);
        }
        let started = Instant::now();
        let mut waited = false;
        let mut files = Vec::new();
        for (stem, name) in locks {
            let path = self.folder.join(format!("{stem}.lock"));
            let note = self.folder.join(format!("{stem}.holder"));
            let failed = |error| Failure::usage(format!("{}: {error}", path.display()));
            let file = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&path)
                .map_err(failed)?;
            let mut said = None;
            loop {
                match file.try_lock() {
                    Ok(()) => break,
                    Err(TryLockError::WouldBlock) => {}
                    Err(TryLockError::Error(error)) => return Err(failed(error)),
                }
                let by = std::fs::read_to_string(&note).unwrap_or_default();
                if said.as_ref() != Some(&by) {
                    let who = if by.is_empty() { "another run" } else { &by };
                    output::error(&printable(&format!("lock {name}: waiting, held by {who}")));
                    said = Some(by);
                }
                if give_up() {
                    return Ok(None);
                }
                std::thread::sleep(PAUSE);
            }
            if said.is_some() {
                waited = true;
                output::error(&printable(&format!("lock {name}: taken")));
            }
            let me = format!(
                "pid {} in {checkout} (tier {}, {})",
                std::process::id(),
                holder.tier,
                holder.hook.unwrap_or("a whole stage")
            );
            // only the line a waiting run prints: without it the lock still holds
            let _unnamed = std::fs::write(&note, me).is_err();
            files.push(file);
        }
        let waited_s = if waited {
            started.elapsed().as_secs_f64()
        } else {
            0.0
        };
        Ok(Some(Held {
            _files: files,
            waited_s,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_names_with_one_file_do_not_wait_for_each_other() {
        let folder = tempfile::tempdir().unwrap();
        let ids = vec!["lint".to_owned()];
        let locks = Locks {
            groups: [
                ("cargo/build".to_owned(), ids.clone()),
                ("cargo_build".to_owned(), ids),
            ]
            .into(),
            folder: folder.path().to_path_buf(),
        };
        let holder = Holder {
            tier: "commit",
            hook: Some("lint"),
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        let held = locks
            .hold(&holder, "repo", || Instant::now() >= deadline)
            .unwrap();
        assert!(held.is_some());
    }

    #[test]
    fn a_wait_that_is_given_up_ends_without_the_lock() {
        let folder = tempfile::tempdir().unwrap();
        let locks = Locks {
            groups: [("e2e".to_owned(), vec!["lint".to_owned()])].into(),
            folder: folder.path().to_path_buf(),
        };
        let holder = Holder {
            tier: "commit",
            hook: Some("lint"),
        };
        let first = locks.hold(&holder, "one", || false).unwrap();
        assert!(first.is_some());
        let second = locks.hold(&holder, "other", || true).unwrap();
        assert!(second.is_none());
    }
}
