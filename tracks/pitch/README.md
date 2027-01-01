# Track: pitch

Make the pitch shifter (the Pitch Shifter plugin and the Guitar Amp's Pitch pedal: one engine, `crates/suite_common/src/dsp/pitch.rs`,
`pitch/spectral.rs` and `pitch/tone.rs`) sound like a detuned guitar, also through a drive and an amp. Track issue: #619 (the old track, #358, is closed). The
loop is `.claude/skills/track/SKILL.md`; how a scorecard is read is `scripts/README.md`, "Tracks".

## Goal

The working target the old track settled on (agreed 2026-11-16): through the driven rig, **tone about 10 at Tracking 15 and 11 at
Tracking 50, shape at least 0.85**. The old stretch goal (tone 11 at Tracking 15) stays a stretch. At the start `main` is at 6.8 to 7.1
through the rig at Tracking 15 (shape 0.50 to 0.55); the old splicing engine got 7.8 to 9.4 there.

## The scorecard (`score.sh --set train|heldout|all`)

Dry takes: the private corpus's `guitar-di/` takes of the chosen set (`CORPUS_DIR`, `tracks/README.md`), narrowed to the stems in
`takes.txt` when that file exists (the old track's four takes plus about ten of the dry takes used for the -6 test). Each is shifted by
`scripts/pitch-bench/run.sh` alone and through the driven rig (compressor, drive, two amps) and scored against the true shifted signal.
Higher is better unless the name ends in `_lower`.

Target (means over the takes):

| Name | What |
|------|------|
| `rig_tone_t15`, `rig_tone_t50` | Through the rig, tone (dB), -4 semitones, Tracking (Max Latency) 15 and 50 ms; truth is the take played slower |
| `rig_shape_t15`, `rig_shape_t50` | The same, shape (0 to 1): how much of the true waveform is left, which is what a drive answers to |
| `keep_tone_m4`, `keep_tone_m6` | Through the rig at Tracking 15, tone against the truth with the guitar's tone put back (`KEEP_TONE=1`), at -4 and -6 semitones: the balance of low and high |

Guards (may not get worse):

| Name | What |
|------|------|
| `cpu_pct_lower` | Time `pitch_render` spends per second of audio (percent of a core, at the amp's 4x rate). Wall-clock, so noisy: the spec's limit is 10 % over the baseline, read it alongside the spread |
| `lag_ms_lower` | The pedal alone's lag at Tracking 15 (latency unchanged) |
| `chord_e_m5_artifacts_lower`, `chord_am_m5_..`, `chord_e_m12_..`, `chord_am_m12_..` | `quality_report`'s ringing-string E and Am chords at -5 and -12 semitones (the made-up-notes artifacts, dB) |
| `ids_ok`, `no_alloc_ok` | 1 when the `ids` and `no_alloc` tests of `plugins/pitch_shifter` pass, else 0 |

`score.py` holds the parsing, tested by `python3 -I tracks/pitch/test-score.py` on made-up logs (a step of `check.sh` and CI,
through `scripts/test-tracks.sh`). A run costs about ten minutes plus a few per take, and needs
python with numpy, scipy and soundfile.

## Baseline

`baseline.json` is the shape of the card, scored on a **synthetic** signal (four made-up plucked notes), because the corpus is not
reachable from a cloud session. It proves the plumbing, not the numbers. The real baseline is the first PC step, on the standing issue
"Checks on a real machine": make `takes.txt`, run `scripts/scorecard.sh pitch --set all --repeat 3` on `main` with `CORPUS_DIR` set, and
compare with the last scores of the old track (rig tone 6.8 to 7.1, shape 0.50 to 0.55; alone tone 13.2 to 14.5, junk 7.2 to 7.8).

## Don't try again

From the closed track (#358), measured on the real takes, all dropped:

- **Onset reset** in the spectral engine (start every track and region from the frame's phase at an onset): onsets are not where the shape goes.
- **The clock variants**: a harmonic series moved by one time shift (A2, works on made-up notes, not on real takes), and a clock per
  pluck (shape alone 0.9, rig tone only 7.5). Three families of spectral fixes pass at most 7.5 through the rig.
- **Hybrid B**: the splicing and the spectral engine switched by a detector; a switch inside a note costs more than it gains.
- **Per-band splicing C**: 2, 4 or 8 bands each spliced alone are worse than splicing the whole signal (the bands slip against each other).
- **The old engine's constants**: crossfade 1 or 4 ms, the window of the comparison, the match threshold up to 0.95.
- **A looser splice match** (0.72, 0.60): worse by 0.1 to 1.0 dB, and the share of forced splices does not move.
- **The tracker's constants** (FIT_WORST, TRACK_SAME, TRACK_NEAR_BIN, LOBE_FLOOR): they change junk by 0.1 dB or less.
- **Gain on tracks only, a cap of 6 dB, a knob for how much tone is kept, a per-bin gain** for the tone balance: recorded as worse or a new parameter.

- **The guitar's low end as a curve without the frame's power kept, a narrower envelope (0.2), a higher cap on it (18 dB), and a tilt
  for the mids** (2026-12-23, with the curve that was kept, `low_end`): the first breaks the level tests, the envelope and the cap look
  better on a modelled guitar and worse on the real takes, the tilt moves the mids by under half a dB.

From the work on the same note at another fret (2027-01-01), measured on real notes (next section):

- **A frame of 8192 samples**: 8 dB fewer artifacts on made-up chords, 1.6 dB on real ones, more wavering in the bass, 8 dB more left in the
  gap after a muted note, and more processor time.
- **Gains that follow every frame** for the partials: a chord's beats get into them and all of it wavers. They are held 250 ms.
- **A smoothed envelope that leaves out the window's leakage**: no nearer to real notes than the plain one.
- **Other widths for the tone read off the partials** (`tone.rs`, 10 % of the frequency or 40 Hz): half and twice as wide score about the same.
- **A shorter reach for the guard** (4 or 6 ms to either side instead of 9): gaps a few dB quieter, and a low E, or a low B and a drop A, picked hard
  at the bridge is distorted.
- **A gain of its own for what is left beside a track**, or the lower of the two: a note cut short leaves up to 3 dB more.
- **The tilt over 800 Hz**: under 0.1 dB nearer to real notes, and a note's first ms is sharper than the amp's switching test allows.

Ideas left open (not tried): Signalsmith Stretch (MIT) read for ideas, and the clock per pluck for chords only with splicing for single
notes at note starts. Room is the lever that works for the old engine (rig tone 9.8 to 10.6 at Tracking 25, 10 to 10.9 at 50), so
expect the track to sleep after its first attempts unless the coach brings a new idea.

## Real notes

The bench's truth is the take played slower. What a shifted note should sound like is the same string played at the other fret, and that can be
measured: EGFxSet (CC BY 4.0, https://zenodo.org/record/7044411) has every fret of every string of an electric guitar, in five pickup settings.
Shift the clean notes, and power and barre chords summed from them, and compare the balance in thirds of an octave with the note at the fret
they were moved to. Two real notes a fret apart are about 4.5 dB apart by that measure, which is the floor. 2027-01-01, mean over the three
kinds and three of the pickup settings after the first 30 ms, in dB (in brackets how far off the mean is), lower is better:

| Shift | Latency | Through | Before | With `tone.rs`, `tilt` and `guard` |
|-------|---------|---------|--------|-------------------------------------|
| -2 | 25 ms | nothing | 5.31 (1.83) | 4.88 (1.62) |
| -4 | 25 ms | nothing | 6.34 (2.67) | 5.59 (2.18) |
| -7 | 25 ms | nothing | 7.11 (3.93) | 6.40 (3.44) |
| +2 | 25 ms | nothing | 5.29 (1.43) | 4.76 (1.11) |
| +4 | 25 ms | nothing | 6.38 (2.18) | 5.40 (1.62) |
| -2 and -4, bridge pickup | 25 ms | the clean amp | 5.40 (2.47) | 4.79 (2.07) |
| -2 and -4, bridge pickup | 25 ms | the driven amp | 3.38 (1.20) | 3.16 (1.01) |

The gain is smaller through the driven amp, which makes most of its overtones itself. Two other things read off the same notes, at 4 semitones:

- **Wavering**: how much the level moves at 4 to 15 Hz between 90 and 200 Hz, over the real chord: power chords 3.9 dB before and 1.9 now, barre
  chords 7.6 and 1.9. Faster movement (15 to 40 Hz) between 800 and 1600 Hz went the other way in barre chords, 2.5 to 4.9 dB.
- **Gaps**: riffs of notes cut off in 6 ms, level in the gaps against the note: -40.2 dB before and -42.5 now at 25 ms, and -45.0 and -49.8 at
  +-2 and 15 ms. A single note cut off in 2 ms leaves 8 dB less, one that is muted over 10 ms or more the same as before.
