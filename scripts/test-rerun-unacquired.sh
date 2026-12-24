#!/usr/bin/env bash
# Tests scripts/rerun-unacquired.sh with a stub `gh`: it re-runs a run whose only trouble is a Mac job that never
# got a runner, and leaves alone a real failure, a cancel for another reason, a run at its cap and an old commit.
#
#   scripts/test-rerun-unacquired.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if command -v shellcheck > /dev/null; then
    shellcheck "$root/scripts/rerun-unacquired.sh" "$root/scripts/test-rerun-unacquired.sh"
else
    echo "shellcheck is not installed: skipped (CI runs it)"
fi

# A `gh api` that answers as GitHub does, in JSON made from the environment, and applies the script's own --jq. The
# run is of the repository me/repo, its branch is in me/fork. JOBS has lines "<id>\t<conclusion>\t<name>"
mkdir -p "$tmp/bin"
cat > "$tmp/bin/gh" << 'STUB'
#!/usr/bin/env bash
set -euo pipefail
filter="${*: -1}"
case "$*" in
"api -X POST repos/me/repo/actions/runs/42/rerun-failed-jobs") echo "$*" >> "$RERUNS" ;;
"api repos/me/repo/check-runs/"[0-9]"/annotations --jq "*) jq -n --arg note "$NOTE" '[{message: $note}]' | jq -r "$filter" ;;
"api repos/me/repo/actions/runs/42/jobs?per_page=100 --jq "*)
    printf '%b' "$JOBS" | jq -Rn '{jobs: [inputs / "\t" | {id: .[0], conclusion: .[1], name: .[2]}]}' | jq -r "$filter"
    ;;
"api -X GET repos/me/fork/commits -f sha=feature/x -f per_page=1 --jq "*)
    [[ -n "$TIP" ]] || exit 1
    jq -n --arg sha "$TIP" '[{sha: $sha}]' | jq -r "$filter"
    ;;
"api repos/me/fork/compare/abc123...def456 --jq "*)
    [[ "$NEWER" != down ]] || exit 1
    printf '%b' "$NEWER" | jq -Rn '{files: [inputs | {filename: .}]}' | jq -r "$filter"
    ;;
"api repos/me/repo/actions/runs/42 --jq "*)
    jq -n --argjson attempt "$ATTEMPT" '{run_attempt: $attempt, head_sha: "abc123", head_branch: "feature/x",
        head_repository: {full_name: "me/fork"}}' | jq -r "$filter"
    ;;
*) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
STUB
chmod +x "$tmp/bin/gh"

no_mac="The job was not acquired by Runner of type hosted even after multiple attempts"
mac='7\tcancelled\tmacos-latest / amp 1/2\n'
verdict='9\tfailure\tTest (macos-latest)\n'

# check <what> <yes|no: is it re-run> <attempt> <jobs> <annotation> <tip> [flag]
check() {
    local out got=no
    rm -f "$tmp/reruns"
    out="$(PATH="$tmp/bin:$PATH" REPO=me/repo RERUNS="$tmp/reruns" ATTEMPT="$3" JOBS="$4" NOTE="$5" TIP="$6" \
        NEWER="${newer:-}" \
        bash "$root/scripts/rerun-unacquired.sh" 42 ${7:+"$7"} 2>&1)" || fail "$1: exited with $?"
    [[ "$out" != *unexpected* ]] || fail "$1: $out"
    [[ ! -f "$tmp/reruns" ]] || got=yes
    [[ "$got" == "$2" ]] || fail "$1: re-run is $got, expected $2 ($out)"
}

check "no free Mac" yes 1 "$mac" "$no_mac" abc123
check "no free Mac, beside jobs that passed or were skipped" yes 1 \
    "1\tsuccess\tubuntu-latest / rest\n2\tskipped\tScripts\n$mac" "$no_mac" abc123
check "no free Mac for two parts" yes 1 "${mac}8\tcancelled\tmacos-latest / rest\n" "$no_mac" abc123
check "a verdict that failed" no 1 "$mac$verdict" "$no_mac" abc123
check "a verdict that failed by itself" no 1 "$verdict" "$no_mac" abc123
check "the last re-run allowed" yes 20 "$mac" "$no_mac" abc123
check "at the cap" no 21 "$mac" "$no_mac" abc123
check "a real failure beside it" no 1 "${mac}8\tfailure\tubuntu-latest / rest\n" "$no_mac" abc123
check "a Mac test that failed" no 1 "7\tfailure\tmacos-latest / amp 1/2\n$verdict" "Process completed with exit code 101." abc123
check "a cancel for another reason" no 1 "$mac" "The operation was canceled." abc123
check "another system without a runner" no 1 "7\tcancelled\tubuntu-latest / rest\n" "$no_mac" abc123
newer='site/index.html\nplugins/amp/src/lib.rs\n' check "a branch that moved on" no 1 "$mac" "$no_mac" def456
newer='site/index.html\nREADME.md\n' check "newer commits without code" yes 1 "$mac" "$no_mac" def456
newer=down check "newer commits GitHub does not name" no 1 "$mac" "$no_mac" def456
check "a branch that is gone" no 1 "$mac" "$no_mac" ""
check "a green run" no 1 "" "$no_mac" abc123
check "a dry run" no 1 "$mac" "$no_mac" abc123 --dry-run

echo "rerun-unacquired.sh: all cases pass"
