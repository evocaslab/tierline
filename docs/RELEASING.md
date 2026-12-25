# Releasing

A release is a `v*` tag on a commit of `main`. `.github/workflows/release.yml` then runs the checks, builds the wheels
and the sdist, writes `SHA256SUMS` and the build-provenance attestations, publishes `evocaslab-tierline` to PyPI and
the two crates to crates.io, and creates the GitHub release, with no manual approval step. No token is stored (trusted
publishing), except the one first-release token below. A re-run of the workflow is safe: a version already on
crates.io or PyPI is skipped and the GitHub release is updated in place. One exception: if only
`evocaslab-tierline-core` got onto crates.io, a re-run within 7 days cannot publish `evocaslab-tierline` (the
publish-age cooldown in `.cargo/config.toml`); release the next patch instead.

The `verify` job also proves the development flow ([dev-flow](dev-flow.md), `scripts/release/proof.sh`): it needs a
green run of the `tierline` workflow's `nightly` job on `main`, by the schedule or by hand
(`gh workflow run tierline.yml`), and a `nightly` record no older than 36 hours. `t4` warns when no scheduled run is
seen. Check before tagging with `gh run list --workflow tierline.yml --branch main --limit 3`.

Nothing publishes from a branch or from `main`: the workflow starts only when a `v*` tag is pushed.

No release job needs a macOS runner. The macOS wheels are built on ubuntu by `scripts/release/mac-wheel.sh` (maturin
linking with zig, no Apple SDK), and the macOS archives by the shared release kit in the same way. A dependency that
links an Apple framework would break that build; it then needs a Mac runner again.

The macOS archives of 0.7.0 and 0.6.0 need macOS 13 (their wheels do not: 10.12 Intel, 11.0 arm64). From the next
release the archives have the wheels' minimums, set by the release kit commit that `release.yml` pins. Nothing else is
needed for it: tag as usual, then check one archive (`otool -l tierline | grep -A3 LC_BUILD_VERSION` on arm64,
`LC_VERSION_MIN_MACOSX` or `LC_BUILD_VERSION` on Intel).

## One-time setup (before the first tag)

1. GitHub: Settings, Environments, create `pypi` and `crates-io`, each restricted to tags `v*`, no required reviewers.
2. PyPI: <https://pypi.org/manage/account/publishing/>, add a pending publisher.

| Field | Value |
| --- | --- |
| PyPI project name | `evocaslab-tierline` |
| Owner | `evocaslab` |
| Repository name | `tierline` |
| Workflow name | `release.yml` |
| Environment name | `pypi` |

## crates.io: the first release needs a token, later ones do not

crates.io trusted publishing can only be added to a crate that already exists. On
<https://crates.io/settings/tokens> create a token named `tierline-first-release` with scopes `publish-new` and
`publish-update`, crate pattern `evocaslab-tierline*`, expiry 7 days, and store it (maintainer only):

```bash
gh secret set CARGO_REGISTRY_TOKEN --env crates-io --repo evocaslab/tierline
```

The workflow publishes from CI with it; there is no local `cargo login`. Then tag the next release.

After that first release, for both `evocaslab-tierline` and `evocaslab-tierline-core` (crate page, Settings, Trusted
Publishing) add owner `evocaslab`, repository `tierline`, workflow `release.yml`, environment `crates-io`. Then delete
the secret and revoke the token:

```bash
gh secret delete CARGO_REGISTRY_TOKEN --env crates-io --repo evocaslab/tierline
```

## Which number to bump

[Semantic Versioning 2.0.0](https://semver.org/). Public surface: the CLI (commands, flags, exit codes, `--json`
shapes), the `tierline.toml` and `dev-flow.toml` formats, and the Rust API of the two crates. A change in what a limit
or a check counts is a change of behaviour, so it counts as breaking.

| Change | Before 1.0 | From 1.0 |
| --- | --- | --- |
| Breaks something in the public surface | minor (0.3.x to 0.4.0) | major |
| New feature, nothing breaks | patch | minor |
| Fix, nothing breaks | patch | patch |

The `CHANGELOG.md` section of a release groups its entries under the [Keep a Changelog](https://keepachangelog.com/)
headings `### Added`, `### Changed`, `### Fixed` and `### Removed`. When a release is breaking, a line starting with
`Breaking:` under the version says what stops working and what to do. Sections up to 0.3.0 keep their older form.

That section is the text of the GitHub release, with a link to the comparison with the previous tag
(`scripts/release/notes.sh vX.Y.Z` prints it). A missing or empty section stops the `verify` job. A re-run does not
change the notes of a release that already exists, so edit those on GitHub.

Pick the number by hand from this table; these checks refuse a wrong one:

- `scripts/release/versions.sh`: the tag equals the version in `Cargo.toml`, `Cargo.lock` and the wheel metadata.
- `scripts/release/bump.sh`: the tag is greater than every other `v*` tag, a bumped version has its `## [X.Y.Z]`
  section in `CHANGELOG.md`, a breaking bump (minor before 1.0, major from 1.0) has a `Breaking:` line and any other
  bump has none, and no name (command, argument, option, default, possible value, exit code, variable, JSON key)
  was removed from the golden CLI surface since the last tag under a non-breaking bump; reworded help passes.
  Without a tag it runs in the T2 gate (`just q-check`, stage `release-bump`) and passes while the version still
  equals the last tag.
- `crates/tierline/tests/golden/cli-surface.txt`: the `--help` of every command and the agent page (config keys,
  `--json` shapes). The `golden` test fails on any change; update it on purpose with
  `UPDATE_GOLDEN=1 cargo test -p evocaslab-tierline --test golden`.
- The release workflow runs `bump.sh` and `cargo semver-checks --workspace --baseline-rev <previous tag>` (public Rust
  API) before anything is built or published.

## Each release

1. On a branch, bump `[workspace.package] version` and the `tierline_core` version in `Cargo.toml`, run
   `cargo update --workspace --offline`, add the `## [X.Y.Z]` section to `CHANGELOG.md`, rewrite
   `README.registry.md` (its links name the tag `vX.Y.Z`; command at the `dossier` hook in
   `.pre-commit-config.yaml`), and land it.
2. On the landed `main`:

   ```bash
   scripts/release/versions.sh
   just q-check
   just release-cut X.Y.Z push
   ```

3. Watch `gh run watch`, then check `uvx --from evocaslab-tierline tierline --version` and
   `cargo install --locked evocaslab-tierline`. The links in `README.registry.md` answer only once the tag is there:
   the `verify` job asks them (`dossier registry --live`) and publishes nothing when one is dead.

4. When the new version is on PyPI, move this repo's own pin to it: `tool` in `dev-flow.toml`, the `dev-flow` and
   `no-backlog-files` hooks in `.pre-commit-config.yaml` and the `pipx run` step in `.github/workflows/ci.yml`
   (`just q-check` refuses a `dev-flow` mismatch). Change the Atlas model in `docs/architecture/dev-flow/` in the same
   commit.

The `binaries` job also attaches one archive per target and proves `cargo binstall` fetches it; name `cargo binstall`
in the README only after that job passed for a release.

A published version cannot be replaced: yank a bad one on PyPI and crates.io and release the next patch.
