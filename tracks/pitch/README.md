# Track: pitch

Make the pitch shifter (the Pitch Shifter plugin and the Guitar Amp's Pitch pedal: one engine, `crates/suite_common/src/dsp/pitch.rs`,
`pitch/spectral.rs`, `pitch/tone.rs`, `pitch/age.rs` and `pitch/pick.rs`) sound like a detuned guitar, also through a drive and an amp. Track issue: #619 (the old track, #358, is closed). The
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

- **Onset reset** in the spectral engine for the sake of the *shape* (start every track and region from the frame's phase at an onset): onsets are not
  where that goes. For the pick itself it is what works, see "The pick" below.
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
- **One rule for what is left beside a track**: with a gain of its own, or the lower of the two, a note that is muted leaves 3 to 8 dB more; with the track's
  gain chords waver more and a note after a lower one starts too loud. It has the track's while the power falls and the lower of the two otherwise.
- **The tilt over 800 Hz, or on what is not a partial**: under 0.1 dB nearer to real notes, and a note's start is sharper than the amp's switching
  test allows.
- **A tilt that is flat under 200 Hz, or that grows over 250 or 500 ms while a partial rings**: no nearer in the first half second, and sines and an octave down
  are less clean. The late part (after 0.5 s) does come 0.5 dB nearer with the one that grows. What was in it is in "The age of a note" now.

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
| -2 | | 5.29 (1.82) | 4.80 (1.43) | 6.2 to 5.3 | 5.0 to 4.6 | 4.7 to 4.4 |
| -4 | | 6.31 (2.65) | 5.47 (1.96) | 7.8 to 6.3 | 5.9 to 5.2 | 5.2 to 4.9 |
| -7 | | 7.04 (3.91) | 6.26 (3.20) | 8.7 to 7.3 | 6.8 to 6.0 | 5.7 to 5.4 |
| +2 | | 5.28 (1.44) | 4.77 (1.14) | 6.0 to 5.3 | 5.1 to 4.6 | 4.7 to 4.4 |
| +4 | | 6.37 (2.18) | 5.39 (1.60) | 7.6 to 6.2 | 6.0 to 5.1 | 5.5 to 4.9 |
| -2 and -4 | the clean amp, bridge pickup | 5.39 (2.46) | 4.73 (1.94) | 6.4 to 5.4 | 5.4 to 4.8 | 4.4 to 4.1 |
| -2 and -4 | the driven amp, bridge pickup | 3.34 (1.15) | 3.11 (0.92) | 3.9 to 3.6 | 3.4 to 3.1 | 2.7 to 2.7 |

The driven amp makes most of its overtones itself, so there is less to gain through it. At 50 ms the balance is the same as at 15 (-4: 6.37 to 5.46).

**Bass**, up to 200 Hz against 315 to 1600 Hz, over the real note, in dB, before and now:

| Shift | | 30 to 150 ms | 150 to 500 ms | 0.5 to 1.2 s |
|-------|-|--------------|---------------|--------------|
| -4 | single | 0.3, -1.8 | 2.2, 0.7 | 5.6, 3.6 |
| | power | 0.2, -1.4 | 3.0, 1.4 | 4.8, 3.2 |
| | barre | 0.3, -0.7 | 2.5, 1.6 | 4.0, 2.8 |
| -2 | single | 0.6, -0.6 | 1.7, 0.6 | 2.6, 1.7 |
| | power | 0.2, -0.5 | 1.6, 0.8 | 2.5, 2.0 |
| | barre | 0.2, -0.1 | 1.3, 1.0 | 1.9, 1.5 |
| +4 | single | -2.0, -0.3 | -3.6, -1.7 | -4.5, -2.1 |
| | power | -0.5, 0.9 | -1.7, -0.2 | -3.2, -0.9 |
| | barre | -0.5, 0.2 | -1.4, -0.3 | -2.2, 0.1 |

It is right at the pick and builds up while the note rings: the shorter string really played loses its overtones sooner than the longer one.

Three other things read off the same notes:

- **Wavering**: how much the level moves, over the real chord, before and now, at 15 ms. At 4 to 15 Hz between 90 and 200 Hz: power chords 5.4 and 2.9 dB at
  +-4, 6.1 and 4.8 at +-2; barre chords 8.7 and 3.9, 9.2 and 6.2. At 25 ms and +-4: 3.9 and 1.3, 7.6 and 2.0. Over every band and speed the mean
  difference goes down by 0.3 to 0.5 dB. Not all of it does: between 800 and 1600 Hz barre chords are rougher, at 15 to 40 Hz 3.1 and 4.9 (+-4), 0.8 and 2.6
  (+-2), at 40 to 90 Hz 0.2 and 3.2, -1.5 and 2.9, and power chords at 40 to 90 Hz -0.3 and 2.0, -0.7 and 1.4. Part of it is the overtones that are
  raised out of a dip, with the noise around them: with at most 3 dB of raise it is 1 dB less, and the balance at -4 is 6.0 dB off instead of 5.5.
- **Gaps**: riffs of notes cut off in 6 ms, level in the gaps against the note at 15 ms: -45.0 before and -49.8 dB now at +-2, -44.9 and -49.5 at +-4. A
  single note cut off in 2 ms leaves 8 dB less, one that is muted over 10 ms or more the same as before.
- **Level of a note right after another** (80 pairs of notes at frets 5 to 12, 6 ms apart, the first 30 ms against the same note alone, at -5, -2, +2 and +5):
  at 15 ms within -2.7 and +1.3 dB, where it was within -1.5 and +0.6; at 50 ms within -2.3 and +2.0, where it was within -0.7 and +0.4. With the gain of a track always on what is beside it (`STOPPING`) a high note after a low
  one at -5 started up to 5 dB loud. Later in the note, 30 to 100 ms in, the level can still be 2 to 3 dB off, which fades within half a second: the scale that
  keeps the power is held that long.

On made-up notes (`quality_report`, artifacts at 15 ms, before and now): the low E string is cleaner going down (-41.4 and -45.9 dB at -5, -41.5 and -47.5 at -12), and
so are E5 and the chords an octave down (by 3 dB). An E major chord is 0.7 to 1.4 dB less clean at -5, -2 and +2 (-21.7 and -21.0, -26.8 and -25.9, -26.7 and
-25.3), and E5 is 3 dB less at +12.

**By ear.** A blind test of 18 pairs (2027-01-02: the phrase really played against the same shifted there, 25 ms, which one is shifted?): through a driven amp 3 of 6
found, with the engine before the work above 1 of 3, which is guessing. Through a clean one 6 of 6, and 3 of 3 with the engine before. So the numbers above did not show
what gives a clean note away.

### The pick

What a shifted note differed in most, next to how much real notes differ among themselves, was its first 10 ms. All overtones leave the pick in step. With the rotations
they happened to have they came out scattered over the chunk. Real single notes, 15, 25 and 50 ms latency, before and now, at -4, -2, +2 and +4:

| | Real | Before | Now |
|-|------|--------|-----|
| Full strength after, over 800 Hz | 1.2 to 3.3 ms | 2.5 to 5.2, 3.5 to 7.5, 6.2 to 8.2 ms | 2.5 to 3.6, 2.3 to 3.5, 2.1 to 3.5 ms |
| Peak over mean of a wave in the first 60 ms, 200 to 800 Hz, -4 | 5.6 dB | 4.8, 4.6, 4.6 dB | 5.3, 5.5, 5.4 dB |
| The same from 60 to 250 ms | 4.8 dB | 4.5, 4.0, 4.1 dB | 4.8, 4.9, 4.8 dB |

The envelope of the pick (1.5 ms steps, 8 ms before to 15 after, three bands) at -2 and 50 ms was 8.0 to 8.4 dB off and is 5.9 to 6.6; two real notes a fret apart are 6.4 to
7.2 dB apart. At -4 and 15 ms, right after another note, 7.9 to 8.6 and now 6.1 to 7.0 (real: 5.8 to 7.3).

At 6 ms, the shortest, nothing changes: a pick was about as sharp as a real one already.

What it costs: a string that rings on dips at another one's pick, for about 20 ms. 160 recorded pairs (a string at fret 5 to 10 of E or A, another picked over it, at -4, -2, +2
and +4), the whole ringing string against the same string alone:

| | Median | Worst twentieth | Over 3 dB |
|-|--------|-----------------|-----------|
| Really played | -0.2 dB | -1.6 dB | 1 % |
| Before, 15 and 50 ms | -0.3, -0.3 | -1.6, -1.5 | 0, 0 % |
| Now, 15 and 50 ms | -0.6, -0.4 | -2.7, -3.0 | 3, 5 % |

Balance, wavering, the gaps in riffs, the artifacts of `quality_report` and the processor time are the same to within the measurement.

Tried on the way:

- **All rotations start over at a pick**: as sharp, and ringing strings dip by 4 to 7 dB.
- **Only those of partials found after the pick**: a note after another, or the same one again, stays as soft as before.
- **Other ways to tell what the pick started** (by when the tracker found the partial, by 512 samples to either side instead of 1024, by 5, 8 or 11 dB more power
  instead of 9): each a little better for ringing strings or for repeated notes, and worse for the other.
- **A tracked partial's own level from before the pick**, instead of what the short piece before it shows (shorter than a wave of a low string, so it goes by where in the
  wave the pick falls): 2 % over 3 dB, but the low end of repeated notes (200 to 800 Hz) loses 0.5 dB of what it gained at 15 ms and nearly all of it at 50. With also a
  check that what has risen peaks at the partial itself, and is not the slope of a note beside it: ringing strings as before the change (1 %, 0 %), repeated notes too.
  At 15 ms there are 7 ms of the new note to tell by, in which 82 and 196 Hz are one peak. Strings that ring and notes that repeat pull opposite ways here.
- **Holding the output to what was played before the pick until the pick comes** (a second guard): nothing to take away once the rotations are right.

### The age of a note

**By ear, again.** 16 clean pairs at 25 ms (2027-01-02), 12 with the engine with the sharp pick, 4 with the one before it: 9 of 12 and 4 of 4 found, and "the tone" was the reason
given nearly every time. Down it was 9 of 9, up 0 of 3. Of the two phrases, the one picked had 2.5 dB less at 250 to 350 Hz and 2 dB more at 700 to 1000 Hz and over 4 kHz.

The balance after 30 ms, which the table above is made of, hides it: the tone is off one way at the start of a note and the other way while it rings. Mean over all notes and
chords of five pickup settings, at -4: the first 60 ms 1.5 to 3.5 dB too bright at 0.8 to 3 kHz, and after 0.4 s 2 to 4 dB too dark over 400 Hz with too much under 250 Hz. At +4 the
reverse. It grows with the shift, and fitted on two of the pickups and on the other three it is nearly the same curve. A shorter string starts brighter and loses its overtones
sooner.

`age.rs` scales for it. How far the mean over the notes is off (rms over half octaves from 100 Hz to 4.5 kHz, both ends counting less; single notes, power and barre
chords; three pickup settings), before and now, dB:

| Shift, latency | 0 to 30 ms | 30 to 80 ms | 80 to 200 ms | 200 to 450 ms | 0.45 to 0.8 s | 0.8 to 1.3 s |
|----------------|------------|-------------|--------------|---------------|---------------|--------------|
| -4, 6 ms | 1.18, 0.73 | 1.09, 0.68 | 0.79, 0.65 | 0.94, 0.93 | 1.74, 1.27 | 1.71, 1.14 |
| -4, 15 ms | 1.21, 0.67 | 1.07, 0.68 | 0.77, 0.62 | 0.94, 0.97 | 1.70, 1.23 | 1.70, 1.25 |
| -4, 50 ms | 1.22, 0.63 | 1.09, 0.70 | 0.73, 0.57 | 0.99, 1.06 | 1.57, 1.17 | 1.64, 1.33 |
| -2, 6 ms | 0.46, 0.54 | 0.52, 0.41 | 0.46, 0.41 | 0.64, 0.59 | 1.25, 0.98 | 1.34, 0.92 |
| -2, 15 ms | 0.52, 0.40 | 0.50, 0.40 | 0.43, 0.40 | 0.59, 0.56 | 1.18, 0.95 | 1.25, 0.93 |
| -2, 50 ms | 0.47, 0.33 | 0.55, 0.44 | 0.41, 0.39 | 0.58, 0.57 | 1.10, 0.95 | 1.19, 0.91 |
| +2, 6 ms | 0.58, 0.51 | 0.67, 0.61 | 0.51, 0.49 | 0.66, 0.65 | 1.26, 1.12 | 1.29, 1.14 |
| +2, 15 ms | 0.46, 0.42 | 0.65, 0.59 | 0.51, 0.50 | 0.65, 0.63 | 1.27, 1.02 | 1.31, 1.11 |
| +2, 50 ms | 0.56, 0.43 | 0.64, 0.58 | 0.48, 0.47 | 0.63, 0.62 | 1.22, 1.02 | 1.30, 1.05 |
| +4, 6 ms | 0.82, 0.79 | 0.85, 0.77 | 0.93, 0.86 | 1.26, 0.95 | 2.45, 1.82 | 2.52, 1.50 |
| +4, 15 ms | 0.66, 0.57 | 0.82, 0.74 | 0.93, 0.87 | 1.34, 0.97 | 2.67, 1.83 | 2.53, 1.53 |
| +4, 50 ms | 0.81, 0.54 | 0.79, 0.71 | 0.86, 0.80 | 1.25, 0.94 | 2.62, 1.80 | 2.52, 1.53 |

It is no better from 200 to 450 ms going down (0.07 dB worse at -4 and 50 ms), and the first 30 ms at -2 and 6 ms are 0.08 dB worse.

Bands more than 42 dB under the note are left out of this. What is quieter still gets too dark going up: at +4 and 15 ms the bands from 1.6 to 3.2 kHz were 2.6 to 2.9 dB too dark after
0.8 s and are 4 to 5, and with everything down to 60 dB under the note the last column reads 1.92, 2.23 at +4 and 1.84, 1.57 at -4.

- What was picked out by ear, as a pattern over the bands: of 64 clean phrases shifted down 2 to 5 at 25 ms, 81 in 100 had it and 67 do now, where 50 is none. Melodies still do (94 in 100),
  chords and fast notes less (69 and 62), barre chords do not.
- Note by note little changes (-4: 5.47 and 5.39 dB at 15 ms): what one note differs from another by is larger than what they have in common, and the ear follows the latter
  through a phrase.
- **Bass** as in the table above, at the pick (30 to 150 ms; single, power, barre): at -4 -1.1, -0.6, 0.2 dB, where it was -1.8, -1.4, -0.7. From 150 ms and after 0.5 s: at -4 0.4, 1.1, 1.3 and 2.7, 2.3, 1.7 dB, at -2 0.5, 0.6, 0.8 and 1.1, 1.4, 0.9, at +4
  -1.0, 0.3, 0.3 and -0.3, 0.7, 1.8. Barre chords at +4 are worse for it: their bass was right after 0.5 s (0.1 dB) and is now 1.8 dB too much.
- Bends and vibrato: a recorded note that has rung for a second at +4 keeps its tone within 0.3 dB through a bend of two semitones and vibrato of 30 cents. At -4 its treble dips by up
  to 0.8 dB: what moves is no steady partial, and has no tilt and a wider tone.
- Wavering is the same. Processor time is 5 to 12 % more (one channel, 50 and 6 ms). A recorded pair of a strummed G chord, fretted at 3 and at 7 and shifted -4 (a few strums, 1.5 to 3 dB of chance):
  2.9 dB off at the pick where it was 3.0, 1.7 in the ring where it was 1.6.
- **What is new and what rings**, on recorded low notes and chords that were picked once: at 15, 25 and 50 ms they never start over (at most 0.04 of it new). At 6 ms they do in part when
  little is left of their overtones, two seconds and more after the pick: 0.25 to 0.3 of it at the most, and 0.6 for a low E through the middle pickup after three.

Tried on the way:

- **The age from `pick.rs`**: a strum over a ringing chord has no edge of 9 dB. Of three in a real take it found the first, and the other two got the treble of a ring at their start. The
  same strums miss the sharp pick.
- **Growth against the frame just before**: right at 25 and 50 ms. At 6 and 15 ms the chunk's window falls off within one wave of a low string, every pulse that comes in is growth, and a
  held low E stayed new for good. At every latency a bend or vibrato was a pick.
- **The ring on tracked partials only**: a bent note loses its tracks for a moment, and its treble with them jumped by 4 dB at +4.
- **The start wearing off in 100 to 150 ms everywhere**: over 1.6 kHz it is the click that is too bright, and 30 ms later the treble is too low by 1 to 3 dB.
- **The start in proportion to the shift**: 0.1 to 0.15 dB further off in the first 30 ms at -2 and the same at -4, with a little less of the pattern above left (58 in 100).
- **A stronger ring going up** (a third more): 0.05 dB nearer at +4, 0.04 further at +2, and chords at +4 with 1.6 to 2.7 dB too much bass.
- **The tone read as a mean in dB, or between that and a mean of power** (`tone.rs`): worse, and no better.
- **A fall of the tone over the last overtone**: nothing.
