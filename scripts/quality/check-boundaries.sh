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
echo "ok: tierline-core does not depend on the CLI crate"
