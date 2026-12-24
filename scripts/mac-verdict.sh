#!/usr/bin/env bash
# The verdict on the Mac tests of a `Test` run in which not every part passed: a part that never got a Mac does not
# count, anything else does. After 15 minutes in the queue without a free Mac, GitHub cancels a job and says so in an
# annotation ("not acquired by Runner"). A pull request cannot wait for that to end, so it may merge without those
# parts, with a warning that names them; `main` runs them again (rerun-mac.yml), and a release is only published
# when its own Mac tests passed (release.yml).
#
# Exit 0: every part passed or never started for want of a Mac. Exit 1: a part failed, was cancelled for another
# reason, or GitHub did not say how it ended. A part that failed and got no Mac when it was run again still
# failed: its earlier attempts are read too. The job `Test (macos-latest)` of ci.yml runs it.
#
#   REPO=<owner>/<name> scripts/mac-verdict.sh <run id>
set -euo pipefail

: "${REPO:?set REPO to <owner>/<name>}"
run="${1:?usage: scripts/mac-verdict.sh <run id>}"
pause="${PAUSE:-10}" # GitHub's answers can be some seconds behind the job that just ended: up to a minute is waited
tries=7

# The Mac parts of one attempt, given as `runs/<id>` (the latest) or `runs/<id>/attempts/<n>`
parts_of() {
    gh api "repos/$REPO/actions/$1/jobs?per_page=100" --jq '.jobs[] | select(.name | startswith("macos-latest / "))
        | [.id, .run_attempt, .conclusion // "none", .name] | @tsv'
}

# Says how the parts ended: sets `passed`, `without` (no Mac) and `bad`, each a list of names, and `failed` to yes
# when a part ran and failed, which no later answer changes
read_parts() {
    local jobs id attempt conclusion name notes
    passed=() without=() bad=() failed=no
    jobs="$(parts_of "runs/$run")" || return 1
    [[ -n "$jobs" ]] || return 1
    while IFS=$'\t' read -r id attempt conclusion name; do
        case "$conclusion" in
            success) passed+=("$name") ;;
            cancelled)
                notes="$(gh api "repos/$REPO/check-runs/$id/annotations" --jq '.[].message')" || return 1
                if [[ "$notes" == *"not acquired by Runner"* ]]; then
                    without+=("$name")
                    ran_before "$name" "$attempt" || return 1
                else
                    bad+=("$name ($conclusion)")
                fi
                ;;
            none) bad+=("$name ($conclusion)") ;;
            *) bad+=("$name ($conclusion)") failed=yes ;;
        esac
    done <<< "$jobs"
}

# ran_before <part> <attempt>: the part got no Mac in this attempt. The last attempt before it that ran to its end
# counts, and it is `bad` when that one did not pass
ran_before() {
    local n jobs conclusion name
    for ((n = $2 - 1; n > 0; n--)); do
        jobs="$(parts_of "runs/$run/attempts/$n")" || return 1
        [[ -n "$jobs" ]] || continue # it ended before the Mac parts were made
        while IFS=$'\t' read -r _ _ conclusion name; do
            [[ "$name" == "$1" ]] || continue
            case "$conclusion" in
                success) return ;;
                cancelled | none) ;;
                *)
                    bad+=("$name ($conclusion in attempt $n, and no Mac since)") failed=yes
                    return
                    ;;
            esac
        done <<< "$jobs"
    done
}

for ((try = 1; try <= tries; try++)); do
    read=no
    if read_parts; then
        read=yes
        if [[ "$failed" == yes || ${#bad[@]} -eq 0 ]]; then break; fi
    fi
    ((try == tries)) || sleep "$pause"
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
