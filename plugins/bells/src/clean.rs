//! The clean-sound track's scorecard for the bells (`tracks/clean/README.md`)

use crate::bells::{self, BellSettings, GlassBells};
use suite_common::clean::{self, Card, Voiced, RATE};

struct Player(GlassBells);

impl Voiced for Player {
    type Settings = BellSettings;
    fn create() -> Self {
        let mut bells = GlassBells::new();
        bells.set_sample_rate(RATE);
        Self(bells)
    }
    fn apply(&mut self, settings: &BellSettings) {
        self.0.set(settings);
    }
    fn note_on(&mut self, note: u8, velocity: f32) {
        self.0.note_on(note, velocity);
    }
    /// A bell rings out by itself: letting go does nothing
    fn note_off(&mut self, _note: u8) {}
    fn next(&mut self) -> f32 {
        let (left, right) = self.0.process();
        0.5 * (left + right)
    }
}

/// Each knob of the pedal at its two ends: the name, and the settings with it at the low end and at the high
fn jumps() -> Vec<(&'static str, BellSettings, BellSettings)> {
    let base = BellSettings::default();
    let both = |name, change: fn(&mut BellSettings, bool)| {
        let (mut low, mut high) = (base, base);
        change(&mut low, false);
        change(&mut high, true);
        (name, low, high)
    };
    vec![
        both("brightness", |s, h| s.brightness = if h { 1.0 } else { 0.0 }),
        both("decay", |s, h| s.decay_s = if h { bells::DECAY_MAX_S } else { bells::DECAY_MIN_S }),
        both("attack", |s, h| {
            s.attack_ms = if h { bells::ATTACK_MAX_MS } else { bells::ATTACK_MIN_MS }
        }),
        both("dry", |s, h| s.dry = if h { 1.0 } else { 0.0 }),
        both("delay_on", |s, h| s.delay_on = h),
        both("delay_time", |s, h| {
            s.delay_ms = if h { bells::DELAY_MAX_MS } else { bells::DELAY_MIN_MS }
        }),
        both("delay_feedback", |s, h| s.delay_feedback = if h { bells::FEEDBACK_MAX } else { 0.0 }),
        both("delay_mix", |s, h| s.delay_mix = if h { 1.0 } else { 0.0 }),
        both("reverb_on", |s, h| s.reverb_on = h),
        both("reverb_decay", |s, h| {
            s.reverb_decay_s = if h { bells::REVERB_DECAY_MAX_S } else { bells::REVERB_DECAY_MIN_S }
        }),
        both("reverb_mix", |s, h| s.reverb_mix = if h { 1.0 } else { 0.0 }),
        both("bend", |s, h| {
            s.bend = if h { bells::BEND_MAX as f32 } else { bells::BEND_MIN as f32 }
        }),
    ]
}

#[test]
#[ignore = "the scorecard of tracks/clean: cargo test -p bells --release --lib -- --ignored clean_scorecard --nocapture"]
fn clean_scorecard() {
    let mut card = Card::new("bells");
    // A bell is struck and rings out: there is no end of a note, so one click, at the strike
    let (on, _) = clean::note_clicks_db::<Player>(&BellSettings::default(), &[48, 60, 72, 84]);
    card.put("click_on_db_lower", on as f64);
    let jump = jumps()
        .iter()
        .map(|(_, low, high)| clean::jump_click_db::<Player>(60, low, high))
        .fold(f32::NEG_INFINITY, f32::max);
    card.put("click_jump_db_lower", jump as f64);

    let (rms, dc) = clean::after_the_note_db::<Player>(&BellSettings::default(), 60, 0.1, 40.0);
    card.put("noise_db_lower", rms);
    card.put("dc_db_lower", dc);

    let notes: Vec<u8> = (48..=96).step_by(2).collect();
    card.put(
        "evenness_db_lower",
        clean::evenness_db::<Player>(&BellSettings::default(), &notes, 2.0),
    );
    card.put(
        "cpu_us_lower",
        clean::micros_per_block_per_voice::<Player>(&BellSettings::default(), &[60, 64, 67, 72]),
    );
    card.print();
}
