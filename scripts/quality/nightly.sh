#!/usr/bin/env bash
# The periodic tier (T4): run the full gate and record its result as tier `nightly` on HEAD.
# Usage: scripts/quality/nightly.sh
# The record is a git note in refs/notes/tierline; fetching and pushing it is the caller's job (the nightly
# workflow does both). Exit 0 only for a pass of a tree the gate left unchanged; a red gate records a failure.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
start="$(date +%s)"
result=pass
if ! just q-check; then
    result=fail
elif [[ -n "$(git status --porcelain)" ]]; then
    echo "nightly: the gate changed or found uncommitted files: not a pass of this tree" >&2
    git status --short >&2
    result=fail
fi
cargo run --locked --quiet --package evocaslab-tierline -- \
    record add --tier nightly --result "${result}" --run-s "$(($(date +%s) - start))"
[[ "${result}" == pass ]]
