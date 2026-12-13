//! The clean-sound track's scorecard for the pitch shifter (`tracks/clean/README.md`)

use suite_common::clean::{self, Card, Processed, RATE};
use suite_common::dsp::pitch::PitchShifter;

/// What the plugin's `process` hands the shifter: its three settings and the Blend after its
/// smoother (the plugin's own is a linear glide of 20 ms, which `Player` follows)
#[derive(Clone, Copy)]
struct Settings {
    /// 0 is the plugin's Bypass
    semitones: i32,
    latency_ms: f32,
    smoothness_ms: f32,
    blend: f32,
}

const DEFAULT: Settings =
    Settings { semitones: -4, latency_ms: 15.0, smoothness_ms: 2.0, blend: 1.0 };

struct Player {
    shifter: PitchShifter,
    /// Where the glide of Blend is
    blend: f32,
}

impl Processed for Player {
    type Settings = Settings;
    fn create() -> Self {
        let mut shifter = PitchShifter::new();
        shifter.set_sample_rate(RATE);
        Self { shifter, blend: 1.0 }
    }
    fn process(&mut self, settings: &Settings, block: &mut [f32]) {
        self.shifter.set_semitones(settings.semitones);
        self.shifter.set_latency_ms(settings.latency_ms);
        self.shifter.set_smoothness_ms(settings.smoothness_ms);
        let step = 1.0 / (0.020 * RATE);
        for sample in block {
            self.blend += (settings.blend - self.blend).clamp(-step, step);
            self.shifter.set_blend(self.blend);
            *sample = self.shifter.process_sample(*sample);
        }
    }
}

#[test]
#[ignore = "the scorecard of tracks/clean: cargo test -p pitch_shifter --release --lib -- --ignored clean_scorecard --nocapture"]
fn clean_scorecard() {
    let mut card = Card::new("pitch_shifter");

    // The tones through a shift down and one up: what is not a harmonic of the shifted tone
    let mut alias = Vec::new();
    for semitones in [-4, 5] {
        let ratio = 2f32.powf(semitones as f32 / 12.0);
        alias.extend(clean::alias_sweep_db::<Player>(&Settings { semitones, ..DEFAULT }, ratio));
    }
    card.put("alias_db_lower", alias.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    card.put("alias_mean_db_lower", alias.iter().sum::<f64>() / alias.len() as f64);

    let (on, off) = clean::burst_clicks_db::<Player>(&DEFAULT);
    card.put("click_on_db_lower", on as f64);
    card.put("click_off_db_lower", off as f64);

    // Each knob from one end to the other: Bypass (a shift of nothing), the shift's ends, Max
    // Latency, Smoothness and Blend
    let ends = [
        Settings { semitones: 0, ..DEFAULT },
        Settings { semitones: -12, ..DEFAULT },
        Settings { semitones: 12, ..DEFAULT },
        Settings { latency_ms: 2.0, ..DEFAULT },
        Settings { latency_ms: 50.0, ..DEFAULT },
        Settings { smoothness_ms: 0.5, ..DEFAULT },
        Settings { smoothness_ms: 10.0, ..DEFAULT },
        Settings { blend: 0.0, ..DEFAULT },
    ];
    let jump = ends
        .iter()
        .map(|to| clean::effect_jump_click_db::<Player>(&DEFAULT, to))
        .fold(f32::NEG_INFINITY, f32::max);
    card.put("click_jump_db_lower", jump as f64);

    let (rms, dc) = clean::silence_db::<Player>(&DEFAULT, 2.0);
    card.put("noise_db_lower", rms);
    card.put("dc_db_lower", dc);
    card.put("cpu_us_lower", clean::micros_per_block::<Player>(&DEFAULT));
    card.print();
}
