#!/usr/bin/env bash
# Regenerates every editor snapshot of the named plugins in one unfiltered run (issue 682). A test-name filter
# such as `looks_as_it_did` misses the pictures other tests draw (19 of them in the amp), so none can be passed.
# Look at the changed images afterwards (crates/suite_common/src/ui/STYLE.md); this script accepts, it does not judge.
#
#   scripts/update-snapshots.sh [plugin...]      no argument: every plugin that has snapshots
set -uo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 1
ci="${CI_YML:-$root/.github/workflows/ci.yml}"

usage() {
    echo "usage: scripts/update-snapshots.sh [plugin...]" >&2
    echo "snapshots are regenerated whole: a plugin's package name only, never a test name, '--' or a filter" >&2
}

# A plugin has snapshots when it has a tests/snapshots folder or its code draws through suite_common's snapshot module
plugins() {
    local dir name
    for dir in plugins/*/; do
        name="$(basename "$dir")"
        if [[ -d "$dir/tests/snapshots" ]] || grep -rqs 'ui::snapshot\|snapshot::' "$dir/src"; then
            echo "$name"
        fi
    done
}

# The toolchain of the test jobs, read from ci.yml as check.sh's test_toolchain does: `+1.100`, or a notice
test_toolchain() {
    local version
    version="$(grep -o 'rust-toolchain@[0-9][0-9.]*' "$ci" | head -1 | cut -d@ -f2)"
    if [[ -n "$version" ]] && rustup run "$version" rustc --version > /dev/null 2>&1; then
        echo "+$version"
    else
        echo "Rust $version, which CI tests with, is not installed (rustup toolchain install $version);" \
            "the tests run on the default toolchain, which may crash where CI's does not" >&2
    fi
}

if [[ "$(uname -s)" != Linux && -z "${UPDATE_SNAPSHOTS_ANY_OS:-}" ]]; then
    echo "the snapshot tests are only built on Linux (crates/suite_common/src/ui/STYLE.md)" >&2
    exit 1
fi

known="$(plugins)"
targets=()
for arg in "$@"; do
    if ! grep -qxF -- "$arg" <<< "$known"; then
        echo "not a plugin with snapshots: $arg" >&2
        usage
        exit 2
    fi
    targets+=("$arg")
done
if [[ ${#targets[@]} -eq 0 ]]; then
    while IFS= read -r name; do
        [[ -n "$name" ]] && targets+=("$name")
    done <<< "$known"
fi

tc="$(test_toolchain)"
rc=0
for name in "${targets[@]}"; do
    echo "== UPDATE_SNAPSHOTS=1 cargo $tc test -p $name --lib --locked"
    # $tc is `+1.100` or empty, so it stays unquoted
    # shellcheck disable=SC2086
    UPDATE_SNAPSHOTS=1 cargo $tc test -p "$name" --lib --locked || rc=1
done
for name in "${targets[@]}"; do
    echo "== git status --short plugins/$name/tests/snapshots"
    git status --short "plugins/$name/tests/snapshots"
done
echo "SNAPSHOTS DONE rc=$rc"
exit "$rc"
