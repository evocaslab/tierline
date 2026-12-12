# feat/diagram-current-by

- `dev-flow.toml` takes `[diagram] current-by = "<hook id>"`: `check` then trusts that hook to keep the model current instead of comparing commit dates (a busy repo failed on every hook change).
