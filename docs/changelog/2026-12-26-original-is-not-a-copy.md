# fix/original-is-not-a-copy

What changed:

- `[check] originals` in `dev-flow.toml` names the replaced scripts whose original the repository holds, such as
  `scripts/setup/setup-just.sh`. `no-vendored` no longer calls a named file a copy. Without the key nothing changes.
- A named file that is gone, or whose header says it is a copy, still fails. A path that the rule does not look for is
  refused with the rest of `dev-flow.toml`.
- Rust API, breaking: `flow::Check` has a new public field, `originals`.

Tests: the original passes; another replaced script, a marked copy and a missing file fail; each wrong shape of the key
is refused with its line.

Skipped: nothing.
