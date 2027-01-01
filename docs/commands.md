# Rules of `check` and the other crate

Where `check` differs from other checkers, and the second program of the workspace. Every command:
[get started](usage.md#use). Overview: [README](../README.md).

## Rule shape: what is missing

`check` follows the [rule shape](https://github.com/evocaslab/ommascore/blob/main/docs/rule-shape.md) of the checkers
except for these, each with its reason:

- A config cannot turn a rule off other than by a skip, limit it to paths or set options per rule: the rules judge the
  repository as a whole. There are no skip comments or per-path skips for the same reason.
- An `unknown` answer is printed and counted and exits 0, because changing the default would turn passing repositories
  red. `check --strict` exits 2 for it, the code that otherwise means wrong usage or unreadable input.
- A rule that does not apply or has no input is recorded as `n-a`, not `info`. `changelog` without `--base` records a
  `pass` whose evidence says that no change was judged; the count line lists that part as not run.
- `rules` and `explain` cover `check`, not the conditions of `proof`.

## Units to split

[`crates/splitcheck`](../crates/splitcheck/README.md) is a second program of this workspace, not released yet: it names
large source files and packages, dependency cycles and forbidden uses, and fails when one is new or grows. A gate runs
it as one more hook; it shares no code with `tierline`.
