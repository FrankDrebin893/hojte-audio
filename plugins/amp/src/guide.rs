//! What the drawers of amps, cabinets and pedals say about each one (#778): the group it stands
//! in, two or three words for its card, a sentence for the panel and, for an amp, three meters and
//! other cabinets to try; for a pedal what its dials do and which picture tells what it does to a
//! sound (`trace.rs` plays it to draw that). Words only: no sound comes from here
//! (`amp/model.rs` is the sound).
//!
//! The tables are in the order the cards stand in, column by column. The words and the cabinets to
//! try are a judgement from the models and the measurements. Dirt is set by hand in a band for
//! each group (Clean 1 to 2, Crunch 3 to 6, High gain 7 to 10); Low end and Bright are measured.
//! `chain/tests/guide_meters.rs` holds both.

use crate::slots::EffectKind;
use crate::Amp;

/// The columns of the amps' drawer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gain {
    Clean,
    Crunch,
    High,
}

impl Gain {
    pub(crate) const ALL: [Gain; 3] = [Gain::Clean, Gain::Crunch, Gain::High];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Gain::Clean => "Clean",
            Gain::Crunch => "Crunch",
            Gain::High => "High gain",
        }
    }
}

/// The columns of the cabinets' drawer. `FullRange` is the one that is no guitar speaker
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Size {
    Small,
    OneTwelve,
    TwoTwelve,
    Big,
    FullRange,
}

impl Size {
    /// The columns with a heading of their own
    pub(crate) const COLUMNS: [Size; 4] =
        [Size::Small, Size::OneTwelve, Size::TwoTwelve, Size::Big];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Size::Small => "Small",
            Size::OneTwelve => "One 12\"",
            Size::TwoTwelve => "Two 12\"",
            Size::Big => "Big",
            Size::FullRange => "Full range",
        }
    }
}

/// The groups of the pedals' drawer, by what a pedal is for
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Use {
    Dirt,
    Shape,
    Movement,
    Space,
}

impl Use {
    pub(crate) const ALL: [Use; 4] = [Use::Dirt, Use::Shape, Use::Movement, Use::Space];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Use::Dirt => "Dirt",
            Use::Shape => "Shape",
            Use::Movement => "Movement",
            Use::Space => "Space",
        }
    }
}

/// How a pedal is played to show what it does (`trace.rs`)
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Shows {
    /// A pedal that distorts: three meters, and a held note with every dial at noon
    Dirt,
    /// A held note with the first dial here (0 to 1), and what that is called
    Held(f32, &'static str),
    /// The level of a note that rings out for this many seconds
    Ringing(f32),
    /// The level of a short note and of what comes after it, for this many seconds
    After(f32),
    /// The tone at two moments of a sweep
    Sweep,
    /// The tone with these dials (counted from 0) at their low end and at their high end, and what
    /// the two are called
    Ends(&'static [usize], [&'static str; 2]),
}

/// Three meters, each 0 to 10: an amp's with its own cabinet and the dials at 5, or a pedal's
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Meters {
    /// How dirty it is. An amp's is set by hand within its group's band, in the order its
    /// distortion measures
    pub dirt: u8,
    /// Small-signal level of the lows against the middle
    pub low_end: u8,
    /// Small-signal level of the highs against the middle
    pub bright: u8,
}

impl Meters {
    pub(crate) fn named(self) -> [(&'static str, u8); 3] {
        [("Dirt", self.dirt), ("Low end", self.low_end), ("Bright", self.bright)]
    }
}

#[derive(Debug)]
pub(crate) struct AmpGuide {
    pub amp: Amp,
    pub gain: Gain,
    pub words: &'static str,
    pub sentence: &'static str,
    pub meters: Meters,
    /// Built-in cabinets to try, by their ids in `SPEAKERS`
    pub also_try: [&'static str; 3],
}

#[derive(Debug)]
pub(crate) struct CabGuide {
    /// The cabinet's id in `SPEAKERS`
    pub id: &'static str,
    pub size: Size,
    pub words: &'static str,
    pub sentence: &'static str,
}

#[derive(Debug)]
pub(crate) struct PedalGuide {
    pub kind: EffectKind,
    pub group: Use,
    pub words: &'static str,
    pub sentence: &'static str,
    /// The controls on its face, each with what it does in a few words
    pub dials: &'static [(&'static str, &'static str)],
    /// What is on its More side, empty for a pedal that has none
    pub more: &'static str,
    pub shows: Shows,
}

pub(crate) const AMPS: [AmpGuide; 17] = [
    AmpGuide {
        amp: Amp::Clear,
        gain: Gain::Clean,
        words: "glassy",
        sentence: "Clean and glassy. Stays clean up the Gain dial at normal playing level.",
        meters: Meters { dirt: 1, low_end: 8, bright: 10 },
        also_try: ["1x12-open", "1x12-clear", "2x12-chime"],
    },
    AmpGuide {
        amp: Amp::Snap,
        gain: Gain::Clean,
        words: "bright, quick",
        sentence: "Bright, tight clean. Two notes played together stay apart.",
        meters: Meters { dirt: 1, low_end: 8, bright: 9 },
        also_try: ["1x10-snap", "1x12-clear", "2x12-chime"],
    },
    AmpGuide {
        amp: Amp::Flat,
        gain: Gain::Clean,
        words: "neutral",
        sentence: "Adds no colour of its own. For pedals and acoustic sounds.",
        meters: Meters { dirt: 1, low_end: 7, bright: 5 },
        also_try: ["full-range", "1x12-open", "2x12-open"],
    },
    AmpGuide {
        amp: Amp::Wood,
        gain: Gain::Clean,
        words: "acoustic-like",
        sentence: "Makes an electric guitar sound close to an acoustic.",
        meters: Meters { dirt: 1, low_end: 8, bright: 6 },
        also_try: ["full-range", "1x12-open", "1x12-clear"],
    },
    AmpGuide {
        amp: Amp::Velvet,
        gain: Gain::Clean,
        words: "dark, soft",
        sentence: "Dark, warm clean. Softens into breakup when played hard or with Gain high.",
        meters: Meters { dirt: 2, low_end: 9, bright: 1 },
        also_try: ["1x15-deep", "2x12-open", "1x12-open"],
    },
    AmpGuide {
        amp: Amp::Glow,
        gain: Gain::Crunch,
        words: "warm breakup",
        sentence: "Warm and chiming. Light picking is clean, hard picking grinds.",
        meters: Meters { dirt: 3, low_end: 9, bright: 6 },
        also_try: ["2x12-open", "1x12-open", "2x12-vintage"],
    },
    AmpGuide {
        amp: Amp::Pocket,
        gain: Gain::Crunch,
        words: "small, honky",
        sentence: "A small amp turned up: honky, and fuzzy at full Gain.",
        meters: Meters { dirt: 5, low_end: 5, bright: 1 },
        also_try: ["1x10-small", "1x8-tiny", "1x12-closed"],
    },
    AmpGuide {
        amp: Amp::Roar,
        gain: Gain::Crunch,
        words: "crunch, mids",
        sentence: "Mid-forward crunch. Chords stay clear.",
        meters: Meters { dirt: 6, low_end: 6, bright: 5 },
        also_try: ["4x12-mid", "2x12-punch", "2x12-vintage"],
    },
    AmpGuide {
        amp: Amp::Crack,
        gain: Gain::Crunch,
        words: "thick, woolly",
        sentence: "Thick, warm, slightly woolly mid gain.",
        meters: Meters { dirt: 4, low_end: 8, bright: 3 },
        also_try: ["2x12-vintage", "4x12-mid", "1x10-small"],
    },
    AmpGuide {
        amp: Amp::Spark,
        gain: Gain::Crunch,
        words: "chimey crunch",
        sentence: "The bright, chiming cousin of Crack.",
        meters: Meters { dirt: 3, low_end: 8, bright: 7 },
        also_try: ["2x12-chime", "4x10-crisp", "2x12-open"],
    },
    AmpGuide {
        amp: Amp::Solid,
        gain: Gain::Crunch,
        words: "hard, bright",
        sentence: "Transistor style: bright, with a hard clip at the top.",
        meters: Meters { dirt: 4, low_end: 1, bright: 7 },
        also_try: ["2x12-punch", "4x10-crisp", "1x12-closed"],
    },
    AmpGuide {
        amp: Amp::Song,
        gain: Gain::High,
        words: "singing lead",
        sentence: "A smooth, squeezed lead tone that sustains.",
        meters: Meters { dirt: 7, low_end: 6, bright: 4 },
        also_try: ["1x12-closed", "2x12-open", "4x12-mid"],
    },
    AmpGuide {
        amp: Amp::Thunder,
        gain: Gain::High,
        words: "tight, modern",
        sentence: "Modern high gain with a tight low end.",
        meters: Meters { dirt: 10, low_end: 2, bright: 2 },
        also_try: ["4x12-tight", "4x12-heavy", "1x12-hush"],
    },
    AmpGuide {
        amp: Amp::Sharp,
        gain: Gain::High,
        words: "crisp, biting",
        sentence: "Crisp, tight high gain with a bite and a deep sag.",
        meters: Meters { dirt: 8, low_end: 3, bright: 7 },
        also_try: ["4x12-tight", "2x12-punch", "1x12-hush"],
    },
    AmpGuide {
        amp: Amp::Edge,
        gain: Gain::High,
        words: "dense, hot",
        sentence: "Dense, hot-rodded high gain with a looser low end.",
        meters: Meters { dirt: 9, low_end: 4, bright: 4 },
        also_try: ["4x12-tight", "4x12-mid", "1x12-hush"],
    },
    AmpGuide {
        amp: Amp::Rumble,
        gain: Gain::High,
        words: "big, dark",
        sentence: "Big, loose and dark, with the low end let through.",
        meters: Meters { dirt: 9, low_end: 10, bright: 3 },
        also_try: ["4x12-heavy", "4x12-tight", "1x15-deep"],
    },
    AmpGuide {
        amp: Amp::Bloom,
        gain: Gain::High,
        words: "long, round lead",
        sentence: "A singing lead for one note at a time: long, round and smooth on top.",
        meters: Meters { dirt: 8, low_end: 2, bright: 2 },
        also_try: ["2x12-punch", "1x12-closed", "1x12-hush"],
    },
];

pub(crate) const CABS: [CabGuide; 17] = [
    CabGuide {
        id: "1x8-tiny",
        size: Size::Small,
        words: "radio-like",
        sentence: "One 8\". No low end, a nasal honk. Lo-fi leads.",
    },
    CabGuide {
        id: "1x10-small",
        size: Size::Small,
        words: "boxy, old",
        sentence: "One 10\" in a small box. Boxy honk, for blues.",
    },
    CabGuide {
        id: "1x10-snap",
        size: Size::Small,
        words: "snappy",
        sentence: "One 10\", stiff box. Cuts through: funk and country.",
    },
    CabGuide {
        id: "1x12-open",
        size: Size::OneTwelve,
        words: "airy",
        sentence: "Open back. Soft lows, glassy top. Clean and airy.",
    },
    CabGuide {
        id: "1x12-clear",
        size: Size::OneTwelve,
        words: "wiry, clear",
        sentence: "Lean lows, pick attack forward. Clean single coils.",
    },
    CabGuide {
        id: "1x12-closed",
        size: Size::OneTwelve,
        words: "focused",
        sentence: "Sealed box. Tight and direct.",
    },
    CabGuide {
        id: "1x12-hush",
        size: Size::OneTwelve,
        words: "tames fizz",
        sentence: "Smooth, steep top. For high gain without the fizz.",
    },
    CabGuide {
        id: "2x12-open",
        size: Size::TwoTwelve,
        words: "full, sweet",
        sentence: "Open back. Round lows and a chime.",
    },
    CabGuide {
        id: "2x12-chime",
        size: Size::TwoTwelve,
        words: "bright, wide",
        sentence: "Scooped low mids, chime on top. Chords that ring.",
    },
    CabGuide {
        id: "2x12-punch",
        size: Size::TwoTwelve,
        words: "punchy",
        sentence: "Closed box. Short firm lows, cutting sizzle.",
    },
    CabGuide {
        id: "2x12-vintage",
        size: Size::TwoTwelve,
        words: "warm, woolly",
        sentence: "Old and soft. Thick rock from before high gain.",
    },
    CabGuide {
        id: "4x10-crisp",
        size: Size::Big,
        words: "sparkly",
        sentence: "Four 10\". Deep mid scoop, hard bright top.",
    },
    CabGuide {
        id: "4x12-mid",
        size: Size::Big,
        words: "classic rock",
        sentence: "Thumping lows, early soft top. Classic rock.",
    },
    CabGuide {
        id: "4x12-tight",
        size: Size::Big,
        words: "tight, metal",
        sentence: "Strong tight thump, scooped. For a lot of gain.",
    },
    CabGuide {
        id: "4x12-heavy",
        size: Size::Big,
        words: "huge, dark",
        sentence: "A huge, deep low end and a dark top.",
    },
    CabGuide {
        id: "1x15-deep",
        size: Size::Big,
        words: "deep, jazz",
        sentence: "One 15\". Round and soft. Warm clean and jazz.",
    },
    CabGuide {
        id: "full-range",
        size: Size::FullRange,
        words: "acoustic",
        sentence: "No guitar speaker: the whole range. Clean only.",
    },
];

/// The pedals of the drawer: one for each of `effects::CARDS`
pub(crate) const PEDALS: [PedalGuide; 12] = [
    PedalGuide {
        kind: EffectKind::Drive,
        group: Use::Dirt,
        words: "warm push",
        sentence: "Pushes the amp with a warm grind, and gets thick and heavy as Drive goes up.",
        dials: &[("Drive", "how gritty"), ("Tone", "dark to bright"), ("Level", "how loud")],
        more: "three voicings",
        shows: Shows::Dirt,
    },
    PedalGuide {
        kind: EffectKind::Fuzz,
        group: Use::Dirt,
        words: "thick, buzzy",
        sentence: "Thick and buzzing, like a speaker about to tear. A note breaks up as it dies.",
        dials: &[("Fuzz", "how much of it"), ("Tone", "dark to bright")],
        more: "three voicings",
        shows: Shows::Dirt,
    },
    PedalGuide {
        kind: EffectKind::Comp,
        group: Use::Shape,
        words: "evens it out",
        sentence: "Lifts the soft notes and holds back the hard ones, so a note rings longer.",
        dials: &[("Sustain", "how long it rings"), ("Level", "how loud")],
        more: "clean sound back in",
        shows: Shows::Ringing(3.0),
    },
    PedalGuide {
        kind: EffectKind::Eq,
        group: Use::Shape,
        words: "lows, mids, highs",
        sentence: "Turns the lows, the middle and the highs up or down. At noon it does nothing.",
        dials: &[
            ("Low", "the bass"),
            ("Mid", "the middle"),
            ("Freq", "which middle"),
            ("High", "the treble"),
        ],
        more: "low and high cut",
        shows: Shows::Ends(&[0, 1, 3], ["dials down", "dials up"]),
    },
    PedalGuide {
        kind: EffectKind::Wah,
        group: Use::Shape,
        words: "talking sweep",
        sentence: "A peak that the rocker sweeps, from woofy at the heel to sharp at the toe.",
        dials: &[
            ("Rocker", "heel to toe"),
            ("Bite", "how sharp"),
            ("Sens", "how far Auto goes"),
            ("Auto", "picking moves it"),
        ],
        more: "",
        shows: Shows::Ends(&[0], ["heel down", "toe down"]),
    },
    PedalGuide {
        kind: EffectKind::Pitch,
        group: Use::Shape,
        words: "down or up",
        sentence: "Moves what you play down or up, for drop tunings, a baritone or a harmony.",
        dials: &[
            ("Semitones", "how many frets"),
            ("Blend", "yours to shifted"),
            ("Tracking", "quick to clean"),
        ],
        more: "",
        shows: Shows::Held(0.0, "an octave down"),
    },
    PedalGuide {
        kind: EffectKind::Phaser,
        group: Use::Movement,
        words: "slow swirl",
        sentence: "Two notches sweep up and down through the sound together, for a soft swirl.",
        dials: &[("Rate", "slow to fast"), ("Depth", "how far it sweeps")],
        more: "",
        shows: Shows::Sweep,
    },
    PedalGuide {
        kind: EffectKind::Chorus,
        group: Use::Movement,
        words: "wide shimmer",
        sentence: "Adds a second guitar that drifts a little in pitch, so one sounds like two.",
        dials: &[("Rate", "slow to fast"), ("Depth", "how deep")],
        more: "",
        shows: Shows::Sweep,
    },
    PedalGuide {
        kind: EffectKind::Flanger,
        group: Use::Movement,
        words: "jet sweep",
        sentence: "A row of peaks runs up and down through the sound, like a jet passing over.",
        dials: &[("Rate", "slow to fast"), ("Depth", "how deep")],
        more: "",
        shows: Shows::Sweep,
    },
    PedalGuide {
        kind: EffectKind::Tremolo,
        group: Use::Movement,
        words: "volume pulse",
        sentence: "The volume goes down and up again in a steady pulse.",
        dials: &[
            ("Rate", "slow to fast"),
            ("Depth", "how far down"),
            ("Sync", "in the song's time"),
        ],
        more: "",
        shows: Shows::Ringing(3.0),
    },
    PedalGuide {
        kind: EffectKind::Delay,
        group: Use::Space,
        words: "repeats",
        sentence: "Repeats what you play, each time softer and darker.",
        dials: &[
            ("Time", "how far apart"),
            ("Repeat", "how many"),
            ("Mix", "how loud"),
            ("Sync", "to the song"),
            ("Tap", "tap the beat"),
        ],
        more: "cuts, ducker",
        shows: Shows::After(1.5),
    },
    PedalGuide {
        kind: EffectKind::Reverb,
        group: Use::Space,
        words: "room around you",
        sentence: "Puts a room round the sound. The attack and the low notes stay clear.",
        dials: &[("Decay", "how long it lasts"), ("Mix", "how much room")],
        more: "pre-delay, cuts",
        shows: Shows::After(1.0),
    },
];

/// What the drawer says about `amp`. A test holds that every amp has an entry
pub(crate) fn amp(amp: Amp) -> &'static AmpGuide {
    AMPS.iter().find(|guide| guide.amp == amp).unwrap_or(&AMPS[0])
}

/// What the drawer says about the built-in cabinet with this id
pub(crate) fn cab(id: &str) -> Option<&'static CabGuide> {
    CABS.iter().find(|guide| guide.id == id)
}

/// What the drawer says about the pedal of `kind`. A test holds that every pedal with a card has an
/// entry; the gate has neither
pub(crate) fn pedal(kind: EffectKind) -> &'static PedalGuide {
    PEDALS.iter().find(|guide| guide.kind == kind).unwrap_or(&PEDALS[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::amp::model::{speaker_index, SPEAKERS};

    #[test]
    fn test_every_amp_and_every_built_in_cabinet_has_one_entry() {
        for each in Amp::ALL {
            assert_eq!(AMPS.iter().filter(|guide| guide.amp == each).count(), 1, "{each:?}");
        }
        assert_eq!(AMPS.len(), Amp::ALL.len());
        for speaker in &SPEAKERS {
            assert_eq!(CABS.iter().filter(|guide| guide.id == speaker.id).count(), 1);
        }
        assert_eq!(CABS.len(), SPEAKERS.len());
    }

    #[test]
    fn test_also_try_names_three_different_built_in_cabinets() {
        for guide in &AMPS {
            for (index, id) in guide.also_try.iter().enumerate() {
                assert!(speaker_index(id).is_some(), "{:?}: {id}", guide.amp);
                assert!(!guide.also_try[..index].contains(id), "{:?}: {id} twice", guide.amp);
            }
        }
    }

    #[test]
    fn test_every_pedal_with_a_card_has_one_entry() {
        for each in crate::effects::CARDS {
            assert_eq!(PEDALS.iter().filter(|guide| guide.kind == each).count(), 1, "{each:?}");
        }
        assert_eq!(PEDALS.len(), crate::effects::CARDS.len());
    }

    #[test]
    fn test_a_pedal_has_words_for_its_more_side_exactly_when_it_has_one() {
        for guide in &PEDALS {
            assert_eq!(guide.more.is_empty(), guide.kind.more_count() == 0, "{:?}", guide.kind);
        }
    }

    #[test]
    fn test_the_words_about_a_pedal_fit_their_places() {
        for guide in &PEDALS {
            let (kind, cells) =
                (guide.kind, guide.dials.len() + usize::from(!guide.more.is_empty()));
            assert!((2..=6).contains(&cells), "{kind:?}: {cells} in the row of dials");
            assert!(guide.words.len() <= 17, "{kind:?}: {}", guide.words);
            assert!(guide.sentence.len() <= 110, "{kind:?}: {}", guide.sentence.len());
            // Six in the row leave each less room
            let most = if cells > 5 { 13 } else { 19 };
            for (_, words) in guide.dials.iter().chain(&[("More", guide.more)]) {
                assert!(words.len() <= most, "{kind:?}: {words}");
            }
        }
    }
}
