//! The meters of the amps' drawer (#778, `guide.rs`) are measured here, on the whole amp with its
//! own cabinet and the dials at 5, and each number in the table has to match

use super::*;
use crate::guide::{self, Gain, Meters};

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

/// `value` from `at_zero` on, a box for every 3 dB
fn boxes(value: f32, at_zero: f32, least: f32) -> u8 {
    ((value - at_zero) / 3.0).round().clamp(least, 10.0) as u8
}

fn measured(amp: Amp) -> Meters {
    let middle = gain_db(amp, MID_HZ);
    Meters {
        dirt: boxes(distortion_db(amp), -40.0, 0.0),
        low_end: boxes(gain_db(amp, LOW_HZ) - middle, -25.0, 1.0),
        bright: boxes(gain_db(amp, HIGH_HZ) - middle, -12.5, 1.0),
    }
}

#[test]
fn test_the_meters_of_the_drawer_are_what_each_amp_measures() {
    let off: Vec<String> = Amp::ALL
        .into_iter()
        .filter_map(|amp| {
            let (said, is) = (guide::amp(amp).meters, measured(amp));
            (said != is).then(|| format!("{amp:?}: guide.rs says {said:?}, measured {is:?}"))
        })
        .collect();
    assert!(off.is_empty(), "{off:#?}");
}

#[test]
fn test_no_amp_in_the_clean_column_bends_a_note_at_gain_5() {
    for each in guide::AMPS.iter().filter(|each| each.gain == Gain::Clean) {
        let thd = distortion_db(each.amp);
        assert!(thd < -100.0, "{:?}: {thd:.1} dB", each.amp);
    }
}
