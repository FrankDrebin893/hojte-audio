#!/usr/bin/env bash
# The verdict on the Mac tests of a `Test` run in which not every part passed: a part that never got a Mac does not
# count, anything else does. After 15 minutes in the queue without a free Mac, GitHub cancels a job and says so in an
# annotation ("not acquired by Runner"). A pull request cannot wait for that to end, so it may merge without those
# parts, with a warning that names them; `main` runs them again until they get their Mac (rerun-mac.yml), and a
# release is only published when its own Mac tests passed (release.yml).
#
# Exit 0: every part passed or never started for want of a Mac. Exit 1: a part failed, was cancelled for another
# reason, or GitHub did not say how it ended. The job `Test (macos-latest)` of ci.yml runs it.
#
#   REPO=<owner>/<name> scripts/mac-verdict.sh <run id>
set -euo pipefail

: "${REPO:?set REPO to <owner>/<name>}"
run="${1:?usage: scripts/mac-verdict.sh <run id>}"
pause="${PAUSE:-10}" # GitHub's answers can be some seconds behind the job that just ended

# Says how the parts ended: sets `passed`, `without` (no Mac) and `bad`, each a list of names
read_parts() {
    local jobs id conclusion name notes
    passed=() without=() bad=()
    jobs="$(gh api "repos/$REPO/actions/runs/$run/jobs?per_page=100" \
        --jq '.jobs[] | select(.name | startswith("macos-latest / ")) | [.id, .conclusion // "none", .name] | @tsv')" || return 1
    [[ -n "$jobs" ]] || return 1
    while IFS=$'\t' read -r id conclusion name; do
        case "$conclusion" in
            success) passed+=("$name") ;;
            cancelled)
                notes="$(gh api "repos/$REPO/check-runs/$id/annotations" --jq '.[].message')" || return 1
                if [[ "$notes" == *"not acquired by Runner"* ]]; then
                    without+=("$name")
                else
                    bad+=("$name ($conclusion)")
                fi
                ;;
            *) bad+=("$name ($conclusion)") ;;
        esac
    done <<< "$jobs"
}

for try in 1 2 3; do
    read=no
    if read_parts; then
        read=yes
        ((${#bad[@]})) || break
    fi
    ((try == 3)) || sleep "$pause"
done
if [[ "$read" == no ]]; then
    echo "::error::GitHub did not say how the Mac parts of run $run ended"
    exit 1
fi
if ((${#bad[@]})); then
    printf '::error::%s did not pass\n' "${bad[@]}"
    exit 1
fi
if ((${#without[@]})); then
    printf '::warning::%s was not tested: GitHub had no free Mac for 15 minutes\n' "${without[@]}"
fi
echo "Mac parts: ${#passed[@]} passed, ${#without[@]} never got a Mac"
