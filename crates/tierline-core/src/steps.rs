//! The names of the steps running below a command, from a table of processes.

use std::collections::{BTreeSet, HashMap};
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

/// The steps running now below `root`: one name for every process without a child.
#[must_use]
pub fn running<S: BuildHasher>(root: i32, table: &HashMap<i32, Proc, S>) -> BTreeSet<String> {
    let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
    for (&pid, found) in table {
        children.entry(found.parent).or_default().push(pid);
    }
    let mut seen = BTreeSet::new();
    let mut todo = vec![root];
    let mut names = BTreeSet::new();
    while let Some(pid) = todo.pop() {
        if !table.contains_key(&pid) || !seen.insert(pid) {
            continue;
        }
        match children.get(&pid) {
            Some(below) => todo.extend(below),
            None => {
                names.insert(step_of(pid, root, table));
            }
        }
    }
    names.remove("");
    names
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
        running(10, table).into_iter().collect()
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
