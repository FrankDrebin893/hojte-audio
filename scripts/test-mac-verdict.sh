#!/usr/bin/env bash
# Tests scripts/mac-verdict.sh with a stub `gh`: Mac parts that never got a Mac pass with a warning, and a part that
# failed, was cancelled for another reason or has no conclusion fails, also beside parts without a Mac. So does an
# answer of GitHub that cannot be read, and a part that failed before a re-run that got no Mac.
#
#   scripts/test-mac-verdict.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if command -v shellcheck > /dev/null; then
    shellcheck "$root/scripts/mac-verdict.sh" "$root/scripts/test-mac-verdict.sh"
else
    echo "shellcheck is not installed: skipped (CI runs it)"
fi

# A `gh api` that answers as GitHub does, in JSON, and applies the script's own --jq. An attempt's jobs are a file of
# lines "<id> <conclusion> <name>"; the run's own are those of the last. Job 7 never got a Mac, job 8 was cancelled by
# hand, and job 6 never got a Mac either, but GitHub says so only when asked the sixth time,
# about a minute later. It does not answer about job 9
mkdir -p "$tmp/bin"
cat > "$tmp/bin/gh" << 'STUB'
#!/usr/bin/env bash
set -euo pipefail
no_mac="The job was not acquired by Runner of type hosted even after multiple attempts"
note() { jq -n --arg note "$1" '[{message: $note}]' | jq -r "$filter"; }
[[ "$1 $3" == "api --jq" ]] || { echo "unexpected: gh $*" >&2; exit 1; }
filter="$4"
last="$(find "$RUN_DIR" -name 'attempt-*' | wc -l)"
case "$2" in
repos/me/repo/check-runs/7/annotations) note "$no_mac" ;;
repos/me/repo/check-runs/6/annotations)
    echo asked >> "$RUN_DIR/asked"
    if (($(wc -l < "$RUN_DIR/asked") > 5)); then note "$no_mac"; else echo '[]' | jq -r "$filter"; fi
    ;;
repos/me/repo/check-runs/8/annotations) note "The operation was canceled." ;;
repos/me/repo/check-runs/9/annotations) exit 1 ;;
repos/me/repo/actions/runs/42/jobs\?per_page=100) n="$last" ;;
repos/me/repo/actions/runs/42/attempts/*/jobs\?per_page=100) n="${2#*/attempts/}" n="${n%%/*}" ;;
*) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
[[ -n "${n:-}" ]] || exit 0
! grep -q down "$RUN_DIR/attempt-$n" || exit 1
jq -Rn --argjson n "$n" '{jobs: [inputs | select(. != "") | capture("^(?<id>[0-9]+) (?<conclusion>[a-z_]+) (?<name>.*)$")
    | .id |= tonumber | .conclusion |= (if . == "null" then null else . end) | .run_attempt = $n]}' \
    < "$RUN_DIR/attempt-$n" | jq -r "$filter"
STUB
chmod +x "$tmp/bin/gh"

linux='3 failure ubuntu-latest / the-rest'
ok='1 success macos-latest / amp 1/2'
no_mac='7 cancelled macos-latest / the-rest'
late='6 cancelled macos-latest / the-rest'
by_hand='8 cancelled macos-latest / the-rest'
failed='2 failure macos-latest / the-rest'

# check <what> <0|1: exit code> <text in the output> <jobs of attempt 1> [<jobs of attempt 2> ...]
check() {
    local what="$1" want="$2" text="$3" out code=0 n=0 jobs
    shift 3
    rm -rf "$tmp/run"
    mkdir "$tmp/run"
    for jobs in "$@"; do
        n=$((n + 1))
        printf '%s\n' "$jobs" > "$tmp/run/attempt-$n"
    done
    out="$(PATH="$tmp/bin:$PATH" REPO=me/repo PAUSE=0 RUN_DIR="$tmp/run" bash "$root/scripts/mac-verdict.sh" 42 2>&1)" || code=$?
    [[ "$out" != *unexpected* ]] || fail "$what: $out"
    [[ "$code" == "$want" ]] || fail "$what: exit $code, expected $want ($out)"
    [[ "$out" == *"$text"* ]] || fail "$what: the output lacks '$text' ($out)"
}

check "one part without a Mac" 0 "::warning::macos-latest / the-rest was not tested" "$ok"$'\n'"$no_mac"
check "no Mac at all" 0 "0 passed, 1 never got a Mac" "$no_mac"
check "all passed" 0 "1 passed, 0 never got a Mac" "$ok"
check "another system's failure" 0 "1 passed, 0 never got a Mac" "$ok"$'\n'"$linux"
check "a failed test" 1 "::error::macos-latest / the-rest (failure)" "$ok"$'\n'"$failed"
check "a failed test beside a part without a Mac" 1 "amp 2/2 (failure)" "$no_mac"$'\n'"2 failure macos-latest / amp 2/2"
check "a cancel for another reason" 1 "the-rest (cancelled)" "$ok"$'\n'"$by_hand"
check "a part that timed out" 1 "amp 2/2 (timed_out)" "2 timed_out macos-latest / amp 2/2"
check "a part with no conclusion" 1 "amp 2/2 (none)" "$ok"$'\n'"2 null macos-latest / amp 2/2"
check "a cancel GitHub explains late" 0 "1 passed, 1 never got a Mac" "$ok"$'\n'"$late"
check "a cancel GitHub says nothing about" 1 "did not say" "9 cancelled macos-latest / amp 2/2"
check "no parts at all" 1 "did not say" "$linux"
check "GitHub does not answer" 1 "did not say" down

# Runs that were run again
check "no Mac twice" 0 "1 passed, 1 never got a Mac" "$ok"$'\n'"$no_mac" "$ok"$'\n'"$no_mac"
check "a failure, then no Mac" 1 "the-rest (failure in attempt 1, and no Mac since)" "$ok"$'\n'"$failed" "$ok"$'\n'"$no_mac"
check "a failure, then no Mac twice" 1 "(failure in attempt 1, and no Mac since)" "$failed" "$no_mac" "$no_mac"
check "a failure, then a cancel, then no Mac" 1 "(failure in attempt 1, and no Mac since)" "$failed" "$by_hand" "$no_mac"
check "a failure of another part, mended" 0 "1 passed, 1 never got a Mac" \
    "1 failure macos-latest / amp 1/2"$'\n'"$no_mac" "$ok"$'\n'"$no_mac"
check "a failure, then a pass" 0 "1 passed, 0 never got a Mac" "$failed" "1 success macos-latest / the-rest"
check "a failure, a pass, then no Mac" 0 "0 passed, 1 never got a Mac" "$failed" "1 success macos-latest / the-rest" "$no_mac"
check "a first attempt that never came to the Mac parts" 0 "1 passed, 1 never got a Mac" \
    "$linux" "$ok"$'\n'"$no_mac"
check "an earlier attempt GitHub does not name" 1 "did not say" down "$no_mac"

echo "mac-verdict.sh: all cases pass"
