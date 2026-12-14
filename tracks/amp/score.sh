#!/usr/bin/env bash
# The amp track's scorecard (tracks/amp/README.md): every amp of the suite rendered by amp_bench (profile optimised) on dry takes and
# scored against a reference tone with tools/amp_opt/loss.py, per group (clean, crunch, metal), plus the guards.
#
#   CORPUS_DIR=<listen/corpus> tracks/amp/score.sh --set train|heldout|all
#   AMP_TRACK_SYNTHETIC=1      tracks/amp/score.sh --set train|heldout|all     (made-up takes and references: plumbing only)
#
# CORPUS_DIR holds guitar-di/, amp-ref/ and split.json (tracks/README.md); bench/di and bench/ref (gitignored) hold the takes of
# bench/cases. Prints one JSON object. Needs python3 with numpy and a Rust toolchain.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
set_name=train
if [[ "${1:-}" == --set ]]; then
    set_name="${2:?--set needs train, heldout or all}"
fi
case "$set_name" in train | heldout | all) ;; *)
    echo "amp score: --set is train, heldout or all, not $set_name" >&2
    exit 2
    ;;
esac
mode=corpus
if [[ -n "${AMP_TRACK_SYNTHETIC:-}" ]]; then
    mode=synthetic
elif [[ -z "${CORPUS_DIR:-}" || ! -f "${CORPUS_DIR}/split.json" ]]; then
    echo "amp score: CORPUS_DIR must hold amp-ref/, guitar-di/ and split.json (the private corpus is not in the repository), or set AMP_TRACK_SYNTHETIC=1" >&2
    exit 2
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$root"
fail() { echo "amp score: $1" >&2; exit 1; }

# The renderer is built here, never a binary found in target/: a stale one would score the code of an earlier checkout
cargo build -q -p amp --bin amp_bench --profile optimised > "$work/build.log" 2>&1 || { cat "$work/build.log" >&2; fail "amp_bench did not build"; }
bench="$root/target/optimised/amp_bench"
[[ -x "$bench" ]] || fail "no $bench after the build"

cargo test -q -p amp --release amp_report -- --ignored --nocapture > "$work/amp_report.log" 2>&1 ||
    { tail -n 30 "$work/amp_report.log" >&2; fail "amp_report failed"; }

# A filter that matches no test would pass for nothing: count what it matches first.
passes() {
    local n
    n="$(cargo test -q "$@" --list 2> /dev/null | grep -c ': test$' || true)"
    if [ "${n:-0}" -lt 1 ]; then echo 0; return; fi
    cargo test -q "$@" > /dev/null 2>&1 && echo 1 || echo 0
}
ids="$(passes -p amp --release --lib -- ids)"
no_alloc="$(passes -p amp --release --lib -- no_alloc)"
user_cab="$(passes -p amp --release --lib -- user_cab::tests::test_every_response_comes_out_at_the_level_of_the_built_in_ones)"
guard=0
python3 -I tools/amp_opt/optimize.py guard > "$work/guard.log" 2>&1 && guard=1

python3 -I "$here/score.py" card --set "$set_name" --mode "$mode" ${CORPUS_DIR:+--corpus "$CORPUS_DIR"} --bench "$bench" --work "$work" \
    --spectrum "$here/spectrum.txt" "$work/amp_report.log" --cpu "$work/amp_report.log" \
    --ok "ids_ok=$ids" "no_alloc_ok=$no_alloc" "user_cab_level_ok=$user_cab" "guard_tests_ok=$guard"
