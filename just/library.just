# Run, build and release the `tierline` binary.

# Run the binary (cargo run); arguments go to the program
[group('dev')]
[positional-arguments]
dev-run *args:
    cargo run --locked -p evocaslab-tierline -- "$@"

# Build what the repo ships (the binary, release profile)
[group('dev')]
dev-build *args:
    cargo build --release --locked --workspace {{ args }}

# Build the PyPI wheel of this machine's platform into dist/
[group('dev')]
dev-wheel:
    uvx maturin build --release --locked --out dist --manifest-path crates/tierline/Cargo.toml

# Cut release <version>: release-check, recorded gate pass, CHANGELOG section, annotated tag (`push` publishes)
[group('release')]
[metadata('manual')]
[positional-arguments]
release-cut *args:
    just q-passed
    scripts/release/release.sh "$@"
