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

# A `gh api` that answers with the --jq output the script reads, from the environment
mkdir -p "$tmp/bin"
cat > "$tmp/bin/gh" << 'STUB'
#!/usr/bin/env bash
case "$*" in
*rerun-failed-jobs*) echo "$*" >> "$RERUNS" ;;
*/annotations*) printf '%s\n' "$NOTE" ;;
*/jobs*) printf '%b' "$JOBS" ;;
*/commits*) printf '%s\n' "$TIP" ;;
*/compare/abc123...def456*) [[ "$NEWER" != down ]] || exit 1; printf '%b' "$NEWER" ;;
*/actions/runs/*) printf '%s\tabc123\tme/repo\tfeature/x\n' "$ATTEMPT" ;;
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
        bash "$root/scripts/rerun-unacquired.sh" 42 ${7:+"$7"})" || fail "$1: exited with $?"
    [[ ! -f "$tmp/reruns" ]] || got=yes
    [[ "$got" == "$2" ]] || fail "$1: re-run is $got, expected $2 ($out)"
}

check "no free Mac" yes 1 "$mac" "$no_mac" abc123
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
