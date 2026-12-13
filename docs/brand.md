# Brand book: tierline

Source of truth for colours, fonts and assets: `brand/brand.yaml`; the name lives in `brand/brand.config.json`. Files
in `brand/generated/` come from `brandforge build` and are never edited by hand (`brandforge check . --strict`).

**Tagline.** Every gate tier wired, timed and checked.

**Mission.** A repository states its development flow, and one offline command checks that the repository really runs
it.

**Vision.** No check a team relies on is silently missing, slow or switched off.

## Audience

Developers and AI agents who maintain the gates of a repository: git hooks, landing checks, release and nightly jobs.
Not for: end users of the software the repository builds.

## Voice

Plain, exact, short sentences. Name the rule, the tier and the file; say what to change.

| Do | Do not |
| --- | --- |
| "T2 names `just q-check`, but no such recipe exists." | "Something looks wrong with your pipeline!" |
| Say `unknown` when a check could not run | Count an unchecked rule as a pass |
| Use the file's own words: tier, budget, recipe, hook | Invent synonyms for them |

## Mark

A staircase of three slanted columns on a navy rounded tile, one per tier, each higher than the one before, and a
check over the low side: a change passes each gate in turn, then it is done. Teal, mint and pale mint columns, an amber
check of 7 units on a 64 unit grid (9 in the small mark). Files: `logo-mark.svg` (full colour), `logo-mark-mono.svg`
(one colour, `currentColor`, no tile), `logo-full.svg` (lockup with the wordmark in Inter bold, lower case),
`favicon.svg`.

- Clear space: about a quarter of the tile on every side.
- Minimum size: mark 16 px, lockup 120 px wide.
- Do not stretch, recolour, outline, add shadows or put the mark on a busy photo; on dark use the generated dark files.

## Motion

Declared in `brand/brand.yaml`, from the masters in `brand/masters/`; `build` writes `generated/<id>.svg` and
`<id>-dark.svg`.

| Id | Use | Motion off shows |
| --- | --- | --- |
| `opening` | opening the tool, once: gate by gate, then the check is drawn | the mark |
| `loading` | loading, repeats; the check waits in the idle colour | the mark |
| `animated` | the README logo, repeats every 8 s: gate by gate, then rest | the mark and name |
| `progress-passed` | checks passed (a real result only): the columns light in turn, the check comes last | the columns and the check |
| `progress-failed` | a check failed (a real result only): a cross takes the check's place | two lit columns, one idle, the cross |

Gate by gate: a column rises into place, a gold cap flashes on its top, then the next one; the check comes last.

The progress animations play on a fixed timeline: they do not follow the progress of a run.

The README logo is `generated/animated.svg` itself, not a `<source>`: PyPI drops `<source>` elements, and the file
guards its own motion with `prefers-reduced-motion`.

## Colour

Flat fills, no gradients. Contrast is checked for every declared pair at AA.

| Role | Light | Dark | Use |
| --- | --- | --- | --- |
| mark-tile | `#14324A` | `#1B4160` | the mark's tile |
| tier-first, tier-second, tier-third | `#4E9C8C`, `#7FE0C2`, `#C4F1E3` | same | the columns |
| mark-check | `#FFC857` | same | the check and the cap flash |
| mark-idle | `#3A5A72` | `#4A6C86` | a tier not yet run, progress animations; the check while loading |
| mark-fail | `#FF6B6B` | same | the cross, `progress-failed` only |
| primary | `#1F6F5F` | `#7FE0C2` | buttons |
| on-primary | `#FEFEFE` | `#0B2530` | text on the accent |
| primary-text | `#17584B` | `#A4EAD4` | links, accent labels |
| ink | `#14151F` | `#ECEEF8` | body text |
| muted | `#545868` | `#A9AEC4` | secondary text |
| paper | `#F6F7FB` | `#111219` | page background |
| surface | `#FFFFFF` | `#1A1C26` | cards, inputs |

Type: Inter (OFL-1.1), self-hosted.

## What the brand must not suggest

- Not a CI service or a task runner: `tierline` checks the wiring; the repository's own tools do the work.
- Not a quality score: a rule passes, fails or is unknown.
- Not a ranking of repositories or people, despite the sequence of tiers.
- Not a green "all fine" stamp: a failed or unknown check is never shown in the brand colour alone.
