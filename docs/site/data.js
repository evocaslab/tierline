// Recorded runs of `tierline check`, written by crates/tierline/tests/docs_site.rs. Do not edit.
export default {
  "breaks": [
    {
      "id": "nothing",
      "label": "Nothing: the setup as written"
    },
    {
      "id": "no-hook",
      "label": "Remove the commit hooks"
    },
    {
      "id": "warn",
      "label": "Let the hook only warn (--warn)"
    },
    {
      "id": "tier",
      "label": "Make T2 name a recipe that does not exist"
    },
    {
      "id": "release",
      "label": "Delete the release recipe"
    },
    {
      "id": "model",
      "label": "Delete the dev-flow model"
    }
  ],
  "budgets": {
    "commit": 15.0,
    "landing": 180.0,
    "nightly": 7200.0,
    "release": 1800.0
  },
  "kinds": [
    {
      "init": true,
      "kind": "tool",
      "runs": [
        {
          "exit": 0,
          "findings": [
            {
              "message": "tool",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "nothing",
          "lines": [
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "tool",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "T0: no commit-stage hook in .pre-commit-config.yaml",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "no-hook",
          "lines": [
            "dev-flow tiers: T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
            "dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "tool",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "warn",
          "lines": [
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "tool",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "tier",
          "lines": [
            "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "tool",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a tool has no release recipe that tags vX.Y.Z",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "release",
          "lines": [
            "dev-flow release: a tool has no release recipe that tags vX.Y.Z",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "tool",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no docs/architecture/dev-flow/atlas.yaml",
              "rule": "diagram",
              "state": "fail"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "model",
          "lines": [
            "dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        }
      ]
    },
    {
      "init": true,
      "kind": "library",
      "runs": [
        {
          "exit": 0,
          "findings": [
            {
              "message": "library",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "nothing",
          "lines": [
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "library",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "T0: no commit-stage hook in .pre-commit-config.yaml",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "no-hook",
          "lines": [
            "dev-flow tiers: T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
            "dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "library",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "warn",
          "lines": [
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "library",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "tier",
          "lines": [
            "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "library",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a library has no release recipe that tags vX.Y.Z",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "release",
          "lines": [
            "dev-flow release: a library has no release recipe that tags vX.Y.Z",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "library",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no docs/architecture/dev-flow/atlas.yaml",
              "rule": "diagram",
              "state": "fail"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "model",
          "lines": [
            "dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        }
      ]
    },
    {
      "init": true,
      "kind": "desktop-app",
      "runs": [
        {
          "exit": 0,
          "findings": [
            {
              "message": "desktop-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "nothing",
          "lines": [
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "desktop-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "T0: no commit-stage hook in .pre-commit-config.yaml",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "no-hook",
          "lines": [
            "dev-flow tiers: T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
            "dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "desktop-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "warn",
          "lines": [
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "desktop-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "tier",
          "lines": [
            "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "desktop-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a desktop-app has no release recipe that tags vX.Y.Z",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "release",
          "lines": [
            "dev-flow release: a desktop-app has no release recipe that tags vX.Y.Z",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "desktop-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "release",
              "state": "ok"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no docs/architecture/dev-flow/atlas.yaml",
              "rule": "diagram",
              "state": "fail"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "model",
          "lines": [
            "dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        }
      ]
    },
    {
      "init": true,
      "kind": "notes",
      "runs": [
        {
          "exit": 0,
          "findings": [
            {
              "message": "notes",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "ships nothing",
              "rule": "release",
              "state": "n.a."
            },
            {
              "message": "ships nothing",
              "rule": "changelog",
              "state": "n.a."
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "nothing",
          "lines": [
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "notes",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "T0: no commit-stage hook in .pre-commit-config.yaml",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "ships nothing",
              "rule": "release",
              "state": "n.a."
            },
            {
              "message": "ships nothing",
              "rule": "changelog",
              "state": "n.a."
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "no-hook",
          "lines": [
            "dev-flow tiers: T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
            "dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "notes",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "ships nothing",
              "rule": "release",
              "state": "n.a."
            },
            {
              "message": "ships nothing",
              "rule": "changelog",
              "state": "n.a."
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "warn",
          "lines": [
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "notes",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "ships nothing",
              "rule": "release",
              "state": "n.a."
            },
            {
              "message": "ships nothing",
              "rule": "changelog",
              "state": "n.a."
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "tier",
          "lines": [
            "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 0,
          "findings": [
            {
              "message": "notes",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "ships nothing",
              "rule": "release",
              "state": "n.a."
            },
            {
              "message": "ships nothing",
              "rule": "changelog",
              "state": "n.a."
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "release",
          "lines": [
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "notes",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "ships nothing",
              "rule": "release",
              "state": "n.a."
            },
            {
              "message": "ships nothing",
              "rule": "changelog",
              "state": "n.a."
            },
            {
              "message": "no docs/architecture/dev-flow/atlas.yaml",
              "rule": "diagram",
              "state": "fail"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "model",
          "lines": [
            "dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        }
      ]
    },
    {
      "init": false,
      "kind": "web-app",
      "runs": [
        {
          "exit": 1,
          "findings": [
            {
              "message": "web-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a web-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a web-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "nothing",
          "lines": [
            "dev-flow release: a web-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a web-app has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "web-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "T0: no commit-stage hook in .pre-commit-config.yaml",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "a web-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a web-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "no-hook",
          "lines": [
            "dev-flow tiers: T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
            "dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml",
            "dev-flow release: a web-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a web-app has no deploy-* tag",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "web-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a web-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a web-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "warn",
          "lines": [
            "dev-flow release: a web-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a web-app has no deploy-* tag",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "web-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "a web-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a web-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "tier",
          "lines": [
            "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
            "dev-flow release: a web-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a web-app has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "web-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a web-app has no release recipe (`just release`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a web-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a web-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "release",
          "lines": [
            "dev-flow release: a web-app has no release recipe (`just release`)",
            "dev-flow release: a web-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a web-app has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "web-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a web-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a web-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no docs/architecture/dev-flow/atlas.yaml",
              "rule": "diagram",
              "state": "fail"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "model",
          "lines": [
            "dev-flow release: a web-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a web-app has no deploy-* tag",
            "dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        }
      ]
    },
    {
      "init": false,
      "kind": "bot",
      "runs": [
        {
          "exit": 1,
          "findings": [
            {
              "message": "bot",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a bot has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a bot has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "nothing",
          "lines": [
            "dev-flow release: a bot has no smoke recipe (`just smoke`)",
            "dev-flow release: a bot has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "bot",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "T0: no commit-stage hook in .pre-commit-config.yaml",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "a bot has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a bot has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "no-hook",
          "lines": [
            "dev-flow tiers: T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
            "dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml",
            "dev-flow release: a bot has no smoke recipe (`just smoke`)",
            "dev-flow release: a bot has no deploy-* tag",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "bot",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a bot has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a bot has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "warn",
          "lines": [
            "dev-flow release: a bot has no smoke recipe (`just smoke`)",
            "dev-flow release: a bot has no deploy-* tag",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "bot",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "a bot has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a bot has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "tier",
          "lines": [
            "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
            "dev-flow release: a bot has no smoke recipe (`just smoke`)",
            "dev-flow release: a bot has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "bot",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a bot has no release recipe (`just release`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a bot has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a bot has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "release",
          "lines": [
            "dev-flow release: a bot has no release recipe (`just release`)",
            "dev-flow release: a bot has no smoke recipe (`just smoke`)",
            "dev-flow release: a bot has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "bot",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a bot has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a bot has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no docs/architecture/dev-flow/atlas.yaml",
              "rule": "diagram",
              "state": "fail"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "model",
          "lines": [
            "dev-flow release: a bot has no smoke recipe (`just smoke`)",
            "dev-flow release: a bot has no deploy-* tag",
            "dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        }
      ]
    },
    {
      "init": false,
      "kind": "client-app",
      "runs": [
        {
          "exit": 1,
          "findings": [
            {
              "message": "client-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a client-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a client-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "nothing",
          "lines": [
            "dev-flow release: a client-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a client-app has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "client-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "T0: no commit-stage hook in .pre-commit-config.yaml",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "a client-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a client-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "no-hook",
          "lines": [
            "dev-flow tiers: T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
            "dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml",
            "dev-flow release: a client-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a client-app has no deploy-* tag",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "client-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a client-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a client-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "warn",
          "lines": [
            "dev-flow release: a client-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a client-app has no deploy-* tag",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "client-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "a client-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a client-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "tier",
          "lines": [
            "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
            "dev-flow release: a client-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a client-app has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "client-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a client-app has no release recipe (`just release`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a client-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a client-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "release",
          "lines": [
            "dev-flow release: a client-app has no release recipe (`just release`)",
            "dev-flow release: a client-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a client-app has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "client-app",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a client-app has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a client-app has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no docs/architecture/dev-flow/atlas.yaml",
              "rule": "diagram",
              "state": "fail"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "model",
          "lines": [
            "dev-flow release: a client-app has no smoke recipe (`just smoke`)",
            "dev-flow release: a client-app has no deploy-* tag",
            "dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        }
      ]
    },
    {
      "init": false,
      "kind": "static-site",
      "runs": [
        {
          "exit": 1,
          "findings": [
            {
              "message": "static-site",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a static-site has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a static-site has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "nothing",
          "lines": [
            "dev-flow release: a static-site has no smoke recipe (`just smoke`)",
            "dev-flow release: a static-site has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "static-site",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "T0: no commit-stage hook in .pre-commit-config.yaml",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "a static-site has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a static-site has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "no-hook",
          "lines": [
            "dev-flow tiers: T0 maps to no recipe, hook or workflow that exists (it names `pre-commit`, `git commit`)",
            "dev-flow tiers: T0: no commit-stage hook in .pre-commit-config.yaml",
            "dev-flow release: a static-site has no smoke recipe (`just smoke`)",
            "dev-flow release: a static-site has no deploy-* tag",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "static-site",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a static-site has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a static-site has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "no hook in .pre-commit-config.yaml runs `tierline check`",
              "rule": "wiring",
              "state": "fail"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "warn",
          "lines": [
            "dev-flow release: a static-site has no smoke recipe (`just smoke`)",
            "dev-flow release: a static-site has no deploy-* tag",
            "dev-flow wiring: no hook in .pre-commit-config.yaml runs `tierline check`",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "static-site",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
              "rule": "tiers",
              "state": "fail"
            },
            {
              "message": "a static-site has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a static-site has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "tier",
          "lines": [
            "dev-flow tiers: T2 maps to no recipe, hook or workflow that exists (it names `just q-full`)",
            "dev-flow release: a static-site has no smoke recipe (`just smoke`)",
            "dev-flow release: a static-site has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "static-site",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a static-site has no release recipe (`just release`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a static-site has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a static-site has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no atlas binary, the model is not checked",
              "rule": "diagram",
              "state": "unknown"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "release",
          "lines": [
            "dev-flow release: a static-site has no release recipe (`just release`)",
            "dev-flow release: a static-site has no smoke recipe (`just smoke`)",
            "dev-flow release: a static-site has no deploy-* tag",
            "unknown dev-flow diagram: no atlas binary, the model is not checked",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        },
        {
          "exit": 1,
          "findings": [
            {
              "message": "static-site",
              "rule": "agents",
              "state": "ok"
            },
            {
              "message": "",
              "rule": "tiers",
              "state": "ok"
            },
            {
              "message": "a static-site has no smoke recipe (`just smoke`)",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "a static-site has no deploy-* tag",
              "rule": "release",
              "state": "fail"
            },
            {
              "message": "rule present; no base, no change judged",
              "rule": "changelog",
              "state": "ok"
            },
            {
              "message": "no docs/architecture/dev-flow/atlas.yaml",
              "rule": "diagram",
              "state": "fail"
            },
            {
              "message": "the required check names were not read (--required or --required-file)",
              "rule": "ci",
              "state": "unknown"
            },
            {
              "message": "",
              "rule": "no-vendored",
              "state": "ok"
            },
            {
              "message": "X.Y.Z",
              "rule": "wiring",
              "state": "ok"
            },
            {
              "message": "no latest version given (--latest)",
              "rule": "pins-fresh",
              "state": "n.a."
            }
          ],
          "id": "model",
          "lines": [
            "dev-flow release: a static-site has no smoke recipe (`just smoke`)",
            "dev-flow release: a static-site has no deploy-* tag",
            "dev-flow diagram: no docs/architecture/dev-flow/atlas.yaml",
            "unknown dev-flow ci: the required check names were not read (--required or --required-file)"
          ]
        }
      ]
    }
  ]
};
