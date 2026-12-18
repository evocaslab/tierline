//! The names of the steps running below a command, from a table of processes.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::BuildHasher;

/// One process of the table.
#[derive(Debug, Clone)]
pub struct Proc {
    /// The parent's process id.
    pub parent: i32,
    /// The command line, one argument per item.
    pub args: Vec<String>,
}

/// Programs that only start another one: a step is named after what they start.
const WRAPPERS: [&str; 17] = [
    "bash",
    "sh",
    "env",
    "git",
    "prek",
    "just",
    "uv",
    "python",
    "python3",
    "pre-commit",
    "nice",
    "ionice",
    "setsid",
    "nohup",
    "timeout",
    "systemd-run",
    "tierline",
];
const NAME_CHARS: usize = 60;

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// An argument fit to be shown: a plain word or path, so that no header, assignment or URL with a password is.
fn shown(arg: &str) -> bool {
    !arg.starts_with('-')
        && arg
            .chars()
            .all(|c| c.is_alphanumeric() || "-_./:+".contains(c))
}

fn is_script(arg: &str) -> bool {
    std::path::Path::new(arg)
        .extension()
        .is_some_and(|extension| extension == "py" || extension == "sh")
}

/// The short name of a command: the script (or program) and its first plain argument.
fn label(args: &[String]) -> String {
    let Some(first) = args.first() else {
        return String::new();
    };
    let program = file_name(first);
    let runs_a_script = ["bash", "sh", "env", "uv"].contains(&program)
        || program.starts_with("python")
        || program.starts_with("pypy");
    let script = args
        .iter()
        .position(|a| runs_a_script && is_script(a) && shown(a))
        .unwrap_or(0);
    let mut words = args.iter().skip(script);
    let name = words.next().map_or("", |a| file_name(a));
    let rest = words.find(|a| shown(a)).map_or("", |a| file_name(a));
    format!("{name} {rest}")
        .trim()
        .chars()
        .take(NAME_CHARS)
        .collect()
}

/// The name of the step `leaf` belongs to: its outermost ancestor below `root` (or `root`) that is not a wrapper.
fn step_of<S: BuildHasher>(leaf: i32, root: i32, table: &HashMap<i32, Proc, S>) -> String {
    let mut chain = vec![leaf];
    let mut pid = leaf;
    while pid != root {
        let Some(found) = table.get(&pid) else { break };
        if chain.contains(&found.parent) {
            break;
        }
        pid = found.parent;
        chain.push(pid);
    }
    let labels = |pid: &i32| table.get(pid).map(|found| label(&found.args));
    chain
        .iter()
        .rev()
        .filter_map(labels)
        .find(|name| {
            name.split_whitespace()
                .next()
                .is_some_and(|word| !WRAPPERS.contains(&word))
        })
        .or_else(|| labels(&leaf))
        .unwrap_or_default()
}

/// Programs that only copy a pipe on: idle for as long as the stage that feeds them is.
const PASSIVE: [&str; 2] = ["tee", "cat"];

/// `top` and its descendants in the table.
fn tree_of(top: i32, children: &HashMap<i32, Vec<i32>>) -> BTreeSet<i32> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![top];
    while let Some(pid) = todo.pop() {
        if seen.insert(pid) {
            todo.extend(children.get(&pid).into_iter().flatten());
        }
    }
    seen
}

/// A process that has ended and is not yet collected runs nothing: it has no command line (`ps` says `<defunct>`).
fn ended(found: &Proc) -> bool {
    found.args.first().is_none_or(|first| first == "<defunct>")
}

/// The steps running now below `root`: one name for every process without a child. `queued` holds the processes
/// that wait in a queue; they and what they started are no step. `None` when the run as a whole waits: one of its
/// processes is queued, and nothing runs beside it but passive pipe readers next to it or one of its ancestors, as
/// in `stage 2>&1 | tee log`.
#[must_use]
pub fn running<S: BuildHasher, T: BuildHasher>(
    root: i32,
    table: &HashMap<i32, Proc, S>,
    queued: &HashSet<i32, T>,
) -> Option<BTreeSet<String>> {
    let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
    for (&pid, found) in table {
        // without a queue the ended ones change nothing
        if queued.is_empty() || !ended(found) {
            children.entry(found.parent).or_default().push(pid);
        }
    }
    let tree: BTreeSet<i32> = tree_of(root, &children)
        .into_iter()
        .filter(|pid| {
            table
                .get(pid)
                .is_some_and(|found| queued.is_empty() || !ended(found))
        })
        .collect();
    let waiters: BTreeSet<i32> = tree
        .iter()
        .filter(|pid| queued.contains(pid))
        .flat_map(|&pid| tree_of(pid, &children))
        .collect();
    // the ancestors of the waiters
    let mut above = BTreeSet::new();
    for pid in &waiters {
        let mut next = table.get(pid).map(|found| found.parent);
        while let Some(parent) = next.filter(|parent| tree.contains(parent)) {
            if !above.insert(parent) {
                break;
            }
            next = table.get(&parent).map(|found| found.parent);
        }
    }
    let passive = |found: &Proc| {
        above.contains(&found.parent)
            && found
                .args
                .first()
                .is_some_and(|first| PASSIVE.contains(&file_name(first)))
    };
    let leaves: Vec<i32> = tree
        .into_iter()
        .filter(|pid| !children.contains_key(pid) && !waiters.contains(pid))
        .filter(|pid| table.get(pid).is_some_and(|found| !passive(found)))
        .collect();
    if leaves.is_empty() && !waiters.is_empty() {
        return None;
    }
    let mut names: BTreeSet<String> = leaves
        .into_iter()
        .map(|pid| step_of(pid, root, table))
        .collect();
    names.remove("");
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[(i32, i32, &[&str])]) -> HashMap<i32, Proc> {
        rows.iter()
            .map(|&(pid, parent, args)| {
                let args = args.iter().map(|&a| a.to_owned()).collect();
                (pid, Proc { parent, args })
            })
            .collect()
    }

    fn names(table: &HashMap<i32, Proc>) -> Vec<String> {
        found(table, &[]).unwrap()
    }

    fn found(table: &HashMap<i32, Proc>, queued: &[i32]) -> Option<Vec<String>> {
        let queued: HashSet<i32> = queued.iter().copied().collect();
        running(10, table, &queued).map(|names| names.into_iter().collect())
    }

    #[test]
    fn a_queued_process_with_only_passive_readers_beside_it_waits() {
        let waiting = table(&[
            (10, 1, &["bash", "gate.sh"]),
            (11, 10, &["bash", "lock.sh"]),
            (12, 11, &["sleep", "1"]),
            (13, 10, &["/usr/bin/tee", "gate.log"]),
            // ended and not collected yet
            (14, 10, &[]),
            (15, 10, &["<defunct>"]),
        ]);
        assert_eq!(found(&waiting, &[11]), None);
        // the root itself may be the one that waits
        assert_eq!(found(&waiting, &[10]), None);
        // a ticket of a process outside the run says nothing
        assert_eq!(found(&waiting, &[99]).unwrap(), ["gate.sh"]);
    }

    #[test]
    fn a_running_step_beside_a_queued_process_is_no_wait() {
        let busy = table(&[
            (10, 1, &["bash", "gate.sh"]),
            (11, 10, &["bash", "lock.sh"]),
            (12, 11, &["sleep", "1"]),
            (13, 10, &["cargo", "clippy"]),
        ]);
        assert_eq!(found(&busy, &[11]).unwrap(), ["gate.sh"]);
        // a reader that is not next to a waiter or an ancestor of one is a running step
        let elsewhere = table(&[
            (10, 1, &["bash", "gate.sh"]),
            (11, 10, &["bash", "lock.sh"]),
            (13, 10, &["bash", "other.sh"]),
            (14, 13, &["cat", "big"]),
        ]);
        assert!(found(&elsewhere, &[11]).is_some());
    }

    #[test]
    fn a_step_is_the_outermost_program_that_is_not_a_wrapper() {
        let found = table(&[
            (10, 1, &["/bin/bash", "-c", "just gate"]),
            (11, 10, &["just", "gate"]),
            (12, 11, &["/usr/bin/cargo", "clippy", "--locked"]),
            (13, 12, &["rustc", "--crate-name", "x"]),
            (14, 11, &["uv", "run", "scripts/quality/check.py"]),
            (99, 1, &["elsewhere"]),
        ]);
        assert_eq!(names(&found), ["cargo clippy", "check.py"]);
    }

    #[test]
    fn a_wrapper_alone_keeps_its_name_and_values_are_not_shown() {
        let only = table(&[(10, 1, &["sh", "-c", "read -r line"])]);
        assert_eq!(names(&only), ["sh"]);
        let secret = table(&[(
            10,
            1,
            &[
                "curl",
                "-H",
                "Authorization: Bearer t",
                "https://u:p@host/x",
            ],
        )]);
        assert_eq!(names(&secret), ["curl"]);
        assert_eq!(names(&table(&[])), Vec::<String>::new());
    }
}
