#!/usr/bin/env bash
# Bump check: the version in Cargo.toml follows the SemVer rules of docs/RELEASING.md against the last release tag.
# Usage: scripts/release/bump.sh [--previous] [<tag>]
#   <tag>        the tag being cut, e.g. v0.4.0 (the release workflow); it must be greater than every other v* tag.
#                Without it (the T2 gate) nothing is checked while Cargo.toml still equals the last tag.
#   --previous   print the greatest v* tag other than <tag> (the baseline of `cargo semver-checks`) and exit.
# Fails on: a version below or equal to the last tag (tag mode), a version bump with no `## [X.Y.Z]` section in
# CHANGELOG.md, a bump that breaks the rule (before 1.0 a minor bump needs a `Breaking:` line in the section and a patch
# bump must have none; from 1.0 the same for a major bump), and lines removed from the golden CLI surface
# (crates/tierline/tests/golden/) under a bump that is not breaking. Needs the tags (CI: fetch-depth 0).
# Bash 3.2 compatible; no network.
set -euo pipefail

usage() {
    sed -n '3,11s/^# \{0,1\}//p' "${0}" >&2
    exit 2
}

[[ "${1:-}" == -h || "${1:-}" == --help ]] && usage

want_previous=0
if [[ "${1:-}" == --previous ]]; then
    want_previous=1
    shift
fi
tag="${1:-}"

root="$(cd "$(dirname "${0}")/../.." && pwd)"
cd "${root}"
golden=crates/tierline/tests/golden

fail() {
    echo "release-bump: $*" >&2
    exit 1
}

version="$(sed -n '/^\[workspace\.package\]/,/^\[/{s/^version = "\(.*\)"$/\1/p;}' Cargo.toml | head -n 1)"
[[ -n "${version}" ]] || fail "no [workspace.package] version in Cargo.toml"
if [[ -n "${tag}" ]]; then
    [[ "${tag}" == "v${version}" ]] || fail "tag ${tag} does not equal v${version} from Cargo.toml"
fi

# The greatest v* tag that is not the one being cut, by version order.
last=""
while IFS= read -r candidate; do
    [[ "${candidate}" == "v${version}" && -n "${tag}" ]] && continue
    last="${candidate}"
    break
done < <(git tag --list 'v[0-9]*' --sort=-version:refname)

if ((want_previous)); then
    [[ -n "${last}" ]] || fail "no earlier v* tag"
    echo "${last}"
    exit 0
fi

if [[ -z "${last}" ]]; then
    echo "release-bump: ok, no earlier tag, ${version} is the first release"
    exit 0
fi
old="${last#v}"

if [[ "${old}" == "${version}" ]]; then
    [[ -z "${tag}" ]] || fail "${tag} is already the last tag"
    echo "release-bump: ok, ${version} equals ${last}, nothing to bump"
    exit 0
fi
newest="$(printf '%s\n%s\n' "${old}" "${version}" | sort -V | tail -n 1)"
[[ "${newest}" == "${version}" ]] || fail "version ${version} is below the last tag ${last}"

old_major="${old%%.*}"
rest="${old#*.}"
old_minor="${rest%%.*}"
new_major="${version%%.*}"
rest="${version#*.}"
new_minor="${rest%%.*}"

if ((new_major > old_major)); then
    kind="major"
elif ((new_minor > old_minor)); then
    kind="minor"
else
    kind="patch"
fi
# The number that must carry a breaking change: the minor before 1.0, the major from 1.0.
if ((new_major == 0)); then
    breaking_kinds="major minor"
else
    breaking_kinds="major"
fi

# The `## [X.Y.Z]` section of CHANGELOG.md, up to the next version heading.
section="$(awk -v v="${version}" '
    $0 ~ "^## \\[" v "\\]" { on = 1; next }
    on && /^## \[/ { exit }
    on { print }
' CHANGELOG.md)"
grep -q "^## \[${version//./\\.}\]" CHANGELOG.md || fail "CHANGELOG.md has no ## [${version}] section for the bump ${last} to v${version}"

declared_breaking=0
if printf '%s\n' "${section}" | grep -Eq '^(- )?Breaking:'; then
    declared_breaking=1
fi
must_break=0
case " ${breaking_kinds} " in
*" ${kind} "*) must_break=1 ;;
*) must_break=0 ;;
esac

if ((must_break && !declared_breaking)); then
    fail "a ${kind} bump (${last} to v${version}) means a breaking change: add a 'Breaking:' line to the ## [${version}] section, or bump the patch"
fi
if ((!must_break && declared_breaking)); then
    fail "the ## [${version}] section says 'Breaking:' under a ${kind} bump: bump the $(echo "${breaking_kinds}" | awk '{print $NF}') number"
fi

# A line gone from the golden CLI surface is a removal: only a breaking bump may carry it.
if ((!must_break)) && [[ -d "${golden}" ]]; then
    removed="$(git diff --no-color -U0 "${last}" -- "${golden}" | grep -E '^-[^-]' || true)"
    if [[ -n "${removed}" ]]; then
        printf '%s\n' "${removed}" >&2
        fail "lines were removed from ${golden} since ${last} under a ${kind} bump: that breaks the CLI surface"
    fi
fi

echo "release-bump: ok, ${last} to v${version} is a ${kind} bump$( ((declared_breaking)) && echo ', declared breaking')"
