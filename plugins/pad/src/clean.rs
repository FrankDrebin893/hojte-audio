//! The clean-sound track's scorecard for the pad (`tracks/clean/README.md`)

use crate::pad::{self, PadSettings, ShimmerPad};
use suite_common::clean::{self, Card, Voiced, RATE};

struct Player(ShimmerPad);

impl Voiced for Player {
    type Settings = PadSettings;
    fn create() -> Self {
        let mut pad = ShimmerPad::new();
        pad.set_sample_rate(RATE);
        Self(pad)
    }
    fn apply(&mut self, settings: &PadSettings) {
        self.0.set(settings);
    }
    fn note_on(&mut self, note: u8, velocity: f32) {
        self.0.note_on(note, velocity);
    }
    fn note_off(&mut self, note: u8) {
        self.0.note_off(note);
    }
    fn next(&mut self) -> f32 {
        let (left, right) = self.0.process();
        0.5 * (left + right)
    }
}

/// Each knob of the pedal at its two ends: the name, and the settings with it at the low end and at the high
fn jumps() -> Vec<(&'static str, PadSettings, PadSettings)> {
    let base = PadSettings::default();
    let both = |name, change: fn(&mut PadSettings, bool)| {
        let (mut low, mut high) = (base, base);
        change(&mut low, false);
        change(&mut high, true);
        (name, low, high)
    };
    vec![
        both("attack", |s, h| s.attack_s = if h { pad::ATTACK_MAX_S } else { pad::ATTACK_MIN_S }),
        both("release", |s, h| {
            s.release_s = if h { pad::RELEASE_MAX_S } else { pad::RELEASE_MIN_S }
        }),
        both("cutoff", |s, h| {
            s.cutoff_hz = if h { pad::CUTOFF_MAX_HZ } else { pad::CUTOFF_MIN_HZ }
        }),
        both("detune", |s, h| s.detune_cents = if h { pad::DETUNE_MAX_CENTS } else { 0.0 }),
        both("breath", |s, h| s.breath = if h { 1.0 } else { 0.0 }),
        both("motion", |s, h| s.motion = if h { 1.0 } else { 0.0 }),
        both("dry", |s, h| s.dry = if h { 1.0 } else { 0.0 }),
        both("chorus_on", |s, h| s.chorus_on = h),
        both("chorus", |s, h| s.chorus = if h { 1.0 } else { 0.0 }),
        both("reverb", |s, h| s.reverb = if h { 1.0 } else { 0.0 }),
        both("reverb_decay", |s, h| {
            s.reverb_decay_s = if h { pad::REVERB_DECAY_MAX_S } else { pad::REVERB_DECAY_MIN_S }
        }),
        both("shimmer_on", |s, h| s.shimmer_on = h),
        both("shimmer", |s, h| s.shimmer = if h { pad::SHIMMER_MAX } else { 0.0 }),
        both("bend", |s, h| s.bend = if h { pad::BEND_MAX as f32 } else { pad::BEND_MIN as f32 }),
    ]
}

#[test]
#[ignore = "the scorecard of tracks/clean: cargo test -p pad --release --lib -- --ignored clean_scorecard --nocapture"]
fn clean_scorecard() {
    let mut card = Card::new("pad");
    // A pad that swells in 10 ms makes its click audible; the default swells in 1.5 s
    let quick = PadSettings { attack_s: pad::ATTACK_MIN_S, ..PadSettings::default() };
    let (on, off) = clean::note_clicks_db::<Player>(&quick, &[36, 48, 60, 72]);
    card.put("click_on_db_lower", on as f64);
    card.put("click_off_db_lower", off as f64);
    let jump = jumps()
        .iter()
        .map(|(_, low, high)| clean::jump_click_db::<Player>(48, low, high))
        .fold(f32::NEG_INFINITY, f32::max);
    card.put("click_jump_db_lower", jump as f64);

    let (rms, dc) = clean::after_the_note_db::<Player>(&PadSettings::default(), 48, 1.0, 40.0);
    card.put("noise_db_lower", rms);
    card.put("dc_db_lower", dc);

    let notes: Vec<u8> = (36..=84).step_by(2).collect();
    card.put(
        "evenness_db_lower",
        clean::evenness_db::<Player>(&PadSettings::default(), &notes, 4.0),
    );
    card.put(
        "cpu_us_lower",
        clean::micros_per_block_per_voice::<Player>(&PadSettings::default(), &[48, 52, 55, 60]),
    );
    card.print();
}
