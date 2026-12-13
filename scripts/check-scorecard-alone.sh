#!/usr/bin/env bash
# Fails a change that edits a track's scorecard (tracks/<track>/score.sh) and code outside tracks/ together: a
# scorecard change has to come alone, so a change cannot move the yardstick and the thing it measures at once.
# Code is every changed file outside tracks/ that is not a light path (scripts/light-paths.txt: markdown, the
# page, .claude/ ...).
#
#   scripts/check-scorecard-alone.sh <base> <head>    the files of `git diff --name-only <base>...<head>`
#   scripts/check-scorecard-alone.sh --files          the changed files, one per line, on stdin
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
light="${LIGHT_PATHS:-$root/scripts/light-paths.txt}"

if [[ "${1:-}" == --files ]]; then
    files="$(cat)"
elif [[ $# -eq 2 ]]; then
    files="$(git diff --name-only "$1...$2" 2> /dev/null || git diff --name-only "$1" "$2")"
else
    sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//' >&2
    exit 2
fi

scores="$(printf '%s\n' "$files" | grep -E '^tracks/[^/]+/score\.sh$' || true)"
[[ -n "$scores" ]] || exit 0
code="$(printf '%s\n' "$files" | grep -vE '^tracks/' | grep -vEf "$light" || true)"
[[ -n "$code" ]] || exit 0

echo "A scorecard change has to come alone. This change edits:" >&2
printf '%s\n' "$scores" | while read -r f; do echo "  $f"; done >&2
echo "and also code outside tracks/:" >&2
printf '%s\n' "$code" | while read -r f; do echo "  $f"; done >&2
exit 1
