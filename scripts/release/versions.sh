#!/usr/bin/env bash
# Version check: every place a version lives says the same thing, and equals the tag.
# Usage: scripts/release/versions.sh [<tag>]
#   <tag>  the tag to cut, e.g. v0.1.0; without it only the files are compared with each other.
# Compares: [workspace.package] version, the two crates in Cargo.lock, and that crates/tierline/pyproject.toml takes
# its version from Cargo.toml (dynamic, no literal copy). Works on a dirty tree and any branch (CI runs it on the tag).
# Bash 3.2 compatible; no jq, no network.
set -euo pipefail

usage() {
    sed -n '3,7s/^# \{0,1\}//p' "${0}" >&2
    exit 2
}

[[ "${1:-}" == -h || "${1:-}" == --help ]] && usage

root="$(cd "$(dirname "${0}")/../.." && pwd)"
cd "${root}"
fail=0
problem() {
    echo "release-versions: $*" >&2
    fail=1
}

# The first `version = "..."` after the [workspace.package] header.
workspace="$(sed -n '/^\[workspace\.package\]/,/^\[/{s/^version = "\(.*\)"$/\1/p;}' Cargo.toml | head -n 1)"
[[ -n "${workspace}" ]] || {
    echo "release-versions: no [workspace.package] version in Cargo.toml" >&2
    exit 1
}

for crate in tierline tierline-core; do
    locked="$(sed -n "/^name = \"evocaslab-${crate}\"\$/{n;s/^version = \"\(.*\)\"\$/\1/p;}" Cargo.lock | head -n 1)"
    [[ "${locked}" == "${workspace}" ]] ||
        problem "Cargo.lock has evocaslab-${crate} ${locked:-none}, workspace version is ${workspace}"
    grep -q '^version\.workspace = true$' "crates/${crate}/Cargo.toml" ||
        problem "crates/${crate}/Cargo.toml does not inherit the workspace version"
done

# The core crate's version as the binary crate requires it from crates.io.
required="$(sed -n 's/^tierline_core = {.* version = "\(.*\)" }$/\1/p' Cargo.toml)"
[[ "${required}" == "${workspace}" ]] ||
    problem "[workspace.dependencies] tierline_core requires ${required:-none}, workspace version is ${workspace}"

wheel=crates/tierline/pyproject.toml
grep -q '^dynamic = \["version"\]$' "${wheel}" || problem "${wheel} must declare dynamic = [\"version\"]"
if grep -q '^version = ' "${wheel}"; then
    problem "${wheel} has a literal version; it comes from Cargo.toml"
fi

if [[ -n "${1:-}" && "${1}" != "v${workspace}" ]]; then
    problem "tag ${1} does not equal v${workspace} from Cargo.toml"
fi

if ((fail)); then
    exit 1
fi
echo "release-versions: ok, ${workspace}${1:+ equals tag ${1}} in Cargo.toml, Cargo.lock and the wheel metadata"
