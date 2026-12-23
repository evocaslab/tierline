# claude/fill-261223-diagram-staged-workflow

## What changed

- `tierline check` (`dev-flow` diagram age) now fails on a staged structural change of the flow that has no staged
  change of the model, so it is seen before the commit and not only after it.
