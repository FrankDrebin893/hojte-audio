//! Stereo reverb behind the delay: a smooth, dark tail that leaves the attack and the low
//! notes of the guitar alone

use crate::delay::{follow, read_cubic, soft_limit, SILENCE};
use crate::dsp::filters::{Biquad, BiquadCoeffs, OnePoleLp, ANTI_DENORMAL};
use crate::dsp::smoothing_coeff;
use crate::effect::{mono_through_stereo, Effect, EffectSettings, Rates};
use crate::order::Zone;
use std::f64::consts::TAU;

pub const DECAY_MIN_S: f32 = 0.3;
pub const DECAY_MAX_S: f32 = 6.0;

const LINES: usize = 8;
// The delay lines of the network. Unrelated lengths, made mutually prime in samples, so
// their echoes never line up. The shortest is the pre-delay: nothing of the tail is heard
// before it, which keeps the attack of the dry signal clear. Long lines cost nothing and
// give the tail more resonances, closer together, which is what keeps it from ringing
const LINE_MS: [f32; LINES] = [15.1, 27.7, 41.3, 56.9, 73.1, 91.9, 111.7, 133.3];

// Every second line is read at a place that drifts slowly back and forth by this much, each
// at its own rate. The resonances of the network move with it, so none stands out as a tone
const MOD_DEPTH_MS: f32 = 0.3;
const MOD_HZ: [f32; LINES / 2] = [0.37, 0.53, 0.71, 0.89];
const MOD_START: [f32; LINES / 2] = [0.0, 0.25, 0.5, 0.75];

// Allpasses in front of the network: they smear a pick attack into a burst, so the lines
// are fed something dense and do not answer a palm mute with single echoes. The longest
// rings for 0.15 s by itself, which is why they are no longer: a short decay stays short
const DIFFUSER_MS: [f32; 6] = [1.3, 2.3, 3.7, 5.9, 8.3, 11.3];
const DIFFUSER_GAIN: f32 = 0.6;

// Only what is above this goes into the reverb: low notes stay tight
const LOW_CUT_HZ: f32 = 150.0;

// The decay time is the one at this frequency, in the middle of what a guitar has
const DECAY_HZ: f64 = 1000.0;
// The lows may last this much longer than that, and no more. With a short decay the
// low-pass below takes so much at `DECAY_HZ` that making up for all of it would leave the
// lows ringing on
const LOW_STRETCH: f64 = 1.12;
// At this frequency the tail lasts this share of the decay time, and less above
const DAMPING_HZ: f64 = 5000.0;
const DAMPING_RATIO: f64 = 0.5;

// Which way round the input goes into each line, and each line into the two outputs. The
// output patterns have nothing in common, so left and right are unrelated; neither is a
// pattern the mixing of the lines would gather into one line
const INPUT_SIGNS: [f32; LINES] = [1.0, 1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0];
const LEFT_SIGNS: [f32; LINES] = [1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, -1.0];
const RIGHT_SIGNS: [f32; LINES] = [1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0];

// Level of the tail at mix 1.0, at a decay of `LEVEL_REFERENCE_S`: about as loud as the
// playing itself. A longer tail holds more energy; turning it down by the fourth root of
// the decay takes back half of that (in dB), so the Decay dial is not a volume dial as well
const WET_GAIN: f32 = 0.19;
const LEVEL_REFERENCE_S: f32 = 2.0;

// The decay is read once per this many samples and the gains move in straight lines between
const TICK: usize = 32;
const DECAY_SMOOTH_MS: f32 = 60.0;
// In seconds
const DECAY_SETTLED: f32 = 1e-3;
// How fast the mix follows its dial
const DIAL_SMOOTH_MS: f32 = 20.0;
const DIAL_SETTLED: f32 = 1e-5;
// Fade of the input to the network when the reverb is switched
const FADE_MS: f32 = 10.0;

/// Pre-delay (#603): the time before the tail starts, on top of the network's own shortest
/// line, in ms. The dial's full turn
pub const PRE_DELAY_MAX_MS: f32 = 100.0;
/// Under this share of a turn a More dial is Off and the reverb is the reverb it was
const MORE_OFF: f32 = 0.01;
/// Low cut (#603) puts a high-pass on the tail: its corner in Hz at the first turn of the dial
/// and at full, on a log scale
const TAIL_LOW_CUT_HZ: [f32; 2] = [120.0, 800.0];
/// High cut puts a low-pass on the tail: its corner in Hz at the first turn and at full, on a
/// log scale
const TAIL_HIGH_CUT_HZ: [f32; 2] = [10_000.0, 1500.0];
/// A cut comes in over this share of a turn above Off, so Off to the first turn does not step
const CUT_RAMP: f32 = 0.04;
/// The most the pre-delay's read point moves against the signal, in samples per sample: a turn
/// of the dial bends the pitch of what enters the tail by at most this much, and never clicks
const PRE_DELAY_SLEW: f32 = 0.25;

/// What the knobs say, read once per block. The reverb smooths the values itself
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverbSettings {
    /// Off lets the tail ring out
    pub on: bool,
    /// Seconds for the tail to fall by 60 dB, `DECAY_MIN_S` to `DECAY_MAX_S`
    pub decay_s: f32,
    /// Level of the tail, 0.0 to 1.0. The dry signal stays as it is
    pub mix: f32,
    /// More side: Pre-delay, 0.0 to 1.0, Off at 0.0 (`pre_delay_ms`)
    pub pre_delay: f32,
    /// More side: Low cut of the tail, 0.0 to 1.0, Off at 0.0 (`tail_low_cut_hz`)
    pub tail_low_cut: f32,
    /// More side: High cut of the tail, 0.0 to 1.0, Off at 0.0 (`tail_high_cut_hz`)
    pub tail_high_cut: f32,
}

impl Default for ReverbSettings {
    fn default() -> Self {
        Self {
            on: false,
            decay_s: 1.5,
            mix: 0.2,
            pre_delay: 0.0,
            tail_low_cut: 0.0,
            tail_high_cut: 0.0,
        }
    }
}

/// How long the tail waits for a Pre-delay dial (0.0 to 1.0), in ms: None while it is Off
pub fn pre_delay_ms(dial: f32) -> Option<f32> {
    let dial = dial.clamp(0.0, 1.0);
    (dial >= MORE_OFF).then_some(PRE_DELAY_MAX_MS * dial)
}

/// Where Low cut (0.0 to 1.0) puts the tail's high-pass, in Hz: None while it is Off
pub fn tail_low_cut_hz(dial: f32) -> Option<f32> {
    cut_hz(dial, TAIL_LOW_CUT_HZ)
}

/// Where High cut (0.0 to 1.0) puts the tail's low-pass, in Hz: None while it is Off
pub fn tail_high_cut_hz(dial: f32) -> Option<f32> {
    cut_hz(dial, TAIL_HIGH_CUT_HZ)
}

fn cut_hz(dial: f32, [first, last]: [f32; 2]) -> Option<f32> {
    let dial = dial.clamp(0.0, 1.0);
    (dial >= MORE_OFF).then(|| first * (last / first).powf(dial))
}

/// How much of a cut is in, 0.0 to 1.0, for a dial that is not Off
fn cut_amount(dial: f32) -> f32 {
    ((dial - MORE_OFF) / CUT_RAMP).clamp(0.0, 1.0)
}

/// The More side of a block's settings, as `run` takes it
#[derive(Clone, Copy)]
struct MoreDials {
    /// Where the pre-delay is set, in samples: 0.0 while it is Off
    pre_samples: f32,
    low_cut: f32,
    high_cut: f32,
}

/// Below -100 dBFS everything that is kept is kept as an exact zero: nothing is left to turn
/// into denormal numbers, and once every buffer is zeros the reverb is idle
fn audible(sample: f32) -> f32 {
    if sample.abs() >= SILENCE {
        sample
    } else {
        0.0
    }
}

struct Diffuser {
    buffer: Vec<f32>,
    position: usize,
}

impl Diffuser {
    fn process(&mut self, input: f32) -> f32 {
        let delayed = self.buffer[self.position];
        let output = delayed - DIFFUSER_GAIN * input;
        self.buffer[self.position] = audible(input + DIFFUSER_GAIN * output);
        self.position = if self.position + 1 == self.buffer.len() { 0 } else { self.position + 1 };
        output
    }
}

struct Line {
    buffer: Vec<f32>,
    write: usize,
    // In samples. A line that stays put is exactly this long
    delay: usize,
}

impl Line {
    fn push(&mut self, sample: f32) {
        self.buffer[self.write] = sample;
        self.write = if self.write + 1 == self.buffer.len() { 0 } else { self.write + 1 };
    }
}

/// What the lines do per pass at one decay time
#[derive(Clone, Copy, PartialEq)]
struct Loop {
    // What is left after one pass, with the mixing's own scale in it
    gains: [f32; LINES],
    // Coefficients of the low-passes that make the highs die faster
    damping: [f32; LINES],
    // Level of the tail in the output
    level: f32,
}

impl Loop {
    const REST: Loop = Loop { gains: [0.0; LINES], damping: [1.0; LINES], level: 0.0 };
}

/// The lines mix into each other with equal weights and alternating signs, so each one
/// feeds all the others and the echoes multiply fast. Scaled by the square root of the
/// number of lines this keeps the energy as it is
fn mix_lines(lines: &mut [f32; LINES]) {
    let mut stride = 1;
    while stride < LINES {
        let mut start = 0;
        while start < LINES {
            for index in start..start + stride {
                let (a, b) = (lines[index], lines[index + stride]);
                lines[index] = a + b;
                lines[index + stride] = a - b;
            }
            start += 2 * stride;
        }
        stride *= 2;
    }
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// The next length from `wanted` up that shares no factor with the ones taken
fn prime_to(wanted: usize, taken: &[usize]) -> usize {
    let mut len = wanted.max(2);
    while taken.iter().any(|&other| gcd(len, other) != 1) {
        len += 1;
    }
    len
}

/// A feedback delay network of eight lines behind four diffusers. The input is the average
/// of the channels; left and right of the tail are unrelated
pub struct Reverb {
    sample_rate: f32,
    low_cut: Biquad,
    diffusers: [Diffuser; DIFFUSER_MS.len()],
    lines: [Line; LINES],
    damping_state: [f32; LINES],
    // Where each moving line is in its drift, 0.0 to 1.0
    mod_phase: [f32; LINES / 2],
    mod_step: [f32; LINES / 2],
    mod_depth: f32,

    // The decay the lines are at, on its way to the setting
    decay_s: f32,
    current: Loop,
    target: Loop,
    step: Loop,
    ramping: bool,
    // False until the first tick after a rest: the decay then starts at the setting
    primed: bool,
    // Samples left until the decay is read again. Counted across blocks, so the output does
    // not depend on how the host cuts the stream into blocks
    until_tick: usize,
    decay_coeff: f32,

    mix: f32,
    dial_coeff: f32,
    // Share of the input that reaches the network: 1.0 on, 0.0 off
    feed: f32,
    feed_step: f32,

    // The pre-delay's buffer, written once in `set_sample_rate`: the mono input of the last
    // `PRE_DELAY_MAX_MS`, and where the next sample goes
    pre: Vec<f32>,
    pre_write: usize,
    // The delay the read point is at, in samples, on its way to the setting. 0.0 is no
    // pre-delay: the buffer is then neither written nor read
    pre_now: f32,
    // Samples in a row that only zeros were written to the buffer, and whether anything else
    // was since it was last cleared
    pre_quiet_run: usize,
    pre_dirty: bool,
    // The buffer's length: that many zeros in a row and it holds nothing
    pre_len: usize,

    // The tail's Low cut and High cut, smoothed like `mix`, the one-poles they act through
    // (a low-pass of the tail each, the high-pass is the tail less its low-pass; the states
    // follow the tail while a cut is Off, so a cut does not step when it comes in) and the
    // dials the coefficients were last set for
    tail_low: f32,
    tail_high: f32,
    tail_lows: [OnePoleLp; 2],
    tail_highs: [OnePoleLp; 2],
    tone_dials: [f32; 2],

    // Samples in a row that only zeros went into the lines
    quiet_run: usize,
    // The longest buffer: after this many the diffusers and lines hold nothing but zeros
    idle_after: usize,
    // Everything is zeros and at rest
    idle: bool,
}

impl Reverb {
    pub fn new() -> Self {
        let mut reverb = Self {
            sample_rate: 44100.0,
            low_cut: Biquad::new(),
            diffusers: std::array::from_fn(|_| Diffuser { buffer: Vec::new(), position: 0 }),
            lines: std::array::from_fn(|_| Line { buffer: Vec::new(), write: 0, delay: 0 }),
            damping_state: [0.0; LINES],
            mod_phase: MOD_START,
            mod_step: [0.0; LINES / 2],
            mod_depth: 0.0,
            decay_s: DECAY_MIN_S,
            current: Loop::REST,
            target: Loop::REST,
            step: Loop::REST,
            ramping: false,
            primed: false,
            until_tick: 0,
            decay_coeff: 1.0,
            mix: 0.0,
            dial_coeff: 1.0,
            feed: 0.0,
            feed_step: 1.0,
            pre: Vec::new(),
            pre_write: 0,
            pre_now: 0.0,
            pre_quiet_run: 0,
            pre_dirty: false,
            pre_len: 0,
            tail_low: 0.0,
            tail_high: 0.0,
            tail_lows: [OnePoleLp::new(); 2],
            tail_highs: [OnePoleLp::new(); 2],
            tone_dials: [f32::NAN; 2],
            quiet_run: 0,
            idle_after: 0,
            idle: true,
        };
        reverb.set_sample_rate(44100.0);
        reverb
    }

    /// Allocates the delay lines. Not for the audio thread
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let samples = |time_ms: f32| (time_ms * 0.001 * sample_rate).round() as usize;

        let mut taken = Vec::new();
        for (diffuser, time_ms) in self.diffusers.iter_mut().zip(DIFFUSER_MS) {
            let len = prime_to(samples(time_ms), &taken);
            taken.push(len);
            diffuser.buffer = vec![0.0; len];
        }
        self.mod_depth = MOD_DEPTH_MS * 0.001 * sample_rate;
        for (index, (line, time_ms)) in self.lines.iter_mut().zip(LINE_MS).enumerate() {
            line.delay = prime_to(samples(time_ms), &taken);
            taken.push(line.delay);
            // A moving line needs room for its drift and for the interpolation
            let room = if index % 2 == 1 { self.mod_depth.ceil() as usize + 4 } else { 0 };
            line.buffer = vec![0.0; line.delay + room];
            // Written to once here, so the memory is there before the audio thread needs it
            line.buffer.fill(1.0);
            std::hint::black_box(&mut line.buffer[..]);
        }
        for (step, rate_hz) in self.mod_step.iter_mut().zip(MOD_HZ) {
            *step = rate_hz / sample_rate;
        }
        // The pre-delay's room: the longest delay, and what the interpolation reads around it
        self.pre_len = (PRE_DELAY_MAX_MS * 0.001 * sample_rate).ceil() as usize + 5;
        self.pre = vec![1.0; self.pre_len];
        // Written to once here, so the memory is there before the audio thread needs it
        std::hint::black_box(&mut self.pre[..]);

        self.low_cut.set(BiquadCoeffs::highpass(
            LOW_CUT_HZ,
            std::f32::consts::FRAC_1_SQRT_2,
            sample_rate,
        ));
        self.decay_coeff = smoothing_coeff(DECAY_SMOOTH_MS, sample_rate / TICK as f32);
        self.dial_coeff = smoothing_coeff(DIAL_SMOOTH_MS, sample_rate);
        self.feed_step = 1.0 / (FADE_MS * 0.001 * sample_rate);
        // The diffusers are shorter than the lines, and go quiet before them
        self.idle_after = self.lines.iter().map(|line| line.buffer.len()).max().unwrap_or(0);
        self.reset();
    }

    /// Drops the tail. Does not allocate
    pub fn reset(&mut self) {
        for diffuser in &mut self.diffusers {
            diffuser.buffer.fill(0.0);
            diffuser.position = 0;
        }
        for line in &mut self.lines {
            line.buffer.fill(0.0);
            line.write = 0;
        }
        self.pre.fill(0.0);
        self.pre_write = 0;
        self.pre_now = 0.0;
        self.pre_dirty = false;
        self.rest();
    }

    /// For when the buffers hold nothing but zeros
    fn rest(&mut self) {
        self.low_cut.reset();
        for filter in self.tail_lows.iter_mut().chain(&mut self.tail_highs) {
            filter.reset();
        }
        self.pre_quiet_run = self.pre_len;
        self.damping_state = [0.0; LINES];
        self.mod_phase = MOD_START;
        self.ramping = false;
        self.primed = false;
        self.until_tick = 0;
        self.quiet_run = 0;
        self.idle = true;
    }

    /// True when there is nothing left to hear of earlier input: the next block comes out as
    /// it goes in, unless the reverb is on and the block has sound in it
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Address and capacity of every buffer, for checking that nothing is allocated anew
    #[cfg(test)]
    pub(crate) fn buffers(&self) -> Vec<(usize, usize)> {
        let lines = self.lines.iter().map(|line| &line.buffer);
        let diffusers = self.diffusers.iter().map(|diffuser| &diffuser.buffer);
        lines
            .chain(diffusers)
            .chain([&self.pre])
            .map(|buffer| (buffer.as_ptr() as usize, buffer.capacity()))
            .collect()
    }

    /// Gains, damping and level for a decay time
    fn design(&self, decay_s: f32) -> Loop {
        let mut design = Loop::REST;
        let cosine =
            (TAU * DAMPING_HZ.min(0.45 * self.sample_rate as f64) / self.sample_rate as f64).cos();
        let decay_cosine = (TAU * DECAY_HZ / self.sample_rate as f64).cos();
        for (index, line) in self.lines.iter().enumerate() {
            let pass_s = line.delay as f64 / self.sample_rate as f64;
            // What a pass leaves at `DECAY_HZ`, where the decay time is the setting
            let wanted = 10.0f64.powf(-3.0 * pass_s / decay_s as f64);
            // A one-pole low-pass makes the highs die faster: its pole is where its gain at
            // `DAMPING_HZ` is `high`. It takes a little away at `DECAY_HZ` as well, which the
            // gain of the line gives back, as far as the lows can take it; a few rounds
            // settle the two
            let most = wanted.powf(1.0 / LOW_STRETCH);
            let (mut gain, mut pole) = (wanted, 0.0);
            for _ in 0..4 {
                let high = (wanted.powf(1.0 / DAMPING_RATIO) / gain).min(1.0 - 1e-9);
                let (lost, lost_at_cosine) = (1.0 - high * high, 1.0 - high * high * cosine);
                pole = (lost_at_cosine
                    - (lost_at_cosine * lost_at_cosine - lost * lost).max(0.0).sqrt())
                    / lost;
                let at_decay_hz =
                    (1.0 - pole) / (1.0 - 2.0 * pole * decay_cosine + pole * pole).sqrt();
                gain = (wanted / at_decay_hz).min(most);
            }
            design.gains[index] = (gain / (LINES as f64).sqrt()) as f32;
            design.damping[index] = (1.0 - pole) as f32;
        }
        design.level = WET_GAIN * (LEVEL_REFERENCE_S / decay_s).powf(0.25);
        design
    }

    /// Moves the decay a step towards the setting, and the lines with it
    fn tick(&mut self, decay_s: f32) {
        if self.ramping {
            self.current = self.target;
            self.ramping = false;
        }
        if !self.primed {
            self.decay_s = decay_s;
            self.current = self.design(decay_s);
            self.target = self.current;
            self.primed = true;
        } else if self.decay_s != decay_s {
            self.decay_s += self.decay_coeff * (decay_s - self.decay_s);
            if (decay_s - self.decay_s).abs() < DECAY_SETTLED {
                self.decay_s = decay_s;
            }
            self.target = self.design(self.decay_s);
            let per_sample = 1.0 / TICK as f32;
            for index in 0..LINES {
                self.step.gains[index] =
                    (self.target.gains[index] - self.current.gains[index]) * per_sample;
                self.step.damping[index] =
                    (self.target.damping[index] - self.current.damping[index]) * per_sample;
            }
            self.step.level = (self.target.level - self.current.level) * per_sample;
            self.ramping = true;
        }
    }

    /// The input after the pre-delay, which moves a step towards `target` (in samples): the
    /// read point never moves faster than `PRE_DELAY_SLEW` against the signal. At 0.0 the buffer
    /// is out of the way and the input goes through as it is
    fn pre_stage(&mut self, input: f32, target: f32) -> f32 {
        if self.pre_now != target {
            let gap = target - self.pre_now;
            self.pre_now = if gap.abs() <= PRE_DELAY_SLEW {
                target
            } else {
                self.pre_now + PRE_DELAY_SLEW.copysign(gap)
            };
        }
        if self.pre_now > 0.0 {
            self.pre_delayed(input)
        } else {
            input
        }
    }

    /// Writes a sample of the input to the pre-delay's buffer and returns what is `pre_now`
    /// samples old. Under one sample the read is a straight line between the newest sample and
    /// the one before, from there a cubic through four, so the delay moves smoothly through 1
    fn pre_delayed(&mut self, input: f32) -> f32 {
        let sample = audible(input);
        if sample == 0.0 {
            self.pre_quiet_run = self.pre_quiet_run.saturating_add(1);
        } else {
            self.pre_quiet_run = 0;
            self.pre_dirty = true;
        }
        let len = self.pre.len();
        self.pre[self.pre_write] = sample;
        self.pre_write = if self.pre_write + 1 == len { 0 } else { self.pre_write + 1 };

        let behind = |back: usize| self.pre[(self.pre_write + len - back) % len];
        if self.pre_now < 1.0 {
            let newest = behind(1);
            newest + self.pre_now * (behind(2) - newest)
        } else {
            // `read_cubic` counts from the place the next sample goes: its `whole` is one
            // more than the age of the sample it lands on
            let age = self.pre_now.min(PRE_DELAY_MAX_MS * 0.001 * self.sample_rate);
            let whole = age as usize;
            read_cubic(&self.pre, self.pre_write, whole + 1, age - whole as f32)
        }
    }

    /// Puts the tail's one-poles at the corners the smoothed Low cut and High cut say, when
    /// they have moved. An Off cut keeps its filter following the tail at the corner of its
    /// first turn, so it comes in from where it stands
    fn set_tone(&mut self) {
        let dials = [self.tail_low, self.tail_high];
        if dials == self.tone_dials {
            return;
        }
        self.tone_dials = dials;
        let low = tail_low_cut_hz(dials[0].max(MORE_OFF)).unwrap_or(TAIL_LOW_CUT_HZ[0]);
        let high = tail_high_cut_hz(dials[1].max(MORE_OFF)).unwrap_or(TAIL_HIGH_CUT_HZ[0]);
        for (lows, highs) in self.tail_lows.iter_mut().zip(self.tail_highs.iter_mut()) {
            lows.set(low, self.sample_rate);
            highs.set(high, self.sample_rate);
        }
    }

    /// The tail through its Low cut (the tail less its own low-pass) and High cut. With a cut
    /// Off that stage is skipped and the tail goes through as it is; the filters follow the
    /// tail either way
    fn toned(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut tail = [left, right];
        let low = (self.tail_low >= MORE_OFF).then(|| cut_amount(self.tail_low));
        let high = (self.tail_high >= MORE_OFF).then(|| cut_amount(self.tail_high));
        for (channel, sample) in tail.iter_mut().enumerate() {
            let lows = self.tail_lows[channel].process(*sample);
            if let Some(amount) = low {
                *sample -= amount * lows;
            }
            let highs = self.tail_highs[channel].process(*sample);
            if let Some(amount) = high {
                *sample += amount * (highs - *sample);
            }
        }
        (tail[0], tail[1])
    }

    /// Adds the tail to a block in place. The network is fed the average of the channels
    pub fn process(&mut self, settings: &ReverbSettings, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        let len = left.len().min(right.len());
        let decay_s = settings.decay_s.clamp(DECAY_MIN_S, DECAY_MAX_S);
        let mix = settings.mix.clamp(0.0, 1.0);
        let more = MoreDials {
            // In samples: 0.0 while it is Off
            pre_samples: pre_delay_ms(settings.pre_delay)
                .map_or(0.0, |ms| ms * 0.001 * self.sample_rate),
            low_cut: settings.tail_low_cut.clamp(0.0, 1.0),
            high_cut: settings.tail_high_cut.clamp(0.0, 1.0),
        };

        let mut start = 0;
        while start < len {
            if self.idle {
                // Nothing to add until the reverb is on and there is something to answer
                if !settings.on {
                    return;
                }
                let Some(first) = (start..len)
                    .find(|&index| (0.5 * (left[index] + right[index])).abs() >= SILENCE)
                else {
                    return;
                };
                // Nothing is heard yet, so there is nothing to smooth
                self.mix = mix;
                [self.tail_low, self.tail_high] = [more.low_cut, more.high_cut];
                self.set_tone();
                // The pre-delay starts where it is set, on a buffer that holds nothing
                self.pre_now = more.pre_samples;
                if self.pre_dirty {
                    self.pre.fill(0.0);
                    self.pre_dirty = false;
                }
                self.feed = 1.0;
                self.idle = false;
                start = first;
            }
            start = self.run(
                settings.on,
                decay_s,
                mix,
                more,
                &mut left[..len],
                &mut right[..len],
                start,
            );
        }
    }

    /// Processes from `start` to the end of the block or to where the reverb falls idle.
    /// Returns where it stopped
    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        on: bool,
        decay_s: f32,
        mix: f32,
        more: MoreDials,
        left: &mut [f32],
        right: &mut [f32],
        start: usize,
    ) -> usize {
        let feed_target = if on { 1.0 } else { 0.0 };

        for index in start..left.len() {
            if self.until_tick == 0 {
                self.tick(decay_s);
                self.set_tone();
                self.until_tick = TICK;
            }
            self.until_tick -= 1;
            if self.ramping {
                for line in 0..LINES {
                    self.current.gains[line] += self.step.gains[line];
                    self.current.damping[line] += self.step.damping[line];
                }
                self.current.level += self.step.level;
            }
            if self.feed != feed_target {
                self.feed =
                    (self.feed + self.feed_step.copysign(feed_target - self.feed)).clamp(0.0, 1.0);
            }
            if self.mix != mix {
                self.mix += self.dial_coeff * (mix - self.mix);
                if (mix - self.mix).abs() < DIAL_SETTLED {
                    self.mix = mix;
                }
            }

            if self.tail_low != more.low_cut {
                self.tail_low = follow(self.tail_low, more.low_cut, self.dial_coeff);
            }
            if self.tail_high != more.high_cut {
                self.tail_high = follow(self.tail_high, more.high_cut, self.dial_coeff);
            }

            let input = 0.5 * (left[index] + right[index]) * self.feed;
            let input = self.pre_stage(input, more.pre_samples);
            let pre_active = self.pre_now > 0.0;
            let mut diffused = self.low_cut.process(input as f64) as f32;
            for diffuser in &mut self.diffusers {
                diffused = diffuser.process(diffused);
            }

            // What comes out of the lines: the even ones stay put, the odd ones drift
            let mut reads = [0.0f32; LINES];
            for pair in 0..LINES / 2 {
                let still = &self.lines[2 * pair];
                reads[2 * pair] = still.buffer[still.write];

                let phase = self.mod_phase[pair] + self.mod_step[pair];
                self.mod_phase[pair] = if phase >= 1.0 { phase - 1.0 } else { phase };
                // A parabola per half turn, close to a sine and as smooth where it turns
                let turn = 2.0 * self.mod_phase[pair] - 1.0;
                let drift = 4.0 * turn * (1.0 - turn.abs());
                let moving = &self.lines[2 * pair + 1];
                let delay = moving.delay as f32 + self.mod_depth * drift;
                let whole = delay as usize;
                reads[2 * pair + 1] =
                    read_cubic(&moving.buffer, moving.write, whole, delay - whole as f32);
            }

            let (mut tail_left, mut tail_right) = (0.0, 0.0);
            let mut fed = [0.0f32; LINES];
            for line in 0..LINES {
                tail_left += LEFT_SIGNS[line] * reads[line];
                tail_right += RIGHT_SIGNS[line] * reads[line];
                let state = &mut self.damping_state[line];
                *state += self.current.damping[line] * (reads[line] - *state) + ANTI_DENORMAL;
                fed[line] = *state * self.current.gains[line];
            }
            mix_lines(&mut fed);

            let mut quiet = true;
            for line in 0..LINES {
                let sample = audible(fed[line] + INPUT_SIGNS[line] * diffused);
                quiet &= sample == 0.0;
                self.lines[line].push(sample);
            }

            (tail_left, tail_right) = self.toned(tail_left, tail_right);
            let level = self.mix * self.current.level;
            left[index] += soft_limit(level * tail_left);
            right[index] += soft_limit(level * tail_right);

            self.quiet_run = if quiet { self.quiet_run + 1 } else { 0 };
            // What is still on its way through the pre-delay is not heard yet: the reverb is
            // not idle until the buffer has held nothing for its whole length
            if self.quiet_run >= self.idle_after
                && (!pre_active || self.pre_quiet_run >= self.pre_len)
            {
                self.rest();
                return index + 1;
            }
        }
        left.len()
    }
}

impl EffectSettings for ReverbSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

/// The reverb as the chain plays it: one instance for the oversampled rate in front of the amp
/// (on one channel), one for the host's rate behind the cabinet
pub struct ReverbEffect {
    front: Reverb,
    back: Reverb,
}

#[cfg(test)]
impl ReverbEffect {
    /// Address and capacity of every buffer, for checking that nothing is allocated anew
    pub(crate) fn buffers(&self) -> Vec<(usize, usize)> {
        let mut layout = self.front.buffers();
        layout.extend(self.back.buffers());
        layout
    }
}

impl Effect for ReverbEffect {
    type Settings = ReverbSettings;

    fn new() -> Self {
        ReverbEffect { front: Reverb::new(), back: Reverb::new() }
    }

    fn set_sample_rate(&mut self, rates: Rates) {
        self.front.set_sample_rate(rates.oversampled);
        self.back.set_sample_rate(rates.host);
    }

    /// Nothing that is idle is cleared: that would only cost time
    fn set_up(&mut self, _zone: Zone, _rates: Rates) {
        if !self.front.is_idle() {
            self.front.reset();
        }
        if !self.back.is_idle() {
            self.back.reset();
        }
    }

    /// The chain's own way: the instance of the side the pedal is not on is put to rest, where
    /// it is not idle or is. The one it is on was put to rest when it was left
    fn set_up_home(&mut self, zone: Zone, _rates: Rates) {
        match zone {
            Zone::Front => self.back.reset(),
            Zone::Back => self.front.reset(),
        }
    }

    fn put_away(&mut self) {
        self.front.reset();
        self.back.reset();
    }

    /// Nothing that is idle is cleared: that would only cost time
    fn rest(&mut self) {
        if !self.front.is_idle() {
            self.front.reset();
        }
        if !self.back.is_idle() {
            self.back.reset();
        }
    }

    fn is_idle(&self) -> bool {
        self.front.is_idle() && self.back.is_idle()
    }

    fn has_tail(&self) -> bool {
        true
    }

    fn process_front(&mut self, settings: &ReverbSettings, block: &mut [f32]) {
        if settings.on || !self.front.is_idle() {
            mono_through_stereo(block, |l, r| self.front.process(settings, l, r));
        }
    }

    fn process_back(&mut self, settings: &ReverbSettings, left: &mut [f32], right: &mut [f32]) {
        self.back.process(settings, left, right);
    }
}

#[cfg(test)]
mod tests;
