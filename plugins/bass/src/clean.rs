//! The clean-sound track's scorecard for the bass (`tracks/clean/README.md`)

use crate::bass::{
    Bass, BassSettings, Voice, BEND_MAX, SUSTAIN_MAX_S, SUSTAIN_MIN_S, TONE_MAX_HZ, TONE_MIN_HZ,
};
use suite_common::clean::{self, Card, Voiced, RATE};

struct Player(Bass);

impl Voiced for Player {
    type Settings = BassSettings;
    fn create() -> Self {
        let mut bass = Bass::new();
        bass.set_sample_rate(RATE);
        Self(bass)
    }
    fn apply(&mut self, settings: &BassSettings) {
        self.0.set(settings);
    }
    fn note_on(&mut self, note: u8, velocity: f32) {
        self.0.note_on(note, velocity);
    }
    fn note_off(&mut self, note: u8) {
        self.0.note_off(note);
    }
    fn next(&mut self) -> f32 {
        self.0.process()
    }
}

/// The range of the instrument the notes are played over: the four open strings and up to G4
const RANGE: std::ops::RangeInclusive<u8> = 28..=67;

/// Each knob of the pedal at its two ends, from the voice it is on: the name and the two settings
fn jumps(voice: Voice) -> Vec<(&'static str, BassSettings, BassSettings)> {
    let base = voice.settings();
    let both = |name, change: fn(&mut BassSettings, bool)| {
        let (mut low, mut high) = (base, base);
        change(&mut low, false);
        change(&mut high, true);
        (name, low, high)
    };
    vec![
        both("drive", |s, high| s.drive = if high { 1.0 } else { 0.0 }),
        both("brightness", |s, high| s.brightness = if high { 1.0 } else { 0.0 }),
        both("sub", |s, high| s.sub = if high { 1.0 } else { 0.0 }),
        both("tone", |s, high| s.tone_hz = if high { TONE_MAX_HZ } else { TONE_MIN_HZ }),
        both("sustain", |s, high| s.sustain_s = if high { SUSTAIN_MAX_S } else { SUSTAIN_MIN_S }),
        both("transpose", |s, high| s.transpose = if high { 24.0 } else { -24.0 }),
        both("bend", |s, high| s.bend = if high { BEND_MAX as f32 } else { 1.0 }),
        both("voice", |s, high| {
            *s = if high { Voice::Groove.settings() } else { Voice::Metal.settings() }
        }),
    ]
}

#[test]
#[ignore = "the scorecard of tracks/clean: cargo test -p bass --release --lib -- --ignored clean_scorecard --nocapture"]
fn clean_scorecard() {
    let mut card = Card::new("bass");
    let (mut on, mut off) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    let mut jump = f32::NEG_INFINITY;
    for voice in Voice::ALL {
        let (voice_on, voice_off) =
            clean::note_clicks_db::<Player>(&voice.settings(), &[28, 40, 52, 64]);
        on = on.max(voice_on);
        off = off.max(voice_off);
        for (_, low, high) in jumps(voice) {
            jump = jump.max(clean::jump_click_db::<Player>(40, &low, &high));
        }
    }
    card.put("click_on_db_lower", on as f64);
    card.put("click_off_db_lower", off as f64);
    card.put("click_jump_db_lower", jump as f64);

    let (mut rms, mut dc) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for voice in Voice::ALL {
        let (voice_rms, voice_dc) =
            clean::after_the_note_db::<Player>(&voice.settings(), 40, 0.5, 8.0);
        rms = rms.max(voice_rms);
        dc = dc.max(voice_dc);
    }
    card.put("noise_db_lower", rms);
    card.put("dc_db_lower", dc);

    let notes: Vec<u8> = RANGE.collect();
    let mut uneven = f64::NEG_INFINITY;
    for voice in Voice::ALL {
        uneven = uneven.max(clean::evenness_db::<Player>(&voice.settings(), &notes, 1.0));
    }
    card.put("evenness_db_lower", uneven);
    // The bass plays one string: one voice
    card.put(
        "cpu_us_lower",
        clean::micros_per_block_per_voice::<Player>(&Voice::Metal.settings(), &[40]),
    );
    card.print();
}
