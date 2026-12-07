#!/usr/bin/env bash
# Tests the skip path of the page's browser check (`check.sh site-browser`, issue 558): with no playwright package it
# prints the skip line and passes, and with CI set it fails instead of skipping.
#
#   scripts/test-check-site-tools.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if command -v shellcheck > /dev/null; then
    shellcheck "$root/scripts/test-check-site-tools.sh"
else
    echo "shellcheck is not installed: skipped (CI runs it)"
fi

command -v node > /dev/null || {
    echo "Node is not installed: skipped (CI runs it)"
    exit 0
}

# A PATH with Node and bash tools only: no npm, so no global modules, and an empty NODE_PATH
mkdir "$tmp/bin"
for t in node bash env dirname mktemp tee rm cat grep sed head tr uname date mkdir; do
    p="$(command -v "$t" || true)"
    [[ -z "$p" ]] || ln -s "$p" "$tmp/bin/$t"
done

run() { (cd "$root" && env -u CI PATH="$tmp/bin" NODE_PATH="" "$@" bash scripts/check.sh site-browser 2>&1); }

# No playwright: skipped, with the line, and it passes
out="$(run)" || fail "a missing playwright failed outside CI: $out"
grep -q "skipping scripts/check-site-tools.js" <<< "$out" || fail "the skip line is not printed: $out"

# ... and the last line of `check.sh` would say so
grep -q "^note:\[ (skipped here: scripts/check-site-tools.js; CI runs it)\]$" <<< "$out" || fail "the skip note does not name the check: $out"

# With nothing skipped there is no note
out="$(cd "$root" && env -u CI PATH="$tmp/bin" NODE_PATH="" bash scripts/check.sh skipped-note 2>&1)" || fail "skipped-note failed: $out"
[[ "$out" == "note:[]" ]] || fail "a run that skipped nothing prints a note: $out"

# The same in CI fails
if out="$(run CI=1)"; then fail "a missing playwright passed in CI: $out"; fi
grep -q "check-site-tools: cannot run\|Failed: node scripts/check-site-tools.js" <<< "$out" || fail "the failure does not name the check: $out"

echo "scripts/test-check-site-tools.sh: all good"
