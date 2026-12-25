#!/usr/bin/env bash
# Build one macOS wheel on Linux (maturin linking with zig), so a release never waits for a macOS runner.
# Usage: scripts/release/mac-wheel.sh <x86_64-apple-darwin|aarch64-apple-darwin> [out-dir]
# No Apple SDK is used: a dependency that links an Apple framework needs a Mac runner instead. Fails unless the wheel's
# binary has the expected minimum macOS version and, on arm64, a code signature (macOS refuses unsigned arm64 files).
# The check needs llvm-objdump, which the ubuntu runners have.
set -euo pipefail

target="${1:?usage: mac-wheel.sh <target> [out-dir]}"
out="${2:-dist}"
case "${target}" in
  x86_64-apple-darwin) minimum=10.12 ;;
  aarch64-apple-darwin) minimum=11.0 ;;
  *)
    echo "not a macOS target: ${target}" >&2
    exit 2
    ;;
esac

here="$(dirname "${BASH_SOURCE[0]}")"
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

# Pinned by version and hash (mac-wheel.lock). A venv: the runner's Python is externally managed.
python3 -m venv "${work}/venv"
"${work}/venv/bin/pip" install --quiet --require-hashes -r "${here}/mac-wheel.lock"

rustup toolchain install
rustup target add "${target}"
# The deployment target sets both the minimum macOS version of the binary and the wheel's platform tag.
PATH="${work}/venv/bin:${PATH}" MACOSX_DEPLOYMENT_TARGET="${minimum}" maturin build --release --locked --zig \
  --target "${target}" --out "${work}/wheel" --manifest-path crates/tierline/Cargo.toml

unzip -q "${work}"/wheel/*.whl -d "${work}/unpacked"
objdump="$(command -v llvm-objdump || find /usr/bin -name 'llvm-objdump-*' | sort -V | tail -n 1)"
headers="$("${objdump}" --macho --private-headers "${work}"/unpacked/*.data/scripts/tierline)"
pattern="^ *(minos|version) ${minimum//./\\.}\$"
if ! grep -qE "${pattern}" <<<"${headers}"; then
  echo "the binary's minimum macOS version is not ${minimum}" >&2
  exit 1
fi
if [[ "${target}" == aarch64-* ]] && ! grep -q LC_CODE_SIGNATURE <<<"${headers}"; then
  echo "the arm64 binary has no code signature" >&2
  exit 1
fi

mkdir -p "${out}"
cp "${work}"/wheel/*.whl "${out}/"
