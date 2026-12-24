#!/usr/bin/env bash
# Re-runs the failed jobs of a finished `Test` run when all that went wrong is that GitHub had no
# free Mac: after 15 minutes in the queue it cancels such a job, which then has no log, and says so in
# an annotation ("not acquired by Runner"). `.github/workflows/rerun-mac.yml` calls it.
#
# The Mac tests are several jobs (`macos-latest / <part>`, test-parts.yml). `Test (macos-latest)`, the verdict on
# them, passes when a part never got its Mac (scripts/mac-verdict.sh); GitHub runs it again with them.
#
# It leaves a run alone, and exits 0, when any other job failed or was cancelled (a real failure stays red),
# when the run has been re-run MAX_RERUNS times already, or when its branch has moved on to other code (the newer
# commit has a run of its own, and a re-run in the same concurrency group could cancel that one). Newer commits
# that change only light paths (light-paths.txt) test nothing on a Mac, so they do not stop it.
#
#   REPO=<owner>/<name> scripts/rerun-unacquired.sh <run id>             re-run it if that is all
#   REPO=<owner>/<name> scripts/rerun-unacquired.sh <run id> --dry-run   only say what it would do
set -euo pipefail

: "${REPO:?set REPO to <owner>/<name>}"
run="${1:?usage: scripts/rerun-unacquired.sh <run id> [--dry-run]}"
max="${MAX_RERUNS:-20}"

leave() {
    echo "Run $run left alone: $*"
    exit 0
}

IFS=$'\t' read -r attempt sha head_repo branch < <(gh api "repos/$REPO/actions/runs/$run" \
    --jq '[.run_attempt, .head_sha, .head_repository.full_name, .head_branch] | @tsv')
[[ "$attempt" -le "$max" ]] || leave "it was re-run $((attempt - 1)) times already"

bad="$(gh api "repos/$REPO/actions/runs/$run/jobs?per_page=100" \
    --jq '.jobs[] | select(.conclusion != "success" and .conclusion != "skipped") | [.id, .conclusion, .name] | @tsv')"
[[ -n "$bad" ]] || leave "no job failed"

while IFS=$'\t' read -r id conclusion name; do
    [[ "$name" == *macos* && "$conclusion" == cancelled ]] || leave "'$name' ended as $conclusion"
    notes="$(gh api "repos/$REPO/check-runs/$id/annotations" --jq '.[].message')"
    [[ "$notes" == *"not acquired by Runner"* ]] || leave "'$name' was cancelled for another reason"
done <<< "$bad"

# The branch as a query value: a name may hold a slash or a `#`. A deleted branch has no tip
tip="$(gh api -X GET "repos/$head_repo/commits" -f sha="$branch" -f per_page=1 --jq '.[0].sha' 2> /dev/null || true)"
if [[ "$tip" != "$sha" ]]; then
    newer=""
    [[ -z "$tip" ]] || newer="$(gh api "repos/$head_repo/compare/$sha...$tip" --jq '.files[].filename')" || newer=""
    code="$(grep -vEf "$(dirname "$0")/light-paths.txt" <<< "$newer" || true)"
    [[ -n "$newer" && -z "$code" ]] || leave "$branch has moved on from ${sha:0:8}"
fi

if [[ "${2:-}" == --dry-run ]]; then
    echo "Run $run would be re-run: no free Mac (attempt $attempt)"
    exit 0
fi
gh api -X POST "repos/$REPO/actions/runs/$run/rerun-failed-jobs" > /dev/null
echo "Run $run re-run: no free Mac (re-run $attempt of $max)"
