#!/usr/bin/env bash
# The pitch track's scorecard (tracks/pitch/README.md): the pitch shifter of this checkout on the private corpus's dry takes,
# through the driven rig, scored against the true shifted signal by scripts/pitch-bench.
#
#   CORPUS_DIR=<listen/corpus> tracks/pitch/score.sh --set train|heldout|all
#
# CORPUS_DIR holds guitar-di/ and split.json (tracks/README.md). tracks/pitch/takes.txt, when it exists, names the takes
# (file stems, one a line) the track uses; without it every take of the set is used. Prints one JSON object.
# Needs python3 with numpy, scipy and soundfile, and a Rust toolchain.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
set_name=train
if [[ "${1:-}" == --set ]]; then
    set_name="${2:?--set needs train, heldout or all}"
fi
case "$set_name" in train | heldout | all) ;; *)
    echo "pitch score: --set is train, heldout or all, not $set_name" >&2
    exit 2
    ;;
esac
[[ -n "${CORPUS_DIR:-}" && -f "${CORPUS_DIR}/split.json" ]] || {
    echo "pitch score: CORPUS_DIR must hold guitar-di/ and split.json (the private corpus is not in the repository)" >&2
    exit 2
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/takes"
while IFS= read -r take; do
    ln -s "$(realpath "$take")" "$work/takes/$(basename "$take")"
done < <(python3 -I "$here/score.py" takes "$CORPUS_DIR" "$set_name" "$here/takes.txt")

bench() { # bench <log> <semitones> <latency ms> [KEEP_TONE]
    KEEP_TONE="${4:-0}" bash "$root/scripts/pitch-bench/run.sh" "$work/takes" "$work/out-$1" "$2" "$3" here > "$work/$1.log" 2>&1 ||
        { cat "$work/$1.log" >&2; exit 1; }
}
bench t15 -4 15
bench t50 -4 50
bench keep4 -4 15 1
bench keep6 -6 15 1

cd "$root"
cargo test -q -p suite_common --release quality_report -- --ignored --nocapture > "$work/quality.log" 2>&1 ||
    { cat "$work/quality.log" >&2; exit 1; }
ids=0
no_alloc=0
cargo test -q -p pitch_shifter --release --lib -- ids::ids > /dev/null 2>&1 && ids=1
cargo test -q -p pitch_shifter --release --lib -- no_alloc > /dev/null 2>&1 && no_alloc=1

python3 -I "$here/score.py" card --set "$set_name" --t15 "$work/t15.log" --t50 "$work/t50.log" \
    --keep4 "$work/keep4.log" --keep6 "$work/keep6.log" --quality "$work/quality.log" --ids "$ids" --no-alloc "$no_alloc"
