#!/usr/bin/env bash
# Delete agent branches (feat/ fix/ chore/ docs/) that are already merged into origin/main,
# locally and on origin, plus stale worktree records. Never touches main or a branch that is
# checked out in a worktree (another agent may still be working there). Unmerged branches are
# only listed, with their last commit date, for a person to decide.
# Usage: scripts/git/cleanup-branches.sh [--dry-run | --delete]
# A dry run unless --delete is given.
set -euo pipefail

dry_run=1
if [[ $# -eq 1 && "$1" == "--delete" ]]; then
    dry_run=""
elif [[ $# -gt 1 || (${1:-} != "" && ${1:-} != "--dry-run") ]]; then
    echo "Usage: $0 [--dry-run | --delete]" >&2
    exit 2
fi

run() {
    if [[ -n "${dry_run}" ]]; then
        echo "would run: $*"
    else
        "$@"
    fi
}

is_agent_branch() {
    case "$1" in
        feat/* | fix/* | chore/* | docs/*) return 0 ;;
        *) return 1 ;;
    esac
}

git fetch --quiet --prune origin
run git worktree prune

# Branches checked out in any worktree, one per line.
in_worktree="$(git worktree list --porcelain | sed -n 's#^branch refs/heads/##p')"

is_in_worktree() {
    grep -qxF -- "$1" <<<"${in_worktree}"
}

echo "Merged into origin/main:"
for branch in $(git for-each-ref --merged origin/main --format='%(refname:short)' refs/heads); do
    if is_agent_branch "${branch}" && ! is_in_worktree "${branch}"; then
        run git branch --delete --force "${branch}"
    fi
done
for branch in $(git for-each-ref --merged origin/main --format='%(refname:lstrip=3)' refs/remotes/origin); do
    if is_agent_branch "${branch}" && ! is_in_worktree "${branch}"; then
        run git push --quiet origin --delete "${branch}"
        [[ -n "${dry_run}" ]] || echo "Deleted origin/${branch}"
    fi
done

echo "Not merged (kept; delete by hand once abandoned):"
git for-each-ref --no-merged origin/main --sort=committerdate \
    --format='  %(committerdate:short)  %(refname:short)' refs/heads refs/remotes/origin
echo "Checked out in worktrees (kept):"
printf '%s\n' "${in_worktree}" | sed 's/^/  /'
