#!/usr/bin/env bash
# The natural track's scorecard (tracks/natural/README.md): the bass and the drums rendered on synthetic lines and grooves
# (tracks/natural/scores/, made for this track, no private corpus) and measured for repetition, string physics, the drive's
# low share and the re-pluck.
#
#   tracks/natural/score.sh --set train|heldout|all
#
# Prints one JSON object. Needs python3 with numpy, scipy and soundfile, and a Rust toolchain.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
set_name=train
if [[ "${1:-}" == --set ]]; then
    set_name="${2:?--set needs train, heldout or all}"
fi
case "$set_name" in
    train) sets=(train); kits=(rock metal) ;;
    heldout) sets=(heldout); kits=(jazz groove) ;;
    all) sets=(train heldout); kits=(rock metal jazz groove) ;;
    *)
        echo "natural score: --set is train, heldout or all, not $set_name" >&2
        exit 2
        ;;
esac

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$root"
fail() { echo "natural score: $1" >&2; exit 1; }

render() { # render <score file> <wav>
    BASS_SCORE="$1" BASS_OUT="$2" cargo test -q -p bass --release render_score -- --ignored > "$work/render.log" 2>&1 ||
        { cat "$work/render.log" >&2; fail "render_score failed on $1"; }
    [[ -s "$2" ]] || fail "render_score wrote nothing for $1"
}

bass_json=()
string_json=()
for set in "${sets[@]}"; do
    for score in "$here"/scores/"$set"-*.txt; do
        name="$(basename "$score" .txt)"
        render "$score" "$work/$name.wav"
        if [[ "$name" == *-strings ]]; then
            python3 -I "$here/score.py" strings "$score" "$work/$name.wav" > "$work/$name.json"
            string_json+=("$work/$name.json")
        else
            clean=""
            if grep -q '^voice metal' "$score"; then # the same line without the drive, for the share of what the drive added
                sed 's/^drive .*/drive 0/' "$score" > "$work/$name-clean.txt"
                render "$work/$name-clean.txt" "$work/$name-clean.wav"
                clean="$work/$name-clean.wav"
            fi
            python3 -I "$here/score.py" bass "$score" "$work/$name.wav" $clean > "$work/$name.json"
            bass_json+=("$work/$name.json")
        fi
    done
done

DRUMS_LISTEN_DIR="$work" cargo test -q -p drums --release render_human_wavs -- --ignored > "$work/drums.log" 2>&1 ||
    { cat "$work/drums.log" >&2; fail "render_human_wavs failed"; }
drum_args=()
for kit in "${kits[@]}"; do
    for human in 0 100; do
        wav="$work/drums_${kit}_rock_beat_human${human}.wav"
        [[ -s "$wav" ]] || fail "no render $wav"
        python3 -I "$here/score.py" drums "$wav" > "$work/drums-$kit-human$human.json"
        drum_args+=("$kit-human$human=$work/drums-$kit-human$human.json")
    done
done

# Guards: the reports run, their cost lines, and the ids and no_alloc tests of both plugins
cargo test -q -p bass --release bass_report -- --ignored --nocapture > "$work/bass_report.log" 2>&1 ||
    { cat "$work/bass_report.log" >&2; fail "bass_report failed"; }
cargo test -q -p drums --release kit_report -- --ignored --nocapture > "$work/kit_report.log" 2>&1 ||
    { cat "$work/kit_report.log" >&2; fail "kit_report failed"; }
cost() { # cost <log> <pattern>: the "% of a core" figure of the line that matches
    local v
    v="$(grep -E "$2" "$1" | head -1 | sed -E 's/.*\(([0-9.]+) % of a core\).*/\1/')"
    [[ "$v" =~ ^[0-9.]+$ ]] || fail "no cost line '$2' in $1"
    echo "$v"
}
bass_cost="$(cost "$work/bass_report.log" 'One note at 48 kHz')"
drum_cost="$(cost "$work/kit_report.log" 'Every cymbal ringing')"
passes() { cargo test -q "$@" > /dev/null 2>&1 && echo 1 || echo 0; }
bass_ids="$(passes -p bass --release --lib -- ids)"
bass_alloc="$(passes -p bass --release --lib -- no_alloc)"
drums_ids="$(passes -p drums --release --lib -- ids)"
drums_alloc="$(passes -p drums --release --lib -- no_alloc)"

python3 -I "$here/score.py" card --set "$set_name" --bass "${bass_json[@]}" --strings "${string_json[@]}" --drums "${drum_args[@]}" \
    --cost "bass_cpu_pct_lower=$bass_cost" "drums_cymbals_cpu_pct_lower=$drum_cost" \
    --ok "bass_ids_ok=$bass_ids" "bass_no_alloc_ok=$bass_alloc" "drums_ids_ok=$drums_ids" "drums_no_alloc_ok=$drums_alloc" \
         "bass_report_ok=1" "drums_report_ok=1"
