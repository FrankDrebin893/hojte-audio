//! Octaver pedal: the notes that are played an octave lower and an octave higher, beside them.
//! Four dials: Down and Up, how loud each octave is, Dry, how loud the guitar itself is, and Tone,
//! how bright the octaves are. Chords come out as chords. The Pitch pedal moves the whole guitar
//! by any number of semitones and keeps its tone; this one only knows octaves, plays both at once
//! and sounds more like an organ or a bass beside the guitar than like another guitar.
//!
//! The octaves are made by a bank of filters (`bank`) at 22 to 25 kHz, whatever rate the pedal
//! runs at. They come a few ms after the guitar, which is not delayed. Behind the cabinet both
//! channels keep their own guitar and get the same octaves, made of the middle of the two: a bass
//! that differs between the sides would be gone in mono.

mod bank;

use crate::dsp::filters::OnePoleLp;
use crate::effect::{Effect, EffectSettings, Rates};
use crate::mods::{middle, Dial, Fade};
use crate::order::Zone;
use bank::Bank;

/// The bank runs at the pedal's rate divided by a whole number, as near to this as that gets
const BANK_RATE: f32 = 24_000.0;

/// Largest such number (768 kHz)
const MAX_FACTOR: usize = 32;

/// Length of the filters that step the rate down and up again, in samples of the bank's rate, and
/// where they are 6 dB down as a share of that rate. Down, what is over the bank's highest filter
/// may go. Up, the octave up reaches 9 kHz and its mirror image begins at 13
const DOWN_TAPS: usize = 16;
const DOWN_CUTOFF: f32 = 0.35;
const UP_TAPS: usize = 32;
const UP_CUTOFF: f32 = 0.46;

/// A level dial at 5 is a gain of 1, at 0 silence and at 10 this (9.5 dB)
const LEVEL_MOST: f32 = 3.0;

/// What makes an octave as loud as it is meant to be at 5: the lower about 4 LU under the guitar,
/// the upper, which stands out more, about 7
const DOWN_TRIM: f32 = 0.65;
const UP_TRIM: f32 = 0.63;

/// Corner of the low-pass on the octaves with Tone at 0 and at 10
const TONE_HZ: [f32; 2] = [400.0, 10_000.0];

/// What the knobs say, each 0.0 to 1.0, read once per call
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OctaverSettings {
    pub on: bool,
    /// How loud the octave down is
    pub down: f32,
    /// How loud the octave up is
    pub up: f32,
    /// How loud the guitar itself is: at 0.5 it is left as it came
    pub dry: f32,
    /// How bright the octaves are
    pub tone: f32,
}

impl Default for OctaverSettings {
    fn default() -> Self {
        Self { on: false, down: 0.5, up: 0.5, dry: 0.5, tone: 0.5 }
    }
}

impl EffectSettings for OctaverSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

/// The gain of a level dial: exactly 1 in the middle
fn level(dial: f32) -> f32 {
    let dial = dial.clamp(0.0, 1.0);
    if dial == 0.5 {
        1.0
    } else {
        (2.0 * dial).powf(LEVEL_MOST.log2())
    }
}

/// The last `len` samples, newest first, in one piece
struct History {
    // Every sample twice, `len` apart
    held: Vec<f32>,
    len: usize,
    newest: usize,
}

impl History {
    fn new(len: usize) -> Self {
        Self { held: vec![0.0; 2 * len], len, newest: 0 }
    }

    fn clear(&mut self) {
        self.held.fill(0.0);
    }

    #[inline]
    fn push(&mut self, sample: f32) {
        self.newest = if self.newest == 0 { self.len - 1 } else { self.newest - 1 };
        self.held[self.newest] = sample;
        self.held[self.newest + self.len] = sample;
    }

    /// The newest `taps.len()` samples through a filter
    #[inline]
    fn through(&self, taps: &[f32]) -> f32 {
        const LANES: usize = 8;
        let samples = &self.held[self.newest..self.newest + taps.len()];
        let mut lanes = [0.0f32; LANES];
        let (taps, samples) = (taps.as_chunks::<LANES>().0, samples.as_chunks::<LANES>().0);
        for (taps, samples) in taps.iter().zip(samples) {
            for lane in 0..LANES {
                lanes[lane] += taps[lane] * samples[lane];
            }
        }
        lanes.iter().sum()
    }
}

/// A low-pass of linear phase (a sinc under a Blackman window) whose taps add up to `gain`
fn design_lowpass(taps: &mut [f32], cutoff: f32, gain: f32) {
    use std::f32::consts::{PI, TAU};
    let len = taps.len() as f32;
    for (index, tap) in taps.iter_mut().enumerate() {
        // There is an even number of taps, so none is in the middle
        let from_middle = index as f32 - 0.5 * (len - 1.0);
        let turn = TAU * (index as f32 + 0.5) / len;
        let window = 0.42 - 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos();
        *tap = window * (TAU * cutoff * from_middle).sin() / (PI * from_middle);
    }
    let scale = gain / taps.iter().sum::<f32>();
    taps.iter_mut().for_each(|tap| *tap *= scale);
}

/// The pedal on one side of the amp. Its buffers are made with it and never resized
pub struct Octaver {
    bank: Bank,

    // The bank works on every `factor`th sample of the pedal's
    factor: usize,
    phase: usize,
    down_taps: Vec<f32>,
    // `UP_TAPS` for each sample between two of the bank's, one after the other
    up_taps: Vec<f32>,
    played: History,
    octaves: History,

    // Where the dials are, on their way to the settings: these at the bank's rate,
    down: Dial,
    up: Dial,
    tone_coeff: Dial,
    bank_rate: f32,
    // One for each octave, so that a level at 0 comes after them and is silence
    tones: [OnePoleLp; 2],
    // and this at the pedal's
    dry: Dial,

    // Share of the pedal in its output: 0.0 switched off, 1.0 on
    share: Fade,
    // Off and faded out: the signal is left alone
    idle: bool,
}

impl Octaver {
    pub fn new() -> Self {
        let mut octaver = Self {
            bank: Bank::new(),
            factor: 1,
            phase: 0,
            down_taps: vec![0.0; DOWN_TAPS * MAX_FACTOR],
            up_taps: vec![0.0; UP_TAPS * MAX_FACTOR],
            played: History::new(DOWN_TAPS * MAX_FACTOR),
            octaves: History::new(UP_TAPS),
            down: Dial::new(),
            up: Dial::new(),
            tone_coeff: Dial::new(),
            bank_rate: BANK_RATE,
            tones: [OnePoleLp::new(); 2],
            dry: Dial::new(),
            share: Fade::new(),
            idle: true,
        };
        octaver.set_sample_rate(48_000.0);
        octaver
    }

    /// The rate the pedal runs at, which starts it over. Not for the audio thread: it designs the
    /// filters
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.factor = ((sample_rate / BANK_RATE).round() as usize).clamp(1, MAX_FACTOR);
        let factor = self.factor;
        design_lowpass(&mut self.down_taps[..DOWN_TAPS * factor], DOWN_CUTOFF / factor as f32, 1.0);

        let mut up = vec![0.0; UP_TAPS * factor];
        design_lowpass(&mut up, UP_CUTOFF / factor as f32, factor as f32);
        for (index, tap) in up.into_iter().enumerate() {
            self.up_taps[(index % factor) * UP_TAPS + index / factor] = tap;
        }

        self.bank_rate = sample_rate / factor as f32;
        self.bank.set_sample_rate(self.bank_rate);
        for dial in [&mut self.down, &mut self.up, &mut self.tone_coeff] {
            dial.set_sample_rate(self.bank_rate);
        }
        self.dry.set_sample_rate(sample_rate);
        self.share.set_sample_rate(sample_rate);
        self.reset();
    }

    /// As after a long time switched off. A pedal that is on fades in again, from silence (what it
    /// holds is cleared when it wakes, not here, so that this costs nothing)
    pub fn reset(&mut self) {
        self.share.snap(false);
        self.idle = true;
    }

    /// The octaves of the signal whose next sample is `input`, in samples of the pedal's rate
    #[inline]
    fn octaves(&mut self, input: f32, targets: &Targets) -> f32 {
        self.played.push(input);
        if self.phase == 0 {
            let played = self.played.through(&self.down_taps[..DOWN_TAPS * self.factor]);
            let (down, up) = self.bank.process(played);
            let coeff = self.tone_coeff.next(targets.tone_coeff);
            self.tones.iter_mut().for_each(|tone| tone.set_coeff(coeff));
            let down = self.down.next(targets.down) * self.tones[0].process(down);
            let up = self.up.next(targets.up) * self.tones[1].process(up);
            self.octaves.push(down + up);
        }
        let first = self.phase * UP_TAPS;
        self.phase = (self.phase + 1) % self.factor;
        self.octaves.through(&self.up_taps[first..first + UP_TAPS])
    }

    fn wake(&mut self, targets: &Targets) {
        self.bank.reset();
        self.played.clear();
        self.octaves.clear();
        self.tones.iter_mut().for_each(OnePoleLp::reset);
        self.phase = 0;
        // Nothing is heard yet, so there is nothing to glide from
        self.down.snap(targets.down);
        self.up.snap(targets.up);
        self.tone_coeff.snap(targets.tone_coeff);
        self.dry.snap(targets.dry);
        self.idle = false;
    }

    /// Adds the octaves to a block in place
    fn process<const N: usize>(
        &mut self,
        settings: &OctaverSettings,
        mut channels: [&mut [f32]; N],
    ) {
        if self.idle && !settings.on {
            return;
        }
        let targets = Targets::new(settings, self.bank_rate);
        if self.idle {
            self.wake(&targets);
        }
        for index in 0..channels[0].len() {
            let octaves = self.octaves(middle(&channels, index), &targets);
            let dry = self.dry.next(targets.dry);
            let share = self.share.next(settings.on);
            for channel in &mut channels {
                let sample = &mut channel[index];
                let played = dry * *sample + octaves;
                *sample = if share >= 1.0 { played } else { *sample + share * (played - *sample) };
            }
            if self.share.is_out() {
                // Faded out in the middle of the block: the rest of it is left alone
                self.idle = true;
                return;
            }
        }
    }

    /// In front of the amp: one channel, at the amp's oversampled rate
    pub fn process_mono(&mut self, settings: &OctaverSettings, block: &mut [f32]) {
        self.process(settings, [block]);
    }

    /// Behind the cabinet: two channels at the host's rate
    pub fn process_stereo(
        &mut self,
        settings: &OctaverSettings,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        debug_assert_eq!(left.len(), right.len());
        let len = left.len().min(right.len());
        self.process(settings, [&mut left[..len], &mut right[..len]]);
    }
}

/// Where the dials are going
struct Targets {
    down: f32,
    up: f32,
    dry: f32,
    tone_coeff: f32,
}

impl Targets {
    fn new(settings: &OctaverSettings, bank_rate: f32) -> Self {
        let mut tone = OnePoleLp::new();
        let [dark, bright] = TONE_HZ;
        tone.set(dark * (bright / dark).powf(settings.tone.clamp(0.0, 1.0)), bank_rate);
        Self {
            down: DOWN_TRIM * level(settings.down),
            up: UP_TRIM * level(settings.up),
            dry: level(settings.dry),
            tone_coeff: tone.coeff(),
        }
    }
}

/// The octaver as the chain plays it: one for each side of the amp, each at its own rate
pub struct OctaverEffect {
    front: Octaver,
    back: Octaver,
}

impl OctaverEffect {
    fn rest_both(&mut self) {
        self.front.reset();
        self.back.reset();
    }
}

impl Effect for OctaverEffect {
    type Settings = OctaverSettings;

    fn new() -> Self {
        Self { front: Octaver::new(), back: Octaver::new() }
    }

    fn set_sample_rate(&mut self, rates: Rates) {
        self.front.set_sample_rate(rates.in_zone(Zone::Front));
        self.back.set_sample_rate(rates.in_zone(Zone::Back));
    }

    fn set_up(&mut self, _zone: Zone, _rates: Rates) {
        self.rest_both();
    }

    fn put_away(&mut self) {
        self.rest_both();
    }

    /// No tail: always idle, as the pedal counts in `AmpChain::is_idle`
    fn is_idle(&self) -> bool {
        true
    }

    fn process_front(&mut self, settings: &OctaverSettings, block: &mut [f32]) {
        self.front.process_mono(settings, block);
    }

    fn process_back(&mut self, settings: &OctaverSettings, left: &mut [f32], right: &mut [f32]) {
        self.back.process_stereo(settings, left, right);
    }
}

#[cfg(test)]
mod tests;
