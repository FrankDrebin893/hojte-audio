//! The meters of the amps' drawer (#778, `guide.rs`). Low end and Bright are measured here, on the
//! whole amp with its own cabinet and the dials at 5, and each number in the table has to match.
//! Dirt is set by hand: distortion at Gain 5 puts Roar, a crunch amp, over most high gain ones, so
//! the test holds each group's band instead

use super::*;
use crate::guide::{self, Group};

/// The level of the note the dirt is measured with, in dBFS RMS
const NOTE_DB: f32 = -30.0;
/// The peak of the tones the low end and the brightness are measured with: small enough that
/// nothing bends
const SMALL: f32 = 1e-4;
const MID_HZ: [f32; 3] = [400.0, 600.0, 900.0];
const LOW_HZ: [f32; 3] = [80.0, 110.0, 150.0];
const HIGH_HZ: [f32; 3] = [2500.0, 3500.0, 5000.0];

fn played(amp: Amp, freq_hz: f32, level: f32) -> Vec<f32> {
    let settings = AmpSettings { gate_on: false, ..with_amp(amp, 0.5) };
    let mut out = run(&settings, &sine(freq_hz, level, SAMPLE_RATE, 19_200), SAMPLE_RATE);
    out.split_off(9600)
}

/// Harmonic distortion of a held 220 Hz note at Gain 5, in dB
fn distortion_db(amp: Amp) -> f32 {
    let level = 10f32.powf(NOTE_DB / 20.0) * std::f32::consts::SQRT_2;
    thd_db(&played(amp, 220.0, level), SAMPLE_RATE, 220.0)
}

/// The mean small-signal gain at `freqs`, in dB
fn gain_db(amp: Amp, freqs: [f32; 3]) -> f32 {
    let each = freqs.map(|f| to_db(level_at(&played(amp, f, SMALL), SAMPLE_RATE, f) / SMALL));
    each.iter().sum::<f32>() / each.len() as f32
}

/// `value` from `at_zero` on, a box for every 3 dB, one at the least
fn boxes(value: f32, at_zero: f32) -> u8 {
    ((value - at_zero) / 3.0).round().clamp(1.0, 10.0) as u8
}

/// Low end and Bright
fn measured(amp: Amp) -> [u8; 2] {
    let middle = gain_db(amp, MID_HZ);
    [boxes(gain_db(amp, LOW_HZ) - middle, -25.0), boxes(gain_db(amp, HIGH_HZ) - middle, -12.5)]
}

#[test]
fn test_the_low_end_and_bright_meters_are_what_each_amp_measures() {
    let off: Vec<String> = Amp::ALL
        .into_iter()
        .filter_map(|amp| {
            let told = guide::amp(amp).meters;
            let (said, is) = ([told.low_end, told.bright], measured(amp));
            (said != is).then(|| format!("{amp:?}: guide.rs says {said:?}, measured {is:?}"))
        })
        .collect();
    assert!(off.is_empty(), "{off:#?}");
}

#[test]
fn test_the_dirt_meter_is_in_the_band_of_the_amps_group() {
    for each in &guide::AMPS {
        let band = match each.group {
            Group::Acoustic | Group::Clean => 1..=2,
            Group::Crunch => 3..=6,
            Group::High => 7..=10,
        };
        assert!(band.contains(&each.meters.dirt), "{:?}: {}", each.amp, each.meters.dirt);
    }
}

// The acoustic and clean amps measure no distortion at Gain 5: only the other two columns have an order
#[test]
fn test_dirt_follows_the_measured_distortion_within_crunch_and_high_gain() {
    for group in [Group::Crunch, Group::High] {
        let mut measured: Vec<(f32, Amp, u8)> = guide::AMPS
            .iter()
            .filter(|each| each.group == group)
            .map(|each| (distortion_db(each.amp), each.amp, each.meters.dirt))
            .collect();
        measured.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in measured.windows(2) {
            assert!(pair[0].2 <= pair[1].2, "{pair:?}");
        }
    }
}

#[test]
fn test_no_amp_in_the_acoustic_and_clean_columns_bends_a_note_at_gain_5() {
    let unbent = [Group::Acoustic, Group::Clean];
    for each in guide::AMPS.iter().filter(|each| unbent.contains(&each.group)) {
        let thd = distortion_db(each.amp);
        assert!(thd < -100.0, "{:?}: {thd:.1} dB", each.amp);
    }
}
