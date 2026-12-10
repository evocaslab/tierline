# Releasing

A release is a `v*` tag on a commit of `main`. `.github/workflows/release.yml` then runs the checks, builds the wheels
and the sdist, writes `SHA256SUMS` and the build-provenance attestations, publishes `evocaslab-tierline` to PyPI and
creates the GitHub release. No token is stored (PyPI trusted publishing). A re-run of the workflow is safe.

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

## Each release

1. On a branch, bump `[workspace.package] version` in `Cargo.toml`, run `cargo update --workspace --offline`, add the
   `## [X.Y.Z]` section to `CHANGELOG.md`, and land it.
2. On the landed `main`:

   ```bash
   scripts/release/versions.sh
   just q-check
   just release-cut X.Y.Z push
   ```

3. Watch `gh run watch`, approve the `pypi` job, then check `uvx evocaslab-tierline --version`.

A published version cannot be replaced: yank a bad one on PyPI and release the next patch.
