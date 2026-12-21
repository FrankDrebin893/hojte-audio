#!/usr/bin/env bash
# Tests scripts/update-snapshots.sh (issue 682) with a stub cargo: one unfiltered call per plugin, no argument means every
# plugin with snapshots, a test name or `--` is refused before cargo runs, and a failing plugin does not stop the next.
#
#   scripts/test-update-snapshots.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if command -v shellcheck > /dev/null; then
    shellcheck "$root/scripts/update-snapshots.sh" "$root/scripts/test-update-snapshots.sh"
else
    echo "shellcheck is not installed: skipped (CI runs it)"
fi

# A scratch tree: two plugins with a snapshots folder, one that draws through the snapshot module, one with neither
scratch="$tmp/tree"
mkdir -p "$scratch/scripts" "$scratch/.github/workflows" "$scratch/stub"
cp "$root/scripts/update-snapshots.sh" "$scratch/scripts/"
mkdir -p "$scratch/plugins/aaa/tests/snapshots" "$scratch/plugins/bbb/tests/snapshots" \
    "$scratch/plugins/ccc/src" "$scratch/plugins/ddd/src"
echo 'use suite_common::ui::snapshot;' > "$scratch/plugins/ccc/src/lib.rs"
echo 'fn main() {}' > "$scratch/plugins/ddd/src/lib.rs"
echo '      - uses: dtolnay/rust-toolchain@9.99' > "$scratch/.github/workflows/ci.yml"
git -C "$scratch" init -q

# The stub records its arguments and UPDATE_SNAPSHOTS; it fails for the package named in FAIL_PKG
cat > "$scratch/stub/cargo" << 'STUB'
#!/usr/bin/env bash
echo "$UPDATE_SNAPSHOTS $*" >> "$STUB_LOG"
[[ "$*" == *"-p ${FAIL_PKG:-none} "* ]] && exit 101
exit 0
STUB
cat > "$scratch/stub/rustup" << 'STUB'
#!/usr/bin/env bash
exit 1
STUB
chmod +x "$scratch/stub/cargo" "$scratch/stub/rustup"

run() {
    : > "$tmp/log"
    STUB_LOG="$tmp/log" PATH="$scratch/stub:$PATH" UPDATE_SNAPSHOTS_ANY_OS=1 \
        bash "$scratch/scripts/update-snapshots.sh" "$@" > "$tmp/out" 2> "$tmp/err"
}

run aaa || fail "one plugin failed"
[[ "$(cat "$tmp/log")" == "1 test -p aaa --lib --locked" ]] || fail "one call per plugin, unfiltered: $(cat "$tmp/log")"
grep -q 'SNAPSHOTS DONE rc=0' "$tmp/out" || fail "last line missing"

run || fail "no argument failed"
[[ "$(wc -l < "$tmp/log")" -eq 3 ]] || fail "no argument must run aaa, bbb and ccc only: $(cat "$tmp/log")"
grep -q -- '-p ccc ' "$tmp/log" || fail "a plugin that draws through the snapshot module is skipped"
grep -q -- '-p ddd ' "$tmp/log" && fail "a plugin without snapshots was run"

for bad in "aaa looks_as_it_did" "aaa -- editor" "nosuch" "looks_as_it_did"; do
    rc=0
    # shellcheck disable=SC2086
    run $bad || rc=$?
    [[ "$rc" -eq 2 ]] || fail "'$bad' exits $rc, wanted 2"
    [[ ! -s "$tmp/log" ]] || fail "'$bad' called cargo"
    grep -q 'regenerated whole' "$tmp/err" || fail "'$bad' gave no usage line"
done

rc=0
FAIL_PKG=aaa run aaa bbb || rc=$?
[[ "$rc" -eq 1 ]] || fail "a failing package exits $rc, wanted 1"
[[ "$(wc -l < "$tmp/log")" -eq 2 ]] || fail "a failure stopped the next package: $(cat "$tmp/log")"
grep -q 'SNAPSHOTS DONE rc=1' "$tmp/out" || fail "last line must say rc=1"

echo "scripts/test-update-snapshots.sh: all good"
