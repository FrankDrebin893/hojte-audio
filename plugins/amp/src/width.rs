//! Width (#612): the finished sound spread into a wide stereo image, as if two takes were panned
//! left and right, with the low end kept in the middle.
//!
//! It works on the mid of the pair only. The mid goes through a short chain of allpass sections,
//! which leaves its spectrum as it is but scrambles its phase, so it no longer lines up with the
//! mid itself; a high-pass at `WIDTH_LOW_CUT_HZ` keeps the low end out of it. That spread, `S`,
//! is added to the left and taken from the right: `L = a*mid + side + g*S`,
//! `R = a*mid - side - g*S` (`g` is applied in front of the lines, see `process`). `S` cancels
//! in `L + R`, so the pair folded to mono is `a*mid`, flat whatever the allpasses do: no comb,
//! which a delayed or pitch-shifted double would make. The side the effects made is left as it
//! is. Nothing is delayed but the spread, so no latency.

use crate::dsp::filters::{Biquad, BiquadCoeffs};
use crate::dsp::Ramp;

/// The corner (-3 dB) of the high-pass on the spread, in Hz: the spread fades out below it, so
/// the low end stays in the middle
pub const WIDTH_LOW_CUT_HZ: f32 = 250.0;

/// The level of the spread against the mid at full Width (`g` at Width 10)
pub const WIDTH_SIDE_MAX: f32 = 0.56;

/// How much of the mid's power is given up at full Width, for the spread to take its place:
/// `a = sqrt(1 - WIDTH_MID_DROP * t^2)`, so the mono fold is 0.97 dB down at Width 10
pub const WIDTH_MID_DROP: f32 = 0.2;

/// Width under this (a share of the dial, 0.1 of 10) is Off: the stage is not run
pub const WIDTH_OFF: f32 = 0.01;

/// The delays of the allpass sections, in ms: about 6 ms in all, none a multiple of another,
/// so their echoes do not pile up on one another
const ALLPASS_MS: [f32; 6] = [0.37, 0.61, 0.83, 1.13, 1.37, 1.79];

/// The gain of each allpass section: high enough to scramble the phase across the band, low
/// enough that a section's echoes die out within a few of its delays
const ALLPASS_GAIN: f32 = 0.6;

/// How long the lines are left to ring once Width has arrived at Off, in ms: the allpasses'
/// echoes are 80 dB down by then (0.6 to the 18th, the longest section's delay 18 times over is
/// 32 ms), and the Low cut has settled
const RING_MS: f32 = 60.0;

/// The two sections of the Low cut, a fourth-order Butterworth high-pass
const LOW_CUT_Q: [f32; 2] = [0.541, 1.307];

/// One Schroeder allpass section: `v[n] = x[n] + k v[n-D]`, `y[n] = v[n-D] - k v[n]`
struct Allpass {
    line: Vec<f32>,
    at: usize,
}

impl Allpass {
    fn new() -> Self {
        Self { line: vec![0.0; 1], at: 0 }
    }

    /// Makes the line `delay` samples long. Not for the audio thread
    fn set_len(&mut self, delay: usize) {
        self.line = vec![0.0; delay.max(1)];
        self.at = 0;
    }

    fn reset(&mut self) {
        self.line.fill(0.0);
        self.at = 0;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let delayed = self.line[self.at];
        let fed = input + ALLPASS_GAIN * delayed;
        self.line[self.at] = fed;
        self.at += 1;
        if self.at == self.line.len() {
            self.at = 0;
        }
        delayed - ALLPASS_GAIN * fed
    }
}

/// The Width stage, on the two channels in front of the Output level
pub struct Widener {
    allpasses: [Allpass; ALLPASS_MS.len()],
    low_cut: [Biquad; 2],
    // Width as a share of the dial, 0.0 to 1.0
    width: Ramp,
    // True once the lines are clear and the stage has not run since
    idle: bool,
    // Samples the lines are left to ring after Width arrives at Off, and how many are left
    ring_len: usize,
    ringing: usize,
}

impl Widener {
    pub fn new() -> Self {
        let mut widener = Self {
            allpasses: std::array::from_fn(|_| Allpass::new()),
            low_cut: [Biquad::new(); 2],
            width: Ramp::new(0.0),
            idle: true,
            ring_len: 0,
            ringing: 0,
        };
        widener.set_sample_rate(44100.0);
        widener
    }

    /// Sizes the lines and designs the Low cut for the rate. Not for the audio thread
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        for (allpass, ms) in self.allpasses.iter_mut().zip(ALLPASS_MS) {
            allpass.set_len((ms * 0.001 * sample_rate).round() as usize);
        }
        for (filter, q) in self.low_cut.iter_mut().zip(LOW_CUT_Q) {
            filter.set(BiquadCoeffs::highpass(WIDTH_LOW_CUT_HZ, q, sample_rate));
        }
        self.ring_len = (RING_MS * 0.001 * sample_rate) as usize;
        self.idle = false;
        self.reset();
    }

    /// Clears the lines. Cheap when nothing is in them
    pub fn reset(&mut self) {
        if self.idle {
            return;
        }
        for allpass in &mut self.allpasses {
            allpass.reset();
        }
        for filter in &mut self.low_cut {
            filter.reset();
        }
        self.ringing = 0;
        self.idle = true;
    }

    /// Where Width is going, as a share of the dial (0.0 to 1.0), reached in `steps` samples
    pub fn set_width(&mut self, width: f32, steps: u32) {
        let width = if width < WIDTH_OFF { 0.0 } else { width.min(1.0) };
        self.width.set_target(width, steps);
    }

    /// Width jumps to where it is going
    pub fn snap(&mut self) {
        self.width.snap();
    }

    /// False while Width is Off and has arrived there: the pair is left as it is
    pub fn is_on(&self) -> bool {
        self.width.value() != 0.0 || self.width.target() != 0.0
    }

    /// Spreads the pair in place. Off, and once what was in the lines has rung out, the pair is
    /// not touched
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.is_on() && self.ringing == 0 {
            self.reset();
            return;
        }
        self.idle = false;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let t = self.width.next();
            let (mid_gain, spread_gain) = gains(t);
            let mid = 0.5 * (*l + *r);
            let side = 0.5 * (*l - *r);
            // The spread's gain is put in front of the lines, not behind them: turned up from
            // Off, what goes into them grows from silence with the dial, so they never start
            // on a step, which would ring through every section as a click
            let scrambled =
                self.allpasses.iter_mut().fold(spread_gain * mid, |x, allpass| allpass.process(x));
            let spread =
                self.low_cut.iter_mut().fold(scrambled as f64, |x, filter| filter.process(x))
                    as f32;
            let centre = mid_gain * mid;
            *l = centre + side + spread;
            *r = centre - side - spread;
        }
        // Turned down to Off, the lines are left to ring out before the stage stops, so their
        // last echoes fade instead of being cut off
        self.ringing =
            if self.is_on() { self.ring_len } else { self.ringing.saturating_sub(left.len()) };
    }
}

/// The mid's gain `a` and the spread's `g` at Width `t` (a share of the dial)
pub fn gains(t: f32) -> (f32, f32) {
    ((1.0 - WIDTH_MID_DROP * t * t).sqrt(), WIDTH_SIDE_MAX * t)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_util::{correlation, octave_band, rms, to_db, Noise};

    const RATES: [f32; 4] = [44100.0, 48000.0, 96000.0, 192000.0];

    fn widened(width: f32, left: &[f32], right: &[f32], sample_rate: f32) -> (Vec<f32>, Vec<f32>) {
        let mut widener = Widener::new();
        widener.set_sample_rate(sample_rate);
        widener.set_width(width, 0);
        let (mut left, mut right) = (left.to_vec(), right.to_vec());
        for (l, r) in left.chunks_mut(32).zip(right.chunks_mut(32)) {
            widener.process(l, r);
        }
        (left, right)
    }

    pub(crate) fn noise(seed: u32, len: usize) -> Vec<f32> {
        let mut noise = Noise::new(seed);
        (0..len).map(|_| 0.25 * noise.next()).collect()
    }

    /// The correlation of the two channels in the band from `from_hz` to `to_hz`, each band
    /// through a fourth-order high-pass and low-pass
    pub(crate) fn band_correlation(
        left: &[f32],
        right: &[f32],
        sample_rate: f32,
        from_hz: f32,
        to_hz: f32,
    ) -> f32 {
        let centre = (from_hz * to_hz).sqrt();
        // `octave_band` takes an octave round its centre; a wider band is cut in octaves and
        // summed, which is the band's own correlation for signals with no level between them
        let octaves = (to_hz / from_hz).log2().round().max(1.0) as i32;
        let (mut cross, mut ll, mut rr) = (0.0f64, 0.0f64, 0.0f64);
        for octave in 0..octaves {
            let at = from_hz * 2f32.powf(octave as f32 + 0.5);
            let at = if octaves == 1 { centre } else { at };
            let (l, r) = (octave_band(left, sample_rate, at), octave_band(right, sample_rate, at));
            let settle = (0.05 * sample_rate) as usize;
            for (a, b) in l[settle..].iter().zip(&r[settle..]) {
                cross += *a as f64 * *b as f64;
                ll += *a as f64 * *a as f64;
                rr += *b as f64 * *b as f64;
            }
        }
        (cross / (ll * rr).sqrt().max(1e-30)) as f32
    }

    #[test]
    fn test_off_leaves_the_pair_as_it_is_to_the_bit() {
        let (left, right) = (noise(1, 9600), noise(2, 9600));
        for width in [0.0, WIDTH_OFF * 0.5] {
            let (l, r) = widened(width, &left, &right, 48000.0);
            assert!(l.iter().zip(&left).all(|(a, b)| a.to_bits() == b.to_bits()));
            assert!(r.iter().zip(&right).all(|(a, b)| a.to_bits() == b.to_bits()));
        }
    }

    #[test]
    fn test_the_mono_fold_is_the_mid_turned_down_by_the_mid_gain() {
        // `S` cancels in `L + R`, whatever the allpasses do: no comb
        let (left, right) = (noise(3, 19200), noise(4, 19200));
        for sample_rate in RATES {
            for width in [0.25, 0.5, 0.75, 1.0] {
                let (l, r) = widened(width, &left, &right, sample_rate);
                let (a, _) = gains(width);
                for index in 0..left.len() {
                    let fold = 0.5 * (l[index] + r[index]);
                    let wanted = a * 0.5 * (left[index] + right[index]);
                    assert!((fold - wanted).abs() < 1e-6, "{sample_rate} Hz, Width {width}");
                }
                // And the side the input had is still there, with the spread on top
                let side: Vec<f32> = l.iter().zip(&r).map(|(a, b)| 0.5 * (a - b)).collect();
                assert!(rms(&side) > 0.5 * rms(&left), "{sample_rate} Hz, Width {width}");
            }
        }
    }

    #[test]
    fn test_full_width_makes_a_mono_noise_wide_above_the_low_cut_and_keeps_it_centred_below() {
        for sample_rate in RATES {
            let mid = noise(5, (2.0 * sample_rate) as usize);
            let (l, r) = widened(1.0, &mid, &mid, sample_rate);
            let wide = band_correlation(&l, &r, sample_rate, 1000.0, 5000.0);
            assert!(wide < 0.45, "{sample_rate} Hz: 1 to 5 kHz correlation {wide:.3}");
            // An octave under the Low cut the spread is 24 dB down: as good as centred
            let low = band_correlation(&l, &r, sample_rate, 88.0, 177.0);
            assert!(low > 0.95, "{sample_rate} Hz: under the Low cut correlation {low:.3}");
            // The two channels together are as loud as the mid was, within half a dB
            let both: Vec<f32> = l[4800..].iter().chain(&r[4800..]).copied().collect();
            let up = to_db(rms(&both) / rms(&mid[4800..]));
            assert!(up.abs() < 0.5, "{sample_rate} Hz: {up:.2} dB");
        }
    }

    #[test]
    fn test_the_mid_and_spread_gains_keep_both_levels() {
        for step in 0..=20 {
            let t = step as f32 / 20.0;
            let (a, g) = gains(t);
            let fold_db = 20.0 * a.log10();
            let power_db = 10.0 * (a * a + g * g).log10();
            assert!(fold_db > -1.0 && fold_db <= 0.0, "Width {t}: fold {fold_db:.3} dB");
            assert!(power_db.abs() < 0.5, "Width {t}: stereo power {power_db:.3} dB");
        }
        let (a, g) = gains(1.0);
        let correlation = (a * a - g * g) / (a * a + g * g);
        assert!(correlation < 0.45, "{correlation:.3}");
    }

    #[test]
    fn test_turning_width_glides_with_no_step_and_off_clears_the_lines() {
        let mid = noise(6, 9600);
        let mut widener = Widener::new();
        widener.set_sample_rate(48000.0);
        widener.set_width(1.0, 32);
        let (mut l, mut r) = (mid.clone(), mid.clone());
        widener.process(&mut l, &mut r);
        assert!(widener.is_on());
        widener.set_width(0.0, 32);
        // Arrived at Off, the lines ring out for `RING_MS` and are still heard meanwhile
        let ring = (RING_MS * 0.001 * 48000.0) as usize;
        for _ in 0..ring / 64 {
            let (mut l, mut r) = (mid[..64].to_vec(), mid[..64].to_vec());
            widener.process(&mut l, &mut r);
            assert!(!widener.idle);
        }
        // Then the next block clears them and leaves the pair as it is
        let (mut l, mut r) = (mid[..64].to_vec(), mid[..64].to_vec());
        widener.process(&mut l, &mut r);
        let (mut l, mut r) = (mid[..64].to_vec(), mid[..64].to_vec());
        widener.process(&mut l, &mut r);
        assert!(!widener.is_on());
        assert!(widener.idle);
        assert!(widener.allpasses.iter().all(|allpass| allpass.line.iter().all(|&x| x == 0.0)));
        assert_eq!(l, mid[..64]);
        assert_eq!(correlation(&l, &r), 1.0);
    }
}
