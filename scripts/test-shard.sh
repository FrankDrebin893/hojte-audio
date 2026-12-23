#!/usr/bin/env bash
# Runs one part of a crate's unit tests, so CI can run the parts on machines side by side
# (.github/workflows/test-parts.yml).
#
#   scripts/test-shard.sh <part>/<parts> <cargo test arguments that name one test binary>
#   scripts/test-shard.sh 2/4 -p amp --lib --locked
#
# The list of tests comes from the test binary itself, and part k takes every test whose place in the list is
# k, k + parts, k + 2 * parts and so on: the parts together are the whole list, each test once, and a new test is
# in one of them without anybody naming it. Tests that belong together stand together in the list, so the slow
# ones are spread over the parts. After the run the number of tests that ran is held against the number asked for.
# scripts/test-test-shard.sh tests it, with a stub cargo. Bash 3.2 (macOS) and Git Bash (Windows) run it too.
set -euo pipefail

part="${1%%/*}"
parts="${1##*/}"
if ! [[ "${1:-}" =~ ^[1-9][0-9]*/[1-9][0-9]*$ ]] || ((part > parts)) || (($# < 2)); then
    echo "usage: scripts/test-shard.sh <part>/<parts> <cargo test arguments>, 1 <= part <= parts" >&2
    exit 2
fi
shift

listed="$(cargo test "$@" -- --list --format terse | tr -d '\r' | sed -n 's/: test$//p')"
total="$(printf '%s\n' "$listed" | grep -c . || true)"
if ((total < parts)); then
    echo "test-shard: found $total tests, fewer than the $parts parts" >&2
    exit 1
fi

names=()
while IFS= read -r name; do
    names+=("$name")
done < <(printf '%s\n' "$listed" | awk -v k="$part" -v n="$parts" 'NR % n == k % n')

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
