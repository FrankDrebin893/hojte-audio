#!/usr/bin/env bash
# Tests the amp notes check of scripts/check.sh (`check.sh notes`) on copies of the amp's router and notes:
# the real ones pass, a notes file the router does not link fails, a link to a missing file fails, a claim of where an
# id sits ("the very last id", "the last two ids", "Last in GuitarAmpParams") fails and the same line reworded passes.
#
#   scripts/test-check-notes.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if command -v shellcheck > /dev/null; then
    shellcheck "$root/scripts/test-check-notes.sh"
else
    echo "shellcheck is not installed: skipped (CI runs it)"
fi

notes() { AMP_NOTES_DIR="$1" bash "$root/scripts/check.sh" notes 2>&1; }
fresh() {
    rm -rf "$tmp/amp"
    mkdir -p "$tmp/amp"
    cp "$root/plugins/amp/CLAUDE.md" "$tmp/amp/CLAUDE.md"
    cp -r "$root/plugins/amp/notes" "$tmp/amp/notes"
}

# The real notes pass
fresh
out="$(notes "$tmp/amp")" || fail "the real router and notes were refused: $out"

# A notes file nothing links to
fresh
echo "# Stray" > "$tmp/amp/notes/stray.md"
if out="$(notes "$tmp/amp")"; then fail "an unlinked notes file was accepted"; fi
grep -q "notes/stray.md is not linked" <<< "$out" || fail "the unlinked file is not named: $out"

# A link to a file that is not there
fresh
rm "$tmp/amp/notes/looper.md"
if out="$(notes "$tmp/amp")"; then fail "a link to a missing file was accepted"; fi
grep -q "notes/looper.md, which does not exist" <<< "$out" || fail "the dead link is not named: $out"

# A notes file that claims where an id sits (retro 659)
fresh
echo "- The Width is the very last id" >> "$tmp/amp/notes/parameters.md"
if out="$(notes "$tmp/amp")"; then fail "a position claim (\"the very last id\") was accepted"; fi
grep -q "notes/parameters.md:.*very last id" <<< "$out" || fail "the position claim's file and line are not named: $out"
grep -q "point to the order test in lib.rs" <<< "$out" || fail "the position claim's hint is missing: $out"

# The wording the first pattern missed (review of the pull request for 659): "the last two ids", "Last in GuitarAmpParams"
for claim in "The EQ's More side, the last two ids" "Last in \`GuitarAmpParams\`, after the slots"; do
    fresh
    echo "| Row | x | x | $claim. Not in presets |" >> "$tmp/amp/notes/parameters.md"
    if out="$(notes "$tmp/amp")"; then fail "a position claim (\"$claim\") was accepted"; fi
    grep -qF "$claim" <<< "$out" || fail "the position claim \"$claim\" is not named: $out"
done

# The same line, reworded without the claim, passes
fresh
echo "- A new id goes at the end; the order test in lib.rs holds its place" >> "$tmp/amp/notes/parameters.md"
out="$(notes "$tmp/amp")" || fail "a line with no position claim was refused: $out"

echo "scripts/test-check-notes.sh: all good"
