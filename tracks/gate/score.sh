#!/usr/bin/env bash
# The gate track's scorecard (tracks/gate/README.md): the corpus's rhythm and solo takes played through the amp's gate and a high-gain
# amp (Thunder) at Gain 0.7 and 1.0, with the gate at its default threshold and one position either side, measured by score.py.
#
#   CORPUS_DIR=<listen/corpus> tracks/gate/score.sh --set train|heldout|all
#   GATE_TRACK_SYNTHETIC=1     tracks/gate/score.sh --set train|heldout|all     (made-up takes: plumbing only)
#
# CORPUS_DIR holds guitar-di/ and split.json (tracks/README.md). Prints one JSON object (and a table per take on stderr).
# Needs python3 with numpy and a Rust toolchain.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
set_name=train
if [[ "${1:-}" == --set ]]; then
    set_name="${2:?--set needs train, heldout or all}"
fi
case "$set_name" in train | heldout | all) ;; *)
    echo "gate score: --set is train, heldout or all, not $set_name" >&2
    exit 2
    ;;
esac
mode=corpus
if [[ -n "${GATE_TRACK_SYNTHETIC:-}" ]]; then
    mode=synthetic
elif [[ -z "${CORPUS_DIR:-}" || ! -f "${CORPUS_DIR}/split.json" ]]; then
    echo "gate score: CORPUS_DIR must hold guitar-di/ and split.json (the private corpus is not in the repository), or set GATE_TRACK_SYNTHETIC=1" >&2
    exit 2
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$root"
fail() { echo "gate score: $1" >&2; exit 1; }

# The renderer is built here, never a binary found in target/: a stale one would score the code of an earlier checkout
cargo build -q -p amp --bin amp_bench --profile optimised > "$work/build.log" 2>&1 || { cat "$work/build.log" >&2; fail "amp_bench did not build"; }
bench="$root/target/optimised/amp_bench"
[[ -x "$bench" ]] || fail "no $bench after the build"

cargo test -q -p amp --release --lib gate_cpu_report -- --ignored --nocapture > "$work/gate_cpu.log" 2>&1 ||
    { tail -n 30 "$work/gate_cpu.log" >&2; fail "gate_cpu_report failed"; }

# A filter that matches no test would pass for nothing: count what it matches first.
passes() {
    local n
    n="$(cargo test -q "$@" --list 2> /dev/null | grep -c ': test$' || true)"
    if [ "${n:-0}" -lt 1 ]; then echo 0; return; fi
    cargo test -q "$@" > /dev/null 2>&1 && echo 1 || echo 0
}
# One filter at a time, so a renamed test cannot hide behind the others that still match.
gate_tests=1
for filter in gate::tests chain::tests::test_gate chain::tests::test_the_gate; do
    [ "$(passes -p amp --release --lib -- "$filter")" = 1 ] || gate_tests=0
done
ids="$(passes -p amp --release --lib -- ids)"
no_alloc="$(passes -p amp --release --lib -- no_alloc)"

python3 -I "$here/score.py" card --set "$set_name" --mode "$mode" ${CORPUS_DIR:+--corpus "$CORPUS_DIR"} --bench "$bench" --work "$work" \
    --cpu "$work/gate_cpu.log" --ok "gate_tests_ok=$gate_tests" "ids_ok=$ids" "no_alloc_ok=$no_alloc"
