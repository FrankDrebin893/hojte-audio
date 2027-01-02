//! Which note is being played: the ear of the harmony. It answers every 2 ms, and two periods
//! of a note are enough for it.
//!
//! The signal is low-passed and thinned out to about 12 kHz. A period is a lag at which the last
//! stretch of the signal is the one before it once more. The shortest lag that fits nearly as well
//! as the best one is taken, so an octave is the most it is ever wrong by, which is the same note
//! to a scale. A chord is no note: most fit at no lag, and two strings that do fit, at the lag of
//! a note far under both, have next to nothing of that note in them.

use crate::dsp::filters::{Biquad, BiquadCoeffs, OnePoleHp};
use std::f32::consts::TAU;

/// The rate the periods are looked for at, about: the input's divided by a whole number
const TARGET_RATE_HZ: f32 = 12_000.0;
/// In front of the thinning out. Under it the notes themselves stand out over their overtones
pub const LOWPASS_HZ: f32 = 1100.0;
const HIGHPASS_HZ: f32 = 60.0;
/// The notes it knows: from a low C to over the top of the neck
pub const LOWEST_HZ: f32 = 64.0;
pub const HIGHEST_HZ: f32 = 1450.0;
/// How often it answers
pub const HOP_MS: f32 = 2.0;
/// The voice goes back or ahead by whole periods, at least this far: a high note jumps several, so
/// as not to jump too often
pub const LEAST_JUMP_MS: f32 = 5.0;
/// The shortest stretch compared, however short the lag
const LEAST_MS: f32 = 3.0;

/// How little of the last stretch may be different from the one before, as a share of the energy
/// of both: 0 is the same again, 1 has nothing to do with it
pub const CLEAR: f32 = 0.10;
/// A shorter lag is taken over the best one if it is no worse than this
pub const MARGIN: f32 = 0.05;
/// Over one period the signal is as much over its middle as under it: how much of the energy of a
/// stretch may be its offset. The flat top of a clipped low note fits itself at any short lag
const OFFSET: f32 = 0.2;
/// A stretch with less than this share of the energy of the last 15 ms is the still part of a
/// longer period
const STILL: f32 = 0.25;
/// The first three overtones of a period hold at least this share of its energy, or nobody plays
/// that note: a third and a fourth fit at the period of a note one or two octaves under them. A
/// single note has from 0.4 up as it leaves the guitar, and two strings have at most 0.25
const ITS_OWN: f32 = 0.25;
/// Under this it is silence, in dBFS
const SILENCE_DB: f32 = -75.0;

/// The longest lag there is, at the highest rate (1.5 times the target's)
const MAX_LAG: usize = 290;
/// A reading looks at so many samples: the longest stretch twice
const SPAN: usize = 2 * MAX_LAG;
const RING: usize = 1024;

/// What was heard at the end of the last hop
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Heard {
    /// The period, in samples of the input's rate. `None` is no note, or more than one
    pub period: Option<f32>,
    /// The mean power of the last 15 ms or so: one period of the lowest note
    pub power: f32,
}

pub struct Listener {
    rate: f32,
    // Every `step`th sample is kept
    step: usize,
    until_kept: usize,
    lowpass: [Biquad; 2],
    highpass: OnePoleHp,
    ring: [f32; RING],
    written: usize,
    // Samples kept between two readings and until the next one
    hop: usize,
    until_hop: usize,
    lags: [usize; 2],
    least: usize,
    jump: f32,
}

impl Listener {
    pub fn new() -> Self {
        let mut listener = Self {
            rate: TARGET_RATE_HZ,
            step: 1,
            until_kept: 1,
            lowpass: [Biquad::new(); 2],
            highpass: OnePoleHp::new(),
            ring: [0.0; RING],
            written: 0,
            hop: 1,
            until_hop: 1,
            lags: [1, 2],
            least: 1,
            jump: 1.0,
        };
        listener.set_sample_rate(48_000.0);
        listener
    }

    /// Does not allocate
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.step = ((sample_rate / TARGET_RATE_HZ).round() as usize).max(1);
        self.rate = sample_rate / self.step as f32;
        for (filter, q) in self.lowpass.iter_mut().zip([0.5412, 1.3066]) {
            filter.set(BiquadCoeffs::lowpass(LOWPASS_HZ, q, sample_rate));
        }
        self.highpass.set(HIGHPASS_HZ, self.rate);
        self.hop = (HOP_MS * 0.001 * self.rate).round() as usize;
        self.least = (LEAST_MS * 0.001 * self.rate).round() as usize;
        self.jump = LEAST_JUMP_MS * 0.001 * self.rate;
        self.lags = [
            (self.rate / HIGHEST_HZ) as usize,
            ((self.rate / LOWEST_HZ).ceil() as usize).min(MAX_LAG - 1),
        ];
        self.reset();
    }

    pub fn reset(&mut self) {
        self.lowpass.iter_mut().for_each(Biquad::reset);
        self.highpass.reset();
        self.ring = [0.0; RING];
        self.written = 0;
        self.until_kept = self.step;
        self.until_hop = self.hop;
    }

    /// Takes the next sample. An answer every `HOP_MS`
    #[inline]
    pub fn hear(&mut self, sample: f32) -> Option<Heard> {
        let low = self.lowpass.iter_mut().fold(sample as f64, |x, filter| filter.process(x));
        self.until_kept -= 1;
        if self.until_kept > 0 {
            return None;
        }
        self.until_kept = self.step;
        self.ring[self.written % RING] = self.highpass.process(low as f32);
        self.written = self.written.wrapping_add(1);
        self.until_hop -= 1;
        if self.until_hop > 0 {
            return None;
        }
        self.until_hop = self.hop;
        let (lag, power) = self.look_back();
        Some(Heard { period: lag.map(|lag| lag * self.step as f32), power })
    }

    /// The period in samples of the ring, and the power
    fn look_back(&self) -> (Option<f32>, f32) {
        let mut last = [0.0f32; SPAN];
        let start = self.written.wrapping_sub(SPAN);
        for (index, sample) in last.iter_mut().enumerate() {
            *sample = self.ring[start.wrapping_add(index) % RING];
        }
        // Sums from the start up to each sample: of the samples and of their squares
        let (mut sums, mut squares) = ([0.0f64; SPAN + 1], [0.0f64; SPAN + 1]);
        for (index, &sample) in last.iter().enumerate() {
            sums[index + 1] = sums[index] + sample as f64;
            squares[index + 1] = squares[index] + (sample * sample) as f64;
        }
        let energy = |from: usize, to: usize| (squares[to] - squares[from]) as f32;
        let [shortest, longest] = self.lags;
        let mean_power = energy(SPAN - longest, SPAN) / longest as f32;
        if mean_power < 10.0f32.powf(SILENCE_DB * 0.1) {
            return (None, mean_power);
        }

        let mut misfit = [1.0f32; MAX_LAG + 1];
        for (lag, misfit) in misfit.iter_mut().enumerate().take(longest + 2).skip(shortest - 1) {
            let len = lag.max(self.least);
            let from = SPAN - len;
            let own = energy(from, SPAN);
            let offset = (sums[SPAN] - sums[from]) as f32;
            if offset * offset > OFFSET * own * len as f32 || own < STILL * mean_power * len as f32
            {
                continue;
            }
            *misfit = apart(&last, lag, len) / (own + energy(from - lag, SPAN - lag));
        }
        let best = misfit.iter().fold(1.0f32, |best, &at| best.min(at));
        if best > CLEAR {
            return (None, mean_power);
        }
        let lag = (shortest..=longest).find(|&lag| {
            let at = misfit[lag];
            at <= best + MARGIN && at <= CLEAR && at <= misfit[lag - 1] && at <= misfit[lag + 1]
        });
        let Some(lag) = lag.filter(|&lag| own_share(&last[SPAN - lag..]) >= ITS_OWN) else {
            return (None, mean_power);
        };
        let period = lag as f32 + lowest_between([misfit[lag - 1], misfit[lag], misfit[lag + 1]]);
        // A high note is measured over as many periods as the voice jumps over: what it is off by
        // is then spread over all of them
        let periods = (self.jump / period).ceil();
        if periods < 2.0 {
            return (Some(period), mean_power);
        }
        let (long, len) = ((periods * period).round() as usize, lag.max(self.least));
        let around = [0, 1, 2, 3, 4].map(|place| apart(&last, long + place - 2, len));
        // The first guess may be off by one
        let lowest =
            (1..4).fold(2, |lowest, at| if around[at] < around[lowest] { at } else { lowest });
        let between = lowest_between([around[lowest - 1], around[lowest], around[lowest + 1]]);
        (Some(((long + lowest - 2) as f32 + between) / periods), mean_power)
    }
}

/// How far the last `len` samples are from those `lag` before them: the energy of the difference
fn apart(last: &[f32; SPAN], lag: usize, len: usize) -> f32 {
    let from = SPAN - len;
    let pairs = last[from..].iter().zip(&last[from - lag..]);
    pairs.map(|(now, before)| (now - before) * (now - before)).sum()
}

/// Where between three neighbours the lowest point is, from the middle one: that of a parabola
/// through them
fn lowest_between([before, at, after]: [f32; 3]) -> f32 {
    let bend = before - 2.0 * at + after;
    if bend > 0.0 {
        (0.5 * (before - after) / bend).clamp(-0.5, 0.5)
    } else {
        0.0
    }
}

/// How much of the energy of one period is in its first three overtones
fn own_share(period: &[f32]) -> f32 {
    let len = period.len() as f32;
    let all: f32 = period.iter().map(|sample| sample * sample).sum();
    let theirs: f32 = (1..=3)
        .map(|overtone| {
            let (turn_sin, turn_cos) = (overtone as f32 * TAU / len).sin_cos();
            let (mut sin, mut cos, mut across, mut along) = (0.0f32, 1.0f32, 0.0f32, 0.0f32);
            for sample in period {
                along += sample * cos;
                across += sample * sin;
                (sin, cos) = (sin * turn_cos + cos * turn_sin, cos * turn_cos - sin * turn_sin);
            }
            2.0 * (along * along + across * across) / len
        })
        .sum();
    theirs / all.max(f32::MIN_POSITIVE)
}
