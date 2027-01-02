//! What the drawers of amps and cabinets say about each one (#778): the group it stands in, two
//! or three words for its card, a sentence for the panel and, for an amp, three meters and other
//! cabinets to try. Words only: no sound comes from here (`amp/model.rs` is the sound).
//!
//! The tables are in the order the cards stand in, column by column. The words and the cabinets to
//! try are a judgement from the models and the measurements. Dirt is set by hand in a band for
//! each group (Acoustic and Clean 1 to 2, Crunch 3 to 6, High gain 7 to 10); Low end and Bright are
//! measured. `chain/tests/guide_meters.rs` holds both.

use crate::Amp;

/// The columns of the amps' drawer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Acoustic,
    Clean,
    Crunch,
    High,
}

impl Group {
    pub(crate) const ALL: [Group; 4] = [Group::Acoustic, Group::Clean, Group::Crunch, Group::High];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Group::Acoustic => "Acoustic",
            Group::Clean => "Clean",
            Group::Crunch => "Crunch",
            Group::High => "High gain",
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

/// An amp's three meters, each 0 to 10, for the amp with its own cabinet and the dials at 5
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Meters {
    /// How dirty it is, set by hand within its group's band, in the order its distortion measures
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
    pub group: Group,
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

pub(crate) const AMPS: [AmpGuide; 19] = [
    AmpGuide {
        amp: Amp::Wood,
        group: Group::Acoustic,
        words: "open, even",
        sentence: "Makes an electric guitar sound close to an acoustic. Even, for strumming.",
        meters: Meters { dirt: 1, low_end: 8, bright: 6 },
        also_try: ["full-range", "1x12-open", "1x12-clear"],
    },
    AmpGuide {
        amp: Amp::Folk,
        group: Group::Acoustic,
        words: "woody ring",
        sentence: "A small acoustic guitar whose body rings. For fingerpicking.",
        meters: Meters { dirt: 1, low_end: 9, bright: 8 },
        also_try: ["full-range", "1x12-clear", "1x10-small"],
    },
    AmpGuide {
        amp: Amp::Clear,
        group: Group::Clean,
        words: "glassy",
        sentence: "Clean and glassy. Stays clean up the Gain dial at normal playing level.",
        meters: Meters { dirt: 1, low_end: 8, bright: 10 },
        also_try: ["1x12-open", "1x12-clear", "2x12-chime"],
    },
    AmpGuide {
        amp: Amp::Snap,
        group: Group::Clean,
        words: "bright, quick",
        sentence: "Bright, tight clean. Two notes played together stay apart.",
        meters: Meters { dirt: 1, low_end: 8, bright: 9 },
        also_try: ["1x10-snap", "1x12-clear", "2x12-chime"],
    },
    AmpGuide {
        amp: Amp::Flat,
        group: Group::Clean,
        words: "neutral",
        sentence: "Adds no colour of its own. For pedals and acoustic sounds.",
        meters: Meters { dirt: 1, low_end: 7, bright: 5 },
        also_try: ["full-range", "1x12-open", "2x12-open"],
    },
    AmpGuide {
        amp: Amp::Velvet,
        group: Group::Clean,
        words: "dark, soft",
        sentence: "Dark, warm clean. Softens into breakup when played hard or with Gain high.",
        meters: Meters { dirt: 2, low_end: 9, bright: 1 },
        also_try: ["1x15-deep", "2x12-open", "1x12-open"],
    },
    AmpGuide {
        amp: Amp::Glow,
        group: Group::Crunch,
        words: "warm breakup",
        sentence: "Warm and chiming. Light picking is clean, hard picking grinds.",
        meters: Meters { dirt: 3, low_end: 9, bright: 6 },
        also_try: ["2x12-open", "1x12-open", "2x12-vintage"],
    },
    AmpGuide {
        amp: Amp::Pocket,
        group: Group::Crunch,
        words: "small, honky",
        sentence: "A small amp turned up: honky, and fuzzy at full Gain.",
        meters: Meters { dirt: 5, low_end: 5, bright: 1 },
        also_try: ["1x10-small", "1x8-tiny", "1x12-closed"],
    },
    AmpGuide {
        amp: Amp::Roar,
        group: Group::Crunch,
        words: "crunch, mids",
        sentence: "Mid-forward crunch. Chords stay clear.",
        meters: Meters { dirt: 6, low_end: 6, bright: 5 },
        also_try: ["4x12-mid", "2x12-punch", "2x12-vintage"],
    },
    AmpGuide {
        amp: Amp::Crack,
        group: Group::Crunch,
        words: "thick, woolly",
        sentence: "Thick, warm, slightly woolly mid gain.",
        meters: Meters { dirt: 4, low_end: 8, bright: 3 },
        also_try: ["2x12-vintage", "4x12-mid", "1x10-small"],
    },
    AmpGuide {
        amp: Amp::Spark,
        group: Group::Crunch,
        words: "chimey crunch",
        sentence: "The bright, chiming cousin of Crack.",
        meters: Meters { dirt: 3, low_end: 8, bright: 7 },
        also_try: ["2x12-chime", "4x10-crisp", "2x12-open"],
    },
    AmpGuide {
        amp: Amp::Solid,
        group: Group::Crunch,
        words: "hard, bright",
        sentence: "Transistor style: bright, with a hard clip at the top.",
        meters: Meters { dirt: 4, low_end: 1, bright: 7 },
        also_try: ["2x12-punch", "4x10-crisp", "1x12-closed"],
    },
    AmpGuide {
        amp: Amp::Song,
        group: Group::High,
        words: "singing lead",
        sentence: "A smooth, squeezed lead tone that sustains.",
        meters: Meters { dirt: 7, low_end: 6, bright: 4 },
        also_try: ["1x12-closed", "2x12-open", "4x12-mid"],
    },
    AmpGuide {
        amp: Amp::Thunder,
        group: Group::High,
        words: "tight, modern",
        sentence: "Modern high gain with a tight low end.",
        meters: Meters { dirt: 10, low_end: 2, bright: 2 },
        also_try: ["4x12-tight", "4x12-heavy", "1x12-hush"],
    },
    AmpGuide {
        amp: Amp::Sharp,
        group: Group::High,
        words: "crisp, biting",
        sentence: "Crisp, tight high gain with a bite and a deep sag.",
        meters: Meters { dirt: 8, low_end: 3, bright: 7 },
        also_try: ["4x12-tight", "2x12-punch", "1x12-hush"],
    },
    AmpGuide {
        amp: Amp::Edge,
        group: Group::High,
        words: "dense, hot",
        sentence: "Dense, hot-rodded high gain with a looser low end.",
        meters: Meters { dirt: 9, low_end: 4, bright: 4 },
        also_try: ["4x12-tight", "4x12-mid", "1x12-hush"],
    },
    AmpGuide {
        amp: Amp::Rumble,
        group: Group::High,
        words: "big, dark",
        sentence: "Big, loose and dark, with the low end let through.",
        meters: Meters { dirt: 9, low_end: 10, bright: 3 },
        also_try: ["4x12-heavy", "4x12-tight", "1x15-deep"],
    },
    AmpGuide {
        amp: Amp::Bloom,
        group: Group::High,
        words: "long, round",
        sentence: "A singing lead for one note at a time: long, round and smooth on top.",
        meters: Meters { dirt: 8, low_end: 2, bright: 2 },
        also_try: ["2x12-punch", "1x12-closed", "1x12-hush"],
    },
    AmpGuide {
        amp: Amp::Sting,
        group: Group::High,
        words: "stinging lead",
        sentence: "A lead for a bright bridge pickup: the pick stands in front of a long note.",
        meters: Meters { dirt: 9, low_end: 2, bright: 3 },
        also_try: ["1x12-closed", "2x12-punch", "4x12-mid"],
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

/// What the drawer says about `amp`. A test holds that every amp has an entry
pub(crate) fn amp(amp: Amp) -> &'static AmpGuide {
    AMPS.iter().find(|guide| guide.amp == amp).unwrap_or(&AMPS[0])
}

/// What the drawer says about the built-in cabinet with this id
pub(crate) fn cab(id: &str) -> Option<&'static CabGuide> {
    CABS.iter().find(|guide| guide.id == id)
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
}
