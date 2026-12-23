# splitcheck

Name what in a repository is big enough to split, and keep it from growing. Offline; reads the tracked and the new
files of a git checkout.

```bash
splitcheck [DIR]                 # one line per new or grown unit, exit 1; without a baseline every unit
splitcheck [DIR] --record        # write what is over a limit now into the baseline of the config file
splitcheck [DIR] --config FILE   # another config than DIR/splitcheck.toml
splitcheck [DIR] --json          # one JSON object per unit over a limit: unit, path, measure, limit, recorded, fail
splitcheck [DIR] --co-change [N] # report only: the N (20) strongest pairs of files that change together
```

A unit is one of:

| Unit | What |
| --- | --- |
| `file` | a hand-written `.rs`, `.py`, `.js`, `.ts`, `.vue` or `.sh` file over 1500 lines |
| `package` | a Cargo package over 30000 lines in `src` |
| `test-binaries` | a package with more than one integration-test binary |
| `cycle` | each top-level Rust module, Python file or JS/TS/Vue file in a group that use each other |
| `crate-cycle` | each package in such a group, dev-dependencies included (Cargo allows that cycle) |
| `forbidden` | a use that a `[[forbidden]]` rule refuses |

Generated and vendored files (by folder, name, first lines or the `linguist-generated` attribute) do not count. Python
imports under `if TYPE_CHECKING:` and `import type` are left out.

With a `[baseline]` table only a new unit, or one above its record (lines: by over 2 %), fails. A recorded cycle may
shrink; a member that joins it is new, a member whose cycle grows fails. A forbidden use is recorded with the number of
files that have it. Exit 2: the files or the config could not be read, which is never a pass.

The co-change report ranks pairs of different modules (folders outside Rust) by the share of the commits that changed
both, a commit of many files counting little for each pair. Tests are left out. It never fails.

```toml
[limits]
file-lines = 1500
package-lines = 30000
test-binaries = 1
cycle-modules = 1            # the largest cycle that is not named; 1 names every cycle

[[forbidden]]                # paths (a file or folder, `*` any text); `to` may be an outside crate's name
from = "crates/core"
to = "crates/api"
reason = "core knows no API"

[limits.language.shell]      # rust, python, web or shell
file-lines = 800

[packages.big-package]       # a package's own limits need a reason
package-lines = 40000
reason = "being split"

[baseline]                   # written by --record; keep it last
"file src/big.py" = 1900
```

Rust is read with `syn`, Python and JS/TS/Vue with the tree-sitter grammars, cycles are petgraph's. The language
tools that do the same (`import-linter`, `dependency-cruiser`, `cargo-modules`) are not wrapped: they need each
repository's runtime and installed packages, or run its configuration as code, and splitcheck only reads files.

A new language is one adapter behind the `Language` trait in `src/adapters/`. Exit codes and the JSON objects are the
interface: the crate depends on no other crate of its workspace, so that it can move to a repository of its own.
