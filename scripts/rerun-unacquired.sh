#!/usr/bin/env bash
# Re-runs the failed jobs of a finished `Test` run when all that went wrong is that GitHub had no
# free Mac: after 15 minutes in the queue it cancels such a job, which then has no log, and says so in
# an annotation ("not acquired by Runner"). `.github/workflows/rerun-mac.yml` calls it.
#
# The Mac tests are several jobs (`macos-latest / <part>`, test-parts.yml), and `Test (macos-latest)` is the
# verdict on them: it fails when one never got its Mac, which is not a failure of its own.
#
# It leaves a run alone, and exits 0, when any other job failed or was cancelled (a real failure stays red),
# when the run has been re-run MAX_RERUNS times already, or when its branch has moved on (the newer
# commit has a run of its own, and a re-run in the same concurrency group could cancel that one).
#
#   REPO=<owner>/<name> scripts/rerun-unacquired.sh <run id>             re-run it if that is all
#   REPO=<owner>/<name> scripts/rerun-unacquired.sh <run id> --dry-run   only say what it would do
set -euo pipefail

: "${REPO:?set REPO to <owner>/<name>}"
run="${1:?usage: scripts/rerun-unacquired.sh <run id> [--dry-run]}"
max="${MAX_RERUNS:-4}"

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

waiting=0
while IFS=$'\t' read -r id conclusion name; do
    # `Test (macos-latest)` only says how the Mac parts ended, and is run again with them
    [[ "$name" != "Test (macos"*")" || "$conclusion" != failure ]] || continue
    [[ "$name" == *macos* && "$conclusion" == cancelled ]] || leave "'$name' ended as $conclusion"
    notes="$(gh api "repos/$REPO/check-runs/$id/annotations" --jq '.[].message')"
    [[ "$notes" == *"not acquired by Runner"* ]] || leave "'$name' was cancelled for another reason"
    waiting=$((waiting + 1))
done <<< "$bad"
((waiting > 0)) || leave "no job was left without a Mac"

# The branch as a query value: a name may hold a slash or a `#`. A deleted branch has no tip
tip="$(gh api -X GET "repos/$head_repo/commits" -f sha="$branch" -f per_page=1 --jq '.[0].sha' 2> /dev/null || true)"
[[ "$tip" == "$sha" ]] || leave "$branch has moved on from ${sha:0:8}"

if [[ "${2:-}" == --dry-run ]]; then
    echo "Run $run would be re-run: no free Mac (attempt $attempt)"
    exit 0
fi
gh api -X POST "repos/$REPO/actions/runs/$run/rerun-failed-jobs" > /dev/null
echo "Run $run re-run: no free Mac (re-run $attempt of $max)"
