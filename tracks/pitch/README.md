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
- **The tilt over 800 Hz, or on what is not a partial**: under 0.1 dB nearer to real notes, and a note's start is sharper than the amp's switching
  test allows.
- **A tilt that is flat under 200 Hz, or that grows over 250 or 500 ms while a partial rings**: no nearer in the first half second, and sines and an octave down
  are less clean. The late part (after 0.5 s) does come 0.5 dB nearer with the one that grows, so there is something in it: what is left is the bass
  that builds up as a shifted note rings (next section).

Ideas left open (not tried): Signalsmith Stretch (MIT) read for ideas, and the clock per pluck for chords only with splicing for single
notes at note starts. Room is the lever that works for the old engine (rig tone 9.8 to 10.6 at Tracking 25, 10 to 10.9 at 50), so
expect the track to sleep after its first attempts unless the coach brings a new idea.

## Real notes

The bench's truth is the take played slower. What a shifted note should sound like is the same string played at the other fret, and that can be
measured: EGFxSet (CC BY 4.0, https://zenodo.org/record/7044411) has every fret of every string of an electric guitar, in five pickup settings.
Shift the clean notes (the three low strings, frets 0 to 12), and power and barre chords summed from them, and compare the balance in thirds of an
octave with the note at the fret they were moved to. Two real notes a fret apart, one brought to the other's pitch, are about 4.5 dB apart by that
measure, which is the floor. 2027-01-01, three of the pickup settings, at the default latency (15 ms), the mean after the first 30 ms in dB, lower is
better. In brackets how far off the mean of the notes is:

| Shift | | Before | With `tone.rs`, `tilt` and `guard` | Single | Power | Barre |
|-------|-|--------|------------------------------------|--------|-------|-------|
| -2 | | 5.29 (1.82) | 4.79 (1.41) | 6.2 to 5.3 | 5.0 to 4.6 | 4.7 to 4.4 |
| -4 | | 6.31 (2.65) | 5.44 (1.92) | 7.8 to 6.2 | 5.9 to 5.1 | 5.2 to 4.9 |
| -7 | | 7.04 (3.91) | 6.17 (3.10) | 8.7 to 7.2 | 6.8 to 5.9 | 5.7 to 5.4 |
| +2 | | 5.28 (1.44) | 4.77 (1.14) | 6.0 to 5.3 | 5.1 to 4.6 | 4.7 to 4.4 |
| +4 | | 6.37 (2.18) | 5.39 (1.59) | 7.6 to 6.2 | 6.0 to 5.1 | 5.5 to 4.9 |
| -2 and -4 | the clean amp, bridge pickup | 5.39 (2.46) | 4.72 (1.92) | 6.4 to 5.4 | 5.4 to 4.7 | 4.4 to 4.0 |
| -2 and -4 | the driven amp, bridge pickup | 3.34 (1.15) | 3.11 (0.94) | 3.9 to 3.6 | 3.4 to 3.1 | 2.7 to 2.7 |

The driven amp makes most of its overtones itself, so there is less to gain through it. At 50 ms the balance is the same as at 15 (-4: 6.37 to 5.45).

**Bass**, up to 200 Hz against 315 to 1600 Hz, over the real note, in dB, before and now:

| Shift | | 30 to 150 ms | 150 to 500 ms | 0.5 to 1.2 s |
|-------|-|--------------|---------------|--------------|
| -4 | single | 0.3, -1.7 | 2.2, 0.8 | 5.6, 3.7 |
| | power | 0.2, -1.4 | 3.0, 1.5 | 4.8, 3.3 |
| | barre | 0.3, -0.8 | 2.5, 1.6 | 4.0, 2.9 |
| -2 | single | 0.6, -0.5 | 1.7, 0.8 | 2.6, 1.8 |
| | power | 0.2, -0.5 | 1.6, 0.9 | 2.5, 2.0 |
| | barre | 0.2, -0.2 | 1.3, 1.0 | 1.9, 1.5 |
| +4 | single | -2.0, -0.3 | -3.6, -1.6 | -4.5, -2.0 |
| | power | -0.5, 0.9 | -1.7, -0.2 | -3.2, -0.9 |
| | barre | -0.5, 0.2 | -1.4, -0.3 | -2.2, 0.1 |

It is right at the pick and builds up while the note rings: the shorter string really played loses its overtones sooner than the longer one.

Three other things read off the same notes:

- **Wavering**: how much the level moves at 4 to 15 Hz between 90 and 200 Hz, over the real chord, before and now. At 15 ms and +-4: power chords 5.4 and
  3.8 dB, barre chords 8.7 and 4.4. At 15 ms and +-2: 6.1 and 5.7, 9.2 and 6.6. At 25 ms and +-4: 3.9 and 1.9, 7.6 and 1.9. Faster movement (15 to 40 Hz)
  between 800 and 1600 Hz went the other way in barre chords, 3.1 to 5.4 at 15 ms and +-4.
- **Gaps**: riffs of notes cut off in 6 ms, level in the gaps against the note at 15 ms: -45.0 before and -49.8 dB now at +-2, -44.9 and -49.5 at +-4. A
  single note cut off in 2 ms leaves 8 dB less, one that is muted over 10 ms or more the same as before.
- **Level of a note right after another** (80 pairs of notes at frets 5 to 12, 6 ms apart, the first 30 ms against the same note alone, at -5, -2,
  +2 and +5): within -2.7 and +1.3 dB, where it was within -1.5 and +0.6. Before the gain of a track was kept from what is beside it while the frame's power rises (`RISING`), a
  high note after a low one at -5 started up to 5 dB loud.

What it costs on made-up notes (`quality_report`, artifacts at 15 ms): an E major chord is 1.3 to 1.5 dB less clean at -5, -2 and +2
(-21.7 to -20.2, -26.8 to -25.5, -26.7 to -25.3), E5 is 3 dB less at +12, and A minor is the same or better from -7 to +7. The octave down is where it was.
