# Glass Bells

Loaded when working in `plugins/bells`. The suite-wide rules are in the root `CLAUDE.md`.

Soft glassy bells for sparse lines far behind a mix. MIDI in, stereo out, twelve voices; a
bell rings out by itself, so note-off does nothing. Ported from `prototypes/jsfx`.

- `src/lib.rs` - Plugin entry point, parameters. Reads them once per block into `BellSettings`
- `src/bells.rs` - `GlassBells`: voices (a sine bent by another at 3.5 times its pitch, and an
  octave partial), ping-pong delay, the hall (`suite_common::dsp::Hall`)
- `src/editor.rs` - egui GUI: pine green pedal, eleven knobs, Delay, Sync and Reverb footswitches.
  While Sync is on, the delay's Time knob, in the same place, picks Delay Note

How it behaves:

- The glass of a strike (how far the modulator bends the tone) fades in 0.35 s, faster than
  the tone; Brightness and velocity set how much there is
- Decay is the time the A above middle C takes to fall by 40 dB; lower bells ring longer
- Each note has its own place between the speakers. The delay takes the bells in on the left
  and bounces them right and back, each bounce a little darker
- A new bell takes a voice that has rung out, or else the one struck longest ago
- All sound off stops bells and tails at once
- The mod wheel (CC 1, any channel; `set_wheel`, not a parameter, so no id) raises Brightness:
  the value a strike uses is `brightness + wheel * (1 - brightness)`, so a full wheel reaches the
  top whatever the knob says. It is read when a bell is struck, so a bell already ringing keeps its
  glass. The wheel is followed over about 30 ms. At 0 the sound is bit-for-bit what it was; the
  knob does not move on screen. Reset keeps the wheel where it is
- The pitch-wheel (`MidiPitchBend`, any channel; `set_bend_wheel`, 8192 exactly centre through
  `suite_common::midi::wheel_position`) bends every bell, ringing or struck from now on, by
  `wheel * Bend` semitones (`bend`, 1-12 st, 2; a setting of the player's keyboard). The target is
  followed per sample over 5 ms, and one ratio, exactly 1.0 at centre, multiplies the carrier's step
  before the modulator (3.5 times) and the octave partial (2 times) are made from it, so the glass keeps
  its shape. The decay, glass fade and pan are not touched; the delay and the hall repeat what they were
  fed, so an echo of a bell struck before the bend keeps its pitch. The top bell (note 96) at +12 st
  has its modulator at 14.65 kHz, under Nyquist at 44.1 kHz. Reset keeps the wheel where it is
- The delay time glides when its knob is turned, and when the song's tempo moves while Sync is
  on. The tempo is read from the host only while Sync is on; with none, the Time knob's ms.
  The footswitches fade in 10 ms; with Delay off the echoes are out of the hall as well

| Parameter (id) | Range | Default | Description |
|-----------|-------|---------|-------------|
| Volume (`volume`) | -40 to +12 dB | -8 dB | Output level |
| Brightness (`brightness`) | 0-100 % | 45 % | Glass in the strike |
| Decay (`decay`) | 0.3-10 s | 3 s | How long a bell rings |
| Attack (`attack`) | 0.5-50 ms | 6 ms | Fade in of the strike |
| Dry (`dry`) | 0-100 % | 55 % | Level of the bells themselves |
| Delay (`delay_on`) | on / off | on | |
| Delay Time, Feedback, Mix (`delay_time`, `delay_feedback`, `delay_mix`) | 50-1500 ms, 0-90 %, 0-100 % | 445 ms, 45 %, 35 % | |
| Delay Sync (`delay_sync`) | on / off | off | The echoes follow the song's tempo: the Time knob picks Delay Note, and the time is `60000 / bpm` times the note's beats (`suite_common::dsp::delay_time_ms`), kept to 50-1500 ms |
| Delay Note (`delay_note`) | 1/4, 1/8 dotted, 1/8, 1/8 triplet, 1/16 | 1/8 dotted | The note value while Sync is on (`suite_common::dsp::NoteValue`, shared with the amp); a new one goes at the end |
| Reverb (`reverb_on`) | on / off | on | |
| Reverb Decay, Mix (`reverb_decay`, `reverb_mix`) | 0.5-20 s, 0-100 % | 6 s, 50 % | |
| Bend (`bend`) | 1-12 st | 2 st | How far the pitch-bend wheel goes at its end |

Tests sit next to the code (`bells.rs`): tuning at several rates, envelopes, voice stealing, the effects and their switches, bounded output with everything up. Two ignored tests are tools for working on the sound:

```bash
# Level, tuning and brightness per note, and the cost
cargo test -p bells --release bells_report -- --ignored --nocapture

# WAV file in target/renders: bells.wav
cargo test -p bells --release render_wavs -- --ignored
```
