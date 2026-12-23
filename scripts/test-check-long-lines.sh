#!/usr/bin/env bash
# Tests the long-line check of scripts/check.sh (`check.sh long-lines [base]`) in a scratch repository: an added
# 101-character `///` line fails and names file:line; 100 characters pass; 100 characters with a `ø` pass; a code line with
# a 120-character string passes; a code line whose trailing comment takes it over 100 fails; a long line already in the
# base passes; an untracked file is read too; no base passes with the skip line; a
# git diff that fails fails the check.
#
#   scripts/test-check-long-lines.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if command -v shellcheck > /dev/null; then
    shellcheck "$root/scripts/test-check-long-lines.sh"
else
    echo "shellcheck is not installed: skipped (CI runs it)"
fi

# A line of exactly $2 characters that starts with $1 (padded with x)
line() {
    local s="$1"
    while ((${#s} < $2)); do s+=x; done
    printf '%s\n' "$s"
}

repo="$tmp/repo"
mkdir -p "$repo/scripts" "$repo/src"
cp "$root/scripts/check.sh" "$repo/scripts/check.sh"
cd "$repo"
git init -q -b main
git config user.email test@example.invalid
git config user.name test
{
    echo "fn main() {}"
    line "/// an old long comment, already in the base " 150
} > src/old.rs
git add -A
git commit -q -m base
base="$(git rev-parse HEAD)"

check() { bash scripts/check.sh long-lines "$base" 2>&1; }
fresh() {
    git reset -q --hard "$base"
    git clean -qfd
}

# Nothing added passes, and the old long line in the base is not counted
out="$(check)" || fail "an unchanged tree was refused: $out"

# An added 101-character /// line fails, with file:line
fresh
{
    echo "fn a() {}"
    line "/// a doc comment " 101
} > src/new.rs
git add src/new.rs
if out="$(check)"; then fail "a 101-character comment was accepted"; fi
grep -q "src/new.rs:2: 101 characters" <<< "$out" || fail "the file and line are not named: $out"
grep -q "wrap the comment at 100 characters" <<< "$out" || fail "the hint is missing: $out"

# Committed counts too
git commit -q -m long
if out="$(check)"; then fail "a committed 101-character comment was accepted"; fi

# Exactly 100 characters pass
fresh
line "    // an indented comment " 100 > src/new.rs
out="$(check)" || fail "a 100-character comment (untracked) was refused: $out"

# 100 characters with a two-byte ø pass (characters, not bytes)
fresh
line "/// Hojte, a comment with one two-byte letter in it " 100 | sed 's/Hojte/Højte/' > src/new.rs
[[ "$(wc -c < src/new.rs)" -gt 101 ]] || fail "the test line is not multi-byte"
out="$(check)" || fail "a 100-character comment with ø was refused: $out"

# An untracked file is read: 101 characters fail
fresh
line "//! a module comment " 101 > src/new.rs
if out="$(check)"; then fail "an untracked 101-character comment was accepted"; fi
grep -q "src/new.rs:1:" <<< "$out" || fail "the untracked file is not named: $out"

# A code line with a 120-character string passes, a // inside the string included
fresh
line '    let s = "http://example.invalid/ a long string ' 119 | sed 's/$/"/' > src/new.rs
out="$(check)" || fail "a code line with a long string was refused: $out"

# A code line whose trailing comment takes it over 100 fails
fresh
line '    let s = "a"; // a trailing comment ' 110 > src/new.rs
if out="$(check)"; then fail "a trailing comment over 100 was accepted"; fi
grep -q "src/new.rs:1: 110 characters" <<< "$out" || fail "the trailing comment is not named: $out"

# An edited line of the base counts as added
fresh
sed -i 's/already in the base/edited now/' src/old.rs
if out="$(check)"; then fail "an edited long comment was accepted"; fi
grep -q "src/old.rs:2:" <<< "$out" || fail "the edited line is not named: $out"

# A file that is not *.rs is not read
fresh
line "// a comment in a shell script " 120 > src/new.sh
out="$(check)" || fail "a long line in a .sh file was refused: $out"

# No base: skipped with a line, and passes
fresh
out="$(bash scripts/check.sh long-lines does-not-exist 2>&1)" || fail "no base failed: $out"
grep -q "No base to compare with: skipping the long-line check" <<< "$out" || fail "the skip line is missing: $out"

# A git diff that fails is a failed check, not a diff without lines
fresh
mkdir "$tmp/bin"
cat > "$tmp/bin/git" << EOF
#!/usr/bin/env bash
[[ "\$1" != diff ]] || exit 128
exec "$(command -v git)" "\$@"
EOF
chmod +x "$tmp/bin/git"
if out="$(PATH="$tmp/bin:$PATH" check)"; then fail "a failed git diff passed: $out"; fi
grep -q "the long-line check did not run" <<< "$out" || fail "the failed git diff is not named: $out"

echo "scripts/test-check-long-lines.sh: all good"
