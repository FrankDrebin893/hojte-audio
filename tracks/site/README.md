# Track: site

Make the page (`site/`) faster and easier to use for everyone, measured with Lighthouse on a phone and a desktop. Track issue: #624 (parent #614).
The loop is `.claude/skills/track/SKILL.md`; how a scorecard is read is `scripts/README.md`, "Tracks". Nothing here is a recording or a listening
test: it is a lab run of one tool, so a number says what Lighthouse sees on this machine, not what a visitor on their own phone feels.

## What is run

`score.sh` serves `site/` on a local port with `serve.py`, which does what GitHub Pages does to text (gzip, a ten-minute cache) and nothing
else, so that "enable text compression" is not flagged for the server's sake. Then it runs Lighthouse (13.8.0, fetched by `npx`, with the
Chromium of `CHROME_PATH`, of `/opt/pw-browsers` or on the path) on **every `index.html` of `site/`** (seven pages: the landing page, `dsp/`,
`piano/`, `resources/` and its three tools) at two widths, **390 px** (Lighthouse's mobile settings: a phone, slow 4G and a slowed CPU, simulated)
and **1440 px** (its desktop settings). Each page and width is run three times (`SITE_RUNS`) and the **median** of each number is kept, because
the largest contentful paint of a page can be a line of text in one run and a picture in the next.
Only the four categories are run. A run that fails, a report with no score, or a number that is not finite stops the script with a message:
nothing is skipped and nothing is turned into a number. A new `index.html` that is in neither set stops it too.

The sets: `train` is the four top pages (`index.html`, `dsp/`, `piano/`, `resources/`), `heldout` the three tools under `resources/`, `all` both.
A fix that only helps the page it was made on shows on `train` and not on `heldout`. A run of `train` takes about 3 minutes and `all` about
6, so a scorecard of three repeats is about ten minutes. It needs Node with `npx`, Chromium and network access to npm.

## The scorecard (`score.sh --set train|heldout|all`)

Each number is the mean over the pages of the set and both widths (of the median of three runs), except the failures, which are the sum.
Higher is better unless the name ends in `_lower`.

| Name | What is scored |
|------|----------------|
| `performance`, `accessibility`, `best_practices`, `seo` | Lighthouse's category score, 0 to 100 |
| `lcp_ms_lower` | The largest contentful paint, in milliseconds, as Lighthouse measures it under its simulated throttling |
| `total_bytes_lower` | The bytes transferred to load the page (Lighthouse's `total-byte-weight`: gzipped text, images as they are) |
| `a11y_failures_lower` | The accessibility audits that fail, added over the pages and widths: an audit of the accessibility category with a score under 1. It counts the audits that carry no weight in the score too (`label-content-name-mismatch` does), so it can be above 0 when `accessibility` is 100. A not-applicable or manual audit is not counted |

Guard (may not get worse): `links_ok`, 1 when `scripts/page-check.sh links` passes (every local link, image, sound and anchor is there).

Two more guards are reviewed in the diff, not scored: the renders of `scripts/site-shots.sh` must not change except where the fix says so,
and the copy must not change. A fix stays inside `DESIGN.md` (the page's look and voice). The page's sound and pictures (`site/audio/`,
`site/img/`) change only in a release commit, so a fix to a picture's weight is noted below for the next release and is not made here.

`python3 -I tracks/site/test-score.py` tests the measures on made-up reports (a step of `check.sh` and CI, through `scripts/test-tracks.sh`). `SITE_REPORTS_DIR=<dir> score.sh` keeps the reports and `score.py table <dir>/*.json` prints the table below.

## Baseline

`baseline.json` is `train`, the mean of three runs of the scorecard on `main` when the track was made (the spread of the three is 0 for `performance`,
`accessibility` and `a11y_failures_lower`, 1 for `best_practices`, 5 ms for `lcp_ms_lower` and 14 kB for `total_bytes_lower`; the piano page's
console error comes and goes). The per page and width numbers, one run of `--set all` (medians of three runs of Lighthouse):

| Page | Width | performance | accessibility | best_practices | seo | lcp_ms | total_bytes | a11y_failures |
|---|---|---|---|---|---|---|---|---|
| dsp/ | 1440 | 99 | 100 | 100 | 100 | 246.089 | 6729502 | 0 |
| dsp/ | 390 | 90 | 100 | 100 | 100 | 903.438 | 6729502 | 0 |
| (landing) | 1440 | 77 | 96 | 100 | 100 | 4864 | 7176780 | 1 |
| (landing) | 390 | 75 | 96 | 100 | 100 | 29554 | 7176780 | 1 |
| piano/ | 1440 | 99 | 96 | 96 | 100 | 941.409 | 1031689 | 1 |
| piano/ | 390 | 90 | 96 | 96 | 100 | 902.195 | 1031689 | 1 |
| resources/chord-progressions/ | 1440 | 99 | 100 | 100 | 100 | 244.527 | 238485 | 1 |
| resources/chord-progressions/ | 390 | 77 | 100 | 100 | 100 | 906.175 | 238485 | 1 |
| resources/guitar-chords/ | 1440 | 76 | 100 | 100 | 100 | 245.088 | 222479 | 1 |
| resources/guitar-chords/ | 390 | 75 | 100 | 100 | 100 | 903.545 | 222479 | 1 |
| resources/ | 1440 | 100 | 100 | 100 | 100 | 241.321 | 264284 | 0 |
| resources/ | 390 | 90 | 100 | 100 | 100 | 903.642 | 264284 | 0 |
| resources/piano-chords/ | 1440 | 100 | 100 | 100 | 100 | 243.318 | 216142 | 1 |
| resources/piano-chords/ | 390 | 90 | 100 | 100 | 100 | 903.138 | 216142 | 1 |

What it says, so the first work is not guessed:

- **The pictures are the weight.** The landing page transfers 7.2 MB, 3.9 MB of it the `guitar-amp.png` render and four more PNGs of 0.4 to 0.6 MB; the
  `dsp/` page 6.7 MB. They are in `site/img/`, which changes only in a release commit: the fix (smaller or WebP renders, sized to what is shown) is for the
  next release. What can be done now is in the page's own files: the images already carry `width` and `height`, so look at `loading`, `fetchpriority` and `srcset`
  (which needs smaller files, so after the release).
- **The landing page's largest contentful paint is a picture** (`img/guitar-amp.png`, 3411 px wide and 3.9 MB, shown at 280 px on the phone; 29.6 s on the phone under slow 4G, 4.9 s on the desktop).
- **Accessibility failures**: `color-contrast` on the landing page and the piano page, `label-content-name-mismatch` on the three resource tools (the
  visible text of a control is not at the start of its accessible name). Both are defects in `site/` and can be fixed within `DESIGN.md`'s palette only where the
  contrast needs a colour that is in it.
- **Best practices**: the piano page logs an error in the console on some runs; find what it asks for.

## First hypotheses

1. Fix `color-contrast` and `label-content-name-mismatch` (`a11y_failures_lower` from 4 to 0 on `train`, with no change of look beyond the failing element).
2. Give the images their loading hints (`loading`, `fetchpriority`, `decoding`) (`performance` and `lcp_ms_lower` on the landing page, whose largest paint is a picture).
3. Find and remove the piano page's console error.
4. Note for the next release commit: the sizes the renders in `site/img/` need (and the piano screenshots), with what they are now.

## Don't try again

- The piano page's console error (`errors-in-console`): dropped 2026-12-20. Three runs of `train` on `main`, at both widths, gave `best_practices` 100 and an `errors-in-console` score of 1 on `piano/` every time; there is no error to reproduce, and the 99 in `baseline.json` was the page's noise, not a fault.
