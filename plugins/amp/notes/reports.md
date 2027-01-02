# Reports and renders

Moved unchanged from `plugins/amp/CLAUDE.md` (issue 370); the router there says when to read it. Read it before editing the files it names.

Amp tests sit next to the code. The ones for the whole chain are in `chain/tests.rs`, the editor's in `editor/tests.rs`. These ignored
tests are the tools for working on the sound:

```bash
# The clean amps against the rest: distortion of a held note per Gain, crest of clean playing,
# bite, air, lows, loudness, what two notes played together make between them (chord blur) at the
# reference level and 6 dB hotter, and peaks
cargo test -p amp --release clean_report -- --ignored --nocapture

# Levels, distortion, aliasing, tightness, gate, drive, cabinet, effects, latency and CPU time.
# Run before and after a DSP change and compare.
cargo test -p amp --release amp_report -- --ignored --nocapture

# How loud each amp is heard (LUFS), its peaks and crest per Gain, for guitars recorded from
# -36 to -12 dBFS RMS, and the distortion of a held note at those levels.
cargo test -p amp --release loudness_report -- --ignored --nocapture

# Wood, the acoustic amp (#400), against Clear: loudness, peaks and crest per Gain, what it adds
# between two held notes per level (the blur of a chord), its response to a quiet sine, aliasing
cargo test -p amp --release wood_report -- --ignored --nocapture

# Flat and Velvet (#563) against Clear, Wood and Snap: loudness and peaks per Gain, THD of a held note and what two held
# notes make between them, the head's and the whole amp's response, the Bass dial's reach at 80 Hz, octave bands of chords
# for every amp and how far each new amp is from the nearest older ones (the largest octave band difference and the mean),
# against the closest two of the older twelve, and aliasing
cargo test -p amp --release flat_and_velvet_report -- --ignored --nocapture

# Pocket and Solid (#564) against Glow, Crack and Edge: loudness and peaks per Gain, THD of a held note, the second and third
# harmonic, the width of the knee (dB of level for the third harmonic to climb from 40 to 20 dB under the note), sag, the
# whole amp's response, octave bands of chords for every amp and the distance of each to the nearest older ones and to
# Glow and Crack, and aliasing
cargo test -p amp --release pocket_and_solid_report -- --ignored --nocapture

# Bloom against Song and Edge: per Gain loudness and peaks, THD of a held note at the reference level and 12 dB under it, its second
# and third harmonic, the blur of two notes and how far a ringing note has fallen after 2.5 s; the octave against the third, a softer
# hand and the ringing note again at six notes from A2 to A5; the blur of every third, fourth and fifth against Edge's; the whole amp's response, how far apart
# it is from every other amp, and its aliasing at Gain 10
cargo test -p amp --release bloom_report -- --ignored --nocapture

# Folk (#802) against Wood: the level of every note of the neck, E2 to E5, over the valley between its body's two notes, the whole amp's
# response, what is left of a pick 30 to 60 ms after it on every amp, and what two notes at once add between them per Gain and level
cargo test -p amp --release folk_report -- --ignored --nocapture

# The four amps of #263 against the others: total preamp gain, loudness, octave bands, the bite
# at 3 to 5 kHz, the fizz above 7 kHz, aliasing, palm mutes. render_voices writes each next to its
# nearest old amp at Gain 3, 5 and 7 as WAV files in target/renders (voices_*.wav)
cargo test -p amp --release voices_report -- --ignored --nocapture
cargo test -p amp --release render_voices -- --ignored

# One number per amp, Gain and pedal that changes with any bit of the output. Save the lines
# before and after a change that must leave a sound as it is, and compare them.
cargo test -p amp --release fingerprint_report -- --ignored --nocapture

# The same for every effect as a block on a slot (#371), on each side, switched off and on again and
# crossed to the other side: one number per kind, side and rate. Save before and after, compare.
cargo test -p amp --release slot_fingerprint_report -- --ignored --nocapture

# Delay and reverb by themselves: echo times, decay times, density, width, cost; and the reverb's voicings side by side
# (REVERB VOICINGS): level, brightness, repeats, the drip of the spring, cost against Room.
cargo test -p amp --release effects_report -- --ignored --nocapture

# Width (#612): at Width 0, 2.5, 5, 7.5 and 10 through Clear and Roar, the improvement loop's scorecard: the mono
# fold's and the stereo pair's K-weighted level against Width 0, the left-right correlation an octave under the Low cut
# and from 1 to 5 kHz (white noise), and the mono fold's deepest notch from 100 Hz to 8 kHz (sines); then the stage's own
# cost alone, Off and at 10 (about 0.06 and 10.5 ns per stereo sample on the development machine)
cargo test -p amp --release width_report -- --ignored --nocapture

# Time per stage of the chain (with a `whole, W` row, Width at 10, #612), and level, peak and tightness of every
# factory preset.
cargo test -p amp --release stage_report -- --ignored --nocapture
# The whole-chain rows vary between runs with nothing changed, more than a 5 % CPU rule can be read from (measured:
# three runs at bf81938 in a cloud session; `whole` 631 to 710 ns at 192 kHz, 12 %; `whole, 2` 930 to 1213 ns at 48 kHz,
# 30 %, and 692 to 992 ns at 192 kHz, 43 %; `whole, W` 474 to 705 ns at 192 kHz, 49 %; `whole` and `whole, W` at 48 and
# 96 kHz within 2 %). The stages timed alone stayed within 4.3 % (every row over 10 ns; 192 kHz `drive` the widest). A rule on
# one stage's cost is read from that stage timed alone, as `width_report` times Width, never from the difference of two
# `stage_report` rows.
cargo test -p amp --release preset_report -- --ignored --nocapture

# How every preset's gate treats ringing notes, quiet playing, palm mutes and hiss.
cargo test -p amp --release preset_gate_report -- --ignored --nocapture

# The drive pedal's three voicings (#481) by themselves: loudness against Soft (within 0.3 LU at every Drive,
# which is how the trims of `DRIVE_VOICINGS` were set), second, third and fifth harmonic, and aliasing; and (#590) each
# voicing against Soft through Clear, Roar and Thunder at Gain 2 and 6 and Drive 2, 5 and 8: best-gain residual, octave
# band differences, loudness and the 220 Hz harmonics.
cargo test -p amp --release drive_report -- --ignored --nocapture

# How far each dial of the drive pedal reaches (#681) in front of every amp at Gain 3 and 7, each voicing: Drive 0 to 10,
# Tone 2 to 8, Level 5 to 10 (the largest octave band change with the level taken out), distortion of a held 220 Hz note,
# crest, the 62 to 250 Hz bands against the pedal off, and the loudness across Drive
cargo test -p amp --profile optimised drive_reach_report -- --ignored --nocapture

# The Distortion and the Buzzsaw (#803) at the ends of their dials beside the Drive and the Fuzz, in front of three
# amps and behind a cabinet: loudness, crest, distortion, octave bands, and how far each is from the Drive and the
# Fuzz. render_distortions writes them as WAV files in target/renders (amp_dist_*.wav), all equally loud; with
# AMP_INPUT_WAV=<recording> of that
cargo test -p amp --profile optimised distortions_report -- --ignored --nocapture
cargo test -p amp --profile optimised render_distortions -- --ignored

# The Swell (#810): when it starts a new note in recordings of a dry guitar at Sens 0, 5 and 10, and its cost; each
# recording through the pedal alone goes to target/renders (amp_swell_alone_*.wav). render_swell writes it in front of
# and behind three amps (amp_swell_*.wav)
AMP_INPUT_WAV=<a.wav:b.wav> cargo test -p amp --profile optimised swell_picks_report -- --ignored --nocapture
AMP_INPUT_WAV=<a.wav> cargo test -p amp --profile optimised render_swell -- --ignored

# The Freeze (#816): how well it holds each strummed chord of a recording (made-up ones without AMP_INPUT_WAV) through
# four amps, on either side of them: colour, steadiness, level and the largest step as it comes. Then its cost. render_freeze
# writes it in front of and behind three amps (amp_freeze_*.wav), stepped on at the seconds in AMP_STEPS
AMP_INPUT_WAV=<a.wav> cargo test -p amp --profile optimised freeze_report -- --ignored --nocapture
cargo test -p amp --profile optimised freeze_cost_report -- --ignored --nocapture
AMP_INPUT_WAV=<a.wav> AMP_STEPS=1,9 cargo test -p amp --profile optimised render_freeze -- --ignored

# Compressor, fuzz and modulation pedals by themselves: what they do per setting, and their cost.
cargo test -p amp --release comp_report -- --ignored --nocapture

# Pitch shifter pedal: level of the shifted note, latency per Tracking, and cost, with the pedal
# off and at -12, 0 and +12 semitones.
cargo test -p amp --release pitch_report -- --ignored --nocapture

# EQ pedal: gain per band at the dials' ends and middle, Mid across Freq, the largest step of a
# sweep of the dials against the signal's own, and cost on either side of the amp.
cargo test -p amp --release eq_report -- --ignored --nocapture

# Wah pedal: peak, width and height of the response at the rocker's heel, middle and toe and
# three Bite settings, the level through the sweep, Auto mode's opening and return, and cost.
cargo test -p amp --release wah_report -- --ignored --nocapture
cargo test -p amp --release fuzz_report -- --ignored --nocapture
cargo test -p amp --release fuzz_voicing_report -- --ignored --nocapture
cargo test -p amp --release mods_report -- --ignored --nocapture

# The metronome's three sounds, in 4/4 and 6/8, at -12 and 0 dB, as WAV files in
# target/renders (amp_metronome_*.wav), with their peaks: to listen to the downbeat and the level
cargo test -p amp --release render_metronome -- --ignored --nocapture

# Tuner: error in cents per note and signal, time to the first reading, drift, cost.
cargo test -p amp --release tuner_report -- --ignored --nocapture

# The player's cabinets: cost per length and rate, latency, what loading does to a response.
cargo test -p amp --release user_cab_report -- --ignored --nocapture

# Long cabinets: direct FIR against the tail, per length and rate; error, evenness, swaps.
cargo test -p amp --release convolver_report -- --ignored --nocapture

# How far apart the built-in cabinets are: octave bands of a guitar through Clear and
# Thunder and each one, and the difference of every pair. render_speakers writes the same
# as WAV files in target/renders (amp_cab_*.wav), to hear them side by side.
cargo test -p amp --release speaker_report -- --ignored --nocapture
cargo test -p amp --release render_speakers -- --ignored

# What the Cab Mic and Cab Res dials do on every cabinet (#591): dB at 100 Hz to 6 kHz at 0, 2.5, 5, 7.5, 9 and 10,
# the change of the 1 to 4 kHz band (Mic) and of the 60 to 400 Hz band (Res), and the ends of each dial.
cargo test -p amp --release cab_dial_report -- --ignored --nocapture

# How far the Presence, Gain, Bass and Treble dials reach (#613): for every amp with its own cabinet, one riff at the reference
# level, the other dials at 5, the dial at 2 against 8: the change of loudness, the largest change of any octave band with the
# level taken out (and its centre), the same over the dial's own bands (Presence 2 to 8 kHz, Bass 62 to 500 Hz, Treble 1 to 8 kHz),
# and the crest and the distortion of a held 220 Hz note at 2 and 8. `chain/tests/dial_reach.rs`
cargo test -p amp --release dial_reach_report -- --ignored --nocapture

# The Gain dial along its length (#613): the distortion of a held 220 Hz note at Gain 0, 2, 4, 5, 6, 7, 8, 9 and 10 for every amp
# with its own cabinet, and the loudness of the riff against Gain 5 at the same settings
cargo test -p amp --release gain_reach_report -- --ignored --nocapture

# What makes a sound clear or blurred: octave bands of a guitar, and how much of two notes a
# major third apart lies between their harmonics (what a clipper adds to a chord), for each amp
# at Gain 3, 5 and 7 with and without its cabinet, and for Clear, Roar and Thunder through each
# built-in cabinet. A cabinet only re-weights what the amp made: it moves the figure by a few dB.
cargo test -p amp --release clarity_report -- --ignored --nocapture

# The amps' own and the built-in cabinets as 48 kHz WAV files in
# target/renders/cabinets (cab_report prints their levels per frequency).
cargo test -p amp --release export_cabinets -- --ignored --nocapture

# A DI guitar through each amp and setting, as WAV files in target/renders (amp_*.wav).
# Optional: AMP_INPUT_WAV=<recording>. render_effects writes the effects alone (amp_fx_*.wav),
# render_presets every preset (amp_preset_*.wav) and all of them in a row, render_comp and
# render_mods those pedals alone (amp_comp_*.wav, amp_mod_*.wav)
cargo test -p amp --release render_wavs -- --ignored
cargo test -p amp --release render_effects -- --ignored
cargo test -p amp --release render_presets -- --ignored
cargo test -p amp --release render_comp -- --ignored
cargo test -p amp --release render_mods -- --ignored
```
