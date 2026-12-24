#!/usr/bin/env bash
# Tests scripts/mac-verdict.sh with a stub `gh`: Mac parts that never got a Mac pass with a warning, and a part that
# failed, was cancelled for another reason or has no conclusion fails, also beside parts without a Mac. So does an
# answer of GitHub that cannot be read.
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

# A `gh api` that answers with the --jq output the script reads. Job 7 never got a Mac, job 8 was cancelled by hand
mkdir -p "$tmp/bin"
cat > "$tmp/bin/gh" << 'STUB'
#!/usr/bin/env bash
case "$*" in
*/check-runs/7/annotations*) echo "The job was not acquired by Runner of type hosted even after multiple attempts" ;;
*/check-runs/8/annotations*) echo "The operation was canceled." ;;
*/check-runs/*) exit 1 ;;
*/jobs*) [[ "$JOBS" != down ]] || exit 1; printf '%b' "$JOBS" ;;
*) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
STUB
chmod +x "$tmp/bin/gh"

ok='1\tsuccess\tmacos-latest / amp 1/2\n'
no_mac='7\tcancelled\tmacos-latest / the-rest\n'

# check <what> <0|1: exit code> <jobs> <text in the output>
check() {
    local out code=0
    out="$(PATH="$tmp/bin:$PATH" REPO=me/repo PAUSE=0 JOBS="$3" bash "$root/scripts/mac-verdict.sh" 42 2>&1)" || code=$?
    [[ "$code" == "$2" ]] || fail "$1: exit $code, expected $2 ($out)"
    [[ "$out" == *"$4"* ]] || fail "$1: the output lacks '$4' ($out)"
}

check "one part without a Mac" 0 "$ok$no_mac" "::warning::macos-latest / the-rest was not tested"
check "no Mac at all" 0 "$no_mac" "0 passed, 1 never got a Mac"
check "all passed" 0 "$ok" "1 passed, 0 never got a Mac"
check "a failed test" 1 "${ok}2\tfailure\tmacos-latest / amp 2/2\n" "::error::macos-latest / amp 2/2 (failure)"
check "a failed test beside a part without a Mac" 1 "${no_mac}2\tfailure\tmacos-latest / amp 2/2\n" "amp 2/2 (failure)"
check "a cancel for another reason" 1 "${no_mac}8\tcancelled\tmacos-latest / amp 2/2\n" "amp 2/2 (cancelled)"
check "a part that timed out" 1 "2\ttimed_out\tmacos-latest / amp 2/2\n" "amp 2/2 (timed_out)"
check "a part with no conclusion" 1 "${ok}2\tnone\tmacos-latest / amp 2/2\n" "amp 2/2 (none)"
check "a cancel GitHub says nothing about" 1 "9\tcancelled\tmacos-latest / amp 2/2\n" "did not say"
check "no parts at all" 1 "" "did not say"
check "GitHub does not answer" 1 down "did not say"

echo "mac-verdict.sh: all cases pass"
