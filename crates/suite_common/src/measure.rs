//! Measurements for the tests and reports of the instruments

pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |max, s| max.max(s.abs()))
}

pub fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

/// Energy of the sample-to-sample difference relative to the signal energy.
/// 0 for DC, 4 at Nyquist: higher means more high-frequency content.
pub fn brightness(samples: &[f32]) -> f32 {
    let energy: f32 = samples.iter().map(|s| s * s).sum();
    let diff_energy: f32 = samples.windows(2).map(|w| (w[1] - w[0]) * (w[1] - w[0])).sum();
    diff_energy / energy.max(1e-12)
}

/// Time of the last sample that is within `db` (negative) of the peak
pub fn decay_time_s(samples: &[f32], sample_rate: f32, db: f32) -> f32 {
    let threshold = peak(samples) * 10.0f32.powf(db / 20.0);
    let last = samples.iter().rposition(|s| s.abs() > threshold).unwrap_or(0);
    last as f32 / sample_rate
}

/// Frequency estimate from the time between the first and last upward zero crossing
pub fn zero_crossing_freq(samples: &[f32], sample_rate: f32) -> f32 {
    let crossings: Vec<f32> = samples
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] <= 0.0 && w[1] > 0.0)
        .map(|(i, w)| i as f32 + w[0] / (w[0] - w[1]))
        .collect();
    if crossings.len() < 2 {
        return 0.0;
    }
    (crossings.len() - 1) as f32 * sample_rate / (crossings[crossings.len() - 1] - crossings[0])
}

/// The fundamental of a tone with overtones: the lag at which it best repeats, between two
/// frequencies. Finer than a sample through a parabola over the peak.
pub fn pitch_hz(samples: &[f32], sample_rate: f32, low_hz: f32, high_hz: f32) -> f32 {
    let shortest = (sample_rate / high_hz) as usize;
    let longest = ((sample_rate / low_hz) as usize).min(samples.len() / 2);
    let match_at = |lag: usize| -> f64 {
        let (mut both, mut first, mut second) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..samples.len() - lag {
            let (a, b) = (samples[i] as f64, samples[i + lag] as f64);
            both += a * b;
            first += a * a;
            second += b * b;
        }
        both / (first * second).sqrt().max(1e-30)
    };

    let scores: Vec<f64> = (shortest..=longest).map(match_at).collect();
    let best = scores.iter().fold(f64::MIN, |best, &score| best.max(score));
    // The first peak that is nearly as good as the best: a later one is a multiple of the period
    let Some(index) = (1..scores.len().saturating_sub(1)).find(|&i| {
        scores[i] > best * 0.97 && scores[i] >= scores[i - 1] && scores[i] >= scores[i + 1]
    }) else {
        return 0.0;
    };
    let (before, at, after) = (scores[index - 1], scores[index], scores[index + 1]);
    let offset = 0.5 * (before - after) / (before - 2.0 * at + after).min(-1e-30);
    sample_rate / ((shortest + index) as f64 + offset) as f32
}

/// Amplitude of the sine at `freq_hz` in the samples, through a Hann window: a sine of
/// amplitude 1 at that frequency reads 1. Two tones are told apart when they are more than
/// four times `sample_rate / samples.len()` apart.
pub fn tone_level(samples: &[f32], sample_rate: f32, freq_hz: f32) -> f32 {
    let length = samples.len();
    if length < 2 {
        return 0.0;
    }
    let step = std::f64::consts::TAU * freq_hz as f64 / sample_rate as f64;
    let window_step = std::f64::consts::TAU / (length - 1) as f64;
    let (mut real, mut imag, mut weight) = (0.0f64, 0.0f64, 0.0f64);
    for (index, &sample) in samples.iter().enumerate() {
        let window = 0.5 - 0.5 * (window_step * index as f64).cos();
        let angle = step * index as f64;
        real += sample as f64 * window * angle.cos();
        imag += sample as f64 * window * angle.sin();
        weight += window;
    }
    (2.0 * (real * real + imag * imag).sqrt() / weight) as f32
}

/// Level of everything in `signal` that is not at one of `partials` (Hz), relative to the whole
/// of it, in dB (at least -200). A constant offset is taken out first and counts as neither.
///
/// Each partial is fitted by least squares through a Hann window and taken out, twice round, so
/// two partials close together do not leak into each other; what is left is the aliasing and the
/// noise. For a clipped sine at `freq_hz`, give its harmonics ([`harmonics_of`])
pub fn alias_level_db(signal: &[f32], sample_rate: f32, partials: &[f64]) -> f64 {
    use std::f64::consts::TAU;
    let len = signal.len();
    if len < 2 {
        return -200.0;
    }
    let window: Vec<f64> =
        (0..len).map(|i| 0.5 - 0.5 * (TAU * i as f64 / len as f64).cos()).collect();
    let mean = signal.iter().zip(&window).map(|(&s, w)| s as f64 * w).sum::<f64>()
        / window.iter().sum::<f64>();
    let mut residual: Vec<f64> = signal.iter().map(|&s| s as f64 - mean).collect();
    let energy =
        |samples: &[f64]| -> f64 { samples.iter().zip(&window).map(|(s, w)| w * s * s).sum() };
    let total = energy(&residual);
    if total <= 1e-30 {
        return -200.0;
    }
    for _ in 0..2 {
        for &frequency in partials {
            // A rotating phasor instead of a sine and cosine per sample
            let omega = TAU * frequency / sample_rate as f64;
            let (step_sin, step_cos) = omega.sin_cos();
            let (mut cc, mut ss, mut cs, mut yc, mut ys) = (0.0, 0.0, 0.0, 0.0, 0.0);
            let (mut sin, mut cos) = (0.0, 1.0);
            for i in 0..len {
                cc += window[i] * cos * cos;
                ss += window[i] * sin * sin;
                cs += window[i] * cos * sin;
                yc += window[i] * residual[i] * cos;
                ys += window[i] * residual[i] * sin;
                (sin, cos) = (sin * step_cos + cos * step_sin, cos * step_cos - sin * step_sin);
            }
            let det = cc * ss - cs * cs;
            if det.abs() < 1e-30 {
                continue;
            }
            let a = (yc * ss - ys * cs) / det;
            let b = (ys * cc - yc * cs) / det;
            let (mut sin, mut cos) = (0.0, 1.0);
            for sample in residual.iter_mut() {
                *sample -= a * cos + b * sin;
                (sin, cos) = (sin * step_cos + cos * step_sin, cos * step_cos - sin * step_sin);
            }
        }
    }
    (10.0 * (energy(&residual) / total).max(1e-20).log10()).max(-200.0)
}

/// The harmonics of `freq_hz` below the Nyquist frequency: what [`alias_level_db`] takes out
pub fn harmonics_of(freq_hz: f32, sample_rate: f32) -> Vec<f64> {
    (1..)
        .map(|harmonic| freq_hz as f64 * harmonic as f64)
        .take_while(|&freq| freq < sample_rate as f64 * 0.499)
        .collect()
}

/// How long a filter of [`click_db`] and [`loudness_k`] settles at the start, in seconds: what
/// [`click_db`] does not read
pub const CLICK_SETTLE_S: f32 = 0.005;

/// The largest jump from one sample to the next of `samples` after a high-pass at 4 kHz
/// (second order, Butterworth), in dB of full scale (at least -200): a click is a step, and a step
/// is all high frequencies, while a note's low partials hardly change from one sample to the next.
/// It reads everything above 4 kHz, the note's own bright content too, so it is for telling a
/// click from none in the same note, not a rating of it. The first [`CLICK_SETTLE_S`] are the
/// filter settling and are not read: start with that much of silence or of the steady sound
pub fn click_db(samples: &[f32], sample_rate: f32) -> f32 {
    let k = (std::f64::consts::PI * 4000.0 / sample_rate as f64).tan();
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let a0 = 1.0 + k / q + k * k;
    let (b0, b1, b2) = (1.0 / a0, -2.0 / a0, 1.0 / a0);
    let (a1, a2) = (2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0);
    let (mut z1, mut z2) = (0.0f64, 0.0f64);
    let settle = (CLICK_SETTLE_S * sample_rate) as usize;
    let (mut before, mut largest) = (0.0f64, 0.0f64);
    for (index, &sample) in samples.iter().enumerate() {
        let x = sample as f64;
        let y = b0 * x + z1;
        z1 = b1 * x - a1 * y + z2;
        z2 = b2 * x - a2 * y;
        if index > settle {
            largest = largest.max((y - before).abs());
        }
        before = y;
    }
    (20.0 * largest.max(1e-10).log10()) as f32
}

/// The weighted level of `samples` as one number, in LUFS (BS.1770's K-weighting: a shelf for the
/// head and a high-pass at 38 Hz, then the mean power of the whole slice), -200 for silence. A
/// full-scale sine at 997 Hz reads -3.01. For one note: give its whole window
pub fn loudness_k(samples: &[f32], sample_rate: f32) -> f32 {
    /// One section of the weighting
    struct Section {
        coeffs: [f64; 5],
        state: [f64; 2],
    }
    impl Section {
        fn process(&mut self, input: f64) -> f64 {
            let [b0, b1, b2, a1, a2] = self.coeffs;
            let output = b0 * input + self.state[0];
            self.state[0] = b1 * input - a1 * output + self.state[1];
            self.state[1] = b2 * input - a2 * output;
            output
        }
    }
    let rate = sample_rate as f64;
    let shelf = {
        let k = (std::f64::consts::PI * 1681.974450955533 / rate).tan();
        let q = 0.7071752369554196;
        let high = 10.0f64.powf(3.999843853973347 / 20.0);
        let band = high.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        Section {
            coeffs: [
                (high + band * k / q + k * k) / a0,
                2.0 * (k * k - high) / a0,
                (high - band * k / q + k * k) / a0,
                2.0 * (k * k - 1.0) / a0,
                (1.0 - k / q + k * k) / a0,
            ],
            state: [0.0; 2],
        }
    };
    let highpass = {
        let k = (std::f64::consts::PI * 38.13547087602444 / rate).tan();
        let q = 0.5003270373238773;
        let a0 = 1.0 + k / q + k * k;
        Section {
            coeffs: [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            state: [0.0; 2],
        }
    };
    let (mut shelf, mut highpass) = (shelf, highpass);
    let power = samples
        .iter()
        .map(|&sample| {
            let weighted = highpass.process(shelf.process(sample as f64));
            weighted * weighted
        })
        .sum::<f64>()
        / samples.len().max(1) as f64;
    if power <= 1e-20 {
        return -200.0;
    }
    (-0.691 + 10.0 * power.log10()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::sine;

    #[test]
    fn test_pitch_of_a_tone_with_a_weak_fundamental() {
        let sample_rate = 48000.0;
        for freq_hz in [41.2f32, 110.0, 246.9] {
            let tone: Vec<f32> = (0..24000)
                .map(|i| {
                    let phase = i as f32 * freq_hz / sample_rate;
                    0.2 * sine(phase) + sine(2.0 * phase) + 0.6 * sine(3.0 * phase)
                })
                .collect();
            let found = pitch_hz(&tone, sample_rate, 30.0, 400.0);
            assert!((found / freq_hz - 1.0).abs() < 0.002, "{} Hz read as {}", freq_hz, found);
        }
    }

    #[test]
    fn test_decay_time_and_zero_crossings() {
        let sample_rate = 44100.0;
        let tone: Vec<f32> = (0..44100)
            .map(|i| {
                sine(i as f32 * 100.0 / sample_rate) * (-(i as f32) / (0.1 * sample_rate)).exp()
            })
            .collect();
        assert!((zero_crossing_freq(&tone, sample_rate) - 100.0).abs() < 0.5);
        // 40 dB is 4.6 time constants
        assert!((decay_time_s(&tone, sample_rate, -40.0) - 0.46).abs() < 0.02);
    }

    #[test]
    fn test_tone_level_reads_each_tone_of_a_chord() {
        let sample_rate = 48000.0;
        let tone: Vec<f32> = (0..8192)
            .map(|i| {
                let t = i as f32 / sample_rate;
                0.5 * sine(t * 41.2) + 0.1 * sine(t * 82.4) + 0.02 * sine(t * 1483.2)
            })
            .collect();
        for (freq_hz, level) in [(41.2, 0.5), (82.4, 0.1), (1483.2, 0.02)] {
            let found = tone_level(&tone, sample_rate, freq_hz);
            assert!((found / level - 1.0).abs() < 0.05, "{} Hz: {} for {}", freq_hz, found, level);
        }
        assert!(tone_level(&tone, sample_rate, 700.0) < 0.002);
    }

    /// A sine of `amplitude` at `freq_hz`, `len` samples
    fn tone(freq_hz: f32, amplitude: f32, sample_rate: f32, len: usize) -> Vec<f32> {
        // The phase in f64: in f32 it is only good to about -90 dB at the end of a second
        (0..len)
            .map(|i| {
                amplitude
                    * (std::f64::consts::TAU * i as f64 * freq_hz as f64 / sample_rate as f64).sin()
                        as f32
            })
            .collect()
    }

    #[test]
    fn test_alias_level_reads_what_is_not_a_harmonic() {
        let sample_rate = 48000.0;
        let len = 24000;
        let harmonics = harmonics_of(1245.0, sample_rate);
        // Only harmonics (a square-ish tone): nothing is left
        let clean: Vec<f32> = (0..len)
            .map(|i| {
                let phase = i as f64 * 1245.0 / sample_rate as f64;
                let at = |n: f64, level: f64| level * (std::f64::consts::TAU * n * phase).sin();
                (at(1.0, 0.5) + at(3.0, 0.2) + at(5.0, 0.1)) as f32
            })
            .collect();
        let got = alias_level_db(&clean, sample_rate, &harmonics);
        assert!(got < -100.0, "{got}");
        // A tone 40 dB under the whole of it, at a frequency that is no harmonic: reads -40
        let strong = clean.clone();
        let whole = (0.5f32 * 0.5 + 0.2 * 0.2 + 0.1 * 0.1) / 2.0;
        let amplitude = (2.0 * whole * 1e-4f32).sqrt();
        let dirty: Vec<f32> = strong
            .iter()
            .zip(tone(2000.0, amplitude, sample_rate, len))
            .map(|(a, b)| a + b)
            .collect();
        let found = alias_level_db(&dirty, sample_rate, &harmonics);
        assert!((found + 40.0).abs() < 1.0, "{found} for -40");
        // A constant offset counts as neither
        let shifted: Vec<f32> = clean.iter().map(|s| s + 0.3).collect();
        assert!(alias_level_db(&shifted, sample_rate, &harmonics) < -100.0);
        // Silence reads the floor, not nan
        assert_eq!(alias_level_db(&vec![0.0; len], sample_rate, &harmonics), -200.0);
    }

    #[test]
    fn test_click_reads_a_step_and_not_a_low_tone() {
        let sample_rate = 48000.0;
        let low = tone(110.0, 0.5, sample_rate, 9600);
        // A step of 0.5 in the middle of it
        let mut stepped = low.clone();
        for sample in stepped[4800..].iter_mut() {
            *sample += 0.5;
        }
        // The high-pass passes 0.5 * b0 of a step at its first sample: b0 of the filter
        let k = (std::f64::consts::PI * 4000.0 / sample_rate as f64).tan();
        let q = std::f64::consts::FRAC_1_SQRT_2;
        let b0 = 1.0 / (1.0 + k / q + k * k);
        let expected = 20.0 * (0.5 * b0).log10() as f32;
        let found = click_db(&stepped, sample_rate);
        assert!((found - expected).abs() < 0.5, "{found} dB for a step of {expected} dB");
        // The tone alone is far under it
        assert!(click_db(&low, sample_rate) < found - 40.0);
        // Silence reads the floor, and a step inside the settling time is not read
        assert_eq!(click_db(&[0.0; 4800], sample_rate), -200.0);
        let mut early = vec![0.0f32; 4800];
        for sample in early[10..].iter_mut() {
            *sample = 0.5;
        }
        assert!(click_db(&early, sample_rate) < -60.0);
    }

    #[test]
    fn test_loudness_k_of_known_tones() {
        for sample_rate in [44100.0, 48000.0] {
            let len = 2 * sample_rate as usize;
            let full = loudness_k(&tone(997.0, 1.0, sample_rate, len), sample_rate);
            assert!((full + 3.01).abs() < 0.05, "{full} LUFS at {sample_rate}");
            let quiet = loudness_k(&tone(997.0, 0.1, sample_rate, len), sample_rate);
            assert!((full - quiet - 20.0).abs() < 0.01);
            // The ear hears 60 Hz much lower than 997 Hz at the same level
            let low = loudness_k(&tone(60.0, 1.0, sample_rate, len), sample_rate);
            assert!(low < full - 3.0, "{low} against {full}");
        }
        assert_eq!(loudness_k(&[0.0; 100], 48000.0), -200.0);
    }
}
