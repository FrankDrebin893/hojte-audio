#!/usr/bin/env bash
# Runs every track's scorecard tests, `python3 -I tracks/<track>/test-score.py`, names each track it ran and exits 1
# if any fails. The tracks are found by a glob, so a new track is picked up with no edit here.
#
# A track whose Python files import, at their top, one of the packages in `optional` that cannot be imported (not
# installed, or installed but raising on import, as apt's scipy does against /usr/local's numpy in a cloud session)
# is skipped with a line, `skipped natural: missing scipy soundfile`: not a pass, not a failure. Whether a package
# can be imported is found by importing it, not by whether it is present. Where CI is set it fails instead: ci.yml
# installs them before this step, so a skip there would hide a test that did not run.
#
#   scripts/test-tracks.sh           run them all
#   scripts/test-tracks.sh --skips   only print the tests that would be skipped here, one per line (check.sh names
#                                    them on its last line)
#
# TRACKS_DIR (default tracks/) is where the tracks are, as for scripts/scorecard.sh.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tracks="${TRACKS_DIR:-$root/tracks}"
mode=run
[[ "${1:-}" == --skips ]] && mode=skips
# The packages beyond the standard library a track's tests may need: the ones ci.yml installs before this step
optional=(numpy scipy soundfile)

# The packages of `optional` that the Python files of a track ($1) import at their top and that cannot be imported
# (each is imported, with the track's folder first on the path, as its test-score.py sees it), space-separated.
# Fails when a file does not parse
missing() {
    python3 -I -B -c '
import ast, importlib, pathlib, sys
sys.path.insert(0, sys.argv[1])
names = set()
for f in sorted(pathlib.Path(sys.argv[1]).glob("*.py")):
    for node in ast.parse(f.read_text(), str(f)).body:
        if isinstance(node, ast.Import):
            names.update(a.name.split(".")[0] for a in node.names)
        elif isinstance(node, ast.ImportFrom) and node.module and node.level == 0:
            names.add(node.module.split(".")[0])
def broken(m):
    try:
        importlib.import_module(m)
    except Exception:
        return True
    return False
print(" ".join(m for m in sys.argv[2:] if m in names and broken(m)))
' "$1" "${optional[@]}"
}

shopt -s nullglob
tests=("$tracks"/*/test-score.py)
if ((${#tests[@]} == 0)); then
    echo "scripts/test-tracks.sh: no */test-score.py under $tracks" >&2
    exit 1
fi

log="$(mktemp)"
trap 'rm -f "$log"' EXIT
ran=0
failed=()
for t in "${tests[@]}"; do
    name="$(basename "$(dirname "$t")")"
    if ! miss="$(missing "$(dirname "$t")" 2> "$log")"; then
        [[ "$mode" == skips ]] && continue
        echo "FAILED $name: its Python files do not parse"
        cat "$log"
        failed+=("$name")
        continue
    fi
    if [[ -n "$miss" ]]; then
        if [[ -n "${CI:-}" ]]; then
            [[ "$mode" == skips ]] && continue
            echo "FAILED $name: missing $miss, which ci.yml installs before this step"
            failed+=("$name")
        elif [[ "$mode" == skips ]]; then
            echo "tracks/$name/test-score.py"
        else
            echo "skipped $name: missing $miss"
        fi
        continue
    fi
    [[ "$mode" == skips ]] && continue
    if python3 -I -B "$t" > "$log" 2>&1; then
        echo "passed $name"
        ran=$((ran + 1))
    else
        echo "FAILED $name: python3 -I $t"
        tail -n 40 "$log"
        failed+=("$name")
    fi
done
[[ "$mode" == skips ]] && exit 0

if ((${#failed[@]})); then
    echo "scripts/test-tracks.sh: ${#failed[@]} failed: ${failed[*]}" >&2
    exit 1
fi
echo "scripts/test-tracks.sh: $ran passed"
