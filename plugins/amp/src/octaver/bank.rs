//! How the octaver makes its octaves: a bank of narrow filters, each of which hears about one
//! partial of what is played, chords included.
//!
//! A filter of the bank gives out a complex number that turns once per wave of its partial. Its
//! length is how loud the partial is, its angle where in the wave it is. Twice the angle is the
//! partial an octave up and half of it an octave down, at the same loudness, and the sum over the
//! bank is the whole chord an octave away. Nothing is cut into frames, so nothing waits for one:
//! a note is heard as soon as its filters have risen, in about 8 ms for the high strings and 25
//! for the lowest, and it stops as soon as they have fallen.
//!
//! Two neighbours that hear the same partial have to agree on it, or they take each other out:
//!
//! - Each lags its own partial by the phase of a filter off its centre. A fixed turn per band
//!   (`Design::turn`) takes that off where two neighbours meet
//! - Half an angle is known but for half a turn: which of the two a band takes depends on when it
//!   woke up. Bands that hear one partial find out how they stand to each other (`agree`), and the
//!   quieter one turns over if it stands against the louder
//!
//! Two partials in one band beat there as they do in the ear, whose bands are no narrower. They
//! come out beating the same way an octave off

use crate::dsp::smoothing_coeff;
use std::f64::consts::TAU;

/// Filters in the bank. Eight at a time are worked out side by side
const BANDS: usize = 80;
const LANES: usize = 8;

/// The centre of the lowest filter: a low string dropped to A is at 55 Hz
const LOWEST_HZ: f64 = 52.0;

/// Filters to each of the ear's bands. With `BANDS` the highest is at 4.5 kHz: an octave up that
/// is 9 kHz, and there is little of a guitar beyond it
const PER_EAR_BAND: f64 = 3.0;

/// The corner of a filter's two poles as a share of the ear's band there, and its least. Narrower
/// tells the partials of a chord further apart and is slower to rise
const WIDTH: f64 = 0.30;
const LEAST_WIDTH_HZ: f64 = 17.0;

/// Bands find out how they stand to their neighbours every this many samples,
const LOOK: usize = 8;
/// over about this long. Two low strings a third apart beat in the bands between them, 25 times a
/// second for an open G and B: over much less than that, such a band sides now with the one string
/// and now with the other, turns their bands over with it, and one of the two is lost. Over much
/// more, a note right after another waits for its bands to agree,
const AGREE_MS: f32 = 40.0;
/// and a band turns over when this much of what the two have in common stands against the other.
/// Bands with a partial each have nothing in common: they pass through every angle
const AGAINST: f32 = 0.8;
/// How fast it turns over. At once would click
const TURN_OVER_MS: f32 = 3.0;

/// Less than this in a band is silence (-200 dBFS). It also keeps the angle of a silent band
const SILENCE_POWER: f32 = 1.0e-20;
/// Goes into the poles all the time and keeps them out of denormals in silence, as `ANTI_DENORMAL`
/// does elsewhere. That one is too small here, where what a band holds is squared
const KEEP_AWAKE: f32 = 1.0e-16;

type Bands = [f32; BANDS];

/// The width of the ear's band at a frequency, and how many of them lie under it (Glasberg and
/// Moore's fit, 1990)
fn ear_band_hz(hz: f64) -> f64 {
    24.7 * (1.0 + 0.004_37 * hz)
}

fn ear_bands_under(hz: f64) -> f64 {
    21.4 * (1.0 + 0.004_37 * hz).log10()
}

fn hz_with_ear_bands_under(bands: f64) -> f64 {
    (10.0_f64.powf(bands / 21.4) - 1.0) / 0.004_37
}

/// The centre of a filter
fn centre_hz(band: usize) -> f64 {
    hz_with_ear_bands_under(ear_bands_under(LOWEST_HZ) + band as f64 / PER_EAR_BAND)
}

/// A complex number, for the design only
#[derive(Clone, Copy)]
struct Turning(f64, f64);

impl Turning {
    fn of(length: f64, angle: f64) -> Self {
        Self(length * angle.cos(), length * angle.sin())
    }

    fn times(self, other: Self) -> Self {
        Self(self.0 * other.0 - self.1 * other.1, self.0 * other.1 + self.1 * other.0)
    }

    fn length(self) -> f64 {
        self.0.hypot(self.1)
    }

    fn angle(self) -> f64 {
        self.1.atan2(self.0)
    }
}

/// A filter before it is set: where its pole is, and the turn and the gain it is given
#[derive(Clone, Copy)]
struct Design {
    length: f64,
    angle: f64,
    turn: f64,
    gain: f64,
}

impl Design {
    fn new(band: usize, rate: f64) -> Self {
        let centre = centre_hz(band);
        let width = (WIDTH * ear_band_hz(centre)).max(LEAST_WIDTH_HZ);
        Self {
            length: (-TAU * width / rate).exp(),
            angle: TAU * centre / rate,
            turn: 0.0,
            gain: 1.0,
        }
    }

    /// What the filter makes of a partial at `hz`: two poles, the same twice
    fn response(&self, hz: f64, rate: f64) -> Turning {
        let back = Turning::of(self.length, self.angle - TAU * hz / rate);
        let one = Turning(1.0 - back.0, -back.1);
        let pole = Turning::of((1.0 - self.length) / one.length(), -one.angle());
        pole.times(pole).times(Turning::of(self.gain, self.turn))
    }
}

/// The filters, set for a rate
fn design(rate: f64) -> [Design; BANDS] {
    let mut bands: [Design; BANDS] = std::array::from_fn(|band| Design::new(band, rate));
    for band in 1..BANDS {
        let (below, own) = (bands[band - 1], bands[band]);
        let between = 0.5 * (centre_hz(band - 1) + centre_hz(band));
        let apart = below.response(between, rate).angle() - own.response(between, rate).angle();
        bands[band].turn = apart;
    }
    // The bands that reach a centre add up to more than the partial there. What each of them gives
    // is taken down until every centre comes out as it went in
    const REACH: usize = 12;
    const ROUNDS: usize = 12;
    for _ in 0..ROUNDS {
        let heard: [f64; BANDS] = std::array::from_fn(|band| {
            let near = band.saturating_sub(REACH)..(band + REACH + 1).min(BANDS);
            let sum = near
                .map(|other| bands[other].response(centre_hz(band), rate))
                .fold(Turning(0.0, 0.0), |sum, one| Turning(sum.0 + one.0, sum.1 + one.1));
            sum.length()
        });
        for (band, heard) in bands.iter_mut().zip(heard) {
            band.gain /= heard.max(0.01).powf(0.7);
        }
    }
    bands
}

/// The bank. All of it is in place: nothing is allocated after it is made, nor when it is
pub struct Bank {
    // What the input is taken in with: a filter's gain, and its turn
    into_re: Bands,
    into_im: Bands,
    pole_re: Bands,
    pole_im: Bands,

    // What each of the two poles holds
    first_re: Bands,
    first_im: Bands,
    second_re: Bands,
    second_im: Bands,

    // Half the angle, as a number of length 1
    half_re: Bands,
    half_im: Bands,
    // Which of the two halves a band plays, 1.0 or -1.0, and that on its way there
    side: Bands,
    side_now: Bands,

    loud: Bands,
    // How a band has stood to the one below it: how much they had in common, and how much of it
    // was the same way round (less what was against)
    common: Bands,
    agreed: Bands,

    until_look: usize,
    agree_coeff: f32,
    turn_over_coeff: f32,
}

impl Bank {
    pub fn new() -> Self {
        let mut bank = Self {
            into_re: [0.0; BANDS],
            into_im: [0.0; BANDS],
            pole_re: [0.0; BANDS],
            pole_im: [0.0; BANDS],
            first_re: [0.0; BANDS],
            first_im: [0.0; BANDS],
            second_re: [0.0; BANDS],
            second_im: [0.0; BANDS],
            half_re: [1.0; BANDS],
            half_im: [0.0; BANDS],
            side: [1.0; BANDS],
            side_now: [1.0; BANDS],
            loud: [0.0; BANDS],
            common: [0.0; BANDS],
            agreed: [0.0; BANDS],
            until_look: LOOK,
            agree_coeff: 1.0,
            turn_over_coeff: 1.0,
        };
        bank.set_sample_rate(24_000.0);
        bank
    }

    /// Works the filters out for a rate, of 22 to 32 kHz
    pub fn set_sample_rate(&mut self, rate: f32) {
        for (band, design) in design(rate as f64).into_iter().enumerate() {
            // Twice: a real partial is half in the filter and half in its mirror image
            let gain = 2.0 * design.gain * (1.0 - design.length).powi(2);
            let into = Turning::of(gain, design.turn);
            let pole = Turning::of(design.length, design.angle);
            (self.into_re[band], self.into_im[band]) = (into.0 as f32, into.1 as f32);
            (self.pole_re[band], self.pole_im[band]) = (pole.0 as f32, pole.1 as f32);
        }
        self.agree_coeff = smoothing_coeff(AGREE_MS, rate / LOOK as f32);
        self.turn_over_coeff = smoothing_coeff(TURN_OVER_MS, rate);
        self.reset();
    }

    /// Forgets what it heard
    pub fn reset(&mut self) {
        for held in [
            &mut self.first_re,
            &mut self.first_im,
            &mut self.second_re,
            &mut self.second_im,
            &mut self.half_im,
            &mut self.loud,
            &mut self.common,
            &mut self.agreed,
        ] {
            *held = [0.0; BANDS];
        }
        self.half_re = [1.0; BANDS];
        self.side = [1.0; BANDS];
        self.side_now = [1.0; BANDS];
        self.until_look = LOOK;
    }

    /// One sample in, and what it is an octave down and an octave up
    pub fn process(&mut self, input: f32) -> (f32, f32) {
        let mut down = [0.0f32; BANDS];
        let mut up = [0.0f32; BANDS];
        // One loop with no branch and no sum in it, which compiles to four or eight bands at a time
        for band in 0..BANDS {
            let (pole_re, pole_im) = (self.pole_re[band], self.pole_im[band]);
            let (re, im) = (self.first_re[band], self.first_im[band]);
            let first_re = input * self.into_re[band] + (pole_re * re - pole_im * im) + KEEP_AWAKE;
            let first_im = input * self.into_im[band] + (pole_re * im + pole_im * re) + KEEP_AWAKE;
            let (re, im) = (self.second_re[band], self.second_im[band]);
            let re_now = first_re + (pole_re * re - pole_im * im);
            let im_now = first_im + (pole_re * im + pole_im * re);
            self.first_re[band] = first_re;
            self.first_im[band] = first_im;
            self.second_re[band] = re_now;
            self.second_im[band] = im_now;

            let (re_power, im_power) = (re_now * re_now, im_now * im_now);
            let loud = (re_power + im_power + SILENCE_POWER).sqrt();
            let per_loud = 1.0 / loud;
            // Twice the angle
            up[band] = (re_power - im_power) * per_loud;

            // Half the angle, next to where it was: the last half turned on by what the whole has
            // moved since would be it, and this is that and the last half added up, which points
            // the same way
            let (half_re, half_im) = (self.half_re[band], self.half_im[band]);
            let sum_re = re_now * half_re + im_now * half_im + loud * half_re + 1.0e-15;
            let sum_im = im_now * half_re - re_now * half_im + loud * half_im;
            let scale = 1.0 / (sum_re * sum_re + sum_im * sum_im + 1.0e-30).sqrt();
            self.half_re[band] = sum_re * scale;
            self.half_im[band] = sum_im * scale;
            self.side_now[band] += self.turn_over_coeff * (self.side[band] - self.side_now[band]);
            let heard = (re_power + im_power) * per_loud;
            down[band] = heard * self.half_re[band] * self.side_now[band];
            self.loud[band] = loud;
        }
        self.until_look -= 1;
        if self.until_look == 0 {
            self.until_look = LOOK;
            self.agree();
        }
        (sum(&down), sum(&up))
    }

    /// Turns a band over where it plays the other half turn of a partial that a louder neighbour
    /// plays too. Goes up the bank and down again, so that what the loudest band plays reaches
    /// everything around it in one look
    fn agree(&mut self) {
        for band in 1..BANDS {
            let both = self.loud[band] * self.loud[band - 1];
            let same_way = self.half_re[band] * self.half_re[band - 1]
                + self.half_im[band] * self.half_im[band - 1];
            self.common[band] += self.agree_coeff * (both - self.common[band]);
            self.agreed[band] += self.agree_coeff * (both * same_way - self.agreed[band]);
        }
        for band in 1..BANDS {
            if self.loud[band - 1] > self.loud[band] && self.stands_against(band) {
                self.side[band] = -self.side[band];
            }
        }
        for band in (1..BANDS).rev() {
            if self.loud[band] > self.loud[band - 1] && self.stands_against(band) {
                self.side[band - 1] = -self.side[band - 1];
            }
        }
    }

    /// Whether a band and the one below it play one partial, each its other half turn
    fn stands_against(&self, band: usize) -> bool {
        self.agreed[band] * self.side[band] * self.side[band - 1] < -AGAINST * self.common[band]
    }
}

#[cfg(test)]
impl Bank {
    /// What the poles hold
    pub fn poles(&self) -> [Bands; 4] {
        [self.first_re, self.first_im, self.second_re, self.second_im]
    }
}

/// A sum that is worked out eight at a time
fn sum(parts: &Bands) -> f32 {
    let mut lanes = [0.0f32; LANES];
    for eight in parts.as_chunks::<LANES>().0 {
        for lane in 0..LANES {
            lanes[lane] += eight[lane];
        }
    }
    lanes.iter().sum()
}
