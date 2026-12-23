#!/usr/bin/env bash
# The site track's scorecard (tracks/site/README.md): every page of site/ run through Lighthouse on a phone (390 px wide) and a
# desktop (1440 px wide), served the way GitHub Pages serves it (tracks/site/serve.py), each run three times (SITE_RUNS), the median of the runs kept, and the pages averaged.
#
#   tracks/site/score.sh --set train|heldout|all
#
# Prints one JSON object. Needs python3, Node with npx (Lighthouse is fetched by npx, pinned below) and Chromium: CHROME_PATH, or the
# one in /opt/pw-browsers, or google-chrome / chromium on the PATH. LIGHTHOUSE overrides the command; SITE_REPORTS_DIR keeps the reports.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
set_name=train
if [[ "${1:-}" == --set ]]; then
    set_name="${2:?--set needs train, heldout or all}"
fi
home_pages=(index.html dsp/index.html piano/index.html resources/index.html)
sub_pages=(resources/chord-progressions/index.html resources/guitar-chords/index.html resources/piano-chords/index.html resources/strumming-trainer/index.html)
case "$set_name" in
    train) pages=("${home_pages[@]}") ;;
    heldout) pages=("${sub_pages[@]}") ;;
    all) pages=("${home_pages[@]}" "${sub_pages[@]}") ;;
    *)
        echo "site score: --set is train, heldout or all, not $set_name" >&2
        exit 2
        ;;
esac

fail() { echo "site score: $1" >&2; exit 1; }

# Every page of site/ is in one of the two sets, so a new page cannot go unscored
listed="$(printf '%s\n' "${home_pages[@]}" "${sub_pages[@]}" | sort)"
found="$(cd "$root/site" && find . -name index.html | sed 's|^\./||' | sort)"
[[ "$listed" == "$found" ]] || fail "the pages in score.sh are not the pages of site/ (add the new page to a set):
$(diff <(echo "$listed") <(echo "$found") || true)"

if [[ -z "${CHROME_PATH:-}" ]]; then
    for c in /opt/pw-browsers/chromium-*/chrome-linux64/chrome "$(command -v google-chrome || true)" "$(command -v chromium || true)"; do
        [[ -x "$c" ]] && { CHROME_PATH="$c"; break; }
    done
fi
[[ -x "${CHROME_PATH:-}" ]] || fail "no Chromium: set CHROME_PATH"
export CHROME_PATH
if [[ -n "${LIGHTHOUSE:-}" ]]; then
    read -r -a lh <<< "$LIGHTHOUSE"
else
    lh=(npx --yes lighthouse@13.8.0)
fi

work="$(mktemp -d)"
server=""
trap '[[ -n "$server" ]] && kill "$server" 2> /dev/null; rm -rf "$work"' EXIT

python3 -I "$here/serve.py" "$root/site" > "$work/port" &
server=$!
for _ in $(seq 100); do
    [[ -s "$work/port" ]] && break
    sleep 0.1
done
port="$(head -1 "$work/port")"
[[ "$port" =~ ^[0-9]+$ ]] || fail "the server did not start"

flags=(--quiet --output=json --only-categories=performance,accessibility,best-practices,seo
       --chrome-flags="--headless=new --no-sandbox --disable-gpu --disable-dev-shm-usage")
runs="${SITE_RUNS:-3}"
[[ "$runs" =~ ^[1-9][0-9]*$ ]] || fail "SITE_RUNS is a whole number of 1 or more, not $runs"
reports=()
for page in "${pages[@]}"; do
    for width in 390 1440; do
        for run in $(seq "$runs"); do
            out="$work/$(echo "$page" | tr '/' '_')-$width-$run.json"
            if ((width == 390)); then
                form=(--form-factor=mobile --screenEmulation.mobile=true --screenEmulation.width=390 --screenEmulation.height=844)
            else
                form=(--preset=desktop --screenEmulation.width=1440 --screenEmulation.height=900)
            fi
            "${lh[@]}" "http://127.0.0.1:$port/${page%index.html}" "${flags[@]}" "${form[@]}" --output-path="$out" > "$work/lh.log" 2>&1 ||
                { cat "$work/lh.log" >&2; fail "Lighthouse failed on $page at $width px, run $run"; }
            [[ -s "$out" ]] || fail "Lighthouse wrote nothing for $page at $width px, run $run"
            reports+=("$out")
        done
    done
done

links=0
"$root/scripts/page-check.sh" links > "$work/links.log" 2>&1 && links=1

if [[ -n "${SITE_REPORTS_DIR:-}" ]]; then # keep the reports of this run, for `score.py table`
    mkdir -p "$SITE_REPORTS_DIR"
    cp "${reports[@]}" "$SITE_REPORTS_DIR"/
fi

python3 -I "$here/score.py" card --set "$set_name" --links "$links" "${reports[@]}"
