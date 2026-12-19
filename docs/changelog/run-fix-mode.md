### Added

- `tierline run --fix`: a hook that rewrote files runs once more and passes if it then passes and changes
  nothing; the changed paths are listed (`fixed: …`, and `fixed` in `--result`). A pass is recorded for the
  fixed tree.
