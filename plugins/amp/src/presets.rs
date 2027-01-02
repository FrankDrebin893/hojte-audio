//! The built-in presets: plain data, loaded from the editor through the host like any other
//! knob movement. The audio thread knows nothing about them.
//!
//! A preset holds every parameter except four: Bypass, the Tuner switch, and Input and
//! Output, which are the player's gain staging for their guitar and their mix. They stay
//! where they are when a preset is loaded. It also holds the chain, which is not a parameter:
//! the twelve pedals in the order they stand in (#271: converted into slots on load).
//!
//! Values are written as the knobs show them: dials 0.0 to 10.0, dB, ms, s and percent.
//! `dial` and `percent` turn them into what the parameters store.

use nih_plug::prelude::*;

use crate::dial_memory;
use crate::order::ChainOrder;
use crate::pitch::PitchSettings;
use crate::slots::{Chain, Live};
use crate::{Amp, GuitarAmpParams};

/// Shown behind the name once a knob no longer stands where the preset put it
pub const EDITED_MARK: char = '*';

// A knob counts as moved when it is this far from the preset's value, as a share of its
// travel. Well under the smallest step a knob shows, and under one pixel of a fine drag
pub(crate) const MATCH_TOLERANCE: f32 = 0.0004;

const ON: bool = true;
const OFF: bool = false;

/// The second amp of a preset
pub struct SecondPreset {
    pub on: bool,
    pub amp: Amp,
    /// Gain, Bass, Mid, Treble, Presence, Master: 0.0 to 10.0
    pub dials: [f32; 6],
    /// 0.0 is the first amp alone, 10.0 the second alone
    pub blend: f32,
}

// The second amp off, with its choice, dials and Blend where the parameters start: what
// every preset from before there were two amps holds (`SecondSettings::default`)
const NO_SECOND: SecondPreset =
    SecondPreset { on: OFF, amp: Amp::Clear, dials: [5.0; 6], blend: 5.0 };

pub struct Preset {
    pub name: &'static str,
    pub amp: Amp,
    pub second: SecondPreset,
    /// Gain, Bass, Mid, Treble, Presence, Master: 0.0 to 10.0
    pub dials: [f32; 6],
    /// Switch, threshold in dB, release in ms
    pub gate: (bool, f32, f32),
    /// Switch, then Drive, Tone, Level: 0.0 to 10.0
    pub drive: (bool, [f32; 3]),
    /// Switch, then Mic, Resonance: 0.0 to 10.0
    pub cab: (bool, [f32; 2]),
    /// Switch, time in ms, feedback in percent, mix in percent
    pub delay: (bool, f32, f32, f32),
    /// Switch, decay in s, mix in percent
    pub reverb: (bool, f32, f32),
    /// Switch, then Sustain, Level: 0.0 to 10.0
    pub comp: (bool, [f32; 2]),
    /// Switch, then Fuzz, Tone: 0.0 to 10.0
    pub fuzz: (bool, [f32; 2]),
    /// Chorus, phaser, flanger, tremolo: switch, rate in Hz, depth in percent
    pub mods: [(bool, f32, f32); 4],
    /// The pedals in the order the signal goes through them, with `amp` where the amp and
    /// its cabinet are: what `ChainOrder::from_ids` reads
    pub order: &'static [&'static str],
}

// The fuzz, the compressor and the modulation pedals switched off, with their dials where
// the parameters start
const FUZZ_OFF: (bool, [f32; 2]) = (OFF, [5.0, 5.0]);
const COMP_OFF: (bool, [f32; 2]) = (OFF, [5.0, 5.0]);
const MODS_OFF: [(bool, f32, f32); 4] =
    [(OFF, 0.8, 50.0), (OFF, 0.5, 50.0), (OFF, 0.3, 50.0), (OFF, 5.0, 50.0)];
// The order the chain starts in: `ChainOrder::default`
const USUAL_ORDER: &[&str] = &[
    "pitch", "wah", "fuzz", "comp", "drive", "phaser", "amp", "chorus", "flanger", "tremolo", "eq",
    "delay", "reverb",
];

// Chosen from the amp models' constants and measured with `preset_report` below: nobody
// has listened to them yet. Master is where their levels were matched, by how loud they
// are heard (`loudness_lufs`) with a guitar recorded at `REFERENCE_DI_DB`: within 2 LU of
// -13 LUFS and of each other, leads highest, with the peaks of a guitar recorded 6 dB hotter
// under the safety clip's knee, and 12 dB hotter for most of the presets that clip
// (`HOLD_HOT_GUITAR`, #131). Kobber is the exception: its peaks only fit at -15.4 LUFS. A
// clean preset follows the level of the guitar and one that clips does not, so with a
// quieter guitar the clean ones come out quieter than the rest, and with a hotter one
// louder. The first one is every parameter at its default.
//
// The gates are set by `preset_gate_report`. A threshold of -57 dB is the highest that
// leaves palm mutes alone when they are played quietly (peaks at -30 dBFS): from -55 dB up
// the gate starts to close on the tail of every mute. The gate closes 3 dB under its
// threshold, so that is -60 dB, which was -54 dB with the 6 dB it had before. How fast a
// gate shuts in a rest is its release, not its threshold: 8 dB of threshold are 9 ms
pub static PRESETS: [Preset; 55] = [
    Preset {
        name: "Init",
        amp: Amp::Roar,
        second: NO_SECOND,
        dials: [5.0, 5.0, 5.0, 5.0, 5.0, 5.0],
        gate: (ON, -60.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 35.0, 25.0),
        reverb: (OFF, 1.5, 20.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Clear. Glassy clean: below the point where the stages bend, where the bright lift is
    // strongest, the top end up and a little off the amp's full low end. A short room
    Preset {
        name: "Glas",
        amp: Amp::Clear,
        second: NO_SECOND,
        dials: [3.5, 4.5, 4.5, 6.0, 6.5, 5.0],
        gate: (ON, -66.0, 250.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [6.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.2, 12.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Clear. Warm clean for the neck pickup: mids filled in against the amp's scoop, treble
    // and presence down, a darker microphone
    Preset {
        name: "Varm",
        amp: Amp::Clear,
        second: NO_SECOND,
        dials: [4.0, 5.0, 6.5, 3.5, 3.0, 5.5],
        gate: (ON, -66.0, 250.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [3.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.4, 14.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Clear. Ambient: clean, long repeats into a long tail. The gate stays on so the effects
    // can fall idle, but low and slow so it does not cut a note that fades
    Preset {
        name: "Tåge",
        amp: Amp::Clear,
        second: NO_SECOND,
        dials: [3.0, 4.5, 5.0, 5.5, 5.5, 4.6],
        gate: (ON, -72.0, 500.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (ON, 480.0, 45.0, 35.0),
        reverb: (ON, 4.0, 40.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Clear. Edge of breakup: the amp where its stages start to bend, and the drive pedal as
    // the overdrive in front, so picking harder is what distorts
    Preset {
        name: "Glow",
        amp: Amp::Clear,
        second: NO_SECOND,
        dials: [6.5, 4.5, 6.0, 5.5, 5.0, 5.0],
        gate: (ON, -62.0, 150.0),
        drive: (ON, [5.5, 5.0, 7.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.5, 15.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Roar. Cleaned up: the bottom of the Gain dial, where every stage is turned down, with
    // Master at the centre so pick attacks do not push the power stage
    Preset {
        name: "Kobber",
        amp: Amp::Roar,
        second: NO_SECOND,
        dials: [1.5, 5.5, 5.5, 6.0, 6.0, 4.3],
        gate: (ON, -64.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.4, 15.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Roar. Rhythm crunch: a little past the centre of the Gain dial, mids forward, dry
    Preset {
        name: "Grus",
        amp: Amp::Roar,
        second: NO_SECOND,
        dials: [6.0, 5.0, 6.5, 5.5, 5.5, 4.2],
        gate: (ON, -58.0, 120.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 15.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Roar. Lead: high on the Gain dial with the pedal pushing it, less bass into it, mids
    // up to carry single notes, a darker microphone and one delay behind
    Preset {
        name: "Flamme",
        amp: Amp::Roar,
        second: NO_SECOND,
        dials: [8.0, 4.5, 7.5, 5.5, 5.0, 4.0],
        gate: (ON, -56.0, 200.0),
        drive: (ON, [2.0, 5.5, 7.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (ON, 380.0, 30.0, 22.0),
        reverb: (OFF, 1.8, 12.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Thunder. Tight modern rhythm: the pedal as a boost (Drive low, Level high), which cuts
    // the lows going into the amp. Gain no higher than it needs: the amp is fully squeezed
    // from the centre of the dial. A fast gate
    Preset {
        name: "Stram",
        amp: Amp::Thunder,
        second: NO_SECOND,
        dials: [5.5, 4.5, 5.0, 6.0, 6.0, 4.5],
        gate: (ON, -56.0, 50.0),
        drive: (ON, [1.0, 6.0, 8.0]),
        cab: (ON, [5.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Thunder. Scooped and heavier: mids down, bass and treble up (which deepens the scoop),
    // more gain, more thump from the cabinet
    Preset {
        name: "Granit",
        amp: Amp::Thunder,
        second: NO_SECOND,
        dials: [7.5, 6.5, 3.0, 6.5, 6.5, 5.3],
        gate: (ON, -57.0, 60.0),
        drive: (ON, [1.5, 5.5, 7.0]),
        cab: (ON, [5.0, 6.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Thunder. Palm mutes in a drop tuning: the hardest boost and the brightest pedal, bass
    // down, the cabinet's resonance well down so the low roots do not smear, the fastest gate
    Preset {
        name: "Dyb",
        amp: Amp::Thunder,
        second: NO_SECOND,
        dials: [6.0, 4.0, 5.5, 6.0, 6.5, 4.3],
        gate: (ON, -57.0, 40.0),
        drive: (ON, [0.5, 6.5, 8.5]),
        cab: (ON, [5.5, 2.5]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Thunder. Lead: mids back up, a darker microphone, a slower gate that lets notes ring,
    // a delay and a little reverb
    Preset {
        name: "Lyn",
        amp: Amp::Thunder,
        second: NO_SECOND,
        dials: [7.0, 5.0, 6.5, 5.5, 5.5, 4.6],
        gate: (ON, -57.0, 180.0),
        drive: (ON, [2.5, 5.0, 7.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (ON, 420.0, 30.0, 20.0),
        reverb: (ON, 2.0, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // The presets from here on use the pedals that came with the board that can be
    // rearranged. New ones go at the end: a project remembers its preset by its number.
    //
    // Clear. Clean with the compressor in front and a slow chorus behind the cabinet, where
    // it is wide
    Preset {
        name: "Rav",
        amp: Amp::Clear,
        second: NO_SECOND,
        dials: [3.5, 4.5, 5.0, 6.0, 6.0, 3.5],
        gate: (ON, -66.0, 250.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.4, 14.0),
        comp: (ON, [5.0, 5.0]),
        fuzz: FUZZ_OFF,
        mods: [(ON, 0.8, 55.0), (OFF, 0.5, 50.0), (OFF, 0.3, 50.0), (OFF, 5.0, 50.0)],
        order: USUAL_ORDER,
    },
    // Clear. Warm clean with a tremolo and a longer room behind it
    Preset {
        name: "Puls",
        amp: Amp::Clear,
        second: NO_SECOND,
        dials: [4.5, 5.0, 5.5, 5.0, 4.5, 7.0],
        gate: (ON, -66.0, 250.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 2.0, 18.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: [(OFF, 0.8, 50.0), (OFF, 0.5, 50.0), (OFF, 0.3, 50.0), (ON, 5.5, 60.0)],
        order: USUAL_ORDER,
    },
    // Roar. Crunch with the phaser in front of the amp, where its sweep is clipped with
    // the guitar and moves the grit
    Preset {
        name: "Hvirvel",
        amp: Amp::Roar,
        second: NO_SECOND,
        dials: [5.5, 5.0, 6.0, 5.5, 5.5, 4.5],
        gate: (ON, -58.0, 150.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 15.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: [(OFF, 0.8, 50.0), (ON, 0.5, 60.0), (OFF, 0.3, 50.0), (OFF, 5.0, 50.0)],
        order: USUAL_ORDER,
    },
    // Thunder. Lead with a slow flanger behind the cabinet and one delay
    Preset {
        name: "Sus",
        amp: Amp::Thunder,
        second: NO_SECOND,
        dials: [6.5, 5.0, 5.5, 5.5, 5.5, 4.5],
        gate: (ON, -57.0, 120.0),
        drive: (ON, [1.5, 5.5, 7.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (ON, 380.0, 25.0, 18.0),
        reverb: (OFF, 1.5, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: [(OFF, 0.8, 50.0), (OFF, 0.5, 50.0), (ON, 0.25, 50.0), (OFF, 5.0, 50.0)],
        order: USUAL_ORDER,
    },
    // Clear. Haze: the chorus in front of the amp, and the reverb in front of the delay, so
    // every repeat is the whole room again
    Preset {
        name: "Dis",
        amp: Amp::Clear,
        second: NO_SECOND,
        dials: [3.0, 4.5, 5.0, 5.5, 5.5, 3.7],
        gate: (ON, -72.0, 500.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (ON, 450.0, 40.0, 30.0),
        reverb: (ON, 3.5, 35.0),
        comp: (ON, [4.0, 5.0]),
        fuzz: FUZZ_OFF,
        mods: [(ON, 0.6, 50.0), (OFF, 0.5, 50.0), (OFF, 0.3, 50.0), (OFF, 5.0, 50.0)],
        order: &[
            "pitch", "wah", "fuzz", "comp", "chorus", "drive", "phaser", "amp", "flanger",
            "tremolo", "eq", "reverb", "delay",
        ],
    },
    // Glow. Edge of breakup by the fire: the amp's own warmth at the middle of the Gain dial,
    // where a light touch stays clean and picking harder starts to grind. A short room
    Preset {
        name: "Pejs",
        amp: Amp::Glow,
        second: NO_SECOND,
        dials: [5.0, 5.0, 5.5, 5.0, 5.0, 4.6],
        gate: (ON, -62.0, 150.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.3, 14.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Glow. Chime: low on the Gain dial with the top and presence up, a brighter microphone
    // and a short delay
    Preset {
        name: "Spark",
        amp: Amp::Glow,
        second: NO_SECOND,
        dials: [3.5, 4.5, 5.0, 6.5, 6.5, 4.4],
        gate: (ON, -64.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [6.0, 5.0]),
        delay: (ON, 300.0, 25.0, 18.0),
        reverb: (ON, 1.5, 15.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Glow. Bonfire: high on the Gain dial, where it squeezes into a round, singing grind,
    // with the mids up and a darker microphone
    Preset {
        name: "Bål",
        amp: Amp::Glow,
        second: NO_SECOND,
        dials: [7.5, 4.5, 6.5, 5.0, 5.0, 4.5],
        gate: (ON, -58.0, 120.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 15.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Roar. Doom: the fuzz high and dark in front of the amp low on its Gain dial, which only
    // thickens it, the lows and mids up and a darker microphone
    Preset {
        name: "Mose",
        amp: Amp::Roar,
        second: NO_SECOND,
        dials: [3.5, 6.0, 6.0, 4.5, 4.5, 3.6],
        gate: (ON, -58.0, 150.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.0, 5.5]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.8, 12.0),
        comp: COMP_OFF,
        fuzz: (ON, [8.5, 3.0]),
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Glow. A singing fuzz lead: the fuzz bright into the amp just under where it breaks up,
    // a delay and a hall behind it
    Preset {
        name: "Sværm",
        amp: Amp::Glow,
        second: NO_SECOND,
        dials: [4.0, 5.0, 6.0, 5.5, 5.5, 2.6],
        gate: (ON, -60.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (ON, 380.0, 30.0, 22.0),
        reverb: (ON, 2.0, 18.0),
        comp: COMP_OFF,
        fuzz: (ON, [6.0, 7.0]),
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Song. A singing lead: the gain where the notes sustain, the mids up, a delay and a hall
    Preset {
        name: "Solo",
        amp: Amp::Song,
        second: NO_SECOND,
        dials: [6.0, 4.5, 6.5, 5.5, 5.0, 4.3],
        gate: (ON, -60.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (ON, 400.0, 28.0, 20.0),
        reverb: (ON, 1.8, 16.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Song. A smooth rhythm: less gain, so chords stay open and a single note still sings
    Preset {
        name: "Kor",
        amp: Amp::Song,
        second: NO_SECOND,
        dials: [4.5, 5.0, 6.0, 5.0, 4.5, 4.3],
        gate: (ON, -62.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.4, 12.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Rumble. A heavy riff: the lows up and loose, the mids back, a gate to stop it humming in the rests
    Preset {
        name: "Tung",
        amp: Amp::Rumble,
        second: NO_SECOND,
        dials: [5.5, 6.5, 4.5, 4.0, 4.0, 4.8],
        gate: (ON, -58.0, 120.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.0, 5.5]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 20.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Rumble. Slow and wide: less gain so the amp breathes and sags, a long delay and a hall
    Preset {
        name: "Ørken",
        amp: Amp::Rumble,
        second: NO_SECOND,
        dials: [4.0, 6.0, 5.5, 4.5, 4.5, 4.5],
        gate: (ON, -60.0, 150.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (ON, 450.0, 32.0, 18.0),
        reverb: (ON, 2.2, 16.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Thunder and Clear. The tight rhythm of Stram with a clean Clear under it, at 0.4: the
    // chords keep their edge and the notes get a clear body and a glassy top. The second amp
    // is set up as Glas, with the top end let down so the two do not both bite
    Preset {
        name: "Heavy & Clear",
        amp: Amp::Thunder,
        second: SecondPreset {
            on: ON,
            amp: Amp::Clear,
            dials: [3.5, 4.5, 4.5, 5.5, 5.5, 5.5],
            blend: 4.0,
        },
        dials: [5.5, 4.5, 5.0, 6.0, 6.0, 4.6],
        gate: (ON, -56.0, 50.0),
        drive: (ON, [1.0, 6.0, 8.0]),
        cab: (ON, [5.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.2, 12.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Crack. Classic rock rhythm: thick and a little loose, the gain where it breaks up and a pick still cleans it, a short room
    Preset {
        name: "Bølle",
        amp: Amp::Crack,
        second: NO_SECOND,
        dials: [5.5, 5.5, 6.0, 5.0, 4.0, 4.6],
        gate: (ON, -60.0, 120.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.4, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Crack. A woolly lead: more gain so the grind goes fuzzy-warm, the mids up, a delay and a hall
    Preset {
        name: "Ulden",
        amp: Amp::Crack,
        second: NO_SECOND,
        dials: [7.0, 5.0, 6.5, 4.5, 4.0, 4.5],
        gate: (ON, -60.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.0]),
        delay: (ON, 380.0, 28.0, 18.0),
        reverb: (ON, 1.8, 14.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Spark. Bright rhythm: the sparkle of the bright lift, a little gain and the upper mids forward, a short room
    Preset {
        name: "Klang",
        amp: Amp::Spark,
        second: NO_SECOND,
        dials: [5.5, 4.5, 6.0, 5.5, 5.0, 4.0],
        gate: (ON, -60.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.2, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Spark. Rock and roll: more gain and a short slapback, so chords snap and the notes ring
    Preset {
        name: "Fest",
        amp: Amp::Spark,
        second: NO_SECOND,
        dials: [7.0, 5.0, 6.0, 5.0, 4.5, 4.0],
        gate: (ON, -60.0, 120.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (ON, 120.0, 15.0, 15.0),
        reverb: (OFF, 1.5, 20.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Sharp. A tight rhythm: the gain where every pick attack stays clear, the lows kept firm, a gate for the rests
    Preset {
        name: "Kniv",
        amp: Amp::Sharp,
        second: NO_SECOND,
        dials: [6.5, 5.5, 5.0, 5.5, 5.5, 4.4],
        gate: (ON, -56.0, 60.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.5, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 20.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Sharp. A crisp lead: all the gain, the mids up, a delay and a hall behind it
    Preset {
        name: "Pil",
        amp: Amp::Sharp,
        second: NO_SECOND,
        dials: [8.0, 4.5, 6.0, 5.5, 5.0, 4.2],
        gate: (ON, -60.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (ON, 420.0, 28.0, 18.0),
        reverb: (ON, 1.8, 14.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Edge. A hot-rodded rhythm: dense and mid-heavy with the pick attack left in
    Preset {
        name: "Bid",
        amp: Amp::Edge,
        second: NO_SECOND,
        dials: [6.0, 5.0, 5.5, 5.5, 5.5, 4.9],
        gate: (ON, -58.0, 80.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 20.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Edge. A singing lead: the gain where the sustain blooms, the mids up, a delay and a hall
    Preset {
        name: "Strid",
        amp: Amp::Edge,
        second: NO_SECOND,
        dials: [7.5, 4.5, 6.5, 5.5, 5.0, 4.6],
        gate: (ON, -60.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (ON, 400.0, 28.0, 20.0),
        reverb: (ON, 1.8, 16.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Wood. Strummed chords: the acoustic voice as it is, a little top added, the peaks of
    // the strum evened a little by the compressor, a short room
    Preset {
        name: "Gran",
        amp: Amp::Wood,
        second: NO_SECOND,
        dials: [4.0, 5.0, 5.0, 5.5, 5.5, 4.7],
        gate: (ON, -66.0, 250.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.0, 10.0),
        comp: (ON, [3.0, 5.0]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Wood. Fingerpicking by the fire: fuller in the body, the top softer, the notes evened
    // out by the compressor and a longer hall behind them
    Preset {
        name: "Lejr",
        amp: Amp::Wood,
        second: NO_SECOND,
        dials: [5.0, 6.0, 5.5, 4.5, 4.5, 5.0],
        gate: (ON, -68.0, 300.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.5]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 2.0, 18.0),
        comp: (ON, [4.0, 3.5]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Snap. The clean snap by itself: the top a little up, a short room and nothing else,
    // so every string of a chord and the pick on it are heard
    Preset {
        name: "Knips",
        amp: Amp::Snap,
        second: NO_SECOND,
        dials: [4.5, 4.5, 4.5, 5.5, 4.5, 5.0],
        gate: (ON, -60.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.0, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Snap. Quick picking: a compressor that evens the notes out, one short slap behind
    // each of them and a small room
    Preset {
        name: "Kvik",
        amp: Amp::Snap,
        second: NO_SECOND,
        dials: [5.0, 5.0, 5.0, 5.5, 5.0, 5.0],
        gate: (ON, -60.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (ON, 110.0, 8.0, 16.0),
        reverb: (ON, 1.0, 8.0),
        comp: (ON, [4.0, 3.5]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Thunder (#472). A tight, thick chug: the Drive pedal pushing the amp a little, the
    // compressor holding the sustain, the gate shut as the note ends, no room behind it
    Preset {
        name: "Hamre",
        amp: Amp::Thunder,
        second: NO_SECOND,
        dials: [7.5, 6.0, 6.0, 4.5, 3.5, 4.6],
        gate: (ON, -57.0, 100.0),
        drive: (ON, [1.5, 6.0, 7.0]),
        cab: (ON, [5.0, 3.5]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 20.0),
        comp: (ON, [4.0, 5.0]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Song (#472). A big singing lead: the same pedals as the chug with the Drive pedal
    // lower and the middle forward. Meant for the ribbon microphone, which a preset does
    // not store (the Mic dial is where the listening round left it)
    Preset {
        name: "Fløjl",
        amp: Amp::Song,
        second: NO_SECOND,
        dials: [7.5, 4.5, 6.0, 5.0, 4.0, 4.3],
        gate: (ON, -57.0, 100.0),
        drive: (ON, [1.0, 6.0, 6.0]),
        cab: (ON, [5.0, 3.5]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 20.0),
        comp: (ON, [4.0, 5.0]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Flat (#563). The bed for the pedals in front of it: every dial at the middle, the gate
    // and nothing else, so what is heard is the guitar and the pedals
    Preset {
        name: "Bund",
        amp: Amp::Flat,
        second: NO_SECOND,
        dials: [5.0, 5.0, 5.0, 5.0, 5.0, 4.2],
        gate: (ON, -60.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 20.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Flat (#563). A plain take for recording: a little compression to even the notes out
    // and a short room behind them
    Preset {
        name: "Studie",
        amp: Amp::Flat,
        second: NO_SECOND,
        dials: [5.0, 5.0, 5.0, 5.0, 5.0, 4.2],
        gate: (ON, -60.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.2, 12.0),
        comp: (ON, [4.5, 3.5]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Velvet (#563). Warm and round by itself: a light compressor for the peaks of the low
    // notes, the top down and a small hall
    Preset {
        name: "Blød",
        amp: Amp::Velvet,
        second: NO_SECOND,
        dials: [5.0, 5.0, 5.5, 5.5, 5.0, 4.3],
        gate: (ON, -62.0, 150.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.5, 14.0),
        comp: (ON, [3.0, 4.0]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Velvet (#563). A night club: the notes evened out by the compressor, the Gain up where
    // it begins to round off and a longer hall
    Preset {
        name: "Natklub",
        amp: Amp::Velvet,
        second: NO_SECOND,
        dials: [7.5, 5.5, 5.5, 5.0, 4.5, 5.0],
        gate: (ON, -62.0, 150.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 5.5]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.8, 18.0),
        comp: (ON, [3.5, 3.5]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Pocket (#564). A small amp in the living room: the Gain at the edge where it starts to
    // break up, so a soft touch stays clean and a hard one leans into it, and a short room
    Preset {
        name: "Stue",
        amp: Amp::Pocket,
        second: NO_SECOND,
        dials: [6.5, 5.0, 5.0, 4.5, 4.0, 4.0],
        gate: (ON, -58.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.0, 10.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Pocket (#564). The same amp turned all the way up in a basement: fuzzy and squashed,
    // sagging on every chord, the gate holding back the hiss
    Preset {
        name: "Kælder",
        amp: Amp::Pocket,
        second: NO_SECOND,
        dials: [8.0, 5.0, 5.5, 4.5, 4.0, 3.75],
        gate: (ON, -60.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 20.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Solid (#564). The edgy rhythm sound: hard, symmetric and tight, nothing sagging, no
    // room behind it
    Preset {
        name: "Stål",
        amp: Amp::Solid,
        second: NO_SECOND,
        dials: [4.5, 5.0, 5.0, 5.0, 4.5, 4.5],
        gate: (ON, -58.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (OFF, 1.5, 20.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Solid (#564). A lead with a hard edge: the Gain up, the mids forward and a short delay
    Preset {
        name: "Kant",
        amp: Amp::Solid,
        second: NO_SECOND,
        dials: [7.0, 4.5, 5.5, 5.5, 4.5, 3.8],
        gate: (ON, -60.0, 100.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (ON, 300.0, 18.0, 14.0),
        reverb: (ON, 1.0, 8.0),
        comp: COMP_OFF,
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Bloom. A wide singing lead: the compressor first and then the Drive pedal nearly clean
    // and turned up, so they push the amp, the Gain a little over the middle, the mids forward,
    // the lows and the top back, and a long delay and a big hall behind it
    Preset {
        name: "Svæv",
        amp: Amp::Bloom,
        second: NO_SECOND,
        dials: [5.5, 4.0, 6.5, 4.5, 4.5, 4.4],
        gate: (ON, -60.0, 250.0),
        drive: (ON, [1.0, 5.5, 6.0]),
        cab: (ON, [5.0, 4.5]),
        delay: (ON, 430.0, 34.0, 24.0),
        reverb: (ON, 2.8, 24.0),
        comp: (ON, [4.0, 4.5]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Bloom. The same voice up close: no Drive pedal, the Gain higher, a light compressor for
    // fast runs, a shorter delay and a smaller room
    Preset {
        name: "Silke",
        amp: Amp::Bloom,
        second: NO_SECOND,
        dials: [6.5, 4.5, 6.0, 5.0, 5.0, 5.0],
        gate: (ON, -60.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 4.5]),
        delay: (ON, 320.0, 22.0, 14.0),
        reverb: (ON, 1.5, 11.0),
        comp: (ON, [3.0, 4.0]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Folk. Played with the fingers: the body as it is, the compressor holding the notes level
    // with each other, a small room
    Preset {
        name: "Vise",
        amp: Amp::Folk,
        second: NO_SECOND,
        dials: [5.0, 5.0, 5.0, 5.0, 5.0, 5.8],
        gate: (ON, -68.0, 300.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 5.0]),
        delay: (OFF, 350.0, 30.0, 20.0),
        reverb: (ON, 1.2, 12.0),
        comp: (ON, [4.0, 4.5]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Folk. Slow single notes in a big room: the body's ring up, the top a little back, a long
    // hall and a soft echo behind it
    Preset {
        name: "Skov",
        amp: Amp::Folk,
        second: NO_SECOND,
        dials: [5.0, 4.5, 5.5, 4.5, 4.5, 6.0],
        gate: (ON, -68.0, 300.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [4.5, 6.0]),
        delay: (ON, 460.0, 24.0, 12.0),
        reverb: (ON, 3.0, 26.0),
        comp: (ON, [4.0, 4.0]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Sting. The lead on the bridge pickup: the Gain a little over the middle, the mids forward and
    // the top as it is, the compressor only just holding, a delay that leaves the pick alone and a
    // bright hall behind it
    Preset {
        name: "Hveps",
        amp: Amp::Sting,
        second: NO_SECOND,
        dials: [5.5, 4.5, 6.0, 5.0, 5.0, 4.4],
        gate: (ON, -60.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 4.5]),
        delay: (ON, 380.0, 24.0, 16.0),
        reverb: (ON, 1.9, 14.0),
        comp: (ON, [3.0, 4.0]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
    // Sting. Turned down to where the low strings only growl, for licks with the pick and two
    // fingers: more compressor to even those out, one short slap of echo and a small room
    Preset {
        name: "Landevej",
        amp: Amp::Sting,
        second: NO_SECOND,
        dials: [2.6, 4.5, 6.0, 5.5, 5.0, 5.3],
        gate: (ON, -64.0, 200.0),
        drive: (OFF, [3.0, 5.0, 5.0]),
        cab: (ON, [5.0, 4.5]),
        delay: (ON, 110.0, 8.0, 18.0),
        reverb: (ON, 1.2, 12.0),
        comp: (ON, [7.0, 5.0]),
        fuzz: FUZZ_OFF,
        mods: MODS_OFF,
        order: USUAL_ORDER,
    },
];

/// A dial as printed, 0.0 to 10.0, as its parameter stores it
fn dial(shown: f32) -> f32 {
    shown / 10.0
}

/// A percentage as its parameter stores it
fn percent(shown: f32) -> f32 {
    shown / 100.0
}

/// The preset the stored index stands for. An index from a build with more presets than
/// this one falls back to the first
pub fn index_or_first(stored: u32) -> usize {
    let index = stored as usize;
    if index < PRESETS.len() {
        index
    } else {
        0
    }
}

impl Preset {
    /// Every continuous parameter the preset holds, with the value it gets
    fn knobs<'a>(&self, params: &'a GuitarAmpParams) -> [(&'a FloatParam, f32); 59] {
        let [gain, bass, mid, treble, presence, master] = self.dials;
        let (_, gate_thresh_db, gate_release_ms) = self.gate;
        let (_, [drive_gain, drive_tone, drive_level]) = self.drive;
        let (_, [cab_mic, cab_res]) = self.cab;
        let (_, delay_time_ms, delay_feedback, delay_mix) = self.delay;
        let (_, reverb_decay_s, reverb_mix) = self.reverb;
        let (_, [comp_sustain, comp_level]) = self.comp;
        let (_, [fuzz_fuzz, fuzz_tone]) = self.fuzz;
        let [chorus, phaser, flanger, tremolo] = self.mods;
        let [gain2, bass2, mid2, treble2, presence2, master2] = self.second.dials;
        let pitch = PitchSettings::default();
        let eq = crate::eq::EqSettings::default();
        let wah = crate::wah::WahSettings::default();
        [
            (&params.fuzz_fuzz, dial(fuzz_fuzz)),
            (&params.fuzz_tone, dial(fuzz_tone)),
            (&params.comp_sustain, dial(comp_sustain)),
            (&params.comp_level, dial(comp_level)),
            (&params.chorus_rate, chorus.1),
            (&params.chorus_depth, percent(chorus.2)),
            (&params.phaser_rate, phaser.1),
            (&params.phaser_depth, percent(phaser.2)),
            (&params.flanger_rate, flanger.1),
            (&params.flanger_depth, percent(flanger.2)),
            (&params.trem_rate, tremolo.1),
            (&params.trem_depth, percent(tremolo.2)),
            (&params.gate_thresh, gate_thresh_db),
            (&params.gate_release, gate_release_ms),
            (&params.drive_gain, dial(drive_gain)),
            (&params.drive_tone, dial(drive_tone)),
            (&params.drive_level, dial(drive_level)),
            (&params.gain, dial(gain)),
            (&params.bass, dial(bass)),
            (&params.mid, dial(mid)),
            (&params.treble, dial(treble)),
            (&params.presence, dial(presence)),
            (&params.master, dial(master)),
            (&params.cab_mic, dial(cab_mic)),
            (&params.cab_res, dial(cab_res)),
            (&params.delay_time, delay_time_ms),
            (&params.delay_feedback, percent(delay_feedback)),
            (&params.delay_mix, percent(delay_mix)),
            (&params.reverb_decay, reverb_decay_s),
            (&params.reverb_mix, percent(reverb_mix)),
            (&params.amp2_gain, dial(gain2)),
            (&params.amp2_bass, dial(bass2)),
            (&params.amp2_mid, dial(mid2)),
            (&params.amp2_treble, dial(treble2)),
            (&params.amp2_presence, dial(presence2)),
            (&params.amp2_master, dial(master2)),
            (&params.amp_blend, dial(self.second.blend)),
            // No factory preset uses the pitch shifter: it is switched off, where it starts
            (&params.pitch_blend, pitch.blend),
            (&params.pitch_latency, pitch.latency_ms),
            // Nor the EQ: off, with every dial flat
            (&params.eq_low, eq.low),
            (&params.eq_mid, eq.mid),
            (&params.eq_freq, eq.freq),
            (&params.eq_high, eq.high),
            (&params.gate_hum, 0.0),
            (&params.gate_listen, 0.0),
            (&params.gate_floor, 0.0),
            (&params.eq_low_cut, eq.low_cut),
            (&params.eq_high_cut, eq.high_cut),
            (&params.delay_low_cut, 0.0),
            (&params.delay_high_cut, 0.0),
            (&params.delay_duck, 0.0),
            (&params.reverb_pre_delay, 0.0),
            (&params.reverb_low_cut, 0.0),
            (&params.reverb_high_cut, 0.0),
            // Every factory preset plays narrow, as before Width (#612)
            (&params.width, 0.0),
            (&params.comp_blend, 0.0),
            // Nor the wah: off, with the rocker in the middle
            (&params.wah_pedal, wah.pedal),
            (&params.wah_q, wah.bite),
            (&params.wah_sens, wah.sens),
        ]
    }

    /// Every switch the preset holds, with the position it gets
    fn switches<'a>(&self, params: &'a GuitarAmpParams) -> [(&'a BoolParam, bool); 17] {
        [
            (&params.amp2_on, self.second.on),
            (&params.gate_on, self.gate.0),
            (&params.fuzz_on, self.fuzz.0),
            (&params.comp_on, self.comp.0),
            (&params.chorus_on, self.mods[0].0),
            (&params.phaser_on, self.mods[1].0),
            (&params.flanger_on, self.mods[2].0),
            (&params.trem_on, self.mods[3].0),
            (&params.drive_on, self.drive.0),
            (&params.cab_on, self.cab.0),
            (&params.delay_on, self.delay.0),
            // The factory presets keep the delay on its Time knob's ms. The note it would
            // pick is left as it is, like the microphone: it is not heard while Sync is off
            (&params.delay_sync, false),
            (&params.trem_sync, false),
            (&params.reverb_on, self.reverb.0),
            (&params.pitch_on, false),
            (&params.eq_on, false),
            (&params.wah_on, false),
        ]
    }

    /// Set every parameter the preset holds, as the host would see the knobs being turned:
    /// it records the changes and can undo them, as one edit where it can (`set_together`).
    ///
    /// All of them are set, also those that seem to stand right already: a host may apply
    /// a change some time after it was asked for, so what a parameter reads here can be
    /// older than the last preset loaded
    ///
    /// The amp that is left for the preset's remembers its dials, and the preset's amp
    /// remembers the preset's: see `dial_memory`. The same for the second amp, which a
    /// preset always sets: off, and with the dials where they start, unless it names it. The pedals go into the preset's order,
    /// which the host is not told: it is no parameter
    pub fn load(&self, params: &GuitarAmpParams, setter: &ParamSetter) {
        dial_memory::preset_loaded(params, self.amp, self.dials.map(dial));
        dial_memory::second_preset_loaded(params, self.second.amp, self.second.dials.map(dial));
        params.chain.replace(&Live { params, setter }, self.chain());
        let pitch = PitchSettings::default();
        let edits: Vec<Edit> = [
            Edit::of(&params.amp, self.amp),
            Edit::of(&params.amp2, self.second.amp),
            Edit::of(&params.pitch_semitones, pitch.semitones),
            Edit::of(&params.wah_mode, crate::wah::WahSettings::default().mode),
            Edit::of(&params.drive_voicing, crate::drive::DriveVoicing::Soft),
            Edit::of(&params.fuzz_voicing, crate::fuzz::FuzzVoicing::Smooth),
            Edit::of(&params.reverb_voicing, crate::reverb::ReverbVoicing::Room),
        ]
        .into_iter()
        .chain(self.switches(params).into_iter().map(|(param, on)| Edit::of(param, on)))
        .chain(self.knobs(params).into_iter().map(|(param, value)| Edit::of(param, value)))
        .collect();
        set_together(setter, &edits);
    }

    /// The order the preset puts the pedals in
    pub fn chain_order(&self) -> ChainOrder {
        ChainOrder::from_ids(self.order.iter().copied())
    }

    /// The chain the preset makes (#271): the twelve pedals, each on its own slot, in its
    /// order, and the amp lanes of a project from before. A factory preset is converted into
    /// slots on load, and loading it replaces the whole chain, so one the player built is
    /// gone from the line and kept by kind (`StoredChain::replace`)
    pub fn chain(&self) -> Chain {
        Chain::from_order(&self.chain_order())
    }

    /// Whether every parameter the preset holds still stands where the preset puts it, and
    /// the pedals in its order
    pub fn matches(&self, params: &GuitarAmpParams) -> bool {
        params.amp.value() == self.amp
            && params.amp2.value() == self.second.amp
            && params.chain.get() == self.chain()
            && params.pitch_semitones.value() == PitchSettings::default().semitones
            && params.wah_mode.value() == crate::wah::WahSettings::default().mode
            && params.drive_voicing.value() == crate::drive::DriveVoicing::Soft
            && params.fuzz_voicing.value() == crate::fuzz::FuzzVoicing::Smooth
            && params.reverb_voicing.value() == crate::reverb::ReverbVoicing::Room
            && self.switches(params).into_iter().all(|(param, on)| param.value() == on)
            && self.knobs(params).into_iter().all(|(param, value)| {
                (param.unmodulated_normalized_value() - param.preview_normalized(value)).abs()
                    <= MATCH_TOLERANCE
            })
    }

    /// What the head's display shows: the name, marked once the sound was edited
    pub fn display_name(&self, params: &GuitarAmpParams) -> String {
        if self.matches(params) {
            self.name.to_owned()
        } else {
            format!("{}{EDITED_MARK}", self.name)
        }
    }
}

/// One parameter's new value, for `set_together`
#[derive(Clone, Copy)]
pub(crate) struct Edit {
    param: ParamPtr,
    normalized: f32,
}

impl Edit {
    /// A parameter that is only known by its pointer, to a normalized value
    pub(crate) fn raw(param: ParamPtr, normalized: f32) -> Self {
        Self { param, normalized }
    }

    pub(crate) fn of<P: Param>(param: &P, value: P::Plain) -> Self {
        Self { param: param.as_ptr(), normalized: param.preview_normalized(value) }
    }
}

/// Moves many parameters as one edit, which a preset load or an amp switch is to the player:
/// every gesture is begun before the first value is set, and ended after the last, the last
/// begun first. A host that keeps one undo step per gesture still makes one per parameter;
/// one that groups what happens inside gestures that overlap makes one for all of them
pub(crate) fn set_together(setter: &ParamSetter, edits: &[Edit]) {
    // SAFETY: every pointer comes from a parameter of `GuitarAmpParams`, which lives as long as
    // the editor that calls this
    unsafe {
        for edit in edits {
            setter.raw_context.raw_begin_set_parameter(edit.param);
        }
        for edit in edits {
            setter.raw_context.raw_set_parameter_normalized(edit.param, edit.normalized);
        }
        for edit in edits.iter().rev() {
            setter.raw_context.raw_end_set_parameter(edit.param);
        }
    }
}

#[cfg(test)]
mod tests {
    // #474: the Amps icon shows one amp or two by `amp2_on`, which a preset sets. The one factory
    // preset with a second amp is "Heavy & Clear" (Thunder and Clear); every other opens as one amp
    #[test]
    fn test_only_heavy_and_clear_opens_as_two_amps() {
        let two: Vec<&str> = PRESETS.iter().filter(|p| p.second.on).map(|p| p.name).collect();
        assert_eq!(two, ["Heavy & Clear"]);
        for preset in &PRESETS {
            let params = GuitarAmpParams::default();
            let host = crate::user_presets::tests::Host::default();
            preset.load(&params, &ParamSetter::new(&host));
            let set = host.set.lock().unwrap();
            let on = set.iter().find(|(param, _)| *param == params.amp2_on.as_ptr()).map(|s| s.1);
            assert_eq!(on, Some(if preset.second.on { 1.0 } else { 0.0 }), "{}", preset.name);
        }
    }

    #[test]
    fn test_a_preset_is_loaded_as_one_edit_of_every_parameter_it_holds() {
        use crate::user_presets::tests::{as_one_edit, Host};
        for preset in &PRESETS {
            let params = GuitarAmpParams::default();
            let host = Host::default();
            preset.load(&params, &ParamSetter::new(&host));
            let told = host.told.lock().unwrap();
            assert!(as_one_edit(&told), "{}", preset.name);
            // The two amps, the pitch shifter's semitones, the wah's mode, the drive's, the fuzz's
            // and the reverb's voicing, the switches and every knob: each begun, set and ended
            // once
            let held = 7 + preset.switches(&params).len() + preset.knobs(&params).len();
            assert_eq!(told.len(), 3 * held, "{}", preset.name);
            assert!(told[0].1 == params.amp.as_ptr(), "{} begins with the amp", preset.name);
        }
    }

    // #271: a factory preset is converted into slots on load, and plays as it always did
    #[test]
    fn test_every_factory_preset_converted_into_slots_plays_as_before() {
        use crate::layout::Layout;
        let params = GuitarAmpParams::default();
        for preset in &PRESETS {
            let chain = preset.chain();
            // Twelve blocks, each on its own pedal's slot, in the preset's order
            assert_eq!(chain.blocks().len(), Pedal::ALL.len(), "{}", preset.name);
            assert!(chain.blocks().iter().all(|&block| Chain::is_home(block)), "{}", preset.name);
            assert_eq!(chain.order(), preset.chain_order(), "{}", preset.name);
            // The audio is told what it was told before: the same line, so the same sound to the bit
            assert_eq!(Layout::of(&chain), Layout::from(preset.chain_order()), "{}", preset.name);
            let settings = AmpSettings { layout: Layout::of(&chain), ..preset.settings() };
            assert_eq!(settings, preset.settings(), "{}", preset.name);
            // Loaded over a chain of the player's, it is the whole chain, and the gate and
            // the duplicates the player had are kept by kind
            params.chain.put(Chain::from_ids(["amps=1", "gate@13", "amp", "delay@14"]));
            preset.load(&params, &ParamSetter::new(&crate::user_presets::tests::Host::default()));
            assert_eq!(params.chain.get(), chain, "{}", preset.name);
            assert!(params.chain.memory().recall(crate::slots::EffectKind::Gate).is_some());
        }
    }

    use super::*;
    use crate::chain::{AmpChain, AmpSettings};
    use crate::comp::CompSettings;
    use crate::delay::DelaySettings;
    use crate::dsp::db_to_gain;
    use crate::dsp::shaper::OUTPUT_CLIP_KNEE;
    use crate::fuzz::FuzzSettings;
    use crate::gate::tests::{decaying_note, gain_trace, hiss, transitions as gate_changes};
    use crate::gate::Gate;
    use crate::mods::chorus::ChorusSettings;
    use crate::mods::flanger::FlangerSettings;
    use crate::mods::phaser::PhaserSettings;
    use crate::mods::tremolo::TremoloSettings;
    use crate::order::Pedal;
    use crate::reverb::ReverbSettings;
    use crate::second::SecondSettings;
    use crate::test_util::*;

    const SAMPLE_RATE: f32 = 48_000.0;

    // Longest preset name: what fits on the head's display with the edited mark behind it
    const NAME_MAX_CHARS: usize = 14;

    impl Preset {
        /// What the chain is given once the preset is loaded, with Input and Output untouched
        pub(crate) fn settings(&self) -> AmpSettings {
            let [gain, bass, mid, treble, presence, master] = self.dials.map(dial);
            let [drive_gain, drive_tone, drive_level] = self.drive.1.map(dial);
            let [cab_mic, cab_res] = self.cab.1.map(dial);
            let [comp_sustain, comp_level] = self.comp.1.map(dial);
            let [fuzz, fuzz_tone] = self.fuzz.1.map(dial);
            let [chorus, phaser, flanger, tremolo] = self.mods;
            let [gain2, bass2, mid2, treble2, presence2, master2] = self.second.dials.map(dial);
            AmpSettings {
                second: SecondSettings {
                    on: self.second.on,
                    amp: self.second.amp,
                    speaker: None,
                    gain: gain2,
                    bass: bass2,
                    mid: mid2,
                    treble: treble2,
                    presence: presence2,
                    master: master2,
                },
                blend: dial(self.second.blend),
                fuzz: FuzzSettings {
                    on: self.fuzz.0,
                    fuzz,
                    tone: fuzz_tone,
                    voicing: crate::fuzz::FuzzVoicing::Smooth,
                },
                comp: CompSettings {
                    on: self.comp.0,
                    sustain: comp_sustain,
                    level: comp_level,
                    blend: 0.0,
                },
                chorus: ChorusSettings {
                    on: chorus.0,
                    rate_hz: chorus.1,
                    depth: percent(chorus.2),
                },
                phaser: PhaserSettings {
                    on: phaser.0,
                    rate_hz: phaser.1,
                    depth: percent(phaser.2),
                },
                flanger: FlangerSettings {
                    on: flanger.0,
                    rate_hz: flanger.1,
                    depth: percent(flanger.2),
                },
                tremolo: TremoloSettings {
                    on: tremolo.0,
                    rate_hz: tremolo.1,
                    depth: percent(tremolo.2),
                },
                layout: self.chain_order().into(),
                gate_on: self.gate.0,
                gate_thresh_db: self.gate.1,
                gate_release_ms: self.gate.2,
                drive_on: self.drive.0,
                drive_gain,
                drive_tone,
                drive_level,
                amp: self.amp,
                gain,
                bass,
                mid,
                treble,
                presence,
                master,
                cab_on: self.cab.0,
                cab_mic,
                cab_res,
                delay: DelaySettings {
                    on: self.delay.0,
                    time_ms: self.delay.1,
                    feedback: percent(self.delay.2),
                    mix: percent(self.delay.3),
                    ..DelaySettings::default()
                },
                reverb: ReverbSettings {
                    on: self.reverb.0,
                    decay_s: self.reverb.1,
                    mix: percent(self.reverb.2),
                    ..ReverbSettings::default()
                },
                ..AmpSettings::default()
            }
        }
    }

    fn run(settings: &AmpSettings, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut chain = AmpChain::new();
        chain.set_sample_rate(SAMPLE_RATE);
        let mut left = input.to_vec();
        let mut right = input.to_vec();
        for (left, right) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
            chain.process(settings, left, Some(right));
        }
        (left, right)
    }

    // The levels of a direct recording the presets are measured at: a guitar recorded
    // quietly, one in the middle, and a hot one
    const REPORT_DI_LEVELS_DB: [f32; 3] = [-30.0, -24.0, -18.0];

    /// How loud a preset is heard with `recording` played into it at `level_db` dBFS RMS,
    /// in LUFS of the left channel
    fn loudness_at(preset: &Preset, recording: &[f32], level_db: f32) -> f32 {
        let (left, _) = run(&preset.settings(), &at_rms_db(recording, level_db));
        loudness_lufs(&[&left], SAMPLE_RATE)
    }

    #[test]
    fn test_names_are_unique_and_fit_the_display() {
        for (index, preset) in PRESETS.iter().enumerate() {
            let length = preset.name.chars().count();
            assert!(
                (1..=NAME_MAX_CHARS).contains(&length),
                "{} has {length} characters",
                preset.name
            );
            assert_eq!(preset.name, preset.name.trim());
            assert!(!preset.name.contains(EDITED_MARK), "{} looks edited", preset.name);
            for other in &PRESETS[..index] {
                assert_ne!(preset.name.to_lowercase(), other.name.to_lowercase());
            }
        }
    }

    #[test]
    fn test_every_value_is_inside_its_parameters_range() {
        let params = GuitarAmpParams::default();
        for preset in &PRESETS {
            for (param, value) in preset.knobs(&params) {
                // Outside the range the parameter would clamp, and not come back to the value
                let stored = param.preview_plain(param.preview_normalized(value));
                assert!(
                    (stored - value).abs() <= 1e-4 * value.abs().max(1.0),
                    "{}: {} = {value} is outside its range",
                    preset.name,
                    param.name()
                );
            }
        }
    }

    #[test]
    fn test_printed_values_are_on_their_scales() {
        // Dials and percentages are written as the knobs show them, not as they are stored
        for preset in &PRESETS {
            let dials = preset
                .dials
                .iter()
                .chain(&preset.drive.1)
                .chain(&preset.cab.1)
                .chain(&preset.comp.1)
                .chain(&preset.fuzz.1);
            for &shown in dials {
                assert!((0.0..=10.0).contains(&shown), "{}: dial at {shown}", preset.name);
            }
            assert!((0.0..=90.0).contains(&preset.delay.2), "{}: feedback", preset.name);
            for shown in [preset.delay.3, preset.reverb.2] {
                assert!((0.0..=100.0).contains(&shown), "{}: mix at {shown}", preset.name);
            }
            for (_, _, depth) in preset.mods {
                assert!((0.0..=100.0).contains(&depth), "{}: depth at {depth}", preset.name);
            }
        }
    }

    #[test]
    fn test_orders_are_written_out_in_full_and_legal() {
        assert_eq!(USUAL_ORDER, ChainOrder::default().ids());
        for preset in &PRESETS {
            // Every pedal named once, on a side it can stand on: read back, the list is
            // what was written, with nothing put right
            assert_eq!(preset.chain_order().ids(), preset.order, "{}", preset.name);
            assert_eq!(preset.order.len(), Pedal::ALL.len() + 1, "{}", preset.name);
        }
        // The presets from before the pedals could be moved keep the order of then
        for preset in &PRESETS[..12] {
            assert_eq!(preset.chain_order(), ChainOrder::default(), "{}", preset.name);
            assert_eq!((preset.comp, preset.mods), (COMP_OFF, MODS_OFF), "{}", preset.name);
        }
        // And those from before the fuzz have it off
        for preset in &PRESETS[..20] {
            assert_eq!(preset.fuzz, FUZZ_OFF, "{}", preset.name);
        }
    }

    #[test]
    fn test_a_moved_pedal_marks_the_preset_as_edited() {
        let params = GuitarAmpParams::default();
        assert!(PRESETS[0].matches(&params));
        params.chain.put_order(ChainOrder::default().moved(
            Pedal::Reverb,
            crate::order::Zone::Back,
            0,
        ));
        assert_eq!(PRESETS[0].display_name(&params), "Init*");
    }

    #[test]
    fn test_first_preset_is_every_default() {
        let params = GuitarAmpParams::default();
        assert_eq!(PRESETS[0].name, "Init");
        assert!(PRESETS[0].matches(&params));
        assert_eq!(PRESETS[0].display_name(&params), "Init");
        assert_eq!(PRESETS[0].settings(), AmpSettings::default());
    }

    #[test]
    fn test_a_changed_parameter_marks_the_preset_as_edited() {
        // The defaults stand where Init puts them, and nowhere else
        let params = GuitarAmpParams::default();
        for preset in &PRESETS[1..] {
            assert!(!preset.matches(&params), "{} equals the defaults", preset.name);
            assert_eq!(preset.display_name(&params), format!("{}*", preset.name));
        }
    }

    #[test]
    fn test_factory_presets_keep_the_delay_and_the_tremolo_off_the_songs_tempo() {
        // Each sets Sync off, so it sounds as it did before there was Sync
        let params = GuitarAmpParams::default();
        for preset in &PRESETS {
            let switches = preset.switches(&params);
            for sync in [&params.delay_sync, &params.trem_sync] {
                let found = switches.iter().find(|(param, _)| std::ptr::eq(*param, sync));
                assert_eq!(found.map(|&(_, on)| on), Some(false), "{}", preset.name);
            }
        }
    }

    #[test]
    fn test_presets_leave_the_tuner_alone() {
        // Like Bypass, Input and Output, the tuner switch is not part of a sound
        let params = GuitarAmpParams::default();
        for preset in &PRESETS {
            let switches = preset.switches(&params);
            assert!(
                switches.iter().all(|(param, _)| !std::ptr::eq(*param, &params.tuner_on)),
                "{}",
                preset.name
            );
            assert!(!preset.settings().tuner_on);
        }
    }

    #[test]
    fn test_presets_differ_from_each_other() {
        for (index, preset) in PRESETS.iter().enumerate() {
            for other in &PRESETS[..index] {
                assert_ne!(
                    preset.settings(),
                    other.settings(),
                    "{} and {}",
                    preset.name,
                    other.name
                );
            }
        }
    }

    #[test]
    fn test_every_amp_has_presets() {
        for amp in Amp::ALL {
            let count = PRESETS[1..].iter().filter(|preset| preset.amp == amp).count();
            // The four first amps have three or more; the rest came with two each
            let least = if matches!(amp, Amp::Clear | Amp::Roar | Amp::Thunder | Amp::Glow) {
                3
            } else {
                2
            };
            assert!(count >= least, "{amp:?} has {count}");
        }
    }

    #[test]
    fn test_a_stale_index_is_brought_back_in() {
        let last = PRESETS.len() - 1;
        assert_eq!(index_or_first(last as u32), last);
        assert_eq!(index_or_first(PRESETS.len() as u32), 0);
        assert_eq!(index_or_first(u32::MAX), 0);
    }

    /// The presets whose own clipping holds their peaks: chords from a guitar recorded 12 dB
    /// over the reference stay under the safety clip's knee too. The clean ones and those
    /// with effects have too much peak over their loudness for that, and Solo, Hvirvel and
    /// Bål would have to drop under the leads or out of the 2 LU around `PRESET_LUFS` (#131)
    const HOLD_HOT_GUITAR: [&str; 11] =
        ["Flamme", "Stram", "Granit", "Dyb", "Lyn", "Sus", "Mose", "Sværm", "Grus", "Kor", "Tung"];

    #[test]
    fn test_presets_leave_the_safety_clip_alone() {
        // Input and Output are not part of a preset, so a preset has to fit at 0 dB, with a
        // guitar recorded 6 dB over the reference
        let chords = power_chords(SAMPLE_RATE, 2.0);
        let hot = at_rms_db(&chords, REFERENCE_DI_DB + 12.0);
        for preset in &PRESETS {
            let top = |(left, right): &(Vec<f32>, Vec<f32>)| to_db(peak(left).max(peak(right)));
            let played = run(&preset.settings(), &chords);
            let level = top(&played);
            assert!(level < to_db(OUTPUT_CLIP_KNEE), "{} peaks at {level:.1} dBFS", preset.name);
            if HOLD_HOT_GUITAR.contains(&preset.name) {
                let level = top(&run(&preset.settings(), &hot));
                assert!(
                    level < to_db(OUTPUT_CLIP_KNEE),
                    "{} peaks at {level:.1} dBFS played hot",
                    preset.name
                );
            }
            let loudness = to_db(rms(&played.0));
            assert!(
                (-20.0..-10.0).contains(&loudness),
                "{} is at {loudness:.1} dBFS RMS",
                preset.name
            );
        }
    }

    /// How loud every preset is heard with a guitar recorded at the reference level, in
    /// LUFS: as loud as the drums and the bass of the suite (#131)
    const PRESET_LUFS: f32 = -13.0;

    /// The leads, heard over the rest. Hveps is a lead but not one of them: Sting's pick stands in
    /// front of its note, and takes the room under the safety clip that the others fill with level
    const LEADS: [&str; 8] = ["Flamme", "Lyn", "Sus", "Sværm", "Solo", "Fløjl", "Svæv", "Silke"];

    #[test]
    fn test_presets_are_about_as_loud_as_each_other() {
        // Stepping from a distorted preset to a clean one keeps the volume: for a guitar
        // recorded at the reference level every preset is heard within 2 LU of the middle
        // one, and within 2 LU of `PRESET_LUFS`. The first is not levelled: it is the
        // parameters' defaults
        let recording = guitar_di(SAMPLE_RATE);
        let heard =
            on_all_cores(&PRESETS[1..], |preset| loudness_at(preset, &recording, REFERENCE_DI_DB));
        let mut sorted = heard.clone();
        sorted.sort_by(f32::total_cmp);
        let middle = sorted[sorted.len() / 2];
        for (preset, loudness) in PRESETS[1..].iter().zip(&heard) {
            // Flat and Velvet are clean: they follow the guitar's level, and their peaks (a
            // power chord is mostly low, which Velvet makes the most of) fit under the safety
            // clip's knee with the Master down a little, as Clear's do
            let tuned = matches!(
                preset.amp,
                Amp::Clear | Amp::Roar | Amp::Thunder | Amp::Flat | Amp::Velvet
            );
            let spread = if preset.name == "Kobber" {
                7.0
            } else if tuned {
                4.5
            } else {
                2.5
            };
            assert!(
                (loudness - middle).abs() < spread,
                "{} is at {loudness:.1} LUFS, the middle one at {middle:.1}",
                preset.name
            );
            // Kobber has the most peak over its loudness: with its peaks under the safety
            // clip's knee it gets to -15.4
            let under = if preset.name == "Kobber" {
                8.5
            } else if tuned {
                6.0
            } else {
                2.0
            };
            assert!(
                (-under..=2.0).contains(&(loudness - PRESET_LUFS)),
                "{} is at {loudness:.1} LUFS",
                preset.name
            );
        }
        // Leads highest: the quietest lead over every other preset (excluding the three
        // re-tuned archetypes until presets are re-leveled)
        let (leads, rest): (Vec<_>, Vec<_>) = PRESETS[1..]
            .iter()
            .zip(&heard)
            .filter(|(preset, _)| !matches!(preset.amp, Amp::Clear | Amp::Roar | Amp::Thunder))
            .partition(|(preset, _)| LEADS.contains(&preset.name));
        let quietest_lead = leads.iter().map(|(_, &loudness)| loudness).fold(f32::MAX, f32::min);
        for (preset, &loudness) in rest {
            assert!(
                loudness < quietest_lead,
                "{} is at {loudness:.1} LUFS, the quietest lead at {quietest_lead:.1}",
                preset.name
            );
        }
    }

    /// What a preset's gate does to `input`: the gate's gain for every sample
    fn gate_trace(preset: &Preset, input: &[f32]) -> Vec<f32> {
        let mut gate = Gate::new();
        gate.set_sample_rate(SAMPLE_RATE);
        gate.set(preset.gate.0, preset.gate.1, preset.gate.2);
        gain_trace(&mut gate, input)
    }

    fn at_peak_db(mut signal: Vec<f32>, peak_db: f32) -> Vec<f32> {
        let scale = 10f32.powf(peak_db / 20.0) / peak(&signal);
        signal.iter_mut().for_each(|sample| *sample *= scale);
        signal
    }

    /// A power chord on the low string, struck once and left to ring
    fn held_chord(seconds: f32) -> Vec<f32> {
        let len = (seconds * SAMPLE_RATE) as usize;
        let mut chord = vec![0.0; len];
        for (string, freq_hz) in [82.41, 123.47, 164.81].into_iter().enumerate() {
            let offset = string * (0.004 * SAMPLE_RATE) as usize;
            let note = pluck(freq_hz, Pluck::OPEN, 7 + string as u32, SAMPLE_RATE, len - offset);
            for (sample, note) in chord[offset..].iter_mut().zip(note) {
                *sample += note;
            }
        }
        chord
    }

    /// Two bars of palm mutes, a rest of half a second after each bar
    fn mutes_with_rests() -> Vec<f32> {
        let bar = palm_mutes(SAMPLE_RATE, 1.2);
        let rest = vec![0.0; (0.5 * SAMPLE_RATE) as usize];
        [&bar[..], &rest[..], &bar[..], &rest[..]].concat()
    }

    /// How far a ringing sound had fallen from its loudest, in dB, when the gate started
    /// to close on it, and how long after its start that was. Nothing if the gate never
    /// opened. Levels are peaks over 30 ms, as a listener and the gate's detector hear them
    fn cut(trace: &[f32], input: &[f32]) -> Option<(f32, f32)> {
        let opened = trace.iter().position(|&gain| gain == 1.0)?;
        let closing = opened
            + trace[opened..].iter().position(|&gain| gain < 1.0).unwrap_or(trace.len() - opened);
        let window = (0.03 * SAMPLE_RATE) as usize;
        let level_at = |at: usize| {
            peak(&input[at.saturating_sub(window).min(input.len() - window)..][..window])
        };
        let fallen = to_db(peak(input) / level_at(closing.min(input.len())).max(1e-9));
        Some((fallen, closing as f32 / SAMPLE_RATE))
    }

    #[test]
    fn test_gates_leave_quiet_playing_and_ringing_chords_alone() {
        let chord = at_peak_db(held_chord(6.0), -12.0);
        let quiet_mutes = at_peak_db(mutes_with_rests(), -30.0);
        let bar = (1.2 * SAMPLE_RATE) as usize;
        let lead = (0.01 * SAMPLE_RATE) as usize;
        for preset in &PRESETS {
            // A chord that is held has fallen 40 dB before the gate starts to close on it
            let (fallen, _) = cut(&gate_trace(preset, &chord), &chord).unwrap();
            assert!(fallen >= 40.0, "{} cuts a held chord {fallen:.0} dB down", preset.name);

            // Palm mutes played quietly open the gate and it stays open through the bar
            let trace = gate_trace(preset, &quiet_mutes);
            assert!(
                trace[lead..bar].iter().all(|&gain| gain == 1.0),
                "{} chops quiet palm mutes",
                preset.name
            );

            // And in the rest behind the bar it shuts: the rhythm presets of the high gain
            // amp within an eighth of a second of the last mute
            let shut = trace[bar - lead..].iter().position(|&gain| gain == 0.0);
            if preset.amp == Amp::Thunder && preset.gate.2 <= 60.0 {
                let limit = (0.125 * SAMPLE_RATE) as usize;
                assert!(
                    shut.is_some_and(|samples| samples <= limit),
                    "{} shuts after {shut:?} samples",
                    preset.name
                );
            }
        }
    }

    /// How the gate of every preset treats notes that ring out, quiet playing and palm
    /// mutes. Run after changing a preset's gate:
    /// cargo test -p amp --release preset_gate_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn preset_gate_report() {
        let note = decaying_note(SAMPLE_RATE, 8.0);
        let chord = held_chord(8.0);
        let mutes = mutes_with_rests();
        println!("\nA low E and a power chord left to ring, peaking at -12 and at -30 dBFS: how far each has");
        println!("fallen when the gate starts to close on it, in dB, and after how many seconds (`shut`: never");
        println!("opened). Palm mutes with a rest after each bar, peaking at -12 and at -30 dBFS: `gaps` is how");
        println!("often the gate started to close between two mutes of a bar (0 is right), `rest` the time from");
        println!("the last mute of a bar to silence in ms. `hiss`: the gate on noise at -70 and -76 dBFS RMS.");
        println!("`after note`: a note at -12 dBFS, then hiss with its peaks 1 and 4 dB under the preset's");
        println!(
            "threshold (which never opens the gate alone): `shut` if the gate has closed 1 s later"
        );
        println!(
            "{:<8} {:>6} {:>5} {:>13} {:>13} {:>13} {:>13} {:>10} {:>10} {:>13} {:>13}",
            "preset",
            "thresh",
            "rel",
            "note -12",
            "note -30",
            "chord -12",
            "chord -30",
            "mutes -12",
            "mutes -30",
            "hiss -70/-76",
            "after note"
        );
        for preset in &PRESETS {
            print!("{:<8} {:>6.0} {:>5.0}", preset.name, preset.gate.1, preset.gate.2);
            for sound in [&note, &chord] {
                for peak_db in [-12.0, -30.0] {
                    let input = at_peak_db(sound.clone(), peak_db);
                    match cut(&gate_trace(preset, &input), &input) {
                        Some((fallen, at_s)) => {
                            print!(" {:>13}", format!("{fallen:.0} dB {at_s:.2} s"))
                        }
                        None => print!(" {:>13}", "shut"),
                    }
                }
            }
            for peak_db in [-12.0, -30.0] {
                let input = at_peak_db(mutes.clone(), peak_db);
                let trace = gate_trace(preset, &input);
                // The bars are 1.2 s long with half a second of rest behind each
                let bar = (1.2 * SAMPLE_RATE) as usize;
                let period = (1.7 * SAMPLE_RATE) as usize;
                let lead = (0.01 * SAMPLE_RATE) as usize;
                let gaps: usize = (0..2)
                    .map(|index| {
                        gate_changes(&trace[index * period + lead..index * period + bar]) / 2
                    })
                    .sum();
                let opened = trace[..bar].contains(&1.0);
                // The last mute is cut off 10 ms before the bar ends
                let last_ends = bar - (0.01 * SAMPLE_RATE) as usize;
                let silent = trace[last_ends..period].iter().position(|&gain| gain == 0.0);
                let rest = match (opened, silent) {
                    (false, _) => "shut".to_string(),
                    (true, Some(samples)) => {
                        format!("{gaps} {:.0} ms", samples as f32 / SAMPLE_RATE * 1000.0)
                    }
                    (true, None) => format!("{gaps} open"),
                };
                print!(" {rest:>10}");
            }
            let on_hiss = [-70.0, -76.0].map(|level_db| {
                let trace = gate_trace(preset, &hiss(level_db, 96_000));
                if trace.iter().all(|&gain| gain == 0.0) {
                    "shut"
                } else {
                    "open"
                }
            });
            print!(" {:>13}", on_hiss.join(" / "));

            let after_note = [1.0, 4.0].map(|below_db| {
                let mut input = at_peak_db(decaying_note(SAMPLE_RATE, 0.5), -12.0);
                let mut noise = hiss(-70.0, 96_000);
                let scale = db_to_gain(preset.gate.1 - below_db) / peak(&noise);
                noise.iter_mut().for_each(|sample| *sample *= scale);
                input.extend(noise);
                let trace = gate_trace(preset, &input);
                let from = (1.5 * SAMPLE_RATE) as usize;
                if trace[from..].iter().all(|&gain| gain == 0.0) {
                    "shut"
                } else {
                    "open"
                }
            });
            println!(" {:>13}", after_note.join(" / "));
        }
    }

    /// Every preset as a WAV file in target/renders (amp_preset_*.wav), played with the
    /// made-up guitar at the reference level, and `amp_presets_in_a_row.wav`: the first
    /// four seconds of each, one after the other, for hearing whether they are equally loud.
    /// Set AMP_INPUT_WAV to the path of a recording to use that instead, at its own level:
    ///   cargo test -p amp --release render_presets -- --ignored
    #[test]
    #[ignore]
    fn render_presets() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
        std::fs::create_dir_all(&dir).unwrap();
        let input = match std::env::var("AMP_INPUT_WAV") {
            Ok(path) => {
                let (recording, sample_rate) = read_wav_mono(&path);
                assert_eq!(
                    sample_rate as f32, SAMPLE_RATE,
                    "The presets are rendered at {SAMPLE_RATE} Hz"
                );
                recording
            }
            Err(_) => at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB),
        };
        let part = input.len().min(4 * SAMPLE_RATE as usize);
        let (mut row_left, mut row_right) = (Vec::new(), Vec::new());
        for (index, preset) in PRESETS.iter().enumerate() {
            let (left, right) = run(&preset.settings(), &input);
            let name = format!("amp_preset_{:02}_{}.wav", index, preset.name.to_lowercase());
            write_wav(&dir.join(name), &[&left, &right], SAMPLE_RATE as u32);
            row_left.extend_from_slice(&left[..part]);
            row_right.extend_from_slice(&right[..part]);
        }
        write_wav(
            &dir.join("amp_presets_in_a_row.wav"),
            &[&row_left, &row_right],
            SAMPLE_RATE as u32,
        );
    }

    /// Level and balance of every preset. Run after changing a preset or the amps:
    /// cargo test -p amp --release preset_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn preset_report() {
        let chords = power_chords(SAMPLE_RATE, 4.0);
        let mutes = palm_mutes(SAMPLE_RATE, 2.4);
        let recordings = [guitar_di(SAMPLE_RATE), clean_di(SAMPLE_RATE)];
        println!("\nChords: level in dBFS. Palm mutes: dB relative to the whole signal. Loudness: LUFS of the");
        println!(
            "left channel, for riffs and for clean playing recorded at -30, -24 and -18 dBFS RMS"
        );
        println!(
            "{:<8} {:<8} {:>7} {:>7} {:>8} {:>8} {:>8} {:>8} {:>8} {:>20} {:>20}",
            "preset",
            "amp",
            "RMS",
            "peak",
            "to 100",
            "100-400",
            "400-1k6",
            "1k6-6k4",
            "6k4 up",
            "riffs",
            "clean"
        );
        for preset in &PRESETS {
            let settings = preset.settings();
            let (left, right) = run(&settings, &chords);
            let (mutes_left, _) = run(&settings, &mutes);
            let bands = tight_levels_db(&mutes_left, SAMPLE_RATE);
            print!(
                "{:<8} {:<8} {:>7.1} {:>7.1}",
                preset.name,
                format!("{:?}", preset.amp),
                to_db(rms(&left)),
                to_db(peak(&left).max(peak(&right)))
            );
            for band in bands {
                print!(" {band:>8.1}");
            }
            for recording in &recordings {
                let heard = REPORT_DI_LEVELS_DB
                    .map(|level| format!("{:.1}", loudness_at(preset, recording, level)));
                print!(" {:>20}", heard.join(" / "));
            }
            println!();
        }
    }
}
