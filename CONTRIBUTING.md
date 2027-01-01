# Contributing

Open an issue or a pull request; for a large change open an issue first. The rules for changes are in
[AGENTS.md](AGENTS.md); `just q-check` must pass. Say in the pull request if an AI tool wrote part of the change: you
must understand and be able to explain all of it. The other defaults are the
[organisation's contributing guide](https://github.com/evocaslab/.github/blob/main/CONTRIBUTING.md).

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as
defined in the Apache-2.0 license, is dual licensed `MIT OR Apache-2.0` (documentation: CC BY 4.0), without any
additional terms or conditions.

Every commit of an outside contribution carries a `Signed-off-by` line (`git commit --signoff`): with it you certify
the [Developer Certificate of Origin 1.1](https://developercertificate.org/). There is no contributor agreement.

## Run from source

```bash
just setup-all        # tools and hooks (needs rustup; cargo-nextest and cargo-deny via `cargo install --locked`)
just dev-run --help   # cargo run
just dev-build        # release build of the workspace
just dev-wheel        # the PyPI wheel of this platform, in dist/
```

## Develop

```bash
just q-fast      # edit loop: fmt, clippy, ruff, ty on changed files
just q-check     # full gate: fmt, clippy -D warnings, doc, nextest + doc tests, cargo-deny, script checks
just q-nightly   # the full gate, then its result recorded as tier `nightly` (the scheduled run)
just q-clippy    # clippy only; q-test runs the tests, q-deny the supply-chain check (network)
just q-ommascan   # optional static security scan; set OMMASCAN_RULES to a rules folder
just release-check   # on a clean main: the tag equals the `version` in Cargo.toml
```

- PyPI and crates.io show `README.registry.md`, a generated copy of the README with absolute links. After editing the
  README or the version, rewrite it (the command is in `.pre-commit-config.yaml`, at the `dossier` hook).
- The docs site is `docs/site/` (published by the `Pages` workflow on a merge to `main`; open it locally with
  `python -m http.server -d docs/site`). Its pages are written from `docs/site-src/`, `docs/usage.md`,
  `docs/reference/` and `docs/methodology/`: after changing one of those run `just docs-site`, and after changing the model in
  `docs/architecture/dev-flow/` run `just docs-site-diagrams` (needs
  [atlas](https://github.com/evocaslab/atlas)). `just docs-site-check` runs what the gate and CI run: the files are
  current and axe finds no WCAG 2.2 AA fault (needs Node and Chrome or Chromium).
- The page "Try it" shows recorded runs in `data.js`, which a test compares with the program; rewrite it with
  `TIERLINE_WRITE_DOCS=1 cargo test --locked -p evocaslab-tierline --test docs_site`.
- Rules for changes: [AGENTS.md](AGENTS.md). The flow: [docs/dev-flow.md](docs/dev-flow.md).
- The `uses` badges at the top of the README are claims that dossier checks: each tool is run by a hook or the `ci`
  workflow, which also has [OmmaScore](https://github.com/evocaslab/ommascore) give its `strict@1` verdict on the flow
  and dossier checks.
- The README's second badge row is real results: the `fmt`, `clippy` and `test` jobs of the `ci` workflow on `main`, and
  the Rust line coverage the `Pages` workflow measures with `cargo llvm-cov` and publishes as `coverage.json`. The
  `ruff` and `basedpyright` jobs check only the repo's Python helper scripts.
- The `tierline` workflow is what `tierline ci` writes from this repo's `dev-flow.toml`: the gate on `main` and pull
  requests, and a `nightly` job that runs `just q-nightly` (the full gate) once a day and records the result in the
  `refs/notes/tierline` notes; the release workflow refuses a tag whose records do not prove it.
- Layout: [ARCHITECTURE.md](ARCHITECTURE.md). Releasing: [docs/RELEASING.md](docs/RELEASING.md).
- History: [CHANGELOG.md](CHANGELOG.md), one note per landed branch in [docs/changelog/](docs/changelog/).
- Also: [user stories](docs/user-stories.md), the [brand page](docs/brand.md) and its [brand.yaml](brand/brand.yaml).
