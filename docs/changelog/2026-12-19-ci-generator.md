### Added

- `tierline ci [DIR] [--check]` writes `.github/workflows/tierline.yml` from `dev-flow.toml`: a `landing` job for the
  `T2` command and a `nightly` job for the scheduled periodic tier, which pushes the tier records. `--check` exits 1
  when the file is not current.
- `proof` counts the `nightly` job of that workflow as the nightly (`t4`).

### Changed

- This repo's `nightly` workflow is replaced by the generated `tierline` workflow and its setup action
  `.github/actions/tierline-setup`. A release needs a scheduled run of `tierline.yml`: runs of the old workflow no
  longer count.
