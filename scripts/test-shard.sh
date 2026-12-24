#!/usr/bin/env bash
# Runs one part of a crate's unit tests, so CI can run the parts on machines side by side
# (.github/workflows/test-parts.yml).
#
#   scripts/test-shard.sh <part>/<parts> <cargo test arguments that name one test binary>
#   scripts/test-shard.sh 2/4 -p amp --lib --locked
#
# The list of tests comes from the test binary itself, and its tests are dealt to the parts in turn: the parts
# together are the whole list, each test once, and a new test is in one of them without anybody naming it. Tests
# that belong together stand together in the list, so they are spread over the parts. scripts/slow-tests.txt names
# the slowest and what they take, which are dealt first so that the parts take about as long: it changes only how
# even they are, never what runs. After the run the number of tests that ran is held against the number asked for.
# scripts/test-test-shard.sh tests it, with a stub cargo. Bash 3.2 (macOS) and Git Bash (Windows) run it too.
set -euo pipefail

part="${1%%/*}"
parts="${1##*/}"
if ! [[ "${1:-}" =~ ^[1-9][0-9]*/[1-9][0-9]*$ ]] || ((part > parts)) || (($# < 2)); then
    echo "usage: scripts/test-shard.sh <part>/<parts> <cargo test arguments>, 1 <= part <= parts" >&2
    exit 2
fi
shift
slow="${SLOW_TESTS:-$(dirname "$0")/slow-tests.txt}"

listed="$(cargo test "$@" -- --list --format terse | tr -d '\r' | sed -n 's/: test$//p')"
total="$(printf '%s\n' "$listed" | grep -c . || true)"
if ((total < parts)); then
    echo "test-shard: found $total tests, fewer than the $parts parts" >&2
    exit 1
fi

# The slow ones are dealt first, each to the part with the least to do so far, then the others in turn
dealt="$(printf '%s\n' "$listed" | awk -v k="$part" -v n="$parts" -v slow_file="$slow" '
    BEGIN {
        while ((getline line < slow_file) > 0)
            if (split(line, word, " ") == 2 && word[1] > 0 && !(word[2] in rank)) {
                rank[word[2]] = ++ranks
                seconds[ranks] = word[1]
            }
    }
    $0 in rank { slow[rank[$0]] = $0; next }
    { other[++others] = $0 }
    END {
        for (i = 1; i <= ranks; i++) if (i in slow) {
            to = 1
            for (p = 2; p <= n; p++) if (work[p] + 0 < work[to] + 0) to = p
            work[to] += seconds[i]
            if (to == k) print slow[i]
        }
        for (i = 1; i <= others; i++) if (i % n == k % n) print other[i]
    }')"
names=()
while IFS= read -r name; do
    names+=("$name")
done <<< "$dealt"
if [[ -z "$dealt" ]]; then
    echo "test-shard: part $part of $parts got no tests" >&2
    exit 1
fi

# Windows takes at most 32767 characters of command line; the others take far more than the whole list
chars=0
for name in "${names[@]}"; do chars=$((chars + ${#name} + 3)); done
if [[ "${OS:-}" == Windows_NT ]] && ((chars > 30000)); then
    echo "test-shard: ${#names[@]} test names are $chars characters, too long for a Windows command line: use more parts" >&2
    exit 1
fi

echo "== Part $part of $parts: ${#names[@]} of $total tests"
log="$(mktemp)"
trap 'rm -f "$log"' EXIT
cargo test "$@" -- --exact "${names[@]}" 2>&1 | tee "$log"

ran="$(tr -d '\r' < "$log" | sed -nE 's/^running ([0-9]+) tests?$/\1/p' | awk '{ sum += $1 } END { print sum + 0 }')"
if ((ran != ${#names[@]})); then
    echo "test-shard: $ran tests ran, ${#names[@]} were asked for" >&2
    exit 1
fi
