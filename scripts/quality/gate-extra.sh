# shellcheck shell=bash
# Rust stages of the gate, sourced by gate.sh.
# The full gate runs the hooks of the commit and push stages through `tierline run` of this tree, one call each. The
# fixer pass leaves the Rust hooks out: they run there, and in the fast loop as stages of their own.
# shellcheck disable=SC2034 # read by gate.sh, which sources this file
prek_skip=(rust-fmt rust-clippy rust-doc rust-test rust-deny)
# shellcheck disable=SC2034 # as above: no Python package here, so no coverage run
pytest_args=()
# shellcheck disable=SC2034 # as above: the full gate runs the basedpyright hook
types_stage=0

# A copy of the binary: the test hook builds over target/debug while it runs.
build_runner() {
  cargo build --locked --quiet --package evocaslab-tierline
  mkdir -p .quality
  cp "${CARGO_TARGET_DIR:-target}/debug/tierline" .quality/tierline
}

extra_stages() {
  local heavy="./scripts/quality/heavy.sh" # gate.sh runs from the repo root; one heavy job at a time
  stage fix-rust-fmt "${heavy}" cargo fmt --all
  if [[ "$1" == "fast" ]]; then
    stage rust-fmt "${heavy}" cargo fmt --all --check
    stage rust-clippy "${heavy}" cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
    return 0
  fi
  stage build-runner build_runner
  # uv run puts prek on PATH; --no-carry because the advisories of cargo deny change while the tree does not
  stage hooks "${heavy}" uv run .quality/tierline run . --tier landing --no-carry
  stage release-bump scripts/release/bump.sh # a version bump needs its changelog section and the right number
  stage docs-a11y bash scripts/docs/site-a11y.sh # needs Node and Chrome or Chromium
}
