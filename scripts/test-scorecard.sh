#!/usr/bin/env bash
# Tests the improvement loop's harness (scripts/scorecard.sh, scorecard-compare.py, check-scorecard-alone.sh) on a
# made-up track whose score.sh prints fixed or noisy numbers, and the CI rule on a scratch git repo.
#
#   scripts/test-scorecard.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

if command -v shellcheck > /dev/null; then
    shellcheck "$root/scripts/scorecard.sh" "$root/scripts/check-scorecard-alone.sh" "$root/scripts/test-scorecard.sh" \
        "$root/scripts/test-tracks.sh"
else
    echo "shellcheck is not installed: skipped (CI runs it)"
fi

export TRACKS_DIR="$tmp/tracks"
mkdir -p "$TRACKS_DIR/fake"
# SCORE_FILE holds the numbers; a line per run, taken in turn (the counter is SCORE_COUNT_FILE)
cat > "$TRACKS_DIR/fake/score.sh" << 'EOF'
#!/usr/bin/env bash
set=train
[[ "${1:-}" == --set ]] && set="$2"
n=$(($(cat "$SCORE_COUNT_FILE" 2> /dev/null || echo 0) + 1))
echo "$n" > "$SCORE_COUNT_FILE"
IFS=' ' read -r q c < <(sed -n "$(((n - 1) % $(wc -l < "$SCORE_FILE") + 1))p" "$SCORE_FILE")
echo "{\"target\": {\"quality\": $q}, \"guards\": {\"cpu_lower\": $c}, \"set\": \"$set\"}"
EOF
export SCORE_FILE="$tmp/numbers" SCORE_COUNT_FILE="$tmp/count"

card() { # card <name> <lines of "quality cpu"> ...: a scorecard of 3 runs
    local name="$1"
    shift
    printf '%s\n' "$@" > "$SCORE_FILE"
    rm -f "$SCORE_COUNT_FILE"
    bash "$root/scripts/scorecard.sh" fake --repeat "$#" --out "$tmp/out-$name" > /dev/null
}
field() { python3 -I -c 'import json,sys; d=json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' "$1" "$2"; }
compare() { python3 -I "$root/scripts/scorecard-compare.py" "$tmp/out-$1/train.json" "$tmp/out-$2/train.json"; }
verdict() { compare "$1" "$2" | tail -n 1; }

# The mean and the spread of every number
card base "10 5" "10 5" "10 5"
[[ "$(field "$tmp/out-base/train.json" 'd["target"]["quality"]["mean"] == 10.0')" == True ]] || fail "mean of fixed numbers"
[[ "$(field "$tmp/out-base/train.json" 'd["target"]["quality"]["spread"] == 0.0')" == True ]] || fail "spread of fixed numbers"
[[ "$(field "$tmp/out-base/train.json" 'd["repeat"] == 3')" == True ]] || fail "repeat"
card noisy "9 5" "10 5" "11 5"
[[ "$(field "$tmp/out-noisy/train.json" 'd["target"]["quality"]["mean"] == 10.0')" == True ]] || fail "mean of noisy numbers"
[[ "$(field "$tmp/out-noisy/train.json" 'd["target"]["quality"]["spread"] == 2.0')" == True ]] || fail "spread of noisy numbers"

# The verdicts
card same "10 5" "10 5" "10 5"
[[ "$(verdict base same)" == "no change" ]] || fail "same code is not 'no change'"
card up "12 5" "12 5" "12 5"
[[ "$(verdict base up)" == better ]] || fail "a clear rise is not 'better'"
card down "8 5" "8 5" "8 5"
[[ "$(verdict base down)" == "worse: quality" ]] || fail "a clear fall is not 'worse'"
# A move inside twice the spread (noisy: spread 2, so 4) is noise
card small "13 5" "13 5" "13 5"
[[ "$(verdict noisy small)" == "no change" ]] || fail "a move inside the noise counted"
card big "15 5" "15 5" "15 5"
[[ "$(verdict noisy big)" == better ]] || fail "a move past the noise did not count"
# A guard that gets worse (cpu_lower goes up) breaks, and the exit code says so; one that improves does not
card slow "12 6" "12 6" "12 6"
[[ "$(verdict base slow)" == "guard broken: cpu_lower" ]] || fail "a worse guard did not break"
if compare base slow > /dev/null; then fail "a broken guard exits 0"; fi
card fast "12 4" "12 4" "12 4"
[[ "$(verdict base fast)" == better ]] || fail "a better guard was not 'better'"
compare base fast > /dev/null || fail "an improved guard exits non-zero"
compare base up > /dev/null || fail "a better run exits non-zero"

# A plain score.sh object (a baseline.json) compares too, and sets that differ are refused
echo '{"target": {"quality": 10}, "guards": {"cpu_lower": 5}, "set": "train"}' > "$tmp/baseline.json"
[[ "$(python3 -I "$root/scripts/scorecard-compare.py" "$tmp/baseline.json" "$tmp/out-up/train.json" | tail -n 1)" == better ]] || fail "baseline.json"
bash "$root/scripts/scorecard.sh" fake --set heldout --repeat 1 --out "$tmp/out-held" > /dev/null
python3 -I "$root/scripts/scorecard-compare.py" "$tmp/out-base/train.json" "$tmp/out-held/heldout.json" > /dev/null 2>&1 && fail "two sets were compared"
bash "$root/scripts/scorecard.sh" nosuch > /dev/null 2>&1 && fail "a missing track ran"
bash "$root/scripts/scorecard.sh" fake --repeat 0 > /dev/null 2>&1 && fail "repeat 0 ran"

# The CI rule: a scorecard change comes alone
alone() { printf '%s\n' "$@" | bash "$root/scripts/check-scorecard-alone.sh" --files > /dev/null 2>&1; }
alone tracks/amp/score.sh tracks/amp/baseline.json tracks/amp/README.md || fail "a scorecard with its own files was refused"
alone tracks/amp/score.sh CHANGELOG.md site/index.html || fail "a scorecard with markdown and the page was refused"
alone plugins/amp/src/lib.rs scripts/check.sh || fail "code without a scorecard was refused"
alone tracks/amp/README.md plugins/amp/src/lib.rs || fail "a track's README with code was refused"
alone tracks/amp/score.sh plugins/amp/src/lib.rs && fail "a scorecard and code were allowed"
alone tracks/amp/score.sh scripts/scorecard.sh && fail "a scorecard and a script were allowed"
alone tracks/amp/score.py plugins/amp/src/lib.rs && fail "a score.py and code were allowed"
alone tracks/amp/test-score.py plugins/amp/src/lib.rs && fail "a test-score.py and code were allowed"
alone tracks/amp/score.py tracks/amp/test-score.py tracks/amp/baseline.json tracks/amp/README.md \
    || fail "a score.py and test-score.py with their own files were refused"
alone tracks/amp/score.py CHANGELOG.md || fail "a score.py with markdown was refused"
alone tracks/amp/baseline.json plugins/amp/src/lib.rs || fail "a track's baseline with code was refused"

# The same on a real diff
repo="$tmp/repo"
mkdir -p "$repo/tracks/amp" "$repo/src"
git -C "$repo" init -q -b main
git -C "$repo" config user.email t@example.com
git -C "$repo" config user.name t
git -C "$repo" config commit.gpgsign false
echo a > "$repo/tracks/amp/score.sh"
echo a > "$repo/src/lib.rs"
git -C "$repo" add -A
git -C "$repo" commit -q -m base
base="$(git -C "$repo" rev-parse HEAD)"
echo b > "$repo/tracks/amp/score.sh"
git -C "$repo" commit -qam score
(cd "$repo" && bash "$root/scripts/check-scorecard-alone.sh" "$base" HEAD) || fail "a diff of a scorecard alone was refused"
echo b > "$repo/src/lib.rs"
git -C "$repo" commit -qam code
if (cd "$repo" && bash "$root/scripts/check-scorecard-alone.sh" "$base" HEAD > /dev/null 2>&1); then fail "a diff of both was allowed"; fi
# A score.py and code on a real diff, with no score.sh in it
echo a > "$repo/tracks/amp/score.py"
git -C "$repo" add -A
git -C "$repo" commit -q -m py
base="$(git -C "$repo" rev-parse HEAD)"
echo b > "$repo/tracks/amp/score.py"
echo c > "$repo/src/lib.rs"
git -C "$repo" commit -qam "py and code"
if (cd "$repo" && bash "$root/scripts/check-scorecard-alone.sh" "$base" HEAD > /dev/null 2>&1); then
    fail "a diff of a score.py and code was allowed"
fi

# scripts/test-tracks.sh on made-up tracks: a passing one, a new one picked up by the glob, a failing one, and one
# that needs a package that is not installed and one whose package is present but raises on import (both skipped
# here, a failure where CI is set)
tt="$tmp/tt"
mkdir -p "$tt/good" "$tt/new"
echo 'print("ok")' > "$tt/good/test-score.py"
cp "$tt/good/test-score.py" "$tt/new/test-score.py"
tracks_out() { TRACKS_DIR="$tt" CI="" bash "$root/scripts/test-tracks.sh" 2>&1; }
out="$(tracks_out)" || fail "test-tracks.sh failed on passing tracks: $out"
grep -qx "passed good" <<< "$out" || fail "test-tracks.sh did not name the passing track: $out"
grep -qx "passed new" <<< "$out" || fail "test-tracks.sh did not pick up the new track: $out"
mkdir -p "$tt/needs"
printf 'import json\nimport hojt_no_such_package_654\n' > "$tt/needs/score.py"
echo 'import score' > "$tt/needs/test-score.py"
(
    # Make the made-up package one of the optional ones on a copy of the script, so the skip path runs anywhere
    sed 's/^optional=(numpy scipy soundfile)$/optional=(hojt_no_such_package_654 hojt_broken_654)/' \
        "$root/scripts/test-tracks.sh" > "$tmp/test-tracks.sh"
    grep -q '^optional=(hojt_no_such_package_654 hojt_broken_654)$' "$tmp/test-tracks.sh" \
        || fail "the optional list of test-tracks.sh moved"
    out="$(TRACKS_DIR="$tt" CI="" bash "$tmp/test-tracks.sh" 2>&1)" || fail "a missing optional package failed outside CI: $out"
    grep -qx "skipped needs: missing hojt_no_such_package_654" <<< "$out" || fail "the skip was not named: $out"
    [[ "$(TRACKS_DIR="$tt" CI="" bash "$tmp/test-tracks.sh" --skips)" == "tracks/needs/test-score.py" ]] || fail "--skips"
    if TRACKS_DIR="$tt" CI=true bash "$tmp/test-tracks.sh" > /dev/null 2>&1; then fail "a missing package passed in CI"; fi
    # A package that is present (a folder next to the track's files, so it is found) but raises on import
    rm -rf "$tt/needs"
    mkdir -p "$tt/broken/hojt_broken_654"
    echo 'raise ImportError("built against another numpy")' > "$tt/broken/hojt_broken_654/__init__.py"
    printf 'import hojt_broken_654\n' > "$tt/broken/score.py"
    echo 'import score' > "$tt/broken/test-score.py"
    out="$(TRACKS_DIR="$tt" CI="" bash "$tmp/test-tracks.sh" 2>&1)" || fail "a package that raises on import failed outside CI: $out"
    grep -qx "skipped broken: missing hojt_broken_654" <<< "$out" || fail "the skip of a broken package was not named: $out"
    [[ "$(TRACKS_DIR="$tt" CI="" bash "$tmp/test-tracks.sh" --skips)" == "tracks/broken/test-score.py" ]] || fail "--skips broken"
    if TRACKS_DIR="$tt" CI=true bash "$tmp/test-tracks.sh" > /dev/null 2>&1; then fail "a broken package passed in CI"; fi
)
rm -rf "$tt/needs" "$tt/broken"
mkdir -p "$tt/bad"
echo 'raise SystemExit(1)' > "$tt/bad/test-score.py"
if out="$(tracks_out)"; then fail "a failing track passed: $out"; fi
grep -q "FAILED bad" <<< "$out" || fail "the failing track was not named: $out"

echo "scripts/test-scorecard.sh: all good"
