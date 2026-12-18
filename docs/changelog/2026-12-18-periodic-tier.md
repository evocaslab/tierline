### Added

- This repo runs its own periodic tier: the `nightly` workflow runs the full gate and records it, and a release
  is refused unless `tierline proof --records` shows the flow followed.

### Changed

- The reference sections of the README (running the gate, tier records, time limits) are pages of `docs/reference/`
  and of the docs site.
