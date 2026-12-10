#!/usr/bin/env bash
# Run a CPU-heavy command (cargo, pnpm) with cargo on PATH, one heavy job at a time on the machine.
# Usage: scripts/quality/heavy.sh <command> [args...]
# Takes a machine-wide heavy lock when HEAVY_LOCK names an executable lock script; without it the command just
# runs. Nested calls run at once: the lock script sets HEAVY_HELD.
set -euo pipefail

export PATH="${HOME}/.cargo/bin:${PATH}"
lock="${HEAVY_LOCK:-}"
if [[ -z "${HEAVY_HELD:-}" && -n "${lock}" && -x "${lock}" ]]; then
    exec "${lock}" "$@"
fi
exec "$@"
