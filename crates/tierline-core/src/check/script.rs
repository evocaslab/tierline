//! What can be shown from the text of a shell script: that the gate runs first, that a hook runs the hooks.
//!
//! Both readings are deliberately narrow. A script they cannot follow is never taken as good.

use crate::pattern::{Pattern, compile};

/// How a failure may be passed on: `exit`, `exit $?` or a status from 1 to 255, and nothing after it.
const PASS_ON: &str =
    r#"(?: *\|\| *exit(?: +(?:"?\$\?"?|[1-9]|[1-9]\d|1\d\d|2[0-4]\d|25[0-5]))?)?"#;
/// Arguments that cannot start or hide another command.
const ARGS: &str = r"(?: +[^|;&()<>`]*?)?";

/// A direct gate call: one of the gate recipes, or the repo's gate-record check.
static GATE_CALL: Pattern = Pattern::new(|| {
    let call =
        r"(?:just (?:q-check|q-gate-cached|q-passed)|(?:\./)?(?:[\w.-]+/)*gate\w*\.sh passed)";
    compile(&format!("^{call}{ARGS}{PASS_ON}$"))
});
/// A call of a script of the repo.
static SCRIPT_CALL: Pattern = Pattern::new(|| {
    let path = r"(?:exec +)?(?:(?:bash|sh) +)?((?:\./)?[\w./-]+\.sh)";
    compile(&format!("^{path}{ARGS}{PASS_ON}$"))
});
static SET: Pattern = Pattern::new(|| {
    compile(r"^set(?: +[-+][A-Za-z]+| +(?:pipefail|errexit|nounset|errtrace|xtrace))+$")
});
/// A variable set to a plain value: no command is run by it.
static ASSIGNMENT: Pattern = Pattern::new(|| {
    compile(r#"^(?:(?:export|readonly|local) +)?\w+=(?:"[^"`]*"|'[^']*'|[^\s;|&<>()`"']*)$"#)
});
static CHANGE_FOLDER: Pattern = Pattern::new(|| {
    let own = r#""\$\(dirname "?\$(?:0|\{BASH_SOURCE\[0\]\})"?\)[\w./-]*""#;
    compile(&format!(
        r#"^cd (?:-- )?(?:{own}|[\w./-]+|"[\w./${{}}-]+"){PASS_ON}$"#
    ))
});

/// An `exit` that ends the script as a success, in a function too.
static EXIT_ZERO: Pattern =
    Pattern::new(|| compile(r"(?:^|[;&|{(]|\b(?:then|do|else)\b) *exit(?: +0)? *(?:$|[;&|})#])"));
/// A bare `exit` after `||`: it ends the script with the failed status, not as a success.
static FAILURE_EXIT: Pattern =
    Pattern::new(|| compile(r#"\|\| *exit(?: +"?\$\?"?)? *($|[;&|})#])"#));
/// A `return` that ends the script as a success when it is in no function.
static RETURN_ZERO: Pattern =
    Pattern::new(|| compile(r"(?:^|[;&|{(]|\b(?:then|do|else)\b) *return(?: +0)? *(?:$|[;&|})#])"));
/// The start of a function definition.
static FUNCTION: Pattern = Pattern::new(|| compile(r"^(?:function +[\w:.-]+|[\w:.-]+ *\(\))"));
/// A command that is `hook-impl` of `prek` or `pre-commit`.
static HOOK_CALL: Pattern = Pattern::new(|| {
    let tool = r#"(?:"\$\{?PREK\}?"|"[^"]*/(?:prek|pre-commit)"|(?:[^\s"']*/)?(?:prek|pre-commit)|(?:[^\s"']*/)?python[\d.]* +-m ?pre_commit)"#;
    compile(&format!(
        r#"^(?:exec +)?{tool} +hook-impl(?: +[^|;&<>`]*|(?: +[^|;&<>`]*)?"\$@")?$"#
    ))
});

/// What runs first in a script, after comments, `set`, plain assignments and `cd`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum First {
    /// The gate, and its failure stops the script.
    Gate,
    /// A script of the repo, and its failure stops this one.
    Script(String),
    /// Something else, or nothing that can be followed.
    Other,
}

/// The lines of a script as commands: continuations joined, trimmed, blank lines and comments dropped.
fn commands<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out = Vec::new();
    let mut open = String::new();
    for line in lines {
        let line = line.trim();
        if open.is_empty() && line.starts_with('#') {
            continue;
        }
        if let Some(head) = line.strip_suffix('\\') {
            open.push_str(head);
            continue;
        }
        open.push_str(line);
        if !open.is_empty() {
            out.push(std::mem::take(&mut open));
        }
    }
    if !open.is_empty() {
        out.push(open);
    }
    out
}

/// Whether `set` leaves the script stopping at a failure.
fn errexit(line: &str, before: bool) -> bool {
    let mut stops = before;
    let mut on = true;
    // whether the flags before ask for an option by name
    let mut named = false;
    for word in line.split_whitespace().skip(1) {
        if let Some(flags) = word.strip_prefix('-') {
            on = true;
            stops |= flags.contains('e');
            named = flags.contains('o');
        } else if let Some(flags) = word.strip_prefix('+') {
            on = false;
            stops &= !flags.contains('e');
            named = flags.contains('o');
        } else {
            if named && word == "errexit" {
                stops = on;
            }
            named = false;
        }
    }
    stops
}

/// The first command of a script that matters. `strict`: a failing line already stops it (a `just` recipe
/// without a shebang), else a `set -e` before the command must. `at_start` drops the `@` of a recipe line.
pub(super) fn first<'a>(lines: impl Iterator<Item = &'a str>, strict: bool) -> First {
    let mut stops = strict;
    let mut moved = false;
    for line in commands(lines) {
        let line = line.strip_prefix('@').unwrap_or(&line);
        if SET.is_match(line) {
            stops = errexit(line, stops);
        } else if CHANGE_FOLDER.is_match(line) {
            moved = true;
        } else if !ASSIGNMENT.is_match(line) || line.contains("$(") {
            if !stops {
                return First::Other;
            }
            if GATE_CALL.is_match(line) {
                return First::Gate;
            }
            // After a `cd` the path no longer says which file runs.
            return SCRIPT_CALL
                .captures(line)
                .and_then(|found| found.get(1))
                .filter(|_| !moved)
                .map_or(First::Other, |path| First::Script(path.as_str().to_owned()));
        }
    }
    First::Other
}

/// What an installed hook can be shown to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shim {
    /// It ends by running `hook-impl`.
    Runs,
    /// It cannot: no `hook-impl`, or a successful `exit`.
    Never,
    /// Neither can be shown.
    Unclear,
}

/// Whether a command can end the script as a success: an `exit`, or a `return` outside every function.
fn ends_early(commands: &[String]) -> bool {
    let mut depth = 0_usize;
    // a function whose `{` is on a later line
    let mut pending = false;
    for line in commands {
        if EXIT_ZERO.is_match(&FAILURE_EXIT.replace_all(line, "|| false$1")) {
            return true;
        }
        let defines = FUNCTION.is_match(line);
        if depth == 0 && !pending && !defines {
            if RETURN_ZERO.is_match(line) {
                return true;
            }
            continue;
        }
        pending |= defines;
        for word in line.split([' ', '\t', ';']) {
            if word.ends_with('{') && !word.contains('$') {
                depth += 1;
                pending = false;
            } else if word.starts_with('}') {
                depth = depth.saturating_sub(1);
            }
        }
        // what follows the closing brace on its line is outside the function
        let after = line.rsplit_once('}').map(|(_, after)| after);
        if depth == 0 && after.is_some_and(|after| RETURN_ZERO.is_match(after)) {
            return true;
        }
    }
    false
}

/// Whether the hook runs the configured hooks: its last command is `hook-impl`, as the shim of `prek`, or it
/// is the template of `pre-commit`.
pub(super) fn shim(text: &str) -> Shim {
    let commands = commands(text.lines());
    if !commands.iter().any(|line| line.contains("hook-impl")) || ends_early(&commands) {
        return Shim::Never;
    }
    let Some((last, before)) = commands.split_last() else {
        return Shim::Never;
    };
    let has = |wanted: &str| commands.iter().any(|line| line == wanted);
    let template = last == "fi"
        && commands
            .iter()
            .any(|line| line.starts_with("ARGS=(hook-impl "))
        && has(r#"exec "$INSTALL_PYTHON" -mpre_commit "${ARGS[@]}""#)
        && has(r#"exec pre-commit "${ARGS[@]}""#);
    let ends = HOOK_CALL.is_match(last)
        && !text.contains("<<")
        && !before.iter().any(|line| {
            line.split([' ', '\t', ';', '&', '|', '(', ')', '{', '}'])
                .any(|word| word == "exec")
        });
    if template || ends {
        Shim::Runs
    } else {
        Shim::Unclear
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(script: &str) -> First {
        first(script.lines(), false)
    }

    #[test]
    fn the_gate_counts_only_when_it_runs_first_and_stops_the_script() {
        for script in [
            "set -euo pipefail\njust q-check\nrelease",
            "#!/usr/bin/env bash\nset -o errexit\ncd \"$(dirname \"$0\")/..\"\nv=\"$1\"\njust q-gate-cached /tmp/log",
            "set -e\nscripts/quality/gate.sh passed || exit 1",
            "set -e\njust q-check || exit $?\n",
        ] {
            assert_eq!(of(script), First::Gate, "{script}");
        }
        for script in [
            "set -e\nrelease\njust q-check",
            "set -e\nif false; then\njust q-check\nfi\nrelease",
            "set -e\n# just q-check\nrelease",
            "set -e\necho just q-check\nrelease",
            "set -e\njust q-check || true",
            "set -e\njust q-check || exit 0",
            "set -e\njust q-check || exit 1; true",
            "set -e\njust q-check || exit 256",
            "set -e\njust q-check ||\ntrue",
            "set -e\njust q-check \\\n || true",
            "set -e\njust q-checks",
            "just q-check\nset -e\nrelease",
            "set -e\nset +e\njust q-check\nrelease",
            "set -u errexit\njust q-check",
            "set -e\nv=\"$(release)\"\njust q-check",
            "set -e\njust q-check \"$(release)\"",
        ] {
            assert_eq!(of(script), First::Other, "{script}");
        }
        assert_eq!(first(["-just q-check"].into_iter(), true), First::Other);
        assert_eq!(first(["@just q-check"].into_iter(), true), First::Gate);
        assert_eq!(
            of("set -e\n./release.sh \"$@\""),
            First::Script("./release.sh".to_owned())
        );
        assert_eq!(of("set -e\ncd sub\n./release.sh"), First::Other);
    }

    #[test]
    #[expect(
        clippy::literal_string_with_formatting_args,
        reason = "the braces are of shell functions"
    )]
    fn a_hook_must_end_in_hook_impl() {
        let prek = "#!/bin/sh\nPREK=\"/x/prek\"\nif [ ! -x \"$PREK\" ]; then\n    PREK=\"prek\"\nfi\n\
                    exec \"$PREK\" hook-impl --hook-dir=\"$HERE\" -- \"$@\"\n";
        let pre_commit = "ARGS=(hook-impl --config=x)\nif [ -x \"$INSTALL_PYTHON\" ]; then\n\
                          exec \"$INSTALL_PYTHON\" -mpre_commit \"${ARGS[@]}\"\n\
                          elif command -v pre-commit > /dev/null; then\nexec pre-commit \"${ARGS[@]}\"\n\
                          else\nexit 1\nfi\n";
        assert_eq!(shim(prek), Shim::Runs);
        assert_eq!(shim(pre_commit), Shim::Runs);
        // a `return` in a function leaves the function, not the hook
        for helper in [
            "ok() {\nreturn 0\n}\nexec prek hook-impl",
            "ok() { return 0; }\nexec prek hook-impl",
            "function ok {\nif true; then\nreturn\nfi\n}\nexec prek hook-impl",
            "cd x || exit\nexec prek hook-impl",
            "cd x || exit $?\nexec prek hook-impl",
        ] {
            assert_eq!(shim(helper), Shim::Runs, "{helper}");
        }
        for never in [
            "ok() {\n:\n}\nreturn 0\nexec prek hook-impl",
            "ok() {\nexit 0\n}\nok\nexec prek hook-impl",
            "exit 0\nexec prek hook-impl -- \"$@\"",
            "true && exit\nexec prek hook-impl",
            "# exec prek hook-impl",
            "true || exit 0\nexec prek hook-impl",
        ] {
            assert_eq!(shim(never), Shim::Never, "{never}");
        }
        for unclear in [
            "echo hook-impl",
            "echo prek hook-impl",
            "exec prek hook-impl || true",
            "exec true\nexec prek hook-impl",
            "x && exec true\nexec prek hook-impl",
            "cat <<X\nexec prek hook-impl",
            "if false; then\nexec prek hook-impl\nfi",
        ] {
            assert_eq!(shim(unclear), Shim::Unclear, "{unclear}");
        }
    }
}
