use nih_plug::prelude::Enum;

/// The most gain stages a preamp can have
pub const MAX_STAGES: usize = 4;

// Frozen: the variant ids are what DAW projects store
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Amp {
    #[id = "klar"]
    #[name = "Clear"]
    Clear,
    #[id = "brol"]
    #[name = "Roar"]
    Roar,
    #[id = "torden"]
    #[name = "Thunder"]
    Thunder,
    #[id = "glod"]
    #[name = "Glow"]
    Glow,
    #[id = "sang"]
    #[name = "Song"]
    Song,
    #[id = "dron"]
    #[name = "Rumble"]
    Rumble,
    #[id = "knald"]
    #[name = "Crack"]
    Crack,
    #[id = "gnist"]
    #[name = "Spark"]
    Spark,
    #[id = "skarp"]
    #[name = "Sharp"]
    Sharp,
    #[id = "hvas"]
    #[name = "Edge"]
    Edge,
    #[id = "trae"]
    #[name = "Wood"]
    Wood,
    #[id = "smaeld"]
    #[name = "Snap"]
    Snap,
    #[id = "flad"]
    #[name = "Flat"]
    Flat,
    #[id = "floejl"]
    #[name = "Velvet"]
    Velvet,
    #[id = "lomme"]
    #[name = "Pocket"]
    Pocket,
    #[id = "massiv"]
    #[name = "Solid"]
    Solid,
    #[id = "blomst"]
    #[name = "Bloom"]
    Bloom,
    #[id = "folk"]
    #[name = "Folk"]
    Folk,
    #[id = "stik"]
    #[name = "Sting"]
    Sting,
}

impl Amp {
    pub const ALL: [Amp; 19] = [
        Amp::Clear,
        Amp::Roar,
        Amp::Thunder,
        Amp::Glow,
        Amp::Song,
        Amp::Rumble,
        Amp::Crack,
        Amp::Spark,
        Amp::Sharp,
        Amp::Edge,
        Amp::Wood,
        Amp::Snap,
        Amp::Flat,
        Amp::Velvet,
        Amp::Pocket,
        Amp::Solid,
        Amp::Bloom,
        Amp::Folk,
        Amp::Sting,
    ];

    pub fn model(self) -> &'static AmpModel {
        match self {
            Amp::Clear => &CLEAR,
            Amp::Roar => &ROAR,
            Amp::Thunder => &THUNDER,
            Amp::Glow => &GLOW,
            Amp::Song => &SONG,
            Amp::Rumble => &RUMBLE,
            Amp::Crack => &CRACK,
            Amp::Spark => &SPARK,
            Amp::Sharp => &SHARP,
            Amp::Edge => &EDGE,
            Amp::Wood => &WOOD,
            Amp::Snap => &SNAP,
            Amp::Flat => &FLAT,
            Amp::Velvet => &VELVET,
            Amp::Pocket => &POCKET,
            Amp::Solid => &SOLID,
            Amp::Bloom => &BLOOM,
            Amp::Folk => &FOLK,
            Amp::Sting => &STING,
        }
    }

    /// Position in `ALL`
    pub fn index(self) -> usize {
        self as usize
    }
}

/// Where the speaker with this id is in `SPEAKERS`
pub fn speaker_index(id: &str) -> Option<usize> {
    SPEAKERS.iter().position(|speaker| speaker.id == id)
}

/// One gain stage of the preamp
#[derive(Clone, Copy)]
pub struct StageModel {
    /// High-pass in front of the stage: how much low end reaches the clipping
    pub coupling_hz: f32,
    /// Gain in dB with the Gain dial at 0, 5 and 10
    pub gain_db: [f32; 3],
    /// Where the stage clips, upwards and downwards. The difference makes even harmonics
    pub headroom: [f32; 2],
    /// Resting operating point, as an offset into the curve
    pub bias: f32,
    /// How far hard playing pushes the operating point down. Soft playing leaves it alone
    pub bias_shift: f32,
    /// Low-pass after the stage
    pub lowpass_hz: f32,
    /// Antialiases the clipping to the second order instead of the first: for the stages
    /// that clip hardest in an amp with a lot of gain. Costs about four times as much
    pub second_order: bool,
    /// Clips at twice the rate while the drive pedal is on (`FineClipper`): for the stage
    /// that is handed square waves once the pedal pushes the stage before it into clipping.
    /// Costs twice the second order, and only while the pedal is on
    pub finer_when_driven: bool,
}

/// Bass, Mid and Treble. They share one network, so each dial moves the others' ranges
#[derive(Clone, Copy)]
pub struct ToneModel {
    pub bass_hz: f32,
    /// Shelf gain in dB at either end of the Bass dial, with `bass_reach` at 0.0. At 7.5 and 2.5
    /// it is half of this, and past that the shelf goes on by `bass_reach` (#613)
    pub bass_db: f32,
    /// How far the last quarter of the Bass dial (above 7.5, below 2.5) reaches past the shelf's
    /// own range, as a multiple of `tonestack::END_LIFT`: 0.0 leaves the dial as it was (#613)
    pub bass_reach: f32,
    pub mid_hz: f32,
    pub mid_q: f32,
    pub mid_db: f32,
    /// Mid level with every dial at centre: above zero is mid-forward, below is scooped
    pub mid_centre_db: f32,
    /// How much deeper the mids sit with Bass and Treble both at 10 (and shallower at 0)
    pub scoop_db: f32,
    /// Octaves the mid frequency moves, up with Bass and down with Treble
    pub mid_shift_octaves: f32,
    pub treble_hz: f32,
    /// Shelf gain in dB at either end of the Treble dial, with `treble_reach` at 0.0. At 7.5 and
    /// 2.5 it is half of this, and past that the shelf goes on by `treble_reach` (#613)
    pub treble_db: f32,
    /// The same for Treble
    pub treble_reach: f32,
    /// Overall level change in dB that comes with the Mid dial, centre to end
    pub mid_level_db: f32,
}

#[derive(Clone, Copy)]
pub struct PowerModel {
    /// Drive into the power stage in dB with Master at 0, 5 and 10
    pub drive_db: [f32; 3],
    /// Level after the power stage in dB with Master at 0, 5 and 10
    pub volume_db: [f32; 3],
    /// Share of the ceiling up to which the stage leaves the signal exactly as it is, and
    /// bends only what goes over: for a clean amp, where a held note stays clean and the
    /// attack of a string picked hard is rounded off. 0.0 for a stage that bends from the
    /// start
    pub clean_to: f32,
    /// Share of the headroom lost at full sustained output
    pub sag: f32,
    pub sag_attack_ms: f32,
    pub sag_release_ms: f32,
    /// With the drive pedal on: how far the stage turns down what it is given, per unit of
    /// load above `driven_sag_from` (what it is given is divided by one plus this times the
    /// load above). For a clean amp, which passes the pedal's Level on to its power stage
    /// as square waves: under that load the stage gives way in front of its clipping, so
    /// it rounds them off and does not clip them again. 0.0 leaves the stage as it is
    pub driven_sag: f32,
    pub driven_sag_from: f32,
    /// Low peak from the speaker's resonance pushing back on the power stage
    pub resonance_hz: f32,
    pub resonance_db: f32,
    /// Corner of the Presence shelf with the dial at 5; it comes down by up to 75 percent of
    /// itself towards either end (`poweramp::presence_shelf`, #613)
    pub presence_hz: f32,
    /// Gain of the Presence shelf in dB with the dial at 5 is half of this; the dial then
    /// changes it by this plus 6 dB (at least 24 dB) over its whole range, so at 10 it is half
    /// of this plus half of the larger of this plus 6 and 24 (about 12.5 dB on Flat)
    pub presence_db: f32,
}

/// The cabinet: speaker and box, as heard by a microphone close to the cone
#[derive(Clone, Copy, PartialEq)]
pub struct CabModel {
    /// Speaker resonance: a high-pass with a bump at its corner
    pub resonance_hz: f32,
    pub resonance_q: f32,
    /// Low-mid body: frequency, Q, dB
    pub body: [f32; 3],
    /// Dip between body and bite: frequency, Q, dB
    pub dip: [f32; 3],
    /// Upper-mid bite: frequency, Q, dB
    pub bite: [f32; 3],
    /// The cone stops radiating above this, 24 dB per octave
    pub rolloff_hz: f32,
    /// A last, gentler slope starts this many times higher: close to 1.0 makes the
    /// roll-off steeper
    pub air_ratio: f32,
    /// Cone breakup: narrow peaks and notches between these frequencies
    pub breakup_hz: [f32; 2],
    pub breakup_count: usize,
    /// Largest peak or notch in dB
    pub breakup_db: f32,
    /// Fixes where the peaks and notches fall
    pub breakup_seed: u32,
    /// Length in milliseconds of the impulse response that holds all of this but the
    /// resonance and `modes`: long enough for the narrowest of the peaks to ring out
    pub ir_ms: f32,
    /// The notes a hollow body rings with, as a guitar's air and top do: frequency, Q, dB. They
    /// ring far longer than `ir_ms`, so each is a filter of its own behind it. 0 dB is none
    pub modes: [[f32; 3]; CAB_MODES],
}

/// How many `CabModel.modes` a cabinet can have
pub const CAB_MODES: usize = 3;
/// Those of a cabinet whose box does not sing
const NO_MODES: [[f32; 3]; CAB_MODES] = [[100.0, 1.0, 0.0]; CAB_MODES];

/// What the Mic and Resonance dials work on while the player's own cabinet is picked: a
/// file has its own mic position and resonance, so the dials shape the sound with the same
/// frequencies whichever amp is chosen. Only the bite and resonance frequencies are used
/// by the dials; the rest is not a cabinet
pub static NEUTRAL_CAB: CabModel = CabModel {
    resonance_hz: 110.0,
    resonance_q: 1.0,
    body: [250.0, 1.0, 0.0],
    dip: [500.0, 1.0, 0.0],
    // With the dial's corner at 1.1 times this, the Mic shelf sits at about 4.5 kHz at the
    // bright end and 3.3 kHz at the dark one
    bite: [4100.0, 1.0, 0.0],
    rolloff_hz: 20000.0,
    air_ratio: 1.0,
    breakup_hz: [1000.0, 6000.0],
    breakup_count: 0,
    breakup_db: 0.0,
    breakup_seed: 0,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// A cabinet that can be picked on the Cab pedal, whichever amp plays through it
pub struct Speaker {
    /// Frozen: what a project stores as its choice
    pub id: &'static str,
    /// What the display shows: at most ten letters
    pub name: &'static str,
    pub cab: CabModel,
}

/// The built-in cabinets, in the order the Speaker display steps through them. Each has a
/// voice of its own, further apart than the amps' own cabinets are (`speaker_report`
/// prints how far). New ones may go anywhere: a project stores the id, not the place.
///
/// The cone of a guitar speaker stops radiating at about 5 kHz, and steeply: that is what
/// hides the fizz of an amp that clips. So a bright one here is bright through its bite, not
/// through a top that reaches further, and its `air_ratio` is 1.0, the steepest there is. The
/// full-range one is no guitar speaker and is left open
/// (`test_a_built_in_guitar_speaker_hides_the_fizz`)
pub static SPEAKERS: [Speaker; 17] = [
    Speaker { id: "1x10-small", name: "1X10 SMALL", cab: SMALL_CAB },
    Speaker { id: "1x12-open", name: "1X12 OPEN", cab: OPEN_ONE_CAB },
    Speaker { id: "2x12-open", name: "2X12 OPEN", cab: OPEN_TWO_CAB },
    Speaker { id: "4x10-crisp", name: "4X10 CRISP", cab: CRISP_CAB },
    Speaker { id: "4x12-mid", name: "4X12 MID", cab: MID_CAB },
    Speaker { id: "4x12-tight", name: "4X12 TIGHT", cab: TIGHT_CAB },
    Speaker { id: "1x15-deep", name: "1X15 DEEP", cab: DEEP_CAB },
    Speaker { id: "1x8-tiny", name: "1X8 TINY", cab: TINY_CAB },
    Speaker { id: "2x12-punch", name: "2X12 PUNCH", cab: PUNCH_CAB },
    Speaker { id: "4x12-heavy", name: "4X12 HEAVY", cab: HEAVY_CAB },
    Speaker { id: "1x12-clear", name: "1X12 CLEAR", cab: CLEAR_CAB },
    Speaker { id: "1x10-snap", name: "1X10 SNAP", cab: SNAP_CAB },
    Speaker { id: "2x12-chime", name: "2X12 CHIME", cab: CHIME_CAB },
    Speaker { id: FULL_RANGE_ID, name: "FULL RANGE", cab: FULL_RANGE_CAB },
    // The names are at most ten letters, as the cabinet's nameplate shows them
    Speaker { id: "1x12-closed", name: "1X12 SEAL", cab: SEALED_CAB },
    Speaker { id: "2x12-vintage", name: "2X12 VINT", cab: VINTAGE_CAB },
    Speaker { id: "1x12-hush", name: "1X12 HUSH", cab: HUSH_CAB },
];

/// The one built-in cabinet that is not a guitar speaker (see `FULL_RANGE_CAB`)
pub const FULL_RANGE_ID: &str = "full-range";

/// One 10" speaker in a small open box: hardly any low end, a boxy honk around 700 Hz
/// and an early top. Small and old-fashioned, for blues and a cutting lead
const SMALL_CAB: CabModel = CabModel {
    resonance_hz: 150.0,
    resonance_q: 0.7,
    body: [700.0, 0.9, 5.0],
    dip: [1500.0, 1.2, -3.0],
    bite: [2500.0, 1.0, 4.0],
    rolloff_hz: 4500.0,
    air_ratio: 1.3,
    breakup_hz: [1400.0, 6000.0],
    breakup_count: 22,
    breakup_db: 2.5,
    breakup_seed: 110,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// One 12" speaker in an open back: a soft low end that does not thump, thin low mids
/// and a glassy top up to 5 kHz, where the cone stops. Clean and bright
const OPEN_ONE_CAB: CabModel = CabModel {
    resonance_hz: 90.0,
    resonance_q: 0.62,
    body: [200.0, 0.8, -2.5],
    dip: [650.0, 1.0, -2.25],
    bite: [3600.0, 0.6, 5.0],
    rolloff_hz: 5000.0,
    air_ratio: 1.0,
    breakup_hz: [1500.0, 7500.0],
    breakup_count: 24,
    breakup_db: 1.8,
    breakup_seed: 120,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// Two 12" speakers in an open back: a round bump in the lows, warm low mids and a
/// chime lower down than one 12". Full and sweet
const OPEN_TWO_CAB: CabModel = CabModel {
    resonance_hz: 95.0,
    resonance_q: 1.23,
    body: [250.0, 0.8, 2.0],
    dip: [600.0, 1.0, -2.75],
    bite: [2200.0, 1.0, 5.0],
    rolloff_hz: 4800.0,
    air_ratio: 1.0,
    breakup_hz: [1200.0, 6500.0],
    breakup_count: 26,
    breakup_db: 2.2,
    breakup_seed: 140,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Four 10" speakers: tight lows, the mids scooped deep and a bright, hard top.
/// Sparkle for clean playing, snap for funk
const CRISP_CAB: CabModel = CabModel {
    resonance_hz: 120.0,
    resonance_q: 0.88,
    body: [180.0, 1.0, -1.0],
    dip: [480.0, 0.8, -9.75],
    bite: [3000.0, 0.8, 8.0],
    rolloff_hz: 5000.0,
    air_ratio: 1.0,
    breakup_hz: [1500.0, 8000.0],
    breakup_count: 26,
    breakup_db: 2.0,
    breakup_seed: 130,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// Four 12" speakers in a closed box, old style: a thumping low end, thick low mids and
/// a honk around 1.6 kHz with the top rolled off early. Classic rock
const MID_CAB: CabModel = CabModel {
    resonance_hz: 100.0,
    resonance_q: 1.32,
    body: [300.0, 0.8, 2.0],
    dip: [700.0, 1.2, -2.0],
    bite: [1600.0, 1.0, 8.0],
    rolloff_hz: 4000.0,
    air_ratio: 1.6,
    breakup_hz: [1000.0, 5500.0],
    breakup_count: 28,
    breakup_db: 3.0,
    breakup_seed: 160,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// Four 12" speakers in a closed box, modern: a strong, tight thump, the mids scooped
/// and a sharp edge at 3.3 kHz. For a lot of gain
const TIGHT_CAB: CabModel = CabModel {
    resonance_hz: 120.0,
    resonance_q: 1.28,
    body: [180.0, 0.8, 2.0],
    dip: [800.0, 1.0, -6.0],
    bite: [3300.0, 1.0, 7.0],
    rolloff_hz: 4600.0,
    air_ratio: 1.0,
    breakup_hz: [1000.0, 5500.0],
    breakup_count: 26,
    breakup_db: 3.0,
    breakup_seed: 170,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// One 15" speaker: deep and round, the upper mids held back and a soft, early top.
/// Warm clean and jazz
const DEEP_CAB: CabModel = CabModel {
    resonance_hz: 85.0,
    resonance_q: 0.9,
    body: [120.0, 0.8, 5.0],
    dip: [1500.0, 1.0, -4.0],
    bite: [2300.0, 0.9, 2.0],
    rolloff_hz: 3200.0,
    air_ratio: 1.8,
    breakup_hz: [900.0, 4500.0],
    breakup_count: 22,
    breakup_db: 2.2,
    breakup_seed: 150,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// One 8" speaker in a small open box: no low end at all, a nasal honk around 900 Hz and a
/// top that stops early. Tiny and lo-fi, for a radio-like lead
const TINY_CAB: CabModel = CabModel {
    resonance_hz: 220.0,
    resonance_q: 0.62,
    body: [900.0, 0.9, 5.0],
    dip: [2000.0, 1.2, -4.0],
    bite: [3000.0, 1.0, 2.0],
    rolloff_hz: 3400.0,
    air_ratio: 1.4,
    breakup_hz: [1800.0, 5500.0],
    breakup_count: 20,
    breakup_db: 2.5,
    breakup_seed: 180,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// Two 12" speakers in a closed box: a firm, short low end, a thick low-mid box, the upper
/// mids scooped out and a bright sizzle at 3.7 kHz. Punchy and cutting
const PUNCH_CAB: CabModel = CabModel {
    resonance_hz: 105.0,
    resonance_q: 1.32,
    body: [350.0, 0.8, 6.0],
    dip: [1800.0, 1.0, -6.0],
    bite: [3700.0, 0.8, 6.0],
    rolloff_hz: 4900.0,
    air_ratio: 1.0,
    breakup_hz: [1100.0, 7000.0],
    breakup_count: 26,
    breakup_db: 2.6,
    breakup_seed: 190,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Four 12" speakers in a big closed box: a huge, deep low end, a thick honk at 1.3 kHz and a
/// dark top. Heavy and wide
const HEAVY_CAB: CabModel = CabModel {
    resonance_hz: 80.0,
    resonance_q: 1.06,
    body: [150.0, 0.8, 5.0],
    dip: [600.0, 1.0, -2.75],
    bite: [1300.0, 1.0, 6.0],
    rolloff_hz: 3000.0,
    air_ratio: 1.8,
    breakup_hz: [1300.0, 5000.0],
    breakup_count: 28,
    breakup_db: 2.2,
    breakup_seed: 200,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// One 12" speaker in an open back, voiced for clear notes: a lean low end (7.5 dB down at
/// 120 Hz), the low mids, where a chord turns to mud, held back, the pick's edge around
/// 2.2 kHz well forward and a top that stays open to 5 kHz. Wiry and bright, for a
/// single-coil bridge pickup played clean
const CLEAR_CAB: CabModel = CabModel {
    resonance_hz: 130.0,
    resonance_q: 0.7,
    body: [300.0, 0.7, -3.0],
    dip: [800.0, 1.0, -1.0],
    bite: [2200.0, 0.6, 7.5],
    rolloff_hz: 5400.0,
    air_ratio: 1.0,
    breakup_hz: [1800.0, 8500.0],
    breakup_count: 20,
    breakup_db: 1.2,
    breakup_seed: 210,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// One 10" speaker in a small, stiff box: hardly any low end, lean low mids and the mids
/// from 1 to 2 kHz forward, with the top let go above 5 kHz. A small combo that snaps
/// where `SMALL_CAB` honks: funk, country picking, a rhythm part that has to cut
const SNAP_CAB: CabModel = CabModel {
    resonance_hz: 160.0,
    resonance_q: 0.75,
    body: [400.0, 0.8, -3.0],
    dip: [800.0, 1.2, -1.0],
    bite: [1300.0, 0.9, 7.0],
    rolloff_hz: 5000.0,
    air_ratio: 1.0,
    breakup_hz: [1600.0, 7500.0],
    breakup_count: 20,
    breakup_db: 1.5,
    breakup_seed: 220,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// Two 12" speakers with light cones in an open back: a full, round low end, the low
/// mids scooped around 380 Hz and a chime high up at 3.8 kHz. Bright and wide, for clean
/// chords that ring
const CHIME_CAB: CabModel = CabModel {
    resonance_hz: 88.0,
    resonance_q: 0.97,
    body: [150.0, 0.8, 1.0],
    dip: [380.0, 1.0, -5.25],
    bite: [3800.0, 0.8, 6.0],
    rolloff_hz: 5200.0,
    air_ratio: 1.0,
    breakup_hz: [1500.0, 8500.0],
    breakup_count: 22,
    breakup_db: 1.5,
    breakup_seed: 230,
    ir_ms: 6.0,
    modes: NO_MODES,
};

/// A woofer and a tweeter, as in an amp for an acoustic guitar or a monitor: all of the
/// guitar from 60 Hz to 12 kHz, a little warmth at 100 Hz and a shallow dip at 2.8 kHz
/// where the two meet. It has no cone breakup and does not hide fizz, so it is for clean
/// sounds: the one built-in cabinet that is not held to the shape of a guitar speaker.
/// The top ends at 12 kHz, not higher: a response with more in it loses level when it is
/// resampled for 96 and 192 kHz (0.18 dB with the roll-off at 14 kHz)
const FULL_RANGE_CAB: CabModel = CabModel {
    resonance_hz: 62.0,
    resonance_q: 0.9,
    body: [100.0, 0.8, 3.0],
    dip: [2800.0, 1.0, -2.0],
    bite: [3800.0, 0.6, 0.5],
    rolloff_hz: 12000.0,
    air_ratio: 1.0,
    breakup_hz: [1000.0, 6000.0],
    breakup_count: 0,
    breakup_db: 0.0,
    breakup_seed: 0,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// One 12" speaker in a sealed box: a tight thump at 95 Hz, the honk forward at 1.5 kHz, a
/// bite at 3 kHz and the top gone by 6 kHz. Every other single 12" is an open back and
/// loose; this is the focused one, for a direct, close sound
const SEALED_CAB: CabModel = CabModel {
    resonance_hz: 95.0,
    resonance_q: 1.1,
    body: [1500.0, 1.0, 6.0],
    dip: [2200.0, 1.2, -4.0],
    bite: [3000.0, 1.0, 7.5],
    rolloff_hz: 5400.0,
    air_ratio: 1.0,
    breakup_hz: [1200.0, 6000.0],
    breakup_count: 24,
    breakup_db: 2.0,
    breakup_seed: 240,
    ir_ms: 6.0,
    modes: NO_MODES,
};

/// Two 12" speakers in a closed box, old and soft: a loose low end (85 Hz, no sharp
/// peak), a thick 250 Hz, a clear honk at 1 kHz and a top that wilts from 4.5 kHz like
/// wool, with a lot of cone breakup. Warm and thick, for rock from before the gain
const VINTAGE_CAB: CabModel = CabModel {
    resonance_hz: 85.0,
    resonance_q: 0.78,
    body: [250.0, 0.5, 8.0],
    dip: [1000.0, 1.0, 3.5],
    bite: [2800.0, 1.0, -1.5],
    rolloff_hz: 4500.0,
    air_ratio: 1.8,
    breakup_hz: [900.0, 5000.0],
    breakup_count: 30,
    breakup_db: 3.5,
    breakup_seed: 250,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// One 12" speaker voiced to tame fizz: a speaker's low end, nothing that honks and a
/// steep, smooth top from about 4 kHz with hardly any cone breakup. For a lot of gain
/// where the full-range cabinet is too open and four 12" too big and dark
const HUSH_CAB: CabModel = CabModel {
    resonance_hz: 135.0,
    resonance_q: 0.7,
    body: [220.0, 0.8, -2.5],
    dip: [700.0, 1.0, -2.0],
    bite: [2400.0, 1.0, 1.0],
    rolloff_hz: 3300.0,
    air_ratio: 1.0,
    breakup_hz: [1500.0, 6000.0],
    breakup_count: 16,
    breakup_db: 0.8,
    breakup_seed: 260,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// Clear's own: one 12" speaker in an open back. Light low end, a clear top
const CLEAR_AMP_CAB: CabModel = CabModel {
    resonance_hz: 91.6,
    resonance_q: 1.29,
    body: [176.0, 0.96, 8.0],
    dip: [633.0, 0.62, -8.0],
    bite: [4954.0, 0.88, 5.02],
    rolloff_hz: 9000.0,
    air_ratio: 1.3,
    breakup_hz: [1200.0, 7000.0],
    breakup_count: 24,
    breakup_db: 0.08,
    breakup_seed: 30,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// Glow's own: two 12" speakers in an open back. Fuller than one, still open
const GLOW_CAB: CabModel = CabModel {
    resonance_hz: 89.9,
    resonance_q: 1.25,
    body: [173.6, 0.83, 2.5],
    dip: [434.5, 0.92, -3.5],
    bite: [3098.0, 0.84, 5.0],
    rolloff_hz: 5637.0,
    air_ratio: 1.64,
    breakup_hz: [1100.0, 6500.0],
    breakup_count: 26,
    breakup_db: 2.6,
    breakup_seed: 70,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Roar's own: four 12" speakers in a closed box. Mids forward, a strong bite
const ROAR_CAB: CabModel = CabModel {
    resonance_hz: 115.4,
    resonance_q: 1.50,
    body: [195.0, 0.50, 1.78],
    dip: [935.0, 1.12, 0.07],
    bite: [4056.0, 0.90, 0.85],
    rolloff_hz: 4235.0,
    air_ratio: 1.67,
    breakup_hz: [1000.0, 6000.0],
    breakup_count: 28,
    breakup_db: 3.41,
    breakup_seed: 50,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// Thunder's own: four 12" speakers in a closed box, tight and heavy in the lows, a
/// steep top for a lot of gain
const THUNDER_CAB: CabModel = CabModel {
    resonance_hz: 128.0,
    resonance_q: 1.68,
    body: [102.0, 0.96, 5.16],
    dip: [957.0, 1.04, -0.86],
    bite: [5000.0, 1.34, -2.0],
    rolloff_hz: 4413.0,
    air_ratio: 1.13,
    breakup_hz: [1000.0, 5500.0],
    breakup_count: 26,
    breakup_db: 3.13,
    breakup_seed: 100,
    ir_ms: 6.0,
    modes: NO_MODES,
};

/// Song's own: two 12" speakers in a closed box, a firm low end, the upper mids pushed
/// forward and a smooth top that stops early
const SONG_CAB: CabModel = CabModel {
    resonance_hz: 98.7,
    resonance_q: 1.35,
    body: [249.6, 0.77, 3.49],
    dip: [795.2, 0.97, -1.48],
    bite: [1970.0, 0.82, 5.5],
    rolloff_hz: 4919.0,
    air_ratio: 1.62,
    breakup_hz: [1100.0, 6000.0],
    breakup_count: 26,
    breakup_db: 2.4,
    breakup_seed: 220,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Rumble's own: four 12" speakers in a big box with a loose, deep low end, a dark top and
/// the bite down at 2 kHz
const RUMBLE_CAB: CabModel = CabModel {
    resonance_hz: 75.7,
    resonance_q: 1.28,
    body: [143.0, 0.82, 4.56],
    dip: [490.0, 0.99, -2.25],
    bite: [2048.0, 0.88, 5.25],
    rolloff_hz: 3895.0,
    air_ratio: 1.72,
    breakup_hz: [900.0, 5000.0],
    breakup_count: 28,
    breakup_db: 2.8,
    breakup_seed: 230,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// Crack's own: four 12" speakers in a closed box, old and thick: fat low mids, a soft low
/// end that does not snap, a modest bite at 2.3 kHz and a top that rounds off early
const CRACK_CAB: CabModel = CabModel {
    resonance_hz: 89.7,
    resonance_q: 1.25,
    body: [201.6, 0.83, 4.0],
    dip: [695.9, 0.95, -1.74],
    bite: [2291.0, 0.93, 5.0],
    rolloff_hz: 4936.0,
    air_ratio: 1.53,
    breakup_hz: [1000.0, 5500.0],
    breakup_count: 28,
    breakup_db: 2.8,
    breakup_seed: 240,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// Spark's own: two 12" speakers in a lightly closed box: a quick low end, the honk up at
/// 1.2 kHz, a ringing bite at 2.9 kHz and a top that reaches
const SPARK_CAB: CabModel = CabModel {
    resonance_hz: 102.8,
    resonance_q: 1.36,
    body: [229.1, 0.77, 2.62],
    dip: [559.1, 1.05, -3.62],
    bite: [2876.0, 0.86, 5.88],
    rolloff_hz: 5701.0,
    air_ratio: 1.35,
    breakup_hz: [1100.0, 6500.0],
    breakup_count: 26,
    breakup_db: 2.6,
    breakup_seed: 250,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Sharp's own: four 12" speakers in a closed box, tight and firm in the lows, a dip around
/// 500 to 800 Hz, a focused bite at 3.6 kHz and a steep top
const SHARP_CAB: CabModel = CabModel {
    resonance_hz: 110.8,
    resonance_q: 1.38,
    body: [196.2, 0.8, 4.13],
    dip: [637.9, 1.0, -4.79],
    bite: [3588.0, 0.91, 10.25],
    rolloff_hz: 4599.0,
    air_ratio: 1.09,
    breakup_hz: [1000.0, 5500.0],
    breakup_count: 26,
    breakup_db: 3.0,
    breakup_seed: 260,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Edge's own: two 12" speakers in a closed box, a looser low end than Sharp's, the mids
/// left in and a hard bite at 2.5 kHz with the top let through
const EDGE_CAB: CabModel = CabModel {
    resonance_hz: 95.3,
    resonance_q: 1.23,
    body: [254.8, 0.82, 3.06],
    dip: [918.1, 1.02, -1.2],
    bite: [2453.0, 0.92, 6.76],
    rolloff_hz: 5316.0,
    air_ratio: 1.32,
    breakup_hz: [1100.0, 6500.0],
    breakup_count: 26,
    breakup_db: 2.8,
    breakup_seed: 270,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Wood's own, and not a speaker: the body of an acoustic guitar as a microphone in front of
/// it hears it. The air in the box at 100 Hz and the top at 200 Hz, the mids of a magnetic
/// pickup taken out, the strings' own top let through all the way up, and the wood: narrow
/// peaks and notches from 1 to 7 kHz, which ring twice as long as a cone's
const WOOD_CAB: CabModel = CabModel {
    resonance_hz: 85.0,
    resonance_q: 0.8,
    body: [205.0, 1.4, 1.5],
    dip: [800.0, 0.8, -2.5],
    bite: [3600.0, 0.6, 2.0],
    rolloff_hz: 9000.0,
    air_ratio: 1.2,
    breakup_hz: [1000.0, 7000.0],
    breakup_count: 24,
    breakup_db: 2.0,
    breakup_seed: 280,
    ir_ms: 10.0,
    modes: NO_MODES,
};

/// Snap's own: one 12" speaker in an open back, voiced for a clear picture of the string: a
/// short, light low end, the low mids thinned out, a wide bite at 3.6 kHz, a top that
/// reaches further than any of the others and a smooth cone (few and small breakup peaks),
/// so nothing rings on behind the note
const SNAP_AMP_CAB: CabModel = CabModel {
    resonance_hz: 98.0,
    resonance_q: 0.9,
    body: [170.0, 0.8, 0.5],
    dip: [420.0, 0.9, -3.5],
    bite: [3600.0, 0.7, 6.0],
    rolloff_hz: 6800.0,
    air_ratio: 1.2,
    breakup_hz: [1500.0, 8000.0],
    breakup_count: 14,
    breakup_db: 1.2,
    breakup_seed: 290,
    ir_ms: 5.0,
    modes: NO_MODES,
};

/// Flat's own: one 12" speaker in an open back, as even as a speaker gets. A lean low end
/// (the resonance at 135 Hz), nothing in the low mids or the upper mids to speak of, a gentle
/// lift at 3.2 kHz and a top that is a speaker's (gone above 8 kHz), so a pedal in front is
/// heard as it is
const FLAT_AMP_CAB: CabModel = CabModel {
    resonance_hz: 135.0,
    resonance_q: 0.7,
    body: [200.0, 0.8, 0.5],
    dip: [700.0, 1.0, -1.0],
    bite: [3200.0, 0.8, 2.0],
    rolloff_hz: 6500.0,
    air_ratio: 1.2,
    breakup_hz: [1500.0, 7000.0],
    breakup_count: 12,
    breakup_db: 0.8,
    breakup_seed: 300,
    ir_ms: 6.0,
    modes: NO_MODES,
};

/// Velvet's own: one 15" speaker in a closed box, warm and round. The low end reaches down
/// to 85 Hz, a broad body at 180 Hz, nothing forward in the mids and a top that is soft and
/// gone early, with little cone breakup, so nothing is sharp
const VELVET_AMP_CAB: CabModel = CabModel {
    resonance_hz: 85.0,
    resonance_q: 0.9,
    body: [180.0, 0.7, 2.5],
    dip: [700.0, 0.9, -2.0],
    bite: [2200.0, 0.8, 0.0],
    rolloff_hz: 3800.0,
    air_ratio: 1.1,
    breakup_hz: [800.0, 4000.0],
    breakup_count: 14,
    breakup_db: 1.0,
    breakup_seed: 310,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Pocket's own: one 8" speaker in a small box, set high. Hardly any low end, a hump of
/// honk at 900 Hz and a top that is gone by 5 kHz, with a lot of cone breakup, so a small
/// amp turned up sounds like one
const POCKET_AMP_CAB: CabModel = CabModel {
    resonance_hz: 150.0,
    resonance_q: 0.8,
    body: [450.0, 0.8, 3.0],
    dip: [1800.0, 1.0, -2.5],
    bite: [2600.0, 0.9, 2.0],
    rolloff_hz: 5200.0,
    air_ratio: 1.3,
    breakup_hz: [1200.0, 5000.0],
    breakup_count: 22,
    breakup_db: 2.4,
    breakup_seed: 320,
    ir_ms: 6.0,
    modes: NO_MODES,
};

/// Solid's own: two 10" speakers in a closed box, firm and quick in the lows, little in the
/// low mids, a bite at 3.4 kHz and a top that is let through to 5.5 kHz and then stops
const SOLID_AMP_CAB: CabModel = CabModel {
    resonance_hz: 140.0,
    resonance_q: 1.1,
    body: [220.0, 0.9, 1.0],
    dip: [600.0, 1.0, -3.0],
    bite: [3400.0, 0.8, 6.0],
    rolloff_hz: 5500.0,
    air_ratio: 1.2,
    breakup_hz: [1100.0, 6000.0],
    breakup_count: 24,
    breakup_db: 2.2,
    breakup_seed: 330,
    ir_ms: 7.0,
    modes: NO_MODES,
};

/// Bloom's own: two 12" speakers in a closed box, voiced for one note at a time. A firm low end
/// that stops early, the low mids held back so the neck pickup does not go woolly, a broad lift
/// around 2.5 kHz that keeps the pick in the note, and then a steep, smooth top: little of the
/// clipping's fizz gets through above 5 kHz, and the cone breaks up little
const BLOOM_AMP_CAB: CabModel = CabModel {
    resonance_hz: 105.0,
    resonance_q: 1.2,
    body: [230.0, 0.8, 2.5],
    dip: [600.0, 1.0, -1.5],
    bite: [2500.0, 0.7, 5.5],
    rolloff_hz: 4700.0,
    air_ratio: 1.08,
    breakup_hz: [1100.0, 6000.0],
    breakup_count: 20,
    breakup_db: 1.0,
    breakup_seed: 340,
    ir_ms: 8.0,
    modes: NO_MODES,
};

/// Folk's own: no speaker but the body of a small steel-string guitar. Its three modes are what was
/// measured between the strings and a microphone in front of one (`DESIGN.md`, Cabinet): the air in
/// the body, the top, and the top moving across. The first two stand between two notes of the neck,
/// as a maker tunes them: 101 Hz is between G and G#, 190.5 between F# and G. A real body lifts
/// those two by 17 dB, here they are 5.5 and 9 dB high, so that no note howls: an electric guitar
/// has far more of its level down there already, and two notes of the neck would drown the rest.
/// The dip under 1 kHz is as wide as it is in the wood, and there is no cone, so the top stays open
/// to 8 kHz
const FOLK_CAB: CabModel = CabModel {
    resonance_hz: 98.0,
    resonance_q: 0.75,
    body: [260.0, 1.0, 0.0],
    dip: [650.0, 0.75, -9.0],
    bite: [2600.0, 0.55, 5.0],
    rolloff_hz: 8200.0,
    air_ratio: 1.3,
    breakup_hz: [900.0, 6000.0],
    breakup_count: 24,
    breakup_db: 2.5,
    breakup_seed: 350,
    ir_ms: 10.0,
    modes: [[101.0, 5.0, 5.5], [190.5, 4.0, 9.0], [1080.0, 3.0, 3.5]],
};

/// Sting's own: one 12" speaker in a closed box, for a bright pickup. The lows are short and firm,
/// a hollow under 600 Hz takes the wool out, and the voice is a broad lift at 2.2 kHz, where a
/// string's snap is. Then it stops: the top is as steep as Bloom's and starts lower, so what hurts
/// from a bright pickup through distortion stays in the box
const STING_AMP_CAB: CabModel = CabModel {
    resonance_hz: 125.0,
    resonance_q: 1.1,
    body: [240.0, 0.8, 0.5],
    dip: [580.0, 0.85, -4.0],
    bite: [2200.0, 1.0, 9.0],
    rolloff_hz: 4000.0,
    air_ratio: 1.03,
    breakup_hz: [1200.0, 5500.0],
    breakup_count: 20,
    breakup_db: 1.5,
    breakup_seed: 350,
    ir_ms: 7.0,
    modes: NO_MODES,
};

/// The circuit archetype an amp runs (`amp/mod.rs` and `preamp.rs` dispatch on this)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmpTopology {
    CleanAcoustic,
    VintageCrunch,
    ModernHighGain,
}

/// Everything that makes one amp differ from another
#[derive(Clone, Copy)]
pub struct AmpModel {
    // Only the report prints it until the editor names the amps
    #[allow(dead_code)]
    pub name: &'static str,
    /// The model number printed on the amp
    #[allow(dead_code)]
    pub model_number: &'static str,
    pub topology: AmpTopology,
    /// High-pass at the input: keeps the low end tight when the gain is up
    pub tight_hz: f32,
    /// Bell in front of the first stage, so the clipping works on this band most:
    /// frequency, Q, dB
    pub focus: [f32; 3],
    /// Treble that bypasses the gain dial, strongest at low gain: corner and dB at Gain 0
    pub bright_hz: f32,
    pub bright_db: f32,
    pub stage_count: usize,
    pub stages: [StageModel; MAX_STAGES],
    /// Low-pass after the last stage, 12 dB per octave, that takes the fizz off a lot of
    /// gain. `None` leaves the top to the stages' own low-passes
    pub fizz_hz: Option<f32>,
    /// High-pass after the last stage, 12 dB per octave: takes away the lows that the
    /// clipping itself makes out of a chord. `None` leaves them in
    pub lowcut_hz: Option<f32>,
    /// Post-preamp peaking EQ `[hz, q, db]` to tame low-mid mud (`db == 0.0` is identity)
    pub mud_cut: [f32; 3],
    /// Post-preamp high shelf `[hz, db]` for upper-end air/sheen (`db == 0.0` is identity)
    pub air_shelf: [f32; 2],
    /// Level after the preamp in dB across the Gain dial (0, 2.5, 5, 7.5, 10), set so the
    /// loudness stays about the same while the distortion changes
    pub level_db: [f32; 5],
    /// Level after the power stage in dB across the Gain dial (0, 2.5, 5, 7.5, 10). What is
    /// made up here instead of in `level_db` does not push the power stage, so the low end
    /// of the dial stays clean on hard pick attacks
    pub makeup_db: [f32; 5],
    /// Extra gain in dB, over all the stages together, that the Gain dial brings in on top of
    /// `stages[..].gain_db` past 5 (#613): none at 5, half of it at 7, all of it from 9 on
    /// (`preamp::gain_lift_share`), shared equally by the stages. `level_db` is turned down by the
    /// same amount, so what is heard stays as loud (`makeup_db` takes back what the clipping eats).
    /// The clean amps' stages are straight lines up to a knee well above the signal: the dial's
    /// own ramp is too slow to reach it before 10, and a straight ramp that reached it by 8 would
    /// be far harder at 10. This brings the knee into reach at 8 and keeps 10 near 8.
    /// 0.0 leaves the dial as the points of `gain_db` and `level_db` say
    pub gain_lift_db: f32,
    pub tone: ToneModel,
    pub power: PowerModel,
    pub cab: CabModel,
}

const UNUSED_STAGE: StageModel = StageModel {
    coupling_hz: 20.0,
    gain_db: [0.0, 0.0, 0.0],
    headroom: [1.0, 1.0],
    bias: 0.0,
    bias_shift: 0.0,
    lowpass_hz: 20000.0,
    second_order: false,
    finer_when_driven: false,
};

/// Clean: glassy. Two stages with high ceilings that only bend at the top of the Gain dial,
/// a bright lift that is strongest at low gain, scooped mids. Nothing in the preamp squeezes
/// a note, so the amp follows the guitar, and it is as loud as the other two for a guitar
/// recorded at -24 dBFS RMS. Its power stage is what holds the peaks: straight up to its
/// knee, so a held note stays clean, and rounding off the attacks that go over, so they do
/// not reach the output's safety clip, which runs at the host's rate and aliases. With the
/// drive pedal on, the stage is handed square waves at the pedal's Level: under that load
/// it turns itself down and does not clip them again
static CLEAR: AmpModel = AmpModel {
    name: "Clear",
    model_number: "KL-30",
    topology: AmpTopology::CleanAcoustic,
    tight_hz: 112.3,
    focus: [2200.0, 0.90, 8.35],
    bright_hz: 1500.0,
    bright_db: 10.18,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 97.0,
            gain_db: [-5.33, 5.62, 11.66],
            headroom: [18.94, 8.16],
            bias: 0.0,
            bias_shift: 0.25,
            lowpass_hz: 9996.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 117.7,
            gain_db: [-14.09, -7.52, 2.84],
            headroom: [2.34, 6.12],
            bias: 0.05,
            bias_shift: 0.20,
            lowpass_hz: 6569.0,
            second_order: false,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [180.0, 2.14, -9.34],
    air_shelf: [4116.0, 9.46],
    level_db: [39.5, 32.5, 23.5, 15.5, 7.0],
    // The power stage holds the peaks, so nothing is made up or taken back behind it
    makeup_db: [0.0, 0.0, 0.0, 0.0, 0.0],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 86.3,
        bass_db: 10.0,
        bass_reach: 3.4,
        mid_hz: 420.6,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: -0.24,
        scoop_db: 4.0,
        mid_shift_octaves: 0.4,
        treble_hz: 4026.0,
        treble_db: 10.0,
        treble_reach: 4.5,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-18.5, -2.93, 12.0],
        volume_db: [-9.7, -9.7, -10.7],
        clean_to: 0.9,
        sag: 0.02,
        sag_attack_ms: 20.0,
        sag_release_ms: 100.0,
        driven_sag: 40.0,
        driven_sag_from: 0.45,
        resonance_hz: 103.2,
        resonance_db: 1.80,
        presence_hz: 5000.0,
        presence_db: 6.35,
    },
    cab: CLEAR_AMP_CAB,
};

/// Crunch: a mid-forward stack. Little low end goes into the clipping, so chords stay
/// defined; the first stage has headroom to spare, so picking softly cleans it up. At the
/// bottom of the Gain dial every stage is turned down and the level is made up after the
/// power stage, so that hard pick attacks stay clean there. With the drive pedal's Level
/// or Drive up the first stage hands the second one square waves, as in Thunder: that one
/// then clips at twice the rate
static ROAR: AmpModel = AmpModel {
    name: "Roar",
    model_number: "BR-50",
    topology: AmpTopology::VintageCrunch,
    tight_hz: 116.7,
    focus: [2200.0, 1.25, 8.86],
    bright_hz: 1800.0,
    bright_db: 0.54,
    stage_count: 3,
    stages: [
        StageModel {
            coupling_hz: 131.5,
            gain_db: [-12.18, 12.58, 19.91],
            headroom: [7.65, 3.61],
            bias: 0.0,
            bias_shift: 0.72,
            lowpass_hz: 6807.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 120.1,
            gain_db: [-7.19, 26.82, 28.0],
            headroom: [0.56, 1.95],
            bias: 0.1,
            bias_shift: 0.20,
            lowpass_hz: 7241.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 83.2,
            gain_db: [-3.34, 6.54, 26.62],
            headroom: [0.63, 1.13],
            bias: -0.1,
            bias_shift: 0.31,
            lowpass_hz: 11862.0,
            second_order: true,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [450.3, 1.40, -1.37],
    air_shelf: [4319.0, 6.16],
    level_db: [45.5, 14.5, 7.0, 4.0, 2.0],
    makeup_db: [1.5, 1.0, 0.0, 0.0, 0.0],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 95.0,
        bass_db: 10.0,
        bass_reach: 1.6,
        mid_hz: 656.6,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: -1.0,
        scoop_db: 4.0,
        mid_shift_octaves: 0.4,
        treble_hz: 4992.0,
        treble_db: 10.0,
        treble_reach: 2.6,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-26.0, -10.92, 14.0],
        volume_db: [-7.7, -6.7, -7.2],
        clean_to: 0.0,
        sag: 0.095,
        sag_attack_ms: 15.0,
        sag_release_ms: 100.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 111.6,
        resonance_db: 3.50,
        presence_hz: 4000.0,
        presence_db: 7.33,
    },
    cab: ROAR_CAB,
};

/// Edge of breakup: warm and chiming, between Clear's headroom and Roar's crunch. Two stages
/// that bend early but softly, so a light touch stays clean and a hard pick or the Gain dial
/// turned up leans into a round, compressed grind with a lot of even harmonics. A gentle
/// bright lift that goes away as the gain comes up, mids a little forward, and a power stage
/// that sags: playing harder squeezes and warms it, as it does a small old amp
static GLOW: AmpModel = AmpModel {
    name: "Glow",
    model_number: "GL-40",
    topology: AmpTopology::VintageCrunch,
    tight_hz: 67.1,
    focus: [954.0, 0.69, 1.6],
    bright_hz: 2200.0,
    bright_db: 6.6,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 26.0,
            gain_db: [-2.0, 10.0, 18.0],
            headroom: [2.2, 3.0],
            bias: 0.05,
            bias_shift: 0.52,
            lowpass_hz: 13875.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 57.2,
            gain_db: [-4.0, 11.0, 21.0],
            headroom: [1.6, 2.2],
            bias: 0.1,
            bias_shift: 0.48,
            lowpass_hz: 9157.0,
            second_order: false,
            finer_when_driven: true,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [300.0, 0.8, 0.0],
    air_shelf: [3000.0, 0.85],
    level_db: [28.0, 20.0, 8.5, 1.5, -7.0],
    makeup_db: [-0.3, 0.1, 0.2, 0.3, 3.0],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 125.7,
        bass_db: 10.0,
        bass_reach: 0.15,
        mid_hz: 630.0,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: 1.47,
        scoop_db: 4.0,
        mid_shift_octaves: 0.4,
        treble_hz: 3060.0,
        treble_db: 10.0,
        treble_reach: 1.6,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-22.0, -4.0, 12.0],
        volume_db: [-7.7, -7.2, -7.7],
        clean_to: 0.0,
        sag: 0.19,
        sag_attack_ms: 18.0,
        sag_release_ms: 110.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 92.3,
        resonance_db: 3.19,
        presence_hz: 4500.0,
        presence_db: 8.6,
    },
    cab: GLOW_CAB,
};

/// High gain: tight and modern. The low end is cut before the clipping and put back after
/// it, four stages clip a signal with its upper mids pushed forward, and the fizz is
/// filtered off after every stage. A stiff power stage with a strong resonance and presence.
/// The second and third stages do most of the clipping, and are antialiased to match. With
/// the drive pedal's Level up the first stage clips as well and hands the second one square
/// waves: that one then clips at twice the rate
static THUNDER: AmpModel = AmpModel {
    name: "Thunder",
    model_number: "TD-100",
    topology: AmpTopology::ModernHighGain,
    tight_hz: 145.0,
    focus: [682.0, 0.78, 12.0],
    bright_hz: 2000.0,
    bright_db: 2.82,
    stage_count: 4,
    stages: [
        StageModel {
            coupling_hz: 61.5,
            gain_db: [0.0, 6.0, 21.30],
            headroom: [1.76, 5.89],
            bias: 0.0,
            bias_shift: 0.2,
            lowpass_hz: 7960.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 194.0,
            gain_db: [9.86, 20.04, 21.5],
            headroom: [1.65, 1.48],
            bias: 0.1,
            bias_shift: 0.2,
            lowpass_hz: 8220.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 76.0,
            gain_db: [6.12, 9.5, 14.61],
            headroom: [2.92, 0.36],
            bias: -0.1,
            bias_shift: 0.15,
            lowpass_hz: 6899.0,
            second_order: true,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 100.0,
            gain_db: [3.32, 14.92, 27.0],
            headroom: [0.40, 1.45],
            bias: 0.05,
            bias_shift: 0.1,
            lowpass_hz: 10387.0,
            second_order: true,
            finer_when_driven: false,
        },
    ],
    fizz_hz: Some(12267.0),
    lowcut_hz: Some(70.0),
    mud_cut: [306.0, 0.5, -0.09],
    air_shelf: [4173.0, 3.24],
    level_db: [9.0, 7.2, 6.3, 5.0, 4.5],
    makeup_db: [0.0; 5],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 117.0,
        bass_db: 10.0,
        bass_reach: 0.0,
        mid_hz: 384.0,
        mid_q: 0.6,
        mid_db: 12.0,
        mid_centre_db: -5.19,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 3199.0,
        treble_db: 10.0,
        treble_reach: 0.55,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-26.0, -8.0, 10.0],
        volume_db: [-6.5, -5.5, -6.0],
        clean_to: 0.0,
        sag: 0.04,
        sag_attack_ms: 10.0,
        sag_release_ms: 60.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 77.0,
        resonance_db: 1.16,
        presence_hz: 3800.0,
        presence_db: 10.0,
    },
    cab: THUNDER_CAB,
};

/// Singing lead: smooth and compressed. Three stages that bend early and softly, the mids
/// pushed up around 1 kHz so a note sings above the band, the top rounded off before it can
/// fizz, and a power stage that holds its level. Plenty of sustain without the tightness
/// of Thunder or the chords-first crunch of Roar
static SONG: AmpModel = AmpModel {
    name: "Song",
    model_number: "SG-60",
    topology: AmpTopology::VintageCrunch,
    tight_hz: 87.9,
    focus: [1272.0, 0.79, 3.6],
    bright_hz: 2500.0,
    bright_db: 1.72,
    stage_count: 3,
    stages: [
        StageModel {
            coupling_hz: 29.5,
            gain_db: [2.0, 10.0, 17.0],
            headroom: [2.0, 2.6],
            bias: 0.0,
            bias_shift: 0.3,
            lowpass_hz: 8276.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 96.8,
            gain_db: [0.0, 11.0, 19.0],
            headroom: [1.3, 1.8],
            bias: 0.1,
            bias_shift: 0.32,
            lowpass_hz: 6979.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 85.8,
            gain_db: [-2.0, 7.0, 14.0],
            headroom: [1.2, 1.1],
            bias: -0.05,
            bias_shift: 0.18,
            lowpass_hz: 6714.0,
            second_order: false,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
    ],
    fizz_hz: Some(9010.0),
    lowcut_hz: None,
    mud_cut: [381.2, 1.09, -0.8],
    air_shelf: [3518.0, 1.0],
    level_db: [24.0, 14.0, 4.0, 1.0, -1.5],
    makeup_db: [1.3, 1.0, 0.3, 0.2, 0.2],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 126.5,
        bass_db: 10.0,
        bass_reach: 0.3,
        mid_hz: 1046.0,
        mid_q: 0.8,
        mid_db: 9.0,
        mid_centre_db: 3.96,
        scoop_db: 2.0,
        mid_shift_octaves: 0.3,
        treble_hz: 3175.0,
        treble_db: 10.0,
        treble_reach: 1.1,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-26.0, -6.0, 12.0],
        volume_db: [-7.8, -7.3, -7.8],
        clean_to: 0.0,
        sag: 0.08,
        sag_attack_ms: 12.0,
        sag_release_ms: 80.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 103.0,
        resonance_db: 3.25,
        presence_hz: 4000.0,
        presence_db: 8.45,
    },
    cab: SONG_CAB,
};

/// Heavy and loose: a big, dark amp that lets the low end through. Little is cut in front of
/// the clipping, so the bass pushes the stages and the note blooms and sags, the mids sit
/// back, the top is rolled off and the fizz filtered. A soft power stage that sags a lot
/// and a deep resonance, for riffs that move air rather than cut
static RUMBLE: AmpModel = AmpModel {
    name: "Rumble",
    model_number: "DR-80",
    topology: AmpTopology::ModernHighGain,
    tight_hz: 72.1,
    focus: [360.5, 0.7, 2.3],
    bright_hz: 1200.0,
    bright_db: 0.02,
    stage_count: 3,
    stages: [
        StageModel {
            coupling_hz: 19.77,
            gain_db: [4.0, 11.0, 18.0],
            headroom: [2.4, 3.0],
            bias: 0.05,
            bias_shift: 0.3,
            lowpass_hz: 7387.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 41.2,
            gain_db: [2.0, 12.0, 20.0],
            headroom: [1.2, 1.7],
            bias: 0.15,
            bias_shift: 0.3,
            lowpass_hz: 7668.0,
            second_order: false,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 41.2,
            gain_db: [0.0, 8.0, 15.0],
            headroom: [1.1, 1.0],
            bias: -0.1,
            bias_shift: 0.2,
            lowpass_hz: 6728.0,
            second_order: false,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
    ],
    fizz_hz: Some(8240.0),
    lowcut_hz: None,
    mud_cut: [280.5, 1.12, -0.4],
    air_shelf: [3000.0, 0.5],
    level_db: [21.0, 13.0, 7.0, 3.5, 1.0],
    makeup_db: [1.0, 0.6, -0.6, -0.3, 0.1],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 88.6,
        bass_db: 10.0,
        bass_reach: 1.4,
        mid_hz: 458.4,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: -0.75,
        scoop_db: 4.0,
        mid_shift_octaves: 0.4,
        treble_hz: 2562.0,
        treble_db: 10.0,
        treble_reach: 0.0,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-26.0, -6.0, 14.0],
        volume_db: [-7.8, -6.8, -7.8],
        clean_to: 0.0,
        sag: 0.08,
        sag_attack_ms: 12.0,
        sag_release_ms: 90.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 74.0,
        resonance_db: 4.87,
        presence_hz: 3500.0,
        presence_db: 6.23,
    },
    cab: RUMBLE_CAB,
};

/// Mid-gain, thick and warm: a slightly woolly classic rock amp. The low end is let into the
/// clipping and the low mids are fat, the treble is smooth and the bright lift almost
/// absent, and the power stage compresses and sags a lot. Three stages: the first two bend
/// early and softly, so it breaks up from Gain 4 and cleans up with the guitar's volume; the
/// last clips unevenly, so the grind goes fuzzy-warm as the gain passes 6
static CRACK: AmpModel = AmpModel {
    name: "Crack",
    model_number: "KN-45",
    topology: AmpTopology::VintageCrunch,
    tight_hz: 71.5,
    focus: [848.0, 0.68, 2.58],
    bright_hz: 1500.0,
    bright_db: 1.6,
    stage_count: 3,
    stages: [
        StageModel {
            coupling_hz: 22.7,
            gain_db: [0.0, 8.0, 13.0],
            headroom: [2.4, 3.0],
            bias: 0.05,
            bias_shift: 0.38,
            lowpass_hz: 9481.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 59.1,
            gain_db: [-2.0, 9.0, 16.0],
            headroom: [1.4, 2.0],
            bias: 0.1,
            bias_shift: 0.48,
            lowpass_hz: 8560.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 39.8,
            gain_db: [-3.0, 5.5, 14.0],
            headroom: [1.1, 0.8],
            bias: -0.1,
            bias_shift: 0.39,
            lowpass_hz: 7291.0,
            second_order: false,
            finer_when_driven: true,
        },
        UNUSED_STAGE,
    ],
    fizz_hz: Some(8461.0),
    lowcut_hz: None,
    mud_cut: [442.8, 1.41, -0.8],
    air_shelf: [3000.0, 1.0],
    level_db: [30.0, 19.0, 8.0, 4.0, 1.0],
    makeup_db: [0.9, 0.5, 0.1, 0.0, -0.1],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 103.5,
        bass_db: 10.0,
        bass_reach: 1.0,
        mid_hz: 624.0,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: 1.05,
        scoop_db: 3.0,
        mid_shift_octaves: 0.4,
        treble_hz: 2765.0,
        treble_db: 10.0,
        treble_reach: 0.0,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-24.0, -5.0, 13.0],
        volume_db: [-7.5, -7.0, -7.5],
        clean_to: 0.0,
        sag: 0.24,
        sag_attack_ms: 20.0,
        sag_release_ms: 100.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 80.9,
        resonance_db: 4.0,
        presence_hz: 3500.0,
        presence_db: 5.6,
    },
    cab: CRACK_CAB,
};

/// Mid-gain, bright and chimey: rock-and-roll rhythm with sparkle. A bright lift that works
/// at low Gain, honky upper mids and a quick, tight low end; it takes some of Crack's
/// thickness and sag, so the two are takes on one family. Three stages with a lot of
/// headroom, so a light touch stays clear and a hard pick leans into a compressed edge
static SPARK: AmpModel = AmpModel {
    name: "Spark",
    model_number: "GN-45",
    topology: AmpTopology::VintageCrunch,
    tight_hz: 86.0,
    focus: [1290.0, 0.72, 2.71],
    bright_hz: 2500.0,
    bright_db: 8.75,
    stage_count: 3,
    stages: [
        StageModel {
            coupling_hz: 23.8,
            gain_db: [0.0, 7.5, 13.0],
            headroom: [2.4, 3.0],
            bias: 0.05,
            bias_shift: 0.42,
            lowpass_hz: 13050.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 80.9,
            gain_db: [-3.0, 9.0, 16.0],
            headroom: [1.5, 2.1],
            bias: 0.1,
            bias_shift: 0.43,
            lowpass_hz: 9735.0,
            second_order: false,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 56.5,
            gain_db: [-4.0, 5.5, 13.0],
            headroom: [1.3, 1.0],
            bias: -0.05,
            bias_shift: 0.27,
            lowpass_hz: 8156.0,
            second_order: false,
            finer_when_driven: true,
        },
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [361.4, 1.6, -1.0],
    air_shelf: [3000.0, 1.25],
    level_db: [30.0, 19.0, 8.0, 4.0, 1.0],
    makeup_db: [0.8, 0.5, 0.1, -0.2, -0.5],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 124.7,
        bass_db: 10.0,
        bass_reach: 0.5,
        mid_hz: 1169.0,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: 2.62,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 3549.0,
        treble_db: 10.0,
        treble_reach: 3.0,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-24.0, -5.0, 12.0],
        volume_db: [-7.5, -7.0, -7.5],
        clean_to: 0.0,
        sag: 0.17,
        sag_attack_ms: 14.0,
        sag_release_ms: 100.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 101.7,
        resonance_db: 3.38,
        presence_hz: 4500.0,
        presence_db: 8.73,
    },
    cab: SPARK_CAB,
};

/// Crisp modern high gain: tight, thick and compressed. The low end is cut before the
/// clipping and put back after it, so the thump is firm and chords stay clear; four stages
/// clip a signal with its upper mids pushed forward, so every pick attack and note reads
/// under the gain; a steep filter after the last stage takes the fizz off, which is what
/// makes it crisp and not thin. The power stage works hard and sags (deeper than Thunder's),
/// which is where the thick saturation comes from. Antialiased as Thunder is
static SHARP: AmpModel = AmpModel {
    name: "Sharp",
    model_number: "SK-100",
    topology: AmpTopology::ModernHighGain,
    tight_hz: 148.6,
    focus: [2363.0, 0.59, 4.3],
    bright_hz: 2200.0,
    bright_db: 2.23,
    stage_count: 4,
    stages: [
        StageModel {
            coupling_hz: 30.9,
            gain_db: [10.0, 12.0, 19.0],
            headroom: [2.5, 3.0],
            bias: 0.0,
            bias_shift: 0.19,
            lowpass_hz: 12083.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 218.4,
            gain_db: [8.0, 14.0, 20.0],
            headroom: [1.0, 1.4],
            bias: 0.1,
            bias_shift: 0.25,
            lowpass_hz: 8102.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 149.9,
            gain_db: [6.0, 9.5, 18.0],
            headroom: [1.2, 0.9],
            bias: -0.1,
            bias_shift: 0.19,
            lowpass_hz: 7213.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 127.2,
            gain_db: [6.0, 8.0, 15.0],
            headroom: [1.0, 1.3],
            bias: 0.05,
            bias_shift: 0.14,
            lowpass_hz: 6728.0,
            second_order: true,
            finer_when_driven: false,
        },
    ],
    fizz_hz: Some(5946.0),
    lowcut_hz: Some(87.9),
    mud_cut: [298.9, 1.05, -0.4],
    air_shelf: [5938.0, 0.5],
    level_db: [4.0, 2.2, 1.3, 0.0, -0.5],
    makeup_db: [0.2, 0.3, 0.4, 0.2, 0.0],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 110.3,
        bass_db: 10.0,
        bass_reach: 0.9,
        mid_hz: 1116.0,
        mid_q: 0.6,
        mid_db: 12.0,
        mid_centre_db: -0.21,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 3690.0,
        treble_db: 10.0,
        treble_reach: 2.3,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-26.0, -8.0, 10.0],
        volume_db: [-6.5, -5.5, -6.0],
        clean_to: 0.0,
        sag: 0.14,
        sag_attack_ms: 14.0,
        sag_release_ms: 90.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 110.9,
        resonance_db: 4.03,
        presence_hz: 4200.0,
        presence_db: 14.0,
    },
    cab: SHARP_CAB,
};

/// Crisp, hot-rodded high gain: dense, mid-heavy and singing, with the pick attack left in.
/// Four stages, a looser low end than Sharp's (less is cut before the clipping, so the
/// bass pushes it a little), the mids up around 1 kHz and a top that is let through further
/// than Song's. A power stage that holds its level, so the sustain is the preamp's
static EDGE: AmpModel = AmpModel {
    name: "Edge",
    model_number: "HV-100",
    topology: AmpTopology::ModernHighGain,
    tight_hz: 100.1,
    focus: [1272.0, 0.7, 3.3],
    bright_hz: 2500.0,
    bright_db: 2.97,
    stage_count: 4,
    stages: [
        StageModel {
            coupling_hz: 27.4,
            gain_db: [6.0, 12.0, 18.0],
            headroom: [2.2, 2.8],
            bias: 0.0,
            bias_shift: 0.3,
            lowpass_hz: 10124.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 120.5,
            gain_db: [4.0, 13.0, 20.0],
            headroom: [1.2, 1.6],
            bias: 0.1,
            bias_shift: 0.3,
            lowpass_hz: 8280.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 101.7,
            gain_db: [3.0, 10.0, 18.0],
            headroom: [1.2, 1.0],
            bias: -0.05,
            bias_shift: 0.25,
            lowpass_hz: 7708.0,
            second_order: true,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 87.9,
            gain_db: [2.5, 8.5, 15.0],
            headroom: [1.1, 1.2],
            bias: 0.05,
            bias_shift: 0.2,
            lowpass_hz: 7211.0,
            second_order: false,
            finer_when_driven: false,
        },
    ],
    fizz_hz: Some(8034.0),
    lowcut_hz: Some(72.1),
    mud_cut: [330.4, 0.92, -0.4],
    air_shelf: [3000.0, 0.49],
    level_db: [7.3, 2.3, -0.7, -2.7, -3.7],
    makeup_db: [0.2, -0.1, -0.2, -0.2, 0.0],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 121.2,
        bass_db: 10.0,
        bass_reach: 0.35,
        mid_hz: 1007.0,
        mid_q: 0.7,
        mid_db: 10.0,
        mid_centre_db: 2.75,
        scoop_db: 2.0,
        mid_shift_octaves: 0.3,
        treble_hz: 3485.0,
        treble_db: 10.0,
        treble_reach: 0.35,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-26.0, -7.0, 11.0],
        volume_db: [-7.0, -6.5, -7.0],
        clean_to: 0.0,
        sag: 0.07,
        sag_attack_ms: 12.0,
        sag_release_ms: 80.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 95.5,
        resonance_db: 3.02,
        presence_hz: 4200.0,
        presence_db: 9.23,
    },
    cab: EDGE_CAB,
};

/// Acoustic: an electric guitar made to sound like an acoustic one, and the clearest of the
/// amps. Nothing in it clips: two stages with ceilings higher than Clear's, which only round
/// off a string struck hard at the top of the Gain dial, and a power stage that is straight
/// up to its knee. What makes the sound is the frequency response: a treble lift in front
/// that gives back what a magnetic pickup loses, the mids scooped at the dials' centre, and a
/// "cabinet" that is the body of a guitar, open to 9 kHz
static WOOD: AmpModel = AmpModel {
    name: "Wood",
    model_number: "TR-15",
    topology: AmpTopology::CleanAcoustic,
    tight_hz: 82.5,
    focus: [776.8, 0.5, 0.34],
    bright_hz: 2500.0,
    bright_db: 4.36,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 20.1,
            gain_db: [-4.0, 1.0, 12.0],
            headroom: [5.0, 6.0],
            bias: 0.0,
            bias_shift: 0.2,
            lowpass_hz: 18114.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 34.6,
            gain_db: [-6.0, 1.0, 14.0],
            headroom: [3.5, 4.3],
            bias: 0.03,
            bias_shift: 0.2,
            lowpass_hz: 16217.0,
            second_order: true,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [200.0, 0.95, -0.48],
    air_shelf: [3000.0, 0.6],
    level_db: [35.5, 29.5, 25.0, 12.0, -1.5],
    makeup_db: [-0.2, -0.3, -0.2, 1.4, 17.0],
    gain_lift_db: 27.0,
    tone: ToneModel {
        bass_hz: 110.8,
        bass_db: 10.0,
        bass_reach: 1.0,
        mid_hz: 690.8,
        mid_q: 0.6,
        mid_db: 8.0,
        mid_centre_db: 0.3,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 4412.0,
        treble_db: 10.0,
        treble_reach: 2.5,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-24.0, -4.0, 6.5],
        volume_db: [-7.5, -7.5, -8.5],
        clean_to: 0.9,
        sag: 0.05,
        sag_attack_ms: 10.0,
        sag_release_ms: 100.0,
        driven_sag: 40.0,
        driven_sag_from: 0.45,
        resonance_hz: 100.5,
        resonance_db: 0.88,
        presence_hz: 5000.0,
        presence_db: 12.97,
    },
    cab: WOOD_CAB,
};

/// Clean with a snap: bright, tight and quick, for single-coil playing where every string
/// of a chord and the pick on it should read. Two stages with more headroom than Clear's, so
/// the Gain dial adds level far more than grit: a held note is barely bent even at 10. Less
/// low end goes in (nothing woolly under a chord), a bell at 2.4 kHz in front puts the twang
/// forward and the bright lift starts lower. The power stage holds its peaks as Clear's does,
/// from a lower knee: straight up to it, so a chord at the reference level is left alone, and
/// rounding off the pick attacks that go over. Its sag is small and fast, so an attack is not
/// squeezed. Under the drive pedal it gives way as Clear's does
static SNAP: AmpModel = AmpModel {
    name: "Snap",
    model_number: "SM-20",
    topology: AmpTopology::CleanAcoustic,
    tight_hz: 98.4,
    focus: [2416.0, 0.81, 2.36],
    bright_hz: 1200.0,
    bright_db: 8.26,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 30.6,
            gain_db: [-4.0, 2.5, 10.0],
            headroom: [5.0, 6.0],
            bias: 0.0,
            bias_shift: 0.2,
            lowpass_hz: 17861.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 72.5,
            gain_db: [-6.0, 4.0, 16.0],
            headroom: [3.6, 4.4],
            bias: 0.05,
            bias_shift: 0.2,
            lowpass_hz: 14171.0,
            second_order: false,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [200.0, 0.67, -0.48],
    air_shelf: [3605.0, 0.43],
    level_db: [31.5, 26.0, 18.0, 9.5, 0.0],
    makeup_db: [0.0, -0.1, -0.1, 0.0, -0.2],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 111.0,
        bass_db: 10.0,
        bass_reach: 0.7,
        mid_hz: 444.1,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: -3.85,
        scoop_db: 4.0,
        mid_shift_octaves: 0.4,
        treble_hz: 3529.0,
        treble_db: 10.0,
        treble_reach: 3.0,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-18.5, -1.0, 12.0],
        volume_db: [-8.7, -8.9, -9.7],
        clean_to: 0.7,
        sag: 0.04,
        sag_attack_ms: 8.0,
        sag_release_ms: 60.0,
        driven_sag: 40.0,
        driven_sag_from: 0.45,
        resonance_hz: 99.6,
        resonance_db: 1.36,
        presence_hz: 5500.0,
        presence_db: 8.09,
    },
    cab: SNAP_AMP_CAB,
};

/// Neutral: the amp to put pedals in front of. Nothing in it has a colour. Two stages with
/// ceilings so high that a guitar at the reference level is not bent anywhere on the Gain
/// dial up to 7.5, symmetrical, so they add no even harmonics, no lift in front, no focus,
/// no coloured filter after them, and a tone network that is flat with the dials at their
/// centres. The power stage holds its peaks as Clear's does and does not sag, so the
/// last chord of a phrase is as loud as the first
static FLAT: AmpModel = AmpModel {
    name: "Flat",
    model_number: "FL-10",
    topology: AmpTopology::CleanAcoustic,
    tight_hz: 20.0,
    focus: [1000.0, 0.7, 0.0],
    bright_hz: 2000.0,
    bright_db: 0.0,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 20.0,
            gain_db: [-4.0, 1.0, 12.0],
            headroom: [8.0, 8.0],
            bias: 0.0,
            bias_shift: 0.0,
            lowpass_hz: 20000.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 20.0,
            gain_db: [-6.0, 1.0, 14.0],
            headroom: [6.0, 6.0],
            bias: 0.0,
            bias_shift: 0.0,
            lowpass_hz: 20000.0,
            second_order: false,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [200.0, 1.0, 0.0],
    air_shelf: [4000.0, 0.0],
    level_db: [35.5, 29.5, 25.0, 12.0, -1.5],
    makeup_db: [0.0, 0.0, 0.0, 1.0, 16.0],
    gain_lift_db: 30.0,
    tone: ToneModel {
        bass_hz: 100.0,
        bass_db: 10.0,
        bass_reach: 1.9,
        mid_hz: 700.0,
        mid_q: 0.6,
        mid_db: 8.0,
        mid_centre_db: 0.0,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 4000.0,
        treble_db: 10.0,
        treble_reach: 1.7,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-24.0, -4.0, 6.5],
        volume_db: [-7.5, -7.5, -8.5],
        clean_to: 0.9,
        sag: 0.0,
        sag_attack_ms: 10.0,
        sag_release_ms: 100.0,
        driven_sag: 40.0,
        driven_sag_from: 0.45,
        resonance_hz: 100.0,
        resonance_db: 0.4,
        presence_hz: 5000.0,
        presence_db: 1.0,
    },
    cab: FLAT_AMP_CAB,
};

/// Dark, warm and round: a clean for jazz and soul. Two stages with high ceilings that bend
/// only at the very top of the Gain dial and then softly, a warm bump at 200 Hz, a bass
/// range that reaches far (14 dB of shelf), a bell in front that thickens the low mids and a
/// top that is rolled off from about 4.5 kHz, in the stages' own low-passes and in a shelf
/// after them. Its power stage sags a little and slowly, so a chord settles rather than
/// snaps
static VELVET: AmpModel = AmpModel {
    name: "Velvet",
    model_number: "FJ-12",
    topology: AmpTopology::CleanAcoustic,
    tight_hz: 40.0,
    focus: [300.0, 0.7, 1.0],
    bright_hz: 1500.0,
    bright_db: 0.0,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 25.0,
            gain_db: [-4.0, 1.0, 12.0],
            headroom: [5.0, 6.0],
            bias: 0.0,
            bias_shift: 0.2,
            lowpass_hz: 9000.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 30.0,
            gain_db: [-6.0, 1.0, 14.0],
            headroom: [3.5, 4.3],
            bias: 0.03,
            bias_shift: 0.2,
            lowpass_hz: 5200.0,
            second_order: false,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [200.0, 0.8, 2.5],
    air_shelf: [4500.0, -6.0],
    level_db: [31.5, 25.5, 19.5, 8.0, 3.0],
    makeup_db: [0.5, 0.5, 2.0, 0.5, 7.5],
    gain_lift_db: 24.0,
    tone: ToneModel {
        bass_hz: 140.0,
        bass_db: 14.0,
        bass_reach: 1.0,
        mid_hz: 500.0,
        mid_q: 0.6,
        mid_db: 8.0,
        mid_centre_db: 0.0,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 3500.0,
        treble_db: 10.0,
        treble_reach: 0.2,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-24.0, -4.0, 6.5],
        volume_db: [-7.5, -7.5, -8.5],
        clean_to: 0.85,
        sag: 0.03,
        sag_attack_ms: 25.0,
        sag_release_ms: 100.0,
        driven_sag: 40.0,
        driven_sag_from: 0.45,
        resonance_hz: 90.0,
        resonance_db: 1.0,
        presence_hz: 4000.0,
        presence_db: 3.0,
    },
    cab: VELVET_AMP_CAB,
};

/// A small amp turned up: low headroom, so it breaks up from about Gain 3, and a power stage
/// that sags deeply, so a hard chord squashes and blooms and comes back. The low end is let
/// into the clipping and goes loose, the mids hump at 900 Hz and the top is rolled off by
/// 5 kHz. Two stages, the second lower than the first: fuzzy, not high-gain, at Gain 10
static POCKET: AmpModel = AmpModel {
    name: "Pocket",
    model_number: "PK-5",
    topology: AmpTopology::VintageCrunch,
    tight_hz: 45.0,
    focus: [900.0, 0.7, 3.0],
    bright_hz: 1800.0,
    bright_db: 1.0,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 20.0,
            gain_db: [-4.0, 12.0, 17.0],
            headroom: [1.4, 1.8],
            bias: 0.08,
            bias_shift: 0.9,
            lowpass_hz: 7000.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 30.0,
            gain_db: [-6.0, 10.0, 17.0],
            headroom: [1.0, 1.5],
            bias: 0.12,
            bias_shift: 0.9,
            lowpass_hz: 5200.0,
            second_order: false,
            finer_when_driven: true,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: Some(5000.0),
    lowcut_hz: None,
    mud_cut: [300.0, 0.8, 0.0],
    air_shelf: [3000.0, -1.0],
    level_db: [29.5, 20.0, 8.5, 5.5, 1.0],
    makeup_db: [0.0, 0.0, 0.0, 0.0, 0.0],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 120.0,
        bass_db: 10.0,
        bass_reach: 1.6,
        mid_hz: 900.0,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: 2.5,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 2400.0,
        treble_db: 10.0,
        treble_reach: 1.1,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-22.0, -4.0, 12.0],
        volume_db: [-7.5, -7.0, -7.5],
        clean_to: 0.0,
        sag: 0.45,
        sag_attack_ms: 20.0,
        sag_release_ms: 110.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 95.0,
        resonance_db: 2.5,
        presence_hz: 3200.0,
        presence_db: 3.0,
    },
    cab: POCKET_AMP_CAB,
};

/// Transistor style: nothing sags and nothing leans to one side. Two stages with high ceilings,
/// the same up and down (so odd harmonics only, no bias and no shift), that only add gain; the
/// clipping is done by the power stage, which is straight up to a knee close under its ceiling
/// (`clean_to`) and bends only what goes over, so the corner is abrupt and no softer than the
/// stage's own. Bright and edgy, a tight low end and a top held to 5 kHz so the edge does not
/// fizz
static SOLID: AmpModel = AmpModel {
    name: "Solid",
    model_number: "MS-60",
    topology: AmpTopology::VintageCrunch,
    tight_hz: 240.0,
    focus: [2800.0, 0.8, 3.0],
    bright_hz: 2500.0,
    bright_db: 4.0,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 60.0,
            gain_db: [0.0, 8.0, 17.0],
            headroom: [3.0, 3.0],
            bias: 0.0,
            bias_shift: 0.0,
            lowpass_hz: 12000.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 90.0,
            gain_db: [-2.0, 8.0, 17.0],
            headroom: [1.1, 1.1],
            bias: 0.0,
            bias_shift: 0.0,
            lowpass_hz: 8000.0,
            second_order: true,
            finer_when_driven: true,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: Some(5500.0),
    lowcut_hz: Some(230.0),
    mud_cut: [350.0, 1.0, -1.5],
    air_shelf: [4000.0, 3.0],
    level_db: [31.5, 26.0, 21.0, 11.0, 4.5],
    makeup_db: [4.5, 4.5, 5.0, 6.0, 7.0],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 110.0,
        bass_db: 10.0,
        bass_reach: 4.0,
        mid_hz: 1000.0,
        mid_q: 0.7,
        mid_db: 8.0,
        mid_centre_db: 0.0,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 3500.0,
        treble_db: 10.0,
        treble_reach: 6.0,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-18.0, 0.0, 16.0],
        volume_db: [-19.0, -17.5, -19.0],
        clean_to: 0.8,
        sag: 0.0,
        sag_attack_ms: 10.0,
        sag_release_ms: 100.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 110.0,
        resonance_db: 1.5,
        presence_hz: 4500.0,
        presence_db: 5.0,
    },
    cab: SOLID_AMP_CAB,
};

/// Modern singing lead: one note at a time, long and round. Four stages share the work, so at Gain
/// 5 none is driven far past its knee, and the break-up comes in over a wide range of playing.
/// Every stage turns the signal over, and the low ceiling is on one side in the first two, on the
/// other in the third and back again in the fourth: so the last three all flatten the same half of
/// the note, and their even harmonics add up instead of cancelling. At Gain 5 that puts the octave
/// over the third harmonic up to D4 and about level with it above, at least 5 dB better off than
/// Song's and Edge's as it leaves the head: round where theirs is hard. The lows are cut in front
/// of every stage after the first, and the low mids are put back after the clipping instead
/// (`mud_cut` is a lift here). A wide bell at 1 kHz pushes the voice of the guitar into the
/// clipping, and the stages' own low-passes and the fizz filter keep the top smooth. The power
/// stage gives way slowly (only Sting's is slower), so the pick gets through and the note settles
/// in behind it
static BLOOM: AmpModel = AmpModel {
    name: "Bloom",
    model_number: "BL-50",
    topology: AmpTopology::ModernHighGain,
    tight_hz: 105.0,
    focus: [1000.0, 0.6, 6.5],
    bright_hz: 2400.0,
    bright_db: 4.0,
    stage_count: 4,
    stages: [
        StageModel {
            coupling_hz: 35.0,
            gain_db: [3.0, 11.5, 17.5],
            headroom: [2.4, 3.2],
            bias: 0.05,
            bias_shift: 0.35,
            lowpass_hz: 9000.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 170.0,
            gain_db: [1.0, 12.0, 18.5],
            headroom: [1.3, 2.2],
            bias: 0.12,
            bias_shift: 0.3,
            lowpass_hz: 7500.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 130.0,
            gain_db: [0.0, 9.0, 15.5],
            headroom: [1.7, 0.95],
            bias: -0.06,
            bias_shift: 0.25,
            lowpass_hz: 7000.0,
            second_order: true,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 100.0,
            gain_db: [-1.0, 6.0, 12.0],
            headroom: [0.95, 1.9],
            bias: 0.1,
            bias_shift: 0.2,
            lowpass_hz: 6500.0,
            second_order: false,
            finer_when_driven: false,
        },
    ],
    fizz_hz: Some(6500.0),
    lowcut_hz: Some(95.0),
    // The low mids the couplings kept out of the clipping, put back clean
    mud_cut: [230.0, 0.7, 3.0],
    air_shelf: [3600.0, 0.0],
    level_db: [20.0, 11.0, 2.0, -1.0, -2.5],
    makeup_db: [0.0; 5],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 130.0,
        bass_db: 10.0,
        bass_reach: 0.5,
        mid_hz: 1150.0,
        mid_q: 0.7,
        mid_db: 9.0,
        mid_centre_db: 2.0,
        scoop_db: 2.0,
        mid_shift_octaves: 0.3,
        treble_hz: 3200.0,
        treble_db: 10.0,
        treble_reach: 0.8,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-26.0, -7.0, 11.0],
        volume_db: [-8.8, -8.3, -8.8],
        clean_to: 0.0,
        sag: 0.16,
        sag_attack_ms: 28.0,
        sag_release_ms: 110.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 100.0,
        resonance_db: 2.5,
        presence_hz: 3800.0,
        presence_db: 7.0,
    },
    cab: BLOOM_AMP_CAB,
};

/// Folk: an electric guitar heard as a small acoustic one, played with the fingers. Wood's clean
/// stages and its power stage, so it is as clear as Wood; the mud between 200 and 400 Hz is taken
/// out before them and the pick's top is not pushed as far, and the body does the rest
static FOLK: AmpModel = AmpModel {
    name: "Folk",
    model_number: "FK-20",
    topology: AmpTopology::CleanAcoustic,
    tight_hz: 82.5,
    focus: [776.8, 0.5, 0.34],
    bright_hz: 2500.0,
    bright_db: 4.36,
    stage_count: 2,
    stages: [
        StageModel {
            coupling_hz: 20.1,
            gain_db: [-4.0, 1.0, 12.0],
            headroom: [5.0, 6.0],
            bias: 0.0,
            bias_shift: 0.2,
            lowpass_hz: 13000.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 34.6,
            gain_db: [-6.0, 1.0, 14.0],
            headroom: [3.5, 4.3],
            bias: 0.03,
            bias_shift: 0.2,
            lowpass_hz: 13000.0,
            second_order: true,
            finer_when_driven: false,
        },
        UNUSED_STAGE,
        UNUSED_STAGE,
    ],
    fizz_hz: None,
    lowcut_hz: None,
    mud_cut: [300.0, 0.8, -3.5],
    air_shelf: [5000.0, 0.5],
    level_db: [35.5, 29.5, 25.0, 12.0, -1.5],
    makeup_db: [-1.4, -1.0, -1.3, 0.0, 13.4],
    gain_lift_db: 25.3,
    tone: ToneModel {
        bass_hz: 110.8,
        bass_db: 10.0,
        bass_reach: 1.0,
        mid_hz: 690.8,
        mid_q: 0.6,
        mid_db: 8.0,
        mid_centre_db: 0.3,
        scoop_db: 3.0,
        mid_shift_octaves: 0.3,
        treble_hz: 4412.0,
        treble_db: 10.0,
        treble_reach: 2.5,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-24.0, -4.0, 6.5],
        volume_db: [-7.5, -7.5, -8.5],
        clean_to: 0.9,
        sag: 0.05,
        sag_attack_ms: 10.0,
        sag_release_ms: 100.0,
        driven_sag: 40.0,
        driven_sag_from: 0.45,
        resonance_hz: 100.5,
        resonance_db: 0.88,
        presence_hz: 5000.0,
        presence_db: 12.97,
    },
    cab: FOLK_CAB,
};

/// High gain lead for a bright bridge pickup: the pick first, then a long note. Four stages flatten
/// a note so far that little of its pick is left. The power stage brings it back: it is driven into
/// its knee and gives way by up to half (`sag`) over some 40 ms, so the pick is through before the
/// note settles. Much slower, and a steady tone at full Gain is still settling after a quarter of a
/// second, which the aliasing tests hear.
///
/// A stage that is driven this hard also flattens what the dials in front of it do. So the lift at
/// 2 kHz that is the amp's voice is the cabinet's (`bite`), the Bass and Treble shelves reach
/// far at their ends (`bass_reach`, `treble_reach`), and the top is opened in front of the power
/// stage (`air_shelf`, `presence_db`) and closed again behind it, by a cabinet that rolls off from
/// 4 kHz: the pick keeps its edge and a bright pickup's ice is gone. A wide bell at 800 Hz in front
/// of the first stage gives a thin pickup a body to clip
static STING: AmpModel = AmpModel {
    name: "Sting",
    model_number: "ST-45",
    topology: AmpTopology::ModernHighGain,
    tight_hz: 105.0,
    focus: [800.0, 0.55, 6.5],
    bright_hz: 2400.0,
    bright_db: 1.0,
    stage_count: 4,
    stages: [
        StageModel {
            coupling_hz: 35.0,
            gain_db: [1.0, 12.0, 20.0],
            headroom: [2.4, 3.2],
            bias: 0.08,
            bias_shift: 0.3,
            lowpass_hz: 6000.0,
            second_order: false,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 140.0,
            gain_db: [-2.0, 10.0, 18.0],
            headroom: [1.5, 1.1],
            bias: 0.2,
            bias_shift: 0.4,
            lowpass_hz: 7000.0,
            second_order: true,
            finer_when_driven: true,
        },
        StageModel {
            coupling_hz: 130.0,
            gain_db: [-2.0, 7.0, 13.0],
            headroom: [1.2, 1.7],
            bias: -0.18,
            bias_shift: 0.3,
            lowpass_hz: 7000.0,
            second_order: true,
            finer_when_driven: false,
        },
        StageModel {
            coupling_hz: 110.0,
            gain_db: [-3.0, 7.0, 12.0],
            headroom: [1.6, 1.3],
            bias: 0.08,
            bias_shift: 0.2,
            lowpass_hz: 7000.0,
            second_order: false,
            finer_when_driven: false,
        },
    ],
    fizz_hz: Some(9000.0),
    lowcut_hz: Some(70.0),
    mud_cut: [300.0, 0.7, 1.5],
    air_shelf: [4200.0, 7.0],
    level_db: [23.0, 11.0, 1.0, -1.5, -2.5],
    makeup_db: [0.0; 5],
    gain_lift_db: 0.0,
    tone: ToneModel {
        bass_hz: 120.0,
        bass_db: 10.0,
        bass_reach: 3.2,
        mid_hz: 1900.0,
        mid_q: 0.8,
        mid_db: 9.0,
        mid_centre_db: -2.0,
        scoop_db: 1.5,
        mid_shift_octaves: 0.3,
        treble_hz: 3000.0,
        treble_db: 10.0,
        treble_reach: 4.0,
        mid_level_db: 2.0,
    },
    power: PowerModel {
        drive_db: [-26.0, 0.3, 11.0],
        volume_db: [-10.0, -9.5, -10.0],
        clean_to: 0.68,
        sag: 0.49,
        sag_attack_ms: 40.0,
        sag_release_ms: 112.0,
        driven_sag: 0.0,
        driven_sag_from: 0.0,
        resonance_hz: 120.0,
        resonance_db: 1.0,
        presence_hz: 3400.0,
        presence_db: 8.4,
    },
    cab: STING_AMP_CAB,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_every_amp_has_a_usable_model() {
        for (index, amp) in Amp::ALL.iter().enumerate() {
            let model = amp.model();
            assert_eq!(amp.index(), index);
            assert!(!model.name.is_empty() && !model.model_number.is_empty());
            assert!(model.focus[0] > 0.0 && model.focus[1] > 0.0);
            assert!(model.cab.air_ratio >= 1.0);
            assert!((1..=MAX_STAGES).contains(&model.stage_count));
            for stage in &model.stages[..model.stage_count] {
                assert!(stage.headroom[0] > 0.0 && stage.headroom[1] > 0.0);
                assert!(
                    stage.gain_db[1] >= stage.gain_db[0] && stage.gain_db[2] >= stage.gain_db[1]
                );
                assert!(stage.bias_shift >= 0.0);
            }
            assert!(model.power.sag >= 0.0 && model.power.sag < 0.5);
            assert!(model.cab.breakup_hz[0] < model.cab.breakup_hz[1]);
        }
    }

    #[test]
    fn test_speakers_are_usable() {
        for (index, speaker) in SPEAKERS.iter().enumerate() {
            assert_eq!(speaker_index(speaker.id), Some(index), "{}: ids must differ", speaker.id);
            assert!(!speaker.id.ends_with(".wav") && !speaker.id.is_empty());
            assert!(speaker.name.chars().count() <= 10, "{}", speaker.name);
            assert!(speaker.name.chars().all(|letter| !letter.is_lowercase()));
            let cab = &speaker.cab;
            assert!(cab.air_ratio >= 1.0 && cab.breakup_hz[0] < cab.breakup_hz[1]);
            assert!(cab.body[0] < cab.dip[0] && cab.dip[0] < cab.bite[0], "{}", speaker.id);
            assert!(cab.bite[0] < cab.rolloff_hz && cab.ir_ms <= 20.0);
            for other in &SPEAKERS[..index] {
                assert!(other.name != speaker.name && other.cab != speaker.cab);
            }
        }
    }

    #[test]
    fn test_amp_ids_are_frozen() {
        // A project stores these: the first six keep their places, new ones go at the end
        let ids: Vec<&str> = (0..Amp::variants().len()).map(|i| Amp::ids().unwrap()[i]).collect();
        assert_eq!(
            ids,
            [
                "klar", "brol", "torden", "glod", "sang", "dron", "knald", "gnist", "skarp",
                "hvas", "trae", "smaeld", "flad", "floejl", "lomme", "massiv", "blomst", "folk",
                "stik"
            ]
        );
        assert_eq!(Amp::ALL.len(), ids.len());
    }

    #[test]
    fn test_speaker_ids_are_frozen() {
        // A project stores these: one may be added, none renamed or taken away
        let ids: Vec<&str> = SPEAKERS.iter().map(|speaker| speaker.id).collect();
        for id in [
            "1x10-small",
            "1x12-open",
            "2x12-open",
            "4x10-crisp",
            "4x12-mid",
            "4x12-tight",
            "1x15-deep",
            "1x8-tiny",
            "2x12-punch",
            "4x12-heavy",
            "1x12-clear",
            "1x10-snap",
            "2x12-chime",
            "full-range",
            "1x12-closed",
            "2x12-vintage",
            "1x12-hush",
        ] {
            assert!(ids.contains(&id), "{id}");
        }
    }
}
