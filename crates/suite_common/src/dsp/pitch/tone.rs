//! The tone of the guitar, read off the partials of the moment.
//!
//! On one string the strength of a partial depends on where it is in Hz and not on the fret: the
//! place of the pick and of the pickup put peaks and dips there, and the pickup and the body add
//! theirs. The partials of a note are points on that curve, so the curve at a frequency is the
//! mean of the partials near it, the nearest counting most. A shifted partial is scaled by the
//! curve where it lands over the curve where it was.
//!
//! Measured on an electric guitar with every fret recorded, against the same strings really played
//! four frets away, this and the engine's `tilt` take a shifted note, power chord or barre chord
//! about half of the way from where a curve smoothed over most of an octave leaves it to where the
//! real note one fret further on is.
//!
//! Nothing here allocates after `Tone::new`.

use super::spectral::MAX_TRACKS;

/// How far the partials near a frequency count, in Hz at 48 kHz: this or this share of the
/// frequency, whichever is more. A partial this much further off than the nearest counts 1/e of it
const NEAR_HZ: f32 = 40.0;
const NEAR_SHARE: f32 = 0.1;

/// A partial 20 dB under those around it is not a point on the curve. What the tracker finds
/// between the partials of a note is noise, and read as a dip it would be raised
const DIP_LEAST: f32 = 0.01;
/// Around it: this many times as far as the curve looks
const DIP_NEAR: f32 = 2.0;

/// The lowest partial of what is played is the lowest within 35 dB of the strongest
const LOWEST_LEAST: f32 = 0.000_316;

/// Most a partial is raised (10 dB) and lowered (18 dB). One in a deep dip is raised with the
/// noise around it, and the curve is least sure there
const RAISE_MOST: f32 = 3.2;
const LOWER_MOST: f32 = 8.0;

/// A sum over the points on one side, each counting less the further away: power and weight
#[derive(Clone, Copy, Default)]
struct Sum {
    power: f32,
    weight: f32,
}

impl Sum {
    /// The sum seen from further away
    fn faded(self, by: f32) -> Self {
        Self { power: self.power * by, weight: self.weight * by }
    }

    fn with(self, other: Self) -> Self {
        Self { power: self.power + other.power, weight: self.weight + other.weight }
    }
}

pub struct Tone {
    len: usize,
    /// The points, rising: frequency in bins, place (see `place`) and power
    freq: Vec<f32>,
    place: Vec<f32>,
    power: Vec<f32>,
    /// The sum of each point and those below it, and of each point and those above it
    below: Vec<Sum>,
    above: Vec<Sum>,
    /// The lowest partial of what is played, in bins
    lowest: f32,
    /// `NEAR_HZ` in bins
    near: f32,
}

impl Tone {
    /// `frame`: samples to a frame, which says how wide a bin is
    pub fn new(frame: usize) -> Self {
        Self {
            len: 0,
            freq: vec![0.0; MAX_TRACKS],
            place: vec![0.0; MAX_TRACKS],
            power: vec![0.0; MAX_TRACKS],
            below: vec![Sum::default(); MAX_TRACKS],
            above: vec![Sum::default(); MAX_TRACKS],
            lowest: 0.0,
            near: NEAR_HZ * frame as f32 / 48000.0,
        }
    }

    pub fn buffers(&self) -> [(usize, usize); 5] {
        [
            (self.freq.as_ptr() as usize, self.freq.capacity()),
            (self.place.as_ptr() as usize, self.place.capacity()),
            (self.power.as_ptr() as usize, self.power.capacity()),
            (self.below.as_ptr() as usize, self.below.capacity()),
            (self.above.as_ptr() as usize, self.above.capacity()),
        ]
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Adds a partial. They come in rising order; one without power is left out
    pub fn add(&mut self, freq: f32, power: f32) {
        if power > 0.0 && freq > 0.0 && self.len < MAX_TRACKS {
            self.freq[self.len] = freq;
            self.place[self.len] = self.place(freq);
            self.power[self.len] = power;
            self.len += 1;
        }
    }

    /// Reads the curve off the partials that were added
    pub fn read(&mut self) {
        let strongest = self.power[..self.len].iter().copied().fold(0.0, f32::max);
        self.lowest = (0..self.len)
            .find(|&i| self.power[i] >= LOWEST_LEAST * strongest)
            .map_or(0.0, |i| self.freq[i]);

        self.sum(DIP_NEAR);
        let mut kept = 0;
        for i in 0..self.len {
            // The point itself is in both sums
            let power = self.below[i].power + self.above[i].power - self.power[i];
            let weight = self.below[i].weight + self.above[i].weight - 1.0;
            if self.power[i] >= DIP_LEAST * power / weight {
                self.freq[kept] = self.freq[i];
                self.place[kept] = self.place[i];
                self.power[kept] = self.power[i];
                kept += 1;
            }
        }
        self.len = kept;
        self.sum(1.0);
    }

    /// What a partial moved from one frequency to another (in bins) is scaled by
    pub fn gain(&self, from: f32, to: f32) -> f32 {
        if self.len == 0 {
            return 1.0;
        }
        (self.at(to) / self.at(from)).sqrt().clamp(1.0 / LOWER_MOST, RAISE_MOST)
    }

    /// A frequency on a scale where the partials that count are as far apart everywhere: even up
    /// to where `NEAR_SHARE` takes over, then by ratio
    fn place(&self, freq: f32) -> f32 {
        let knee = self.near / NEAR_SHARE;
        if freq < knee {
            freq / self.near
        } else {
            (1.0 + (freq / knee).ln()) / NEAR_SHARE
        }
    }

    /// Fills the sums, `wider` times as far as the curve looks
    fn sum(&mut self, wider: f32) {
        let (place, power) = (&self.place[..self.len], &self.power[..self.len]);
        let fade = |i: usize| ((place[i] - place[i + 1]) / wider).exp();
        let point = |i: usize| Sum { power: power[i], weight: 1.0 };
        for i in 0..self.len {
            self.below[i] =
                if i == 0 { point(i) } else { point(i).with(self.below[i - 1].faded(fade(i - 1))) };
        }
        for i in (0..self.len).rev() {
            self.above[i] = if i + 1 == self.len {
                point(i)
            } else {
                point(i).with(self.above[i + 1].faded(fade(i)))
            };
        }
    }

    /// The curve at a frequency. Under the lowest partial there is nothing to read: a string
    /// moves less and less over a pick and a pickup near its end, 6 dB an octave
    fn at(&self, freq: f32) -> f32 {
        let place = self.place(freq);
        let next = self.freq[..self.len].partition_point(|&other| other < freq);
        // Distances beyond that of the nearest point, which counts in full
        let down = if next > 0 { place - self.place[next - 1] } else { f32::INFINITY };
        let up = if next < self.len { self.place[next] - place } else { f32::INFINITY };
        let nearest = down.min(up);
        let mut sum = Sum::default();
        if next > 0 {
            sum = sum.with(self.below[next - 1].faded((nearest - down).exp()));
        }
        if next < self.len {
            sum = sum.with(self.above[next].faded((nearest - up).exp()));
        }
        let under = if freq < self.lowest { (freq / self.lowest).powi(2) } else { 1.0 };
        under * sum.power / sum.weight
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = 4096;

    fn bins(hz: f32) -> f32 {
        hz * FRAME as f32 / 48000.0
    }

    fn db(gain: f32) -> f32 {
        20.0 * gain.log10()
    }

    /// The tone of a note of `note` Hz whose partials have the power `curve` gives them
    fn tone_of(note: f32, curve: impl Fn(f32) -> f32) -> Tone {
        let mut tone = Tone::new(FRAME);
        for k in 1..=40 {
            let freq = k as f32 * note;
            tone.add(bins(freq), curve(freq));
        }
        tone.read();
        tone
    }

    #[test]
    fn test_an_even_tone_changes_nothing() {
        let tone = tone_of(110.0, |_| 0.3);
        for freq in [110.0, 440.0, 2200.0, 4400.0] {
            for ratio in [1.0, 1.26, 2.0] {
                let gain = db(tone.gain(bins(freq), bins(freq * ratio)));
                assert!(gain.abs() < 0.01, "{freq} Hz by {ratio}: {gain:.2} dB");
            }
        }
    }

    #[test]
    fn test_a_dip_stays_where_it_is() {
        // A dip of 15 dB at 880 Hz, two partials of a low A wide to either side
        let curve = |freq: f32| {
            let away = ((freq - 880.0).abs() / 220.0).min(1.0);
            10.0_f32.powf(-1.5 * (1.0 - away))
        };
        let tone = tone_of(110.0, curve);
        let into = db(tone.gain(bins(1100.0), bins(880.0)));
        let out_of = db(tone.gain(bins(880.0), bins(660.0)));
        // Not the whole 15 dB, since the partials beside it count too. A curve smoothed over 30 %
        // to either side has about 1 dB of it
        assert!(into < -5.0, "a partial moved into the dip: {into:.1} dB");
        assert!(out_of > 5.0, "a partial moved out of the dip: {out_of:.1} dB");
    }

    #[test]
    fn test_noise_between_the_partials_is_not_raised() {
        let mut tone = Tone::new(FRAME);
        for k in 1..=20 {
            let freq = k as f32 * 110.0;
            tone.add(bins(freq), 1.0);
            tone.add(bins(freq + 55.0), 1.0e-5);
        }
        tone.read();
        let gain = db(tone.gain(bins(1155.0), bins(1100.0)));
        assert!(gain.abs() < 1.0, "noise 50 dB down is moved by {gain:.1} dB");
    }

    #[test]
    fn test_the_fundamental_falls_off_under_the_lowest_partial() {
        let tone = tone_of(110.0, |_| 1.0);
        let gain = db(tone.gain(bins(110.0), bins(55.0)));
        assert!((gain + 6.02).abs() < 0.1, "an octave under it: {gain:.1} dB");
    }

    #[test]
    fn test_nothing_played_is_nothing_changed() {
        let mut tone = Tone::new(FRAME);
        tone.add(10.0, 0.0);
        tone.read();
        assert_eq!(tone.gain(10.0, 8.0), 1.0);
    }
}
