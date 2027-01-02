//! Finds where the strings are struck, in the guitar as it arrives at the plugin.
//!
//! A pedal behind a high-gain amp cannot hear that itself: the amp plays every note as loud as the
//! last one, and of 33 strummed chords only 4 could be found again behind it. In front of
//! everything they all can. So the chain lets every pedal hear the guitar (`Effect::hear`), and a
//! pedal that has to know when a note begins keeps a `Strikes` of its own.
//!
//! What gives a strike away is the noise of the pick over the strings: the bands above the
//! fundamentals are louder at once than they were at any time just before. Against the loudest of
//! the last `BEFORE_MS`, and not the average, neither the beating of a chord nor the slow wave of a
//! low string is a strike.

use crate::dsp::filters::{OnePoleHp, OnePoleLp, ANTI_DENORMAL};
use crate::dsp::smoothing_coeff;

const BANDS: usize = 3;
/// The bands that are listened to, in Hz, and how much the rise of each counts
const BANDS_HZ: [[f32; 2]; BANDS] = [[300.0, 900.0], [900.0, 2500.0], [2500.0, 7000.0]];
const WEIGHTS: [f32; BANDS] = [0.5, 1.0, 1.0];

/// What the level of a band is averaged over
const AVERAGE_MS: f32 = 1.5;

/// The level is held against the loudest it was between these two, ago
const BEFORE_MS: [f32; 2] = [5.0, 80.0];

/// The rise of a band counts for no less and no more than this, in dB
const RISE_DB: [f32; 2] = [-6.0, 10.0];

/// The weighted rises of the bands add up to this at a strike, in dB
const STRIKE_DB: f32 = 7.0;

/// A strike is at least this loud, as the sum of the bands in dBFS: under it is handling noise
const LEAST_LEVEL_DB: f32 = -66.0;

/// After a strike none is looked for this long: the strings of a strummed chord are struck one
/// after the other, and are one strike
const REST_MS: f32 = 60.0;

/// The power a band is taken to have at least: silence is not infinitely quiet
const FLOOR: f32 = 1e-9;

/// Room for the looks of the longest `BEFORE_MS` at the shortest look (0.5 ms)
const MOST_LOOKS: usize = 168;

#[derive(Clone, Copy)]
struct Band {
    low_cut: [OnePoleHp; 2],
    high_cut: [OnePoleLp; 2],
    power: f32,
}

/// Listens to one channel and says when a strike was heard. It looks every `look_len` samples,
/// and time is counted in looks
pub struct Strikes {
    bands: [Band; BANDS],
    power_coeff: f32,
    look_len: usize,
    until_look: usize,
    // The level of each band at the last looks in dB, the newest at `at`
    levels: [[f32; BANDS]; MOST_LOOKS],
    at: usize,
    // `BEFORE_MS` and `REST_MS` in looks
    before: [usize; 2],
    rest: u64,
    looks: u64,
    last: Option<u64>,
}

impl Strikes {
    /// `reset` has to follow before it is used. Neither allocates
    pub fn new() -> Self {
        let band =
            Band { low_cut: [OnePoleHp::new(); 2], high_cut: [OnePoleLp::new(); 2], power: 0.0 };
        Self {
            bands: [band; BANDS],
            power_coeff: 1.0,
            look_len: 1,
            until_look: 1,
            levels: [[10.0 * FLOOR.log10(); BANDS]; MOST_LOOKS],
            at: 0,
            before: [1, 1],
            rest: 0,
            looks: 0,
            last: None,
        }
    }

    /// Starts over as after a long silence, at the host's `sample_rate`, with a look every
    /// `look_len` samples (0.5 ms or more)
    pub fn reset(&mut self, sample_rate: f32, look_len: usize) {
        *self = Self::new();
        for (band, [from, to]) in self.bands.iter_mut().zip(BANDS_HZ) {
            band.low_cut.iter_mut().for_each(|filter| filter.set(from, sample_rate));
            band.high_cut.iter_mut().for_each(|filter| filter.set(to, sample_rate));
        }
        self.power_coeff = smoothing_coeff(AVERAGE_MS, sample_rate);
        self.look_len = look_len;
        self.until_look = look_len;
        let looks = |ms: f32| ms * 0.001 * sample_rate / look_len as f32;
        self.before = BEFORE_MS.map(|ms| (looks(ms).round() as usize).clamp(1, MOST_LOOKS - 1));
        self.rest = looks(REST_MS).round() as u64;
    }

    /// The look the strings were last struck in, counted from `reset`
    pub fn last(&self) -> Option<u64> {
        self.last
    }

    pub fn hear(&mut self, guitar: &[f32]) {
        for &sample in guitar {
            for band in &mut self.bands {
                let mut signal = sample + ANTI_DENORMAL;
                for filter in &mut band.low_cut {
                    signal = filter.process(signal);
                }
                for filter in &mut band.high_cut {
                    signal = filter.process(signal);
                }
                band.power += self.power_coeff * (signal * signal - band.power);
            }
            self.until_look -= 1;
            if self.until_look == 0 {
                self.until_look = self.look_len;
                self.look();
            }
        }
    }

    fn look(&mut self) {
        self.looks += 1;
        self.at = (self.at + 1) % MOST_LOOKS;
        self.levels[self.at] = self.bands.map(|band| 10.0 * (band.power + FLOOR).log10());
        if self.last.is_some_and(|last| self.looks - last < self.rest) {
            return;
        }
        let all: f32 = self.bands.iter().map(|band| band.power).sum();
        if 10.0 * (all + FLOOR).log10() < LEAST_LEVEL_DB {
            return;
        }
        let mut loudest = [f32::MIN; BANDS];
        for back in self.before[0]..=self.before[1] {
            let then = &self.levels[(self.at + MOST_LOOKS - back) % MOST_LOOKS];
            for (loudest, then) in loudest.iter_mut().zip(then) {
                *loudest = loudest.max(*then);
            }
        }
        let now = &self.levels[self.at];
        let rise: f32 = (0..BANDS)
            .map(|band| WEIGHTS[band] * (now[band] - loudest[band]).clamp(RISE_DB[0], RISE_DB[1]))
            .sum();
        if rise > STRIKE_DB {
            self.last = Some(self.looks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{guitar_di, read_wav_mono, strum, Noise};

    /// Where strikes are found, in seconds, at looks of about 0.67 ms
    fn strikes_s(guitar: &[f32], sample_rate: f32) -> Vec<f32> {
        let look_len = 32 * (sample_rate / 48_000.0).round() as usize;
        let mut strikes = Strikes::new();
        strikes.reset(sample_rate, look_len);
        let mut found: Vec<f32> = Vec::new();
        let mut last = None;
        for look in guitar.chunks(look_len) {
            strikes.hear(look);
            if strikes.last() != last {
                last = strikes.last();
                found.extend(last.map(|look| (look as usize * look_len) as f32 / sample_rate));
            }
        }
        found
    }

    #[test]
    fn test_every_chord_struck_over_the_last_one_is_found_at_once() {
        for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let mut guitar = vec![0.0; (4.0 * sample_rate) as usize];
            for index in 0..8 {
                // Each over the ones that still ring
                let chord = [[82.41, 123.47, 164.81], [98.0, 146.83, 196.0]][index % 2];
                strum(&mut guitar, sample_rate, 0.5 * index as f32, &chord);
            }
            let found = strikes_s(&guitar, sample_rate);
            assert_eq!(found.len(), 8, "{sample_rate}: {found:?}");
            for (index, at) in found.iter().enumerate() {
                let late = at - 0.5 * index as f32;
                assert!(
                    (0.0..0.016).contains(&late),
                    "{sample_rate}, chord {index}: {late} s late"
                );
            }
        }
    }

    #[test]
    fn test_noise_and_a_note_that_swells_are_no_strikes() {
        let rate = 48_000.0;
        let mut noise = Noise::new(5);
        let hiss: Vec<f32> = (0..96_000).map(|_| 0.02 * noise.next()).collect();
        // The first is the hiss itself, out of silence
        let found = strikes_s(&hiss, rate);
        assert!(found.iter().all(|&at| at < 0.02), "{found:?}");
        let swell: Vec<f32> = (0..96_000)
            .map(|i| {
                let time = i as f32 / rate;
                let gain = 0.3 * time.min(1.0).powi(2);
                let turns = |hz: f32| (std::f32::consts::TAU * hz * time).sin();
                gain * (turns(220.0) + 0.5 * turns(880.0) + 0.3 * turns(3080.0))
            })
            .collect();
        assert_eq!(strikes_s(&swell, rate), [] as [f32; 0]);
    }

    /// Where strikes are found in a recording, `AMP_INPUT_WAV`, or in the made-up guitar:
    ///   cargo test -p amp --profile optimised strike_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn strike_report() {
        let (guitar, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
            Ok(path) => read_wav_mono(&path),
            Err(_) => (guitar_di(48_000.0), 48_000),
        };
        let found = strikes_s(&guitar, sample_rate as f32);
        println!("{} strikes: {found:.3?}", found.len());
    }
}
