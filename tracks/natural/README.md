# Track: natural

Make the bass and the drums sound played, not repeated. Track issue: #621 (parent #614). The loop is `.claude/skills/track/SKILL.md`; how a
scorecard is read is `scripts/README.md`, "Tracks". Everything is **synthetic**: there are no recordings of real players here, so the
targets are bands, not a match, and a number inside a band does not say the plugin sounds like a person.

## What is rendered

- Bass: the `render_score` test of `plugins/bass/src/bass/tests.rs` plays the score files in `tracks/natural/scores/` (the demo project's
  lines of issue #382 are not in the repository, so these are made-up lines of the same kind: sixteenths and eighths on the low D to G, each note
  held to the next). `train-metal`, `train-hardrock` and `train-strings` are the training set, `heldout-metal`, `heldout-groove` and
  `heldout-strings` the held-out one.
- Drums: the `render_human_wavs` test of `plugins/drums` plays the four-bar rock beat of `render_test.rs` through every kit with Human at 0 and at
  100 %. `rock` and `metal` are the training kits, `jazz` and `groove` the held-out ones.

## The scorecard (`score.sh --set train|heldout|all`)

Higher is better unless the name ends in `_lower`. A measurement that cannot be made (no pair of identical hits, a partial that is not there,
a nan or an infinity, a missing render) stops the run with a message; nothing is dropped or turned into a number.

| Name | What is scored |
|------|----------------|
| `bass_repeat_in_band` | Share of consecutive notes of the same pitch and velocity (every score but the strings) whose spectra are between 2 and 6 dB apart: the first 90 ms (or the shortest note) from the pluck, RMS over the third-octave bands from 60 Hz to 6 kHz of the dB difference |
| `drums_repeat_in_band` | The same for the rock beat at Human 100 %, mean of three shares: kick (the same velocity, hits of bars 2 to 4, found by the first sample over 10 % of the peak near the nominal time, low-passed at 200 Hz, 80 ms, 100 Hz to 8 kHz bands, 2 to 6 dB), snare (800 Hz to 5 kHz, 2 to 6 dB) and closed hat (two eighths apart, so the same velocity, not where the snare sounds; high-passed at 6 kHz, 50 ms, 5 to 9 dB). The first bar is left out, where the crash rings |
| `string_inharmonicity_in_band` | Share of the notes of the strings scores (each string open and on frets 1, 3 and 4) whose inharmonicity B (from the 6th to 9th partials that the pickup's comb leaves, at least two) is 2e-5 to 3e-4 on an open string and 2e-5 to 3e-3 on a fretted one |
| `string_decay_in_band` | Share of those notes whose fundamental's T60 (a line through its level from 0.2 to 2.5 s, extrapolated) is 1.5 to 15 s |
| `metal_low_share_lower` | The power the drive added to a Metal line that is below 120 Hz, as a share of all it added (issue #382's fault). What it added is the render less the render with Drive 0, at the gain that fits best |
| `repluck_dip_db_lower` | At every note struck again on the same pitch where the previous note ends (to 1 ms): how far the envelope (Hilbert) falls in the 10 ms before the pluck and 2 ms after, under its mean 40 to 20 ms before, in dB, 0 for none. It includes the let-go of the note before, as a player hears it |
| `repluck_click_db_lower` | At the same plucks: the peak of the signal above 1 kHz from 0.5 ms before to 1 ms after the pluck against the RMS above 1 kHz of the 20 ms before, in dB. The pluck's own start is in it, so only changes of it mean anything |

Guards (may not get worse): `drums_human0_repeat_dist_db_lower` (the drum repetition distance at Human 0, which is a grid and must not get
less exact than it is), `bass_cpu_pct_lower` (one note, from `bass_report`) and `drums_cymbals_cpu_pct_lower` (every cymbal ringing, from
`kit_report`; both wall-clock, so read them with their spread), `bass_ids_ok`, `bass_no_alloc_ok`, `drums_ids_ok`, `drums_no_alloc_ok` (1 when the
`ids` and `no_alloc` tests pass) and `bass_report_ok`, `drums_report_ok` (1 when the sound report ran; the script stops if it did not).

`python3 -I tracks/natural/test-score.py` tests the measures on made-up signals (a step of `check.sh` and CI, through `scripts/test-tracks.sh`,
which skips it with a line where numpy, scipy or soundfile is missing). A run takes about two minutes and needs python with numpy, scipy and soundfile.

## The bands, and what is not known

Nothing published gives a band for the spectral distance between two strokes or notes of a player, so the edges of `bass_repeat_in_band` and
`drums_repeat_in_band` are **chosen, not cited**: the low edge is 2 dB, about twice the level difference a listener just notices (about 1 dB), so
that a pair closer than that is a copy; the high edge is where a pair is far enough apart to be a different stroke. The hat's are higher because
the spectrum of a short burst of noise already varies by 4 to 5 dB between two windows. Published work on drummers measures timing, not spectra:
Altenmuller, Trappe and Jabusch, "Expertise-Related Differences in Cyclic Motion Patterns in Drummers: A Kinematic Analysis", Frontiers in
Psychology 11:538958 (2020), report deviations of 6 to 31 ms from the beat at 76 bpm for sixteenths (experts the smallest), and nothing on
loudness or timbre. Moving a hit in time is Human's job already and is not scored here.

For the bass string, J. A. Kemp, "On inharmonicity in bass guitar strings with application to tapered and lumped constructions", SN Applied
Sciences 2, 636 (2020), measured a five-string bass's B string: the open string's inharmonicity is "not very significant for the first ten
modes", at the 12th fret about 100 cents at the 10th partial, which is B of about 1e-3. The bands for B (up to 3e-4 open, up to 3e-3 fretted, a
floor of 2e-5 so that a perfectly harmonic string fails) are wide around that and are one string's, not every make's. The T60 band (1.5 to 15 s) is
read from Kemp's simulation targets, 13 s at 600 Hz on the open string and 10 s at the 21st fret, which he chose to approximate his measurements and
are not measurements. The plugin's Sustain is 3 s by default, so `string_decay_in_band` and `string_inharmonicity_in_band` are sanity floors that
the baseline already meets (they fail only if a change breaks the string), not things to raise.

## Baseline

`baseline.json` is the training set on `main` when the track was made. `bass_repeat_in_band` is already 1, so the first work is the drums
(`drums_repeat_in_band` is below half: Human moves a hit in time and hardly changes how it sounds) and the re-pluck numbers.

## First hypotheses (the leftovers recorded on issue #382)

1. The cabinet low cut around 45 Hz: the low D is 36.7 Hz, a third of the line's power is below 60 Hz and most speakers do not play it. It changes
   every voice and line, so look at `metal_low_share_lower` and the re-pluck dip together.
2. The top of a held note dies within 0.3 s, far sooner than a round-wound string: a longer-ringing top.
3. A note-off that arrives after the next note of the same pitch has started lets go of the new note (found while rendering; it needs a score
   that sends it, which `render_score` does not do yet).
4. Drums: let Human change the velocity-to-timbre of a hit a little, not only its time, so that `drums_repeat_in_band` moves.

## Don't try again

Nothing yet.
