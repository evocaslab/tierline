# splitcheck

Name what in a repository is big enough to split, and keep it from growing. Offline; reads the tracked and the new
files of a git checkout.

```bash
splitcheck [DIR]                 # one line per new or grown unit, exit 1; without a baseline every unit
splitcheck [DIR] --record        # write what is over a limit now into the baseline of the config file
splitcheck [DIR] --config FILE   # another config than DIR/splitcheck.toml
splitcheck [DIR] --json          # one JSON object per unit over a limit: unit, path, measure, limit, recorded, fail
```

A unit is a hand-written `.rs`, `.py`, `.js`, `.ts`, `.vue` or `.sh` file over 1500 lines, a Cargo package over 30000
lines in `src`, a package with more than one integration-test binary, and, when `cycle-modules` is set, a group of
top-level modules that use each other. Generated and vendored files (by folder, name, first lines or the
`linguist-generated` attribute) do not count.

With a `[baseline]` table only a new unit, or one over 2 % above its record, fails. Exit 2: the files or the config
could not be read, which is never a pass.

```toml
[limits]
file-lines = 1500
package-lines = 30000
test-binaries = 1
cycle-modules = 1            # refuse any module cycle; no limit when not set

[limits.language.shell]      # rust, python, web or shell
file-lines = 800

[packages.big-package]       # a package's own limits need a reason
package-lines = 40000
reason = "being split"

[baseline]                   # written by --record; keep it last
"file src/big.py" = 1900
```

A new language is one adapter behind the `Language` trait in `src/adapters/`. Exit codes and the JSON objects are the
interface: the crate depends on no other crate of its workspace, so that it can move to a repository of its own.
