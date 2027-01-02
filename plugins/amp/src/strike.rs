//! Hears when a string is struck, in the guitar as it arrives (`Effect::hear`): behind a pedal
//! that clips or a high gain amp the level says next to nothing about it any more.
//!
//! A pick is heard in the mids and highs, which a ringing string soon loses, so a new note stands
//! out there even when it is the same note as loud as before. The signal is split into three
//! bands, and every `look_len` samples the level of each is held against the loudest it has been
//! in the last `PAST_MS`. That it is the loudest and not the mean keeps the slow pulse of a low
//! string, two strings that beat and vibrato from passing for picks: they seldom make the bands
//! much louder than they just were. The numbers were set on 180 clear picks in four dry
//! recordings (single notes on ringing strings, bends, chords)

use crate::dsp::filters::{Biquad, BiquadCoeffs};
use crate::dsp::smoothing_coeff;

/// The bands, from and to in Hz, and what the rise of each counts
const BANDS: [([f32; 2], f32); 3] =
    [([300.0, 900.0], 0.5), ([900.0, 2500.0], 1.0), ([2500.0, 7000.0], 1.0)];

/// How long a band's level is averaged
const LEVEL_MS: f32 = 1.5;

/// A band is held against the loudest it was from this long ago
const PAST_MS: f32 = 80.0;

/// until this long ago: what is newer may be the pick itself
const NOW_MS: f32 = 5.0;

/// The most one band can say for a pick and against it, in dB
const RISE_DB: [f32; 2] = [-6.0, 10.0];

/// Under this a band holds nothing but noise, in dBFS: what rises from it rises from here
const FLOOR_DB: f32 = -85.0;

/// The looks there is room for: `PAST_MS` of them, a third of a millisecond each
const MOST_LOOKS: usize = 240;

pub struct Strikes {
    bands: [Biquad; BANDS.len()],
    power: [f32; BANDS.len()],
    power_coeff: f32,
    floor: f32,
    // The levels at the last looks in dB, the newest just before `at`
    past: [[f32; MOST_LOOKS]; BANDS.len()],
    at: usize,
    past_len: usize,
    now_len: usize,
    look_len: usize,
    until_look: usize,
}

impl Strikes {
    pub fn new() -> Self {
        let mut strikes = Self {
            bands: [Biquad::new(); BANDS.len()],
            power: [0.0; BANDS.len()],
            power_coeff: 1.0,
            floor: 10.0f32.powf(FLOOR_DB / 10.0),
            past: [[0.0; MOST_LOOKS]; BANDS.len()],
            at: 0,
            past_len: 1,
            now_len: 0,
            look_len: 1,
            until_look: 1,
        };
        strikes.reset(44_100.0, 22);
        strikes
    }

    /// From rest, for a signal at `sample_rate` that is looked at every `look_len` samples. What
    /// is ringing already is not a pick: it is taken to have been loud until now. Does not
    /// allocate
    pub fn reset(&mut self, sample_rate: f32, look_len: usize) {
        for (band, ([from, to], _)) in self.bands.iter_mut().zip(BANDS) {
            let centre = (from * to).sqrt();
            band.set(BiquadCoeffs::bandpass(centre, centre / (to - from), sample_rate));
            band.reset();
        }
        self.power = [0.0; BANDS.len()];
        self.power_coeff = smoothing_coeff(LEVEL_MS, sample_rate);
        self.past = [[0.0; MOST_LOOKS]; BANDS.len()];
        self.at = 0;
        let looks = |ms: f32| (ms * 0.001 * sample_rate / look_len as f32).round() as usize;
        self.past_len = looks(PAST_MS).clamp(1, MOST_LOOKS);
        self.now_len = looks(NOW_MS).min(self.past_len - 1);
        self.look_len = look_len;
        self.until_look = look_len;
    }

    /// Takes in one sample. Where a look ends with it: how much it is like a pick, which is the
    /// rises of the bands in dB, up to 25
    #[inline]
    pub fn listen(&mut self, sample: f32) -> Option<f32> {
        for (band, power) in self.bands.iter_mut().zip(&mut self.power) {
            let heard = band.process(sample as f64) as f32;
            *power += self.power_coeff * (heard * heard - *power);
        }
        self.until_look -= 1;
        if self.until_look > 0 {
            return None;
        }
        self.until_look = self.look_len;
        Some(self.look())
    }

    fn look(&mut self) -> f32 {
        let mut strength = 0.0;
        // The look `back` looks ago stands at `at - back`
        let from = self.at + MOST_LOOKS - self.past_len;
        let len = self.past_len - self.now_len;
        for ((past, &power), (_, weight)) in self.past.iter_mut().zip(&self.power).zip(BANDS) {
            let level = 10.0 * (power + self.floor).log10();
            let loudest = (from..from + len)
                .map(|place| past[place % MOST_LOOKS])
                .fold(f32::NEG_INFINITY, f32::max);
            past[self.at] = level;
            strength += weight * (level - loudest).clamp(RISE_DB[0], RISE_DB[1]);
        }
        self.at = (self.at + 1) % MOST_LOOKS;
        strength
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::*;

    const RATE: f32 = 48_000.0;
    const LOOK: usize = 24;

    /// What the swell takes for a pick with Sens at 5
    const PICK: f32 = 7.0;

    /// When a pick begins, in seconds
    fn picks(strikes: &mut Strikes, guitar: &[f32], rate: f32) -> Vec<f32> {
        let mut picks: Vec<f32> = Vec::new();
        for (index, &sample) in guitar.iter().enumerate() {
            let picked = strikes.listen(sample).is_some_and(|strength| strength > PICK);
            let at = index as f32 / rate;
            if picked && picks.last().is_none_or(|last| at - last > 0.05) {
                picks.push(at);
            }
        }
        picks
    }

    /// A note every 0.4 s, each ringing on under the next ones
    fn notes(rate: f32) -> Vec<f32> {
        let mut guitar = vec![0.0; (2.0 * rate) as usize];
        for (index, freq) in [196.0, 220.0, 261.6, 329.6].into_iter().enumerate() {
            let from = ((0.2 + 0.4 * index as f32) * rate) as usize;
            let len = guitar.len() - from;
            let note = pluck(freq, Pluck::OPEN, 3 + index as u32, rate, len);
            let scale = 0.2 / peak(&note);
            for (sample, note) in guitar[from..].iter_mut().zip(note) {
                *sample += scale * note;
            }
        }
        guitar
    }

    #[test]
    fn test_it_finds_each_note_within_eight_ms_at_every_rate() {
        for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            let look = (0.0005 * rate) as usize;
            let mut strikes = Strikes::new();
            strikes.reset(rate, look);
            let found = picks(&mut strikes, &notes(rate), rate);
            assert_eq!(found.len(), 4, "{rate}: {found:?}");
            for (index, found) in found.iter().enumerate() {
                let late = 1000.0 * (found - 0.2 - 0.4 * index as f32);
                assert!((0.0..8.0).contains(&late), "{rate}, note {index}: {late} ms");
            }
        }
    }

    /// How loud the guitar is plays no part, down to where it drowns in the noise
    #[test]
    fn test_it_finds_them_in_a_quiet_guitar_too() {
        for gain in [4.0, 0.25, 0.1] {
            let quiet: Vec<f32> = notes(RATE).iter().map(|sample| gain * sample).collect();
            let mut strikes = Strikes::new();
            strikes.reset(RATE, LOOK);
            assert_eq!(picks(&mut strikes, &quiet, RATE).len(), 4, "{gain}");
        }
    }

    #[test]
    fn test_nothing_is_struck_in_silence_or_hiss() {
        let mut noise = Noise::new(5);
        let hiss: Vec<f32> = (0..2 * RATE as usize).map(|_| 0.0003 * noise.next()).collect();
        for guitar in [vec![0.0; RATE as usize], hiss] {
            let mut strikes = Strikes::new();
            strikes.reset(RATE, LOOK);
            assert!(picks(&mut strikes, &guitar, RATE).is_empty());
        }
    }

    /// From rest in the middle of a note, that note is not a new one
    #[test]
    fn test_what_rings_already_is_not_a_pick() {
        let guitar = notes(RATE);
        let mut strikes = Strikes::new();
        picks(&mut strikes, &guitar, RATE);
        strikes.reset(RATE, LOOK);
        let ringing = &guitar[(0.3 * RATE) as usize..(0.59 * RATE) as usize];
        assert!(picks(&mut strikes, ringing, RATE).is_empty());
    }
}
