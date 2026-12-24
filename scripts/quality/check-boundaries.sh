#!/usr/bin/env bash
# Usage: scripts/quality/check-boundaries.sh
# Crate boundary: the rules crate `tierline-core` never depends on the CLI crate. Exit 1 on a violation.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
manifest="${root}/crates/tierline-core/Cargo.toml"

if grep -Eq '^[[:space:]]*(evocaslab-)?tierline([[:space:]]*=|\.workspace)' "${manifest}"; then
  echo "boundary violated: tierline-core depends on the tierline CLI crate" >&2
  exit 1
fi

# `splitcheck` shares the workspace and nothing else, so that it can move to a repository of its own.
if grep -q 'tierline[_-]' <(sed -n '/dependencies\]/,$p' "${root}/crates/splitcheck/Cargo.toml") ||
  grep -q 'splitcheck' "${manifest}" "${root}/crates/tierline/Cargo.toml"; then
  echo "boundary violated: splitcheck and the tierline crates must not depend on each other" >&2
  exit 1
fi
# `gitlanded` reaches the network and deletes branches: it is not part of the tool that does neither.
if grep -q 'tierline[_-]' <(sed -n '/dependencies\]/,$p' "${root}/crates/gitlanded/Cargo.toml") ||
  grep -q 'gitlanded' "${manifest}" "${root}/crates/tierline/Cargo.toml"; then
  echo "boundary violated: gitlanded and the tierline crates must not depend on each other" >&2
  exit 1
fi
echo "ok: tierline-core does not depend on the CLI crate, splitcheck and gitlanded stand alone"
