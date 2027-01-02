# Pitch Shifter

Loaded when working in `plugins/pitch_shifter`. The suite-wide rules are in the root `CLAUDE.md`.

Shift guitar audio by semitones (-12 to +12), chords as well as single notes, with a fixed latency
of about 11 ms for live playing. A spectral shifter that waits only for the newest few
milliseconds of each frame.

- `src/lib.rs` - Plugin entry point, parameters, nih-plug integration
- DSP: `crates/suite_common/src/dsp/pitch.rs` (`suite_common::dsp::pitch::PitchShifter`: the dry
  signal, the blend, the switch to and from a shift of nothing, the step down to the engine's rate),
  `crates/suite_common/src/dsp/pitch/spectral.rs` (the engine), `pitch/tone.rs` (the guitar's tone,
  read off the partials), `pitch/age.rs` (how it changes as a note rings) and `pitch/pick.rs` (when a
  string is picked). Shared with the Guitar Amp's
  pitch pedal, with its tests and the two tools below
- `src/editor.rs` - egui GUI: orange pedal, four knobs, bypass footswitch (`test_the_controls_do_not_touch` keeps them apart)

Algorithm (the engine's module comment has it in full):

1. The engine runs at 44.1 to 48 kHz: at a higher rate the input is stepped down by a whole
   number and the output up again (0.25 ms of filters)
2. Every hop (128 samples, 2.7 ms) the last 4096 samples (85 ms) are windowed and transformed. The
   window is lopsided: it rises over the frame and falls over the last half chunk, so the frame
   resolves the partials of a chord while the output only waits for the chunk (the latency)
3. A tracker (a symmetric window over the same samples, every 512 samples) finds the steady
   partials, with their frequencies read from the phase
4. Each tracked partial is fitted to the frame as a sinusoid, taken out, and put back at its
   shifted frequency. What is left (attacks, noise, bends, what the tracker has not caught yet)
   is cut into regions around its peaks and each region is moved as it is
5. What is moved is scaled to the tone where it lands, so the guitar's own tone (its pickup's treble, its
   body, the overtones missing for where it is picked and heard) stays where it is in Hz while the
   notes move, as when the same notes are played there. A tracked partial takes the tone off the partials near
   it (`tone.rs`: 10 % of the frequency or 40 Hz). What is left takes the frame's power smoothed over 30 % of the
   frequency to either side, which is too wide to see the guitar's low end fall, so a fixed curve does
   it there (`low_end`, 3 dB down at 130 Hz, at most 4.6 dB either way). Under 800 Hz the partials also
   get a tilt (`tilt`): against real notes the body of a shifted note still has too much bass going down
   and too little going up. At 2, 4 and 5 semitones it is 0.7, 1.2 and 1.3 dB an octave down, and 0.6 of
   that up. Level is kept over about 400 ms, for the tracks and the rest apart, and a partial's gain is
   held over 250 ms, or a chord's beats would make all of it waver. What is left beside a track takes
   that track's gain while a note is being stopped: there the two cancel, and with two gains they would
   not. Otherwise it takes the lower of that and its own, since it can be the next note's pick.
   On top of that comes the age (`pitch/age.rs`): a string fretted higher up starts brighter and loses its
   overtones sooner, so shifted down a note's start gets less treble (it wears off in 40 to 150 ms) and its
   ring more (it grows for a second), and shifted up the other way round. Each bin has an age of its own,
   and starts over when the overtones of the whole frame grow at once (a strum over a ringing chord has
   no edge for `pick.rs`). Growth is over the most there was in the last 19 ms, there and in the next bin to either side:
   the short chunks take in a low string pulse by pulse, and a bent note moves into bins where it was not
6. Each partial and region carries a rotation on from frame to frame, so the chunks join. At a pick
   (`pitch/pick.rs` finds it in the input) they start over from nothing for what the pick started, or
   the overtones, which leave the string in step, come out scattered and the note starts softly. What
   has no more power after the pick than before it is a string that was ringing, and goes on as it was
   (`find_risen`). The newest chunk of the inverse transform is overlap-added to the output
7. The output is held to at most 12 dB over what was played at that moment (`guard`): a muted note is
   in the frames for a while after it, and would ring on in the gap. "That moment" is a whole wave of
   55 Hz wide, since a low string picked hard at the bridge is all but silent between its pulses. A
   lower note picked that way (a bass's low E) is touched a little
8. 0 semitones: the engine rests and the input passes through bit-exactly, 2 samples late

Each stereo channel has an engine of its own.

| Parameter | Range | Default | Description |
|-----------|-------|---------|-------------|
| Semitones | -12 to +12 | 0 | Pitch shift amount |
| Max Latency | 2-50 ms | 15 ms | The lag is the largest of 5.3, 10.7, 21 and 43 ms (at 48 kHz) that fits under it; under 5.3 ms it is 5.3. Longer is cleaner |
| Smoothness | 0.5-10 ms | 2 ms | Crossfade between the input and the shifted signal when a shift starts or ends (Bypass, 0 semitones) or Max Latency takes another step |
| Blend | 0-100 % | 100 % | All dry to all shifted, mixed linearly. Smoothed per sample (20 ms) |
| Bypass | on / off | off | The footswitch. Bypass is a shift of 0 semitones, so it switches without a click |

Blend's dry part is the input 2 samples late, which is also what a shift of 0 is, so at a shift
of 0 (and in Bypass) the two parts are one signal and the output stays bit-exact at any Blend.
The shifted part trails the dry one by the latency: at octaves and fifths that is what a pitch
pedal does, at +-1 and +-2 semitones it can be heard as a short doubling. That is left as it is.

The delay is fixed by Max Latency and does not depend on the note. At the default it is 10.7 ms
(48 kHz), where single strings come out 40 to 50 dB clean and full chords 18 to 37 dB;
5.3 ms costs single notes about 10 dB, and chords little. It costs 4 to 5 % of a core per channel
up to 15 ms, 2.5 % at 30 ms and 1.5 % at 50 ms, in a frame every 2.7 to 10.7 ms (about a tenth of a
64-sample block at 48 kHz).

Why not the splicing shifter this replaced (variable-rate playback with waveform-matched splices,
until 0.3.0): a splice needs a period to land on. A string's partials are not whole multiples,
so every splice of a ringing note left a small step, at the rate of the splices (a buzz, 20 to
35 dB down), and the notes of an equal-tempered chord share no period under 50 ms, so a chord
was mostly artifacts (5 to 10 dB down) at the default. The measurements are on the issue.

Its CLAP ID and VST3 class ID predate the suite and are kept as they were.

Measure DSP changes with `quality_report` before judging them by ear.

Pitch shifter tests are in `crates/suite_common/src/dsp/pitch/tests.rs` and cover:
- Bit-exact passthrough at 0 semitones, and with Bypass, at any Blend
- Blend: 100 % unchanged from the shifted output, 0 % the dry input, 50 % a two-note harmony,
  no click while it turns
- Artifact level of shifted sines and harmonic tones (`artifact_ratio_db`: energy that is not at
  the expected shifted frequencies), and of ringing strings and equal-tempered chords of them
  (`fading_artifact_ratio_db`, which lets every partial decay)
- Latency: a note starts one latency late whatever its pitch, and the latency stays within the setting
- Level of notes, chords and noise, stereo, no clicks under parameter changes, 96 and 192 kHz
- The guitar's tone: a note through a pickup (a treble peak at 3 kHz) shifted -6, -4 and +5 against
  the same guitar played there, partial by partial
- The guitar's low end: the fundamental of a string picked near the bridge, shifted -6 to +6, against the
  same string at the fret it is moved to
- Where the string is picked and heard: every overtone under 2.5 kHz, shifted -5 and +5, against the same
  string played there
- A stopped note is silent in the gap after it, two strings that beat do not move the rest of a chord, and a note
  right after a lower one starts at its own level
- The pick: its first pulse is as sharp as it was at every latency, and a string that rings goes on through another one's.
  `pitch/pick.rs` has tests of its own: every pick found where it is, none in a ringing string, noise or a swell
- The tone as a note rings: the treble of a chord that does not fade starts lower and comes up when it is shifted down,
  the other way round shifted up, and a second chord strummed over it starts over alone. Held low notes and chords, vibrato
  and a bend do not start over at any latency, nor does what rings when the shift is switched on or the latency
  changed, and a bend does not get brighter. (The strings are made up
  and held for a second or two; recorded low ones do start over in part at 6 ms, later on.) `pitch/age.rs` has tests
  of its own.
  A steady tone is therefore measured after it has rung for two seconds (`STEADY`)
- Reset and silence

Two ignored tests are tools for working on the sound:

```bash
# Table of artifact levels and latency per note and shift. Compare before/after a DSP change.
cargo test -p suite_common --release quality_report -- --ignored --nocapture

# WAV files in target/renders for listening (notes, a chord, power chords, a long note).
# Optional env vars: PITCH_SHIFTER_INPUT_WAV=<recording>, PITCH_SHIFTER_LATENCY_MS=<ms>
cargo test -p suite_common --release render_wavs -- --ignored
```

Three more tools score the shifter on recorded playing, which the made-up strings above cannot
stand in for (`scripts/pitch-bench/`):

```bash
# A WAV through the shifter: in, out, semitones, max latency in ms, rate factor (4 = in the amp)
cargo run -p suite_common --release --example pitch_render -- in.wav out.wav -4 15 4

# The pedal in front of a driven rig (compressor, drive, two amps): AMP_INPUT_WAV, AMP_OUTPUT_WAV,
# PITCH_SEMITONES (0 = off), PITCH_LATENCY_MS
cargo test -p amp --release render_pitch_rig -- --ignored

# Every take of a folder, alone and through the rig, scored against the true shifted signal
# (the take played slower): tone, junk, shape, attack, level, lag. Run it on two checkouts with
# the same output folder and two names to compare engines
scripts/pitch-bench/run.sh <takes> <out> -4 15 <name>

# The same against the take played slower with the guitar's tone put back where it was
# (keep_tone.py): what the same notes played there sound like. Use it for the balance of low
# and high, since the take played slower moves the tone with the notes. Its own output folder.
# It only knows the tone in broad strokes: overtone by overtone, judge by real notes
# (`tracks/pitch/README.md`, "Real notes")
KEEP_TONE=1 scripts/pitch-bench/run.sh <takes> <out> -6 15 <name>
```

`shape` is what decides how the pedal sounds in front of a drive or an amp: a clipper answers to
the waveform, not to the spectrum, so a shifter that keeps every partial but lets their phases
drift apart sounds unlike a detuned guitar once it is distorted. Judge a change by the rig's
table as well as by the pedal's own.
