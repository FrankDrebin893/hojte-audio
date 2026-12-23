#!/usr/bin/env bash
# One part of the workspace's tests, as .github/workflows/test-parts.yml splits them over machines:
#
#   scripts/test-part.sh [--no-run] <part>
#
#   amp <k>/<n>            one n-th of the amp's unit tests, by far the longest (scripts/test-shard.sh)
#   amp-optimised <k>/<n>  the same on the `optimised` profile. The clippers' two-at-a-time path is only compiled in
#                          optimised x86-64 builds. The profile is `release` without the link-time optimisation,
#                          which no test is about (root Cargo.toml)
#   rest                   what else the amp has (its programs, tests/, its doc tests), and the bass, both ways: its
#                          cost bound only means something optimised
#   others                 every other crate of the workspace
#
# All of `amp`, all of `amp-optimised`, `rest` and `others` are `cargo test --workspace` and
# `cargo test -p amp -p bass --profile optimised`, the two steps scripts/check.sh runs whole. With --no-run it only
# builds, so CI shows what the build takes and what the tests take.
set -euo pipefail

no_run=()
if [[ "${1:-}" == --no-run ]]; then
    no_run=(--no-run)
    shift
fi
part="${1:?usage: scripts/test-part.sh [--no-run] <part>}"

# ${no_run[@]+...}: an empty array is an error under `set -u` in the Bash 3.2 of macOS
run() {
    echo "== cargo test $*"
    cargo test --locked ${no_run[@]+"${no_run[@]}"} "$@"
}
unit_tests() {
    if ((${#no_run[@]})); then
        run "$@"
    else
        "$(dirname "$0")/test-shard.sh" "${part##* }" --locked "$@"
    fi
}
# Everything of a crate but its unit tests. Cargo builds doc tests only as it runs them
beside_the_unit_tests() {
    run "$@" --bins --test '*'
    ((${#no_run[@]})) || run "$@" --doc
}

case "$part" in
    "amp "*) unit_tests -p amp --lib ;;
    "amp-optimised "*) unit_tests -p amp --lib --profile optimised ;;
    rest)
        beside_the_unit_tests -p amp
        run -p bass
        beside_the_unit_tests -p amp --profile optimised
        run -p bass --profile optimised
        ;;
    others) run --workspace --exclude amp --exclude bass ;;
    *)
        echo "test-part: no part called '$part'" >&2
        exit 2
        ;;
esac
