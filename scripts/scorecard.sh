#!/usr/bin/env bash
# Runs a track's scorecard: tracks/<track>/score.sh, n times, and writes the mean and the spread of every number.
#
#   scripts/scorecard.sh <track> [--set train|heldout|all] [--repeat <n>] [--out <dir>]
#
# score.sh is called as `score.sh --set <set>` and prints one JSON object,
# {"target": {...}, "guards": {...}, "set": "train|heldout|all"}. The scorecard is written to
# <dir>/<set>.json (default target/scorecard/<track>) and printed. A number whose name ends in `_lower` is
# better when it is lower. Compare two scorecards with scripts/scorecard-compare.py. TRACKS_DIR (default
# tracks/) is where the tracks are; scripts/test-scorecard.sh points it at a made-up one.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tracks="${TRACKS_DIR:-$root/tracks}"

usage() {
    sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//' >&2
    exit 2
}

[[ $# -ge 1 && "$1" != -* ]] || usage
track="$1"
shift
set_name=train
repeat=3
out=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --set)
            [[ $# -ge 2 ]] || usage
            set_name="$2"
            shift 2
            ;;
        --repeat)
            [[ $# -ge 2 ]] || usage
            repeat="$2"
            shift 2
            ;;
        --out)
            [[ $# -ge 2 ]] || usage
            out="$2"
            shift 2
            ;;
        *) usage ;;
    esac
done

case "$set_name" in train | heldout | all) ;; *)
    echo "scorecard: --set is train, heldout or all, not $set_name" >&2
    exit 2
    ;;
esac
[[ "$repeat" =~ ^[1-9][0-9]*$ ]] || {
    echo "scorecard: --repeat is a whole number of 1 or more, not $repeat" >&2
    exit 2
}
[[ "$track" =~ ^[a-z0-9][a-z0-9_-]*$ ]] || {
    echo "scorecard: a track's name is lowercase letters, digits, - and _, not $track" >&2
    exit 2
}
score="$tracks/$track/score.sh"
[[ -f "$score" ]] || {
    echo "scorecard: no $score" >&2
    exit 2
}
[[ -n "$out" ]] || out="$root/target/scorecard/$track"
mkdir -p "$out"

runs=()
for ((i = 1; i <= repeat; i++)); do
    raw="$out/run-$set_name-$i.json"
    bash "$score" --set "$set_name" > "$raw"
    runs+=("$raw")
done

python3 -I "$root/scripts/scorecard-aggregate.py" "$track" "$set_name" "${runs[@]}" > "$out/$set_name.json"
cat "$out/$set_name.json"
