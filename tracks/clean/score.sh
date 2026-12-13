#!/usr/bin/env bash
# The clean-sound track's scorecard (tracks/clean/README.md): each of the six plugins plays its synthetic test
# material through its own DSP (the `clean_scorecard` test of each plugin crate) and prints one line of numbers.
#
#   tracks/clean/score.sh --set train|heldout|all
#
# Everything is made up in the tests, so the three sets are the same card (the set is only repeated in the
# output) and no corpus is needed. Needs a Rust toolchain; the tests are built optimised. Prints one JSON object.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
set_name=train
if [[ "${1:-}" == --set ]]; then
    set_name="${2:?--set needs train, heldout or all}"
fi
case "$set_name" in train | heldout | all) ;; *)
    echo "clean score: --set is train, heldout or all, not $set_name" >&2
    exit 2
    ;;
esac

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$root"
for plugin in pitch_shifter drums bass pad bells amp; do
    cargo test -q -p "$plugin" --release --lib -- --ignored clean_scorecard --nocapture > "$work/$plugin.log" 2>&1 ||
        { cat "$work/$plugin.log" >&2; echo "clean score: the scorecard test of $plugin failed" >&2; exit 1; }
    # Whether these passed is read from the logs by score.py: a filter that matches no test counts as a failure there
    cargo test -p "$plugin" --release --lib -- ids::ids > "$work/$plugin.ids.log" 2>&1 || true
    cargo test -p "$plugin" --release --lib -- no_alloc > "$work/$plugin.no_alloc.log" 2>&1 || true
done

python3 -I "$here/score.py" card --set "$set_name" --work "$work"
