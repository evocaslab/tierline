# Git housekeeping for agent branches and worktrees.

# List merged agent branches (local + origin; never main or a worktree's); --delete removes them
[group('git')]
[positional-arguments]
git-cleanup *args:
    cargo run --locked -q -p evocaslab-gitlanded -- branches "$@"
