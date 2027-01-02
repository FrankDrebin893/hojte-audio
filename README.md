# Højte Audio

Free plugins for your DAW, and a piano practice app. All open source, with no sign-up and no ads.

- **Højte DSP**: six plugins for guitar, drums, bass and keys, each drawn as a stompbox. VST3 and
  CLAP, for Windows, macOS and Linux. The rest of this page is about them.
- **[Højte Piano](piano/)**: a Windows app that plays your MIDI keyboard through a SoundFont or
  SFZ piano and names the chord you hold ([its page](https://hojte.net/hojte-audio/piano/)).

**[The page, with sound examples and downloads](https://hojte.net/hojte-audio/)** ·
**[Latest release](https://github.com/FrankDrebin893/hojte-audio/releases/latest)**

[![The Guitar Amp](site/img/guitar-amp.png)](https://hojte.net/hojte-audio/dsp/#guitar-amp)

| | | |
|---|---|---|
| [![The Drum Synth](site/img/drum-synth.png)](https://hojte.net/hojte-audio/dsp/#drum-synth) | [![The Pitch Shifter](site/img/pitch-shifter.png)](https://hojte.net/hojte-audio/dsp/#pitch-shifter) | [![The Bass Synth](site/img/bass-synth.png)](https://hojte.net/hojte-audio/dsp/#bass-synth) |
| [![The Shimmer Pad](site/img/shimmer-pad.png)](https://hojte.net/hojte-audio/dsp/#shimmer-pad) | [![The Glass Bells](site/img/glass-bells.png)](https://hojte.net/hojte-audio/dsp/#glass-bells) | |

## The Højte DSP plugins

**Guitar Amp** (`plugins/amp`). A guitar amp and a pedal board in one plugin. Seventeen amps of our
own design, each with its own cabinet (Clear is clean, Roar is a crunch, Thunder is high gain, and
there are fourteen more), and seventeen pedals that can be dragged into another order: gate, wah, fuzz,
pitch, compressor, overdrive, two distortions, bitcrusher, ring modulator, phaser, chorus, flanger,
tremolo, EQ, delay and reverb. Run two amps at once if one feels lonely. The cabinet is heard through one of five microphones, or is your own
impulse response. It has presets, a looper, a tuner, a metronome and level meters, and adds 0.1 to
0.3 ms of latency.

**Drum Synth** (`plugins/drums`). A full drum kit with no samples: every sound is made in the
plugin. It has four kits (Rock, Jazz, Metal and Groove) and a General MIDI drum map, and the
hi-hat follows an electronic kit's pedal. Playing harder changes the sound, not only the level.
Besides the stereo mix it has six stereo outputs, one per group, for a host with multi-out.

**Pitch Shifter** (`plugins/pitch_shifter`). Shifts a guitar by -12 to +12 semitones for live
playing. The delay is set by a knob and is the same for every note: 10.7 ms at the default.

**Bass Synth** (`plugins/bass`). A plucked string bass, one note at a time, with two voices:
Metal is picked, Groove is played with a finger and slides between notes that overlap.

**Shimmer Pad** (`plugins/pad`). A slow ambient pad of detuned saws and breath, with a chorus
and a large hall whose tail comes back an octave up.

**Glass Bells** (`plugins/bells`). Soft glassy bells with a ping-pong delay and a hall.

## Install

Download the zip for your system from the [page](https://hojte.net/hojte-audio/)
or the [latest release](https://github.com/FrankDrebin893/hojte-audio/releases/latest), and copy
the `.vst3` or the `.clap` to its folder:

| System | VST3 | CLAP |
|--------|------|------|
| Windows | `C:\Program Files\Common Files\VST3` | `C:\Program Files\Common Files\CLAP` |
| macOS | `~/Library/Audio/Plug-Ins/VST3` | `~/Library/Audio/Plug-Ins/CLAP` |
| Linux | `~/.vst3` | `~/.clap` |

On macOS, run `xattr -dr com.apple.quarantine <the file you copied>` once afterwards, or use
`HojtDSP-macos.pkg` from the release (unsigned: Open Anyway in Privacy & Security; untested, nobody has
installed it on a Mac yet). The macOS and Linux builds come from the build server and have not been
tried in a DAW yet.

## Build from source

Requires [Rust](https://rustup.rs/). On Linux also the packages listed in
[.github/workflows/ci.yml](.github/workflows/ci.yml).

```bash
# VST3 and CLAP bundles in target/bundled
cargo xtask bundle pitch_shifter --release
cargo xtask bundle drums --release
cargo xtask bundle amp --release
cargo xtask bundle bass --release
cargo xtask bundle pad --release
cargo xtask bundle bells --release

# Every bundle carries its plugin's artwork: a bundle without it was built from other sources
cargo xtask check-art

# Tests
cargo test --workspace

# A plugin's window as a program, without a DAW and without sound
cargo run -p amp --features standalone -- --backend dummy
```

On Windows, `scripts/install.ps1` builds the VST3 bundles from your checkout and installs them
(all six, or name some: `scripts/install.ps1 amp drums`; add `-main` to fetch and build the
latest `origin/main`). Close the DAW first.

The plugins are written in Rust on [NIH-plug](https://github.com/robbert-vdh/nih-plug).
[CLAUDE.md](CLAUDE.md) describes the suite, and `plugins/<name>/CLAUDE.md` how each plugin works,
its parameters and the tools for working on its sound. [CHANGELOG.md](CHANGELOG.md) says what
changed in each release.

## Licence

Copyright (c) 2026 Rasmus Højte. Free software under the
[GNU General Public License](LICENSE), version 3 or later. The name Højte and its logo are not
part of that licence, and third-party components keep their own: see [NOTICE.md](NOTICE.md).
Højte Piano, in `piano/`, is under the [MIT licence](piano/LICENSE), with its own
[third-party notices](piano/THIRD-PARTY-NOTICES.txt).
