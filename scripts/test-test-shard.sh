#!/usr/bin/env bash
# Tests scripts/test-shard.sh with a stub cargo: the parts together run every test once, a failing test fails its
# part, and a run that left a test out fails too.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "test-test-shard: $*" >&2
    exit 1
}

mkdir "$tmp/bin"
cat > "$tmp/bin/cargo" << 'STUB'
#!/usr/bin/env bash
# `cargo test <args> -- --list --format terse` lists TESTS; `-- --exact <names>` runs them, into RAN
[[ "$1 $2 $3 $4" == "test -p amp --lib" ]] || { echo "unexpected: cargo $*" >&2; exit 1; }
while [[ "$1" != -- ]]; do shift; done
shift
if [[ "$1" == --list ]]; then
    for t in $TESTS; do printf '%s: test\r\n' "$t"; done
    echo "some::bench: benchmark"
    exit 0
fi
[[ "$1" == --exact ]] || { echo "unexpected: $*" >&2; exit 1; }
shift
echo "running $(($# - ${LEFT_OUT:-0})) tests"
for t in "$@"; do
    echo "$t" >> "$RAN"
    [[ "$t" != "${BAD:-}" ]] || { echo "test $t ... FAILED"; exit 101; }
done
STUB
chmod +x "$tmp/bin/cargo"
export PATH="$tmp/bin:$PATH" RAN="$tmp/ran"
TESTS="$(seq -f 'mod::test_%g' 1 23 | tr '\n' ' ')"
export TESTS

shard() { bash "$root/scripts/test-shard.sh" "$@" > "$tmp/out" 2>&1; }

# Slow tests go to the part with the least to do, and a name that is gone changes nothing
printf '%s\n' '# the slow ones' '9 mod::test_3' '8 mod::test_gone' '4 mod::test_6' '3 mod::test_9' '1 mod::test_12' > "$tmp/slow"
export SLOW_TESTS="$tmp/slow"
for part in 1 2; do
    : > "$RAN"
    shard "$part/2" -p amp --lib || fail "part $part of 2 failed: $(cat "$tmp/out")"
    grep -xE 'mod::test_(3|6|9|12)' "$RAN" | tr '\n' ' ' > "$tmp/slow-$part"
done
[[ "$(cat "$tmp/slow-1" "$tmp/slow-2")" == "mod::test_3 mod::test_6 mod::test_9 mod::test_12 " ]] ||
    fail "the slow tests are dealt as: $(cat "$tmp/slow-1") and $(cat "$tmp/slow-2")"

for parts in 1 2 3 4 5 7 11; do
    : > "$RAN"
    for ((part = 1; part <= parts; part++)); do
        shard "$part/$parts" -p amp --lib || fail "part $part of $parts failed: $(cat "$tmp/out")"
    done
    diff <(tr ' ' '\n' <<< "$TESTS" | grep . | sort) <(sort "$RAN") > "$tmp/diff" ||
        fail "$parts parts do not run every test once: $(cat "$tmp/diff")"
done

# Without slow ones the tests go round in turn, so test 5 is in part 2 of 3; and the file may be missing
export SLOW_TESTS="$tmp/none"
BAD=mod::test_5 shard 2/3 -p amp --lib && fail "a failing test passed"
BAD=mod::test_5 shard 1/3 -p amp --lib || fail "a part failed for another part's test"
LEFT_OUT=1 shard 1/3 -p amp --lib && fail "a run that left a test out passed"
grep -q "were asked for" "$tmp/out" || fail "it does not say what was left out"
TESTS="" shard 1/3 -p amp --lib && fail "an empty list passed"
long="$(printf 'x%.0s' {1..2000})"
TESTS="$(for i in {1..20}; do printf '%s_%s ' "$long" "$i"; done)"
OS=Windows_NT shard 1/1 -p amp --lib && fail "a command line too long for Windows was run there"
grep -q "use more parts" "$tmp/out" || fail "it does not say what to do about a long command line"
OS="" shard 1/1 -p amp --lib || fail "a long command line failed off Windows: $(cat "$tmp/out")"
for bad in 0/3 4/3 3 a/b ""; do
    shard "$bad" -p amp --lib && fail "'$bad' was taken for a part"
done
shard 1/3 && fail "no cargo arguments passed"

echo "test-shard.sh: all cases pass"
