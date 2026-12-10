# Releasing

A release is a `v*` tag on a commit of `main`. `.github/workflows/release.yml` then runs the checks, builds the wheels
and the sdist, writes `SHA256SUMS` and the build-provenance attestations, publishes `evocaslab-tierline` to PyPI and
the two crates to crates.io, and creates the GitHub release. No token is stored (trusted publishing). A re-run of the
workflow is safe for PyPI and the release; crates.io refuses a version it already has.

Nothing in this repo publishes by itself: the workflow starts only when a tag is pushed. Releasing is the maintainer's
step.

## One-time setup (before the first tag)

1. GitHub: Settings, Environments, create `pypi`; add a required reviewer and restrict deployment to tags `v*`.
2. PyPI: <https://pypi.org/manage/account/publishing/>, add a pending publisher.

| Field | Value |
| --- | --- |
| PyPI project name | `evocaslab-tierline` |
| Owner | `evocaslab` |
| Repository name | `tierline` |
| Workflow name | `release.yml` |
| Environment name | `pypi` |

## One-time setup for crates.io

crates.io accepts a trusted publisher only for a crate that exists, so the first version is published by hand from the
tag, with a token that may publish new crates:

```bash
git checkout v0.1.1
cargo login
cargo publish --workspace --locked
cargo logout
git checkout main
```

Then, for both `evocaslab-tierline` and `evocaslab-tierline-core` (crate page, Settings, Trusted Publishing): owner
`evocaslab`, repository `tierline`, workflow `release.yml`, environment `crates-io`; revoke the token; and switch the
workflow job on:

```bash
gh variable set CRATES_IO_TRUSTED --body true -R evocaslab/tierline
```

## Each release

1. On a branch, bump `[workspace.package] version` and the `tierline_core` version in `Cargo.toml`, run
   `cargo update --workspace --offline`, add the `## [X.Y.Z]` section to `CHANGELOG.md`, and land it.
2. On the landed `main`:

   ```bash
   scripts/release/versions.sh
   just q-check
   just release-cut X.Y.Z push
   ```

3. Watch `gh run watch`, approve the `pypi` job, then check `uvx evocaslab-tierline --version`.

A published version cannot be replaced: yank a bad one on PyPI and release the next patch.
