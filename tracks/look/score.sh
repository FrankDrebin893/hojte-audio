#!/usr/bin/env bash
# The look track's scorecard (tracks/look/README.md): every editor drawn off screen, in its states, and the measurable faults of
# each picture counted (overlapping controls, clipped text, faint text, small hit targets: crates/suite_common/src/ui/audit.rs).
#
#   tracks/look/score.sh --set train|heldout|all
#
# Prints one JSON object. Linux only (the pictures are drawn with Mesa's software Vulkan driver, package mesa-vulkan-drivers).
# Needs python3 and a Rust toolchain. A run draws about forty windows, a minute or two once built.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
set_name=train
if [[ "${1:-}" == --set ]]; then
    set_name="${2:?--set needs train, heldout or all}"
fi
case "$set_name" in train | heldout | all) ;; *)
    echo "look score: --set is train, heldout or all, not $set_name" >&2
    exit 2
    ;;
esac
[[ "$(uname -s)" == Linux ]] || {
    echo "look score: the editors are drawn on Linux only" >&2
    exit 2
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$root"

plugins=(amp bass bells drums pad pitch_shifter)
logs=()
for plugin in "${plugins[@]}"; do
    # Each plugin draws all its states, whatever the set: score.py picks the states of the set
    cargo test -q -p "$plugin" --lib audit_report -- --ignored --nocapture --test-threads=1 > "$work/$plugin.log" 2>&1 ||
        { cat "$work/$plugin.log" >&2; echo "look score: the audit of $plugin failed" >&2; exit 1; }
    logs+=(--log "$work/$plugin.log")
done

# Guards: the editors' snapshot tests and the ids tests of every plugin pass, and at least one test ran
passes() { # passes <plugin> <filter>
    cargo test -q -p "$1" --lib -- "$2" 2> /dev/null | grep -Eq 'test result: ok\. [1-9][0-9]* passed'
}
ids=1
snapshots=1
for plugin in "${plugins[@]}"; do
    passes "$plugin" ids::ids || ids=0
    passes "$plugin" editor:: || snapshots=0
done

python3 -I "$here/score.py" card --set "$set_name" "${logs[@]}" --ids "$ids" --snapshots "$snapshots"
