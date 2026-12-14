# Track: amp

Bring each amp closer to the reference tone it is meant to be, as measured on dry takes it was not tuned on, without the amps losing what
sets them apart. Track issue: #618 (parent #614). The loop is `.claude/skills/track/SKILL.md`; how a scorecard is read is
`scripts/README.md`, "Tracks". The builder of an attempt follows the `amp-tune` skill (diagnose, then a two-stage CMA-ES on `train` cases,
then blend and bake); amps differ only by constants (ADR 0003). A new structural part, such as a topology, is allowed only when the ledger
shows that tuning parameters has stalled on that group.

## What is scored

A **case** is a dry take, an amp, a Gain position and a reference. `score.sh` renders each case with `amp_bench` (profile `optimised`,
built by the script itself, never a binary found in `target/`) and scores it against the reference with `tools/amp_opt/loss.py`'s
`evaluate_pair` (aligned, loudness-matched). Where the cases come from:

- **`bench/cases/*.json`**: the takes the amps were tuned on (`bench/di`, `bench/ref`, gitignored on the PC). `<amp>_head.json` is the amp
  without its cabinet, `<amp>_cab.json` the amp with its own. They are all **`train`**. `speaker_*.json` tune a built-in cabinet and name no
  amp, so they are not scored here. The group is the take's: `di_clean`, `di_crunch` or `di_metal`.
- **The corpus's `amp-ref/`** (`tracks/README.md`): `<take>__<tone>.wav` is the take `guitar-di/<take>.wav` played through the owner's tone.
  Its set is the take's set in `split.json`, so **`heldout`** is the corpus's held-out takes, which no tuning has seen.
  `tones.json` says for each tone which amp of the suite it is scored against, its group and its dials; a tone not listed there stops the run.

A case is scored only at a Gain position that has a reference. Bench references exist at Gain **0.3, 0.5, 0.7 and 0.8** (`bench/cases`): Gain
0, 0.1, 0.2, 0.4, 0.6, 0.9 and 1 have none (the clean amps are only checked at 0.3 and 0.5, the high-gain ones at 0.8), and the
corpus's tones have the position `tones.json` names. The numbers say nothing about the other positions.

### Target, per group (`clean`, `crunch`, `metal`): lower is better

| Name | What |
|------|------|
| `<group>_mr_stft_lower` | Median over the group's cases of `mr_stft_loss` (multi-resolution STFT) |
| `<group>_envelope_db_lower` | Median of the 10 ms envelope loss in dB |
| `<group>_band_db_lower` | The largest over the seven bands of a band's median absolute delta (`band_deltas_db`, dB). A median per band so one odd case does not set it, the largest so that no band hides behind the others |

A group with no case in the set (no held-out clean take, say), a missing file, a tone `tones.json` does not know, a sample rate that differs or
a nan stops the run with a message; nothing is left out of a median.

### Guards (may not get worse)

| Name | What |
|------|------|
| `guard_tests_ok` | 1 when `python tools/amp_opt/optimize.py guard` (the tests of `tools/amp_opt/guards.txt`) passes |
| `spread_worst_loss_db_lower` | The most any pair of amps lost of its difference in an octave band of `amp_report`'s Spectrum section (averaged over the Gain rows), against `spectrum.txt`, the section as `main` printed it. The rule of the `amp-tune` skill: it must stay under 1 dB; 0 when nobody came closer |
| `cpu_<amp>_pct_lower` | `amp_report`'s block time of each amp playing chords at 48 kHz, in percent of a core. Wall clock, so read it with its spread; the comparator calls it worse when it moves past twice its own noise |
| `ids_ok`, `no_alloc_ok` | 1 when the amp's `ids` and `no_alloc` tests pass |
| `user_cab_level_ok` | 1 when a user cabinet comes out as loud as a built-in one (`user_cab::tests::test_every_response_comes_out_at_the_level_of_the_built_in_ones`: within 0.01 dB, stricter than the 1 dB of the spec) |

The sound reports of a pull request (`scripts/sound-reports.sh`) are diffed as in every sound pull request. When a kept change moves the
Spectrum section on purpose, the same pull request (or the coach's baseline one) refreshes `spectrum.txt` from `amp_report`.

`python3 -I tracks/amp/test-score.py` tests the aggregation, the case lists and the guards' parsing on made-up numbers (not yet a step of
`check.sh`: a scorecard change comes alone, so wiring it in is a pull request of its own). A run needs python with numpy, takes the
time of `amp_report` and the guard tests (a quarter of an hour warm) plus about a second a case.

## Baseline

`baseline.json` is scored **synthetically** (`AMP_TRACK_SYNTHETIC=1 tracks/amp/score.sh`), because the corpus is not reachable from a cloud
session: made-up takes of plucked notes, and as the reference not a recorded tone but another amp of ours at the same Gain (`SYNTHETIC` in
`score.py`: Wood against Clear, Crack against Song, Edge against Thunder). It proves the plumbing and the guards, not the sound; the
spectrum and CPU guards are real. The real baseline is the first PC step, on the standing issue "Checks on a real machine": fill `tones.json`
for the tones in `amp-ref/`, run `scripts/corpus.py list` with `--train-cases bench/cases/*.json`, then
`CORPUS_DIR=<listen/corpus> scripts/scorecard.sh amp --set all --repeat 3` on `main` and commit that as `baseline.json`.

Until then a nightly run in the cloud has no corpus: it sets `AMP_TRACK_SYNTHETIC=1` only to prove the plumbing, never to judge a change of sound.

## Don't try again

Nothing yet.


The card does not record which mode made it. `AMP_TRACK_SYNTHETIC=1` wins over `CORPUS_DIR`, so the nightly run must not set it once the real baseline (the line on "Checks on a real machine") has replaced the synthetic one; comparing a synthetic card with a real baseline, or the reverse, means nothing.
