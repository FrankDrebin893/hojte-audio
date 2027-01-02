//! Reads the chord that is to be held: which tones are in a piece of what was played, how loud
//! each is on either side, and where in its turn it is, so that it can be played on from there.

use crate::dsp::fft::RealFft;
use std::f64::consts::{PI, TAU};
use std::ops::RangeInclusive;

/// The samples a chord is read from, at the rate the pedal listens at (44.1 to 48 kHz): 0.34 to
/// 0.37 s, in which two strings a tone apart at the bottom of the neck are two peaks
pub const FULL: usize = 1 << 14;

/// The piece is transformed in so many parts, each with every so manyth sample of it, so that no
/// block has to do it all. Joined they give the tones up to `FULL / PARTS` turns over the piece
const PARTS: usize = 4;
const PART: usize = FULL / PARTS;

/// The tones a held chord is made of, a multiple of `pad::LANES`. A clean chord has fewer
pub const TONES: usize = 128;

/// What is read, in Hz. Behind a cabinet, and in a dry guitar, there is nothing over it
const LOWEST_HZ: f32 = 50.0;
const HIGHEST_HZ: f32 = 10_000.0;

/// The range is divided in thirds of an octave. Of each the `PER_BAND` loudest tones are taken
/// first and the loudest of all the others after them, and then the tones of a band are lifted
/// together to the level all of the band had, by no more than `MOST_LIFT_DB`. A distorted chord has
/// thousands of tones: without this it would lose its top, which is many quiet ones
const BANDS: usize = 24;
const PER_BAND: usize = 5;
const MOST_LIFT_DB: f32 = 6.0;

/// Tones this far under the loudest, as they are heard, are left out
const QUIETEST_DB: f32 = -60.0;

/// The share of the power the tones themselves have to hold: in a chord it is over 0.6 through
/// any amp, in hiss about 0.1
const LEAST_TONAL: f32 = 0.35;

/// How far about a tone the window it is seen through makes more peaks, each side of it, which are
/// no tones: in turns over the length of the piece
const SIDES: f32 = 8.0;
/// A peak no more than this many times as high as the window would make it is not a tone
const SIDE_MARGIN: f32 = 2.0;

/// More peaks than there can be between `LOWEST_HZ` and `HIGHEST_HZ`: every other step
const PEAKS: usize = PART / 2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tone {
    pub hz: f32,
    /// How loud it is on each channel, and where in its turn at the end of the piece that was
    /// read, in radians
    pub level: [f32; 2],
    pub phase: [f32; 2],
}

/// The tones of a chord
#[derive(Clone)]
pub struct Chord {
    pub tones: [Tone; TONES],
    pub count: usize,
}

impl Chord {
    pub fn new() -> Self {
        Self { tones: [Tone::default(); TONES], count: 0 }
    }

    /// The level of all the tones together, as the RMS of a channel
    pub fn rms(&self) -> f32 {
        let power: f32 = self.tones[..self.count]
            .iter()
            .map(|tone| 0.25 * (tone.level[0].powi(2) + tone.level[1].powi(2)))
            .sum();
        power.sqrt()
    }
}

/// A peak of the spectrum
#[derive(Clone, Copy, Default)]
struct Peak {
    bin: u16,
    band: u8,
    taken: bool,
    // How far past the bin it is, -0.5 to 0.5 of a bin
    past: f32,
    // Its power over that of the bin
    over: f32,
    // How loud it is heard, as a power
    heard: f32,
}

/// What is left to do for a chord that is being read: a step is done at a time, so that no block
/// has to do all of it
#[derive(Clone, Copy, PartialEq)]
enum Step {
    /// Takes a part of the piece on a channel, and transforms it
    Part(usize, usize),
    /// Joins the parts
    Join,
    /// Finds the peaks
    Find,
    /// Takes the ones the chord is made of
    Pick,
    /// Makes the chord of them
    Keep,
}

pub struct Reader {
    fft: RealFft,
    samples: Vec<f32>,
    // The spectrum of each part, one after the other, on each channel
    parts_re: [Vec<f32>; 2],
    parts_im: [Vec<f32>; 2],
    // A turn by one sample of the piece, at every step of the spectrum
    turn_re: Vec<f32>,
    turn_im: Vec<f32>,
    re: [Vec<f32>; 2],
    im: [Vec<f32>; 2],
    power: Vec<f32>,
    peaks: Vec<Peak>,
    count: usize,
    chord: Chord,
    sample_rate: f32,
    channels: usize,
    // The steps of the spectrum that are looked at
    bins: RangeInclusive<usize>,
    next: Option<Step>,
    // The piece that is read: how many samples ago it ended when `start` was called, its length
    ago: usize,
    len: usize,
    waited: usize,
}

impl Reader {
    /// Allocates: not for the audio thread
    pub fn new() -> Self {
        let row = || vec![0.0; PART];
        let parts = || vec![0.0; PARTS * (PART / 2 + 1)];
        let turn = |part: fn(f64) -> f64| {
            (0..PART).map(|bin| part(-TAU * bin as f64 / FULL as f64) as f32).collect()
        };
        Self {
            fft: RealFft::new(PART),
            samples: row(),
            parts_re: [parts(), parts()],
            parts_im: [parts(), parts()],
            turn_re: turn(f64::cos),
            turn_im: turn(f64::sin),
            re: [row(), row()],
            im: [row(), row()],
            power: row(),
            peaks: vec![Peak::default(); PEAKS],
            count: 0,
            chord: Chord::new(),
            sample_rate: 48_000.0,
            channels: 1,
            bins: 2..=2,
            next: None,
            ago: 0,
            len: FULL,
            waited: 0,
        }
    }

    /// The rate of the samples it will be given, and how many channels of them there are
    pub fn set_up(&mut self, sample_rate: f32, channels: usize) {
        self.sample_rate = sample_rate;
        self.channels = channels;
        let bin = |hz: f32| (hz * FULL as f32 / sample_rate) as usize;
        self.bins = bin(LOWEST_HZ).max(2)..=bin(HIGHEST_HZ).min(PART - 2);
        self.next = None;
    }

    /// Begins to read the `len` samples that ended `ago` samples ago, `FULL` at most
    pub fn start(&mut self, len: usize, ago: usize) {
        self.len = len.min(FULL);
        self.ago = ago;
        self.waited = 0;
        self.next = Some(Step::Part(0, 0));
    }

    pub fn stop(&mut self) {
        self.next = None;
    }

    pub fn is_reading(&self) -> bool {
        self.next.is_some()
    }

    /// Does the next step. `kept` is what was played on each channel, a ring whose oldest sample
    /// is at `oldest` and which is `passed` samples further than at the last call. At the last step
    /// it says whether what was read is a chord or a note and no noise: then `chord` has it, its
    /// phases those of this moment. Does not allocate
    pub fn step(&mut self, kept: &[Vec<f32>; 2], oldest: usize, passed: usize) -> Option<bool> {
        let step = self.next?;
        if step != Step::Part(0, 0) {
            self.waited += passed;
        }
        self.next = match step {
            Step::Part(channel, part) => {
                self.transform(channel, part, &kept[channel], oldest);
                Some(if part + 1 < PARTS {
                    Step::Part(channel, part + 1)
                } else if channel + 1 < self.channels {
                    Step::Part(channel + 1, 0)
                } else {
                    Step::Join
                })
            }
            Step::Join => {
                self.join();
                Some(Step::Find)
            }
            Step::Find => {
                self.find();
                Some(Step::Pick)
            }
            Step::Pick => {
                self.pick();
                Some(Step::Keep)
            }
            Step::Keep => {
                self.next = None;
                return Some(self.keep());
            }
        };
        None
    }

    pub fn chord(&self) -> &Chord {
        &self.chord
    }

    /// One part of the piece, under a window that fades the whole in and out (a raised cosine)
    fn transform(&mut self, channel: usize, part: usize, kept: &[f32], oldest: usize) {
        let size = kept.len();
        let back = (self.ago + self.waited + self.len).min(size);
        let start = oldest + size - back;
        let a_turn = TAU / self.len as f64;
        let (mut im, mut re) = (a_turn * part as f64).sin_cos();
        let (step_im, step_re) = (a_turn * PARTS as f64).sin_cos();
        self.samples.fill(0.0);
        for (sample, index) in self.samples.iter_mut().zip((part..self.len).step_by(PARTS)) {
            *sample = kept[(start + index) % size] * (0.5 - 0.5 * re) as f32;
            (re, im) = (re * step_re - im * step_im, re * step_im + im * step_re);
        }
        let row = part * (PART / 2 + 1)..(part + 1) * (PART / 2 + 1);
        let (to_re, to_im) = (&mut self.parts_re[channel], &mut self.parts_im[channel]);
        self.fft.forward(&self.samples, &mut to_re[row.clone()], &mut to_im[row]);
    }

    /// The spectrum of the whole piece out of those of its parts, and its power on all channels
    fn join(&mut self) {
        const HALF: usize = PART / 2;
        let bins = self.bins.start() - 1..=self.bins.end() + 1;
        self.power.fill(0.0);
        for channel in 0..self.channels {
            let (parts_re, parts_im) = (&self.parts_re[channel], &self.parts_im[channel]);
            for bin in bins.clone() {
                let (turn_re, turn_im) = (self.turn_re[bin], self.turn_im[bin]);
                // The upper half of a part's spectrum is the lower one mirrored
                let (at, sign) = if bin <= HALF { (bin, 1.0) } else { (PART - bin, -1.0) };
                let (mut re, mut im) = (0.0, 0.0);
                for part in (0..PARTS).rev() {
                    let place = part * (HALF + 1) + at;
                    (re, im) = (
                        re * turn_re - im * turn_im + parts_re[place],
                        re * turn_im + im * turn_re + sign * parts_im[place],
                    );
                }
                self.re[channel][bin] = re;
                self.im[channel][bin] = im;
                self.power[bin] += re * re + im * im;
            }
        }
    }

    fn find(&mut self) {
        let bin_hz = self.sample_rate / FULL as f32;
        let mut count = 0;
        for bin in self.bins.clone() {
            let [before, here, after] = [self.power[bin - 1], self.power[bin], self.power[bin + 1]];
            if here <= before || here < after || before <= 0.0 || after <= 0.0 {
                continue;
            }
            // The window's peak is very nearly a parabola on a log scale, which says where between
            // the bins the tone is and how far it stands over the bin
            let (left, right) = ((before / here).ln(), (after / here).ln());
            let past = 0.5 * (left - right) / (left + right).min(-1e-6);
            let past = past.clamp(-0.5, 0.5);
            let over = (-0.25 * (left - right) * past).exp();
            self.peaks[count] = Peak {
                bin: bin as u16,
                band: band_of((bin as f32 + past) * bin_hz) as u8,
                taken: false,
                past,
                over,
                heard: here * over * ear(bin as f32 * bin_hz),
            };
            count += 1;
        }
        self.leave_out_the_sides(count);
        self.count = count;
    }

    fn pick(&mut self) {
        let peaks = &mut self.peaks[..self.count];
        let loudest = peaks.iter().fold(0.0f32, |loudest, peak| loudest.max(peak.heard));
        let least = loudest * 10.0f32.powf(QUIETEST_DB / 10.0);
        peaks.sort_unstable_by(|a, b| b.heard.total_cmp(&a.heard).then(a.bin.cmp(&b.bin)));
        let count = peaks.partition_point(|peak| peak.heard > least);
        let peaks = &mut peaks[..count];

        let mut in_band = [0usize; BANDS];
        let mut taken = 0;
        for every in [false, true] {
            for peak in peaks.iter_mut().filter(|peak| !peak.taken) {
                let held = &mut in_band[peak.band as usize];
                if taken < TONES && (every || *held < PER_BAND) {
                    *held += 1;
                    peak.taken = true;
                    taken += 1;
                }
            }
        }
        self.count = count;
    }

    /// Leaves out of the first `count` peaks, which stand in the order of their bins, those that
    /// the window makes about a louder one
    fn leave_out_the_sides(&mut self, count: usize) {
        let turns_a_bin = self.len as f32 / FULL as f32;
        let height = |peak: &Peak| self.power[peak.bin as usize] * peak.over;
        for index in 0..count {
            let here = self.peaks[index];
            let place = here.bin as f32 + here.past;
            let is_side_of = |other: &&Peak| {
                let away = (other.bin as f32 + other.past - place).abs() * turns_a_bin;
                // How high the sides of a raised cosine are, this far from its middle
                let side = 1.0 / (std::f32::consts::PI * away * (away * away - 1.0)).powi(2);
                away > 1.5 && height(&here) < SIDE_MARGIN.powi(2) * side * height(other)
            };
            let near =
                |other: &&Peak| (other.bin as f32 - here.bin as f32).abs() * turns_a_bin < SIDES;
            let before = self.peaks[..index].iter().rev().take_while(near);
            let after = self.peaks[index + 1..count].iter().take_while(near);
            if before.chain(after).any(|other| is_side_of(&other)) {
                self.peaks[index].heard = 0.0;
            }
        }
    }

    /// Makes the chord of the peaks that were taken, each band as loud as it was
    fn keep(&mut self) -> bool {
        let count = self.count;
        let bin_hz = self.sample_rate / FULL as f32;
        let len = self.len as f32;
        // A tone of level 1 stands this high in the spectrum; and a bin's share of the power
        let tone_scale = 2.0 / (0.5 * len);
        let bin_scale = 2.0 / (0.375 * len * FULL as f32);
        let (mut all, mut held) = ([0.0f32; BANDS], [0.0f32; BANDS]);
        for bin in self.bins.clone() {
            all[band_of(bin as f32 * bin_hz)] += bin_scale * self.power[bin];
        }
        for peak in self.peaks[..count].iter().filter(|peak| peak.taken) {
            let level_squared = tone_scale.powi(2) * self.power[peak.bin as usize] * peak.over;
            held[peak.band as usize] += 0.5 * level_squared;
        }
        let whole: f32 = all.iter().sum();
        if whole <= 0.0 || held.iter().sum::<f32>() < LEAST_TONAL * whole {
            return false;
        }

        let most = 10.0f32.powf(MOST_LIFT_DB / 20.0);
        let lift: [f32; BANDS] = std::array::from_fn(|band| {
            if held[band] > 0.0 {
                (all[band] / held[band]).sqrt().clamp(1.0 / most, most)
            } else {
                1.0
            }
        });
        let since_start = (self.len + self.ago + self.waited) as f64;
        self.chord.count = 0;
        for peak in self.peaks[..count].iter().filter(|peak| peak.taken) {
            let bin = peak.bin as usize;
            let place = bin as f64 + peak.past as f64;
            let scale = tone_scale * peak.over.sqrt() * lift[peak.band as usize];
            // The window has its middle half its length in, which turns the phase between bins
            let turn = TAU * (place * since_start / FULL as f64).fract()
                - PI * peak.past as f64 * self.len as f64 / FULL as f64;
            let mut tone = Tone { hz: place as f32 * bin_hz, ..Default::default() };
            for channel in 0..self.channels {
                let (re, im) = (self.re[channel][bin], self.im[channel][bin]);
                tone.level[channel] = scale * re.hypot(im);
                tone.phase[channel] = ((im as f64).atan2(re as f64) + turn).rem_euclid(TAU) as f32;
            }
            if self.channels == 1 {
                tone.level[1] = tone.level[0];
                tone.phase[1] = tone.phase[0];
            }
            self.chord.tones[self.chord.count] = tone;
            self.chord.count += 1;
        }
        true
    }
}

/// The third of an octave a frequency is in
fn band_of(hz: f32) -> usize {
    (((hz / LOWEST_HZ).log2() * 3.0) as usize).min(BANDS - 1)
}

/// How much of the power of a tone is heard: less under 60 Hz and more over 1.5 kHz, as loudness
/// is measured
pub fn ear(hz: f32) -> f32 {
    let low = 1.0 / (1.0 + (38.0 / hz).powi(4));
    let high = 1.0 / (1.0 + (1700.0 / hz).powi(4));
    low * (1.0 + 1.5 * high)
}
