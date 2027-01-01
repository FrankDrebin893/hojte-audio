#!/usr/bin/env bash
# Tests the names check of scripts/check.sh (`check.sh names`): the real documents pass; then, in a scratch repository, a
# removed constant, function and type each fail and name file:line, and so does a name left only in a comment or in
# markdown; a test filter inside a command, a fenced block, a prefix (`LOOPER_`), a single word and an allowed name pass;
# a code span that goes on over a line's end does not turn the spans after it inside out; an allow entry without a reason
# and one that is no longer needed fail.
#
#   scripts/test-check-doc-names.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if command -v shellcheck > /dev/null; then
    shellcheck "$root/scripts/test-check-doc-names.sh"
else
    echo "shellcheck is not installed: skipped (CI runs it)"
fi

# The real documents pass
out="$(bash "$root/scripts/check.sh" names 2>&1)" || fail "the real documents were refused: $out"

repo="$tmp/repo"
mkdir -p "$repo/scripts" "$repo/src" "$repo/plugins/amp/notes" "$repo/crates/suite_common/src/ui"
cp "$root/scripts/check.sh" "$repo/scripts/check.sh"
cd "$repo"
git init -q -b main
git config user.email test@example.invalid
git config user.name test
cat > src/lib.rs << 'RUST'
pub const KNOB_GAP: f32 = 16.0;
/// Beside `OLD_GAP`, which is gone
pub struct KnobRow;
pub fn paint_row(row: KnobRow) {} // the row
pub fn lift() {}
RUST
echo "# The names a document may write" > scripts/doc-names-allow.txt
cat > plugins/amp/notes/look.md << 'MD'
# Look

- A row (`KnobRow`) is drawn by `ui::paint_row`, `KNOB_GAP` apart, and `lift()` lifts it
MD
echo "# Style" > crates/suite_common/src/ui/STYLE.md
echo "# Design" > plugins/amp/DESIGN.md
echo "# Amp" > plugins/amp/CLAUDE.md
echo "\`GONE_GAP\` was here" > CHANGELOG.md
git add -A
git commit -q -m base

names() { bash scripts/check.sh names 2>&1; }
fresh() {
    git reset -q --hard HEAD
    git clean -qfd
}
# The document look.md with the line $1 added (its line 4) passes, or fails and names $2 at that line
passes() {
    fresh
    printf '%s\n' "$1" >> plugins/amp/notes/look.md
    out="$(names)" || fail "refused: $1: $out"
}
refuses() {
    fresh
    printf '%s\n' "$1" >> plugins/amp/notes/look.md
    if out="$(names)"; then fail "accepted: $1"; fi
    grep -qF "plugins/amp/notes/look.md:4: \`$2\` is not in the code" <<< "$out" || fail "$2 is not named at line 4: $out"
}

out="$(names)" || fail "documents whose names are all in the code were refused: $out"

# A constant, a function and a type that were removed or renamed; what is left in a comment or in markdown does not count
# shellcheck disable=SC2016 # the backticks are markdown's
{
    refuses '- The gap is `GONE_GAP`' GONE_GAP
    refuses '- Drawn by `ui::paint_gone`' paint_gone
    refuses '- It is `sink()` that sinks it' sink
    refuses '- A `GoneRow` holds it' GoneRow
    refuses '- The gap is `OLD_GAP`' OLD_GAP
    refuses '| A table | `ui::GONE_GAP` |' GONE_GAP
}

# Every kind of document it reads
for doc in plugins/amp/DESIGN.md plugins/amp/CLAUDE.md crates/suite_common/src/ui/STYLE.md; do
    fresh
    echo "\`GONE_GAP\`" >> "$doc"
    if out="$(names)"; then fail "a removed name in $doc was accepted"; fi
    grep -qF "$doc:2: \`GONE_GAP\`" <<< "$out" || fail "$doc:2 is not named: $out"
done

# A name that goes out of the code is caught in the document that did not change
fresh
sed -i.bak 's/KNOB_GAP/KNOB_SPACE/' src/lib.rs
if out="$(names)"; then fail "a renamed constant was accepted"; fi
grep -qF "look.md:3: \`KNOB_GAP\`" <<< "$out" || fail "the renamed constant is not named: $out"

# What is no name of the code
# shellcheck disable=SC2016
{
    passes '- Run `cargo test -p amp gone_filter` for it'
    passes '- The `LOOPER_` constants, `LOOPER_*`, a `badge`, a `CLIP` and `4x`'
    passes '- GONE_GAP outside a code span'
    passes $'```\nGONE_GAP gone_row()\n```'
}

# A span over a line's end: the next ones are still read as spans, on their own lines
# shellcheck disable=SC2016
{
    passes $'- Run `cargo test\n  gone_filter` and read GONE_GAP, then `KNOB_GAP`'
    fresh
    printf '%s\n' '- Run `cargo test' '  a b` and then `GONE_GAP`' >> plugins/amp/notes/look.md
    if out="$(names)"; then fail "a removed name after a span over two lines was accepted"; fi
    grep -qF 'look.md:5: `GONE_GAP`' <<< "$out" || fail "the name after a span over two lines is not at line 5: $out"
    refuses '- Two around one, ``a`b``, and three ``` alone, then `GONE_GAP`' GONE_GAP
}

# An allowed name passes; an entry without a reason, and one that nothing needs, fail
fresh
echo "- The host's \`GONE_GAP\`" >> plugins/amp/notes/look.md
echo "GONE_GAP the host's, not ours" >> scripts/doc-names-allow.txt
out="$(names)" || fail "an allowed name was refused: $out"
fresh
echo "- The host's \`GONE_GAP\`" >> plugins/amp/notes/look.md
echo "GONE_GAP" >> scripts/doc-names-allow.txt
if out="$(names)"; then fail "an allow entry without a reason was accepted"; fi
grep -q "doc-names-allow.txt:2: GONE_GAP has no reason" <<< "$out" || fail "the entry without a reason is not named: $out"
for name in GONE_GAP KNOB_GAP; do # no document names it; it is in the code
    fresh
    echo "$name not ours" >> scripts/doc-names-allow.txt
    if out="$(names)"; then fail "an allow entry nothing needs was accepted ($name)"; fi
    grep -q "doc-names-allow.txt:2: $name is no longer needed" <<< "$out" || fail "the unused entry is not named: $out"
done

echo "scripts/test-check-doc-names.sh: all good"
