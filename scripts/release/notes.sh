#!/usr/bin/env bash
# Print the GitHub release notes of a tag: its section of CHANGELOG.md, plus a compare link.
# Usage: scripts/release/notes.sh <tag>
#   <tag>  for example v1.2.0 (needs the whole history and the tags for the compare link)
# The section starts at "## [1.2.0]", "## [1.2.0](url)", "## 1.2.0" or "## v1.2.0" and ends at the next "## " heading.
# A missing or empty section fails. The "Full Changelog" line needs GITHUB_REPOSITORY and an earlier v* tag.
set -euo pipefail

usage() {
    sed -n '2,6s/^# \{0,1\}//p' "${0}" >&2
    exit 2
}

[[ "${1:-}" == -h || "${1:-}" == --help || -z "${1:-}" ]] && usage

tag="${1}"
version="${tag#v}"

section="$(awk -v want="${version}" '
    /^## / {
        if (on) exit
        name = substr($0, 4)
        sub(/^\[/, "", name)
        sub(/^v/, "", name)
        sub(/[] (].*$/, "", name)
        if (name == want) on = 1
        next
    }
    on && (NF || seen) { seen = 1; print }
' CHANGELOG.md)"

# Sub-headings alone are no notes.
if ! grep -Eqv '^(###.*)?[[:space:]]*$' <<<"${section}"; then
    echo "notes: CHANGELOG.md has no notes for ${version} (no '## [${version}]' section, or an empty one)" >&2
    exit 1
fi
printf '%s\n' "${section}"

previous="$(git describe --tags --abbrev=0 --match 'v*' "${tag}^" 2>/dev/null || true)"
if [[ -n "${previous}" && -n "${GITHUB_REPOSITORY:-}" ]]; then
    printf '\nFull Changelog: https://github.com/%s/compare/%s...%s\n' "${GITHUB_REPOSITORY}" "${previous}" "${tag}"
fi
