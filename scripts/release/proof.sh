#!/usr/bin/env bash
# The release's proof of the development flow: `tierline proof --records`, judged by the conditions a CI checkout
# can show.
# Usage: scripts/release/proof.sh
# Fetches refs/notes/tierline from origin and the scheduled nightly runs with `gh` (GH_TOKEN with `actions: read`),
# prints every condition and exits 1 unless each required one is `ok`. Not required: `t0` (the hook of a developer's
# clone), `time` (commit runs are recorded only there) and `release` (it looks for a recipe named `release`).
set -euo pipefail

required=(t2 t4 model deferred periodic)

cd "$(git rev-parse --show-toplevel)"
git fetch --quiet origin +refs/notes/tierline:refs/notes/tierline
runs="$(mktemp)"
trap 'rm -f "${runs}"' EXIT
gh run list --workflow nightly.yml --event schedule --status completed \
    --json conclusion,createdAt,event,workflowName >"${runs}"

# Exit 1 is `not all ok`, judged below; anything else is a broken run.
status=0
out="$(cargo run --locked --quiet --package evocaslab-tierline -- \
    proof . --records --json --nightly-runs "${runs}")" || status=$?
if [[ "${status}" -gt 1 ]]; then
    echo "proof: tierline proof failed (exit ${status})" >&2
    exit "${status}"
fi
printf '%s\n' "${out}"

failed=0
for rule in "${required[@]}"; do
    state="$(jq -r --arg rule "${rule}" 'select(.rule == $rule) | .state' <<<"${out}")"
    if [[ "${state}" != ok ]]; then
        echo "proof: ${rule} is ${state:-absent}, not ok" >&2
        failed=1
    fi
done
exit "${failed}"
