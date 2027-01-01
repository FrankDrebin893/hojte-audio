//! Stereo reverb behind the delay: a tail that leaves the attack and the low notes of the guitar
//! alone, in one of three voicings (#731): Room, smooth and dark; Plate, bright and dense; Spring,
//! a short bounce that repeats with a drip on each pick

use crate::delay::{follow, read_cubic, soft_limit, SILENCE};
use crate::dsp::filters::{Biquad, BiquadCoeffs, OnePoleLp, ANTI_DENORMAL};
use crate::dsp::smoothing_coeff;
use crate::effect::{mono_through_stereo, Effect, EffectSettings, Rates};
use crate::order::Zone;
use nih_plug::prelude::Enum;
use std::f64::consts::TAU;

pub const DECAY_MIN_S: f32 = 0.3;
pub const DECAY_MAX_S: f32 = 6.0;

/// What the reverb sounds like (#731)
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReverbVoicing {
    /// The reverb as it always was
    #[default]
    #[id = "room"]
    #[name = "Room"]
    Room,
    /// Bright and dense: full almost at once, and the highs last longer
    #[id = "plate"]
    #[name = "Plate"]
    Plate,
    /// The reverb of a guitar amp: a short bounce that repeats, its highs arriving after its lows
    #[id = "spring"]
    #[name = "Spring"]
    Spring,
}

impl ReverbVoicing {
    pub const ALL: [ReverbVoicing; 3] =
        [ReverbVoicing::Room, ReverbVoicing::Plate, ReverbVoicing::Spring];

    fn tuning(self) -> &'static ReverbTuning {
        &REVERB_VOICINGS[self as usize]
    }
}

/// What sets a voicing apart. Everything the audio path does differently is a number here
#[derive(Clone, Copy, Debug)]
struct ReverbTuning {
    /// The delay lines. Unrelated lengths, made mutually prime in samples, so their echoes never
    /// line up. The shortest is the pre-delay: nothing of the tail is heard before it, which
    /// keeps the attack of the dry signal clear. The more delay there is in all, the more
    /// resonances the tail has and the closer together, which is what keeps it from ringing
    line_ms: &'static [f32],
    /// Allpasses in front of the lines: they smear a pick attack into a burst, so the lines are
    /// fed something dense and do not answer a palm mute with single echoes. In Room the longest
    /// rings for 0.15 s by itself, which is why they are no longer: a short decay stays short
    diffuser_ms: &'static [f32],
    /// How much an allpass smears
    diffuser_gain: f32,
    /// At `DAMPING_HZ` the tail lasts this share of the decay time, and less above
    damping_ratio: f64,
    /// What is done to the top of what goes into the lines, and so to the top of the tail
    top: Top,
    /// How the lines are heard behind the cabinet, on two channels
    back: Heard,
    /// How they are heard in front of the amp, where the two sides are averaged into one channel
    /// (`Reverb::on_one_channel`)
    front: Heard,
    /// The lines are springs: each repeats by itself, through the chirp (`Chirp`), and feeds no
    /// other. Else they mix into each other (`mix_lines`)
    springs: bool,
}

/// How the lines of a voicing are heard
#[derive(Clone, Copy, Debug)]
struct Heard {
    /// Which way round each line is heard on the left and on the right
    sides: [[f32; LINES]; 2],
    /// Level of the tail at mix 1.0, at a decay of `LEVEL_REFERENCE_S`
    wet_gain: f32,
}

/// The top of a voicing's tail
#[derive(Clone, Copy, Debug, PartialEq)]
enum Top {
    Flat,
    /// A shelf: from this frequency up, this many dB more
    Lift {
        hz: f32,
        db: f32,
    },
    /// A low-pass (12 dB an octave) at this frequency
    Cut {
        hz: f32,
    },
}

/// By `ReverbVoicing`. Room is the reverb that was before there were voicings, to the bit: do
/// not touch it
const REVERB_VOICINGS: [ReverbTuning; 3] = [
    ReverbTuning {
        line_ms: &[15.1, 27.7, 41.3, 56.9, 73.1, 91.9, 111.7, 133.3],
        diffuser_ms: &[1.3, 2.3, 3.7, 5.9, 8.3, 11.3],
        diffuser_gain: 0.6,
        damping_ratio: 0.5,
        top: Top::Flat,
        // About as loud as the playing itself
        back: Heard { sides: [LEFT_SIGNS, RIGHT_SIGNS], wet_gain: 0.19 },
        front: Heard { sides: [LEFT_SIGNS, RIGHT_SIGNS], wet_gain: 0.19 },
        springs: false,
    },
    ReverbTuning {
        line_ms: &[11.3, 17.9, 25.3, 33.1, 42.7, 53.9, 66.1, 79.3],
        diffuser_ms: &[1.1, 1.9, 2.9, 4.3, 6.1, 8.9],
        diffuser_gain: 0.7,
        damping_ratio: 0.8,
        top: Top::Lift { hz: 3500.0, db: 6.0 },
        back: Heard { sides: [LEFT_SIGNS, RIGHT_SIGNS], wet_gain: 0.157 },
        front: Heard { sides: [PLATE_FRONT; 2], wet_gain: 0.109 },
        springs: false,
    },
    ReverbTuning {
        // Of 400 sets of four, the one whose tail is the most evenly loud against Room's over three
        // recordings of playing and every decay: a spring rings at its own notes, and a phrase
        // that meets many of them comes out louder than one that misses them
        line_ms: &[29.21, 32.11, 34.47, 36.83],
        diffuser_ms: &[],
        diffuser_gain: 0.0,
        damping_ratio: 0.4,
        top: Top::Cut { hz: 3700.0 },
        back: Heard { sides: [SPRINGS_LEFT, SPRINGS_RIGHT], wet_gain: 0.254 },
        front: Heard { sides: [SPRINGS_FRONT; 2], wet_gain: 0.178 },
        springs: true,
    },
];

/// The most delay lines a voicing has
const LINES: usize = 8;
/// The most diffusers a voicing has
const DIFFUSERS: usize = 6;
/// The delay lines of a voicing of springs
const SPRINGS: usize = 4;

/// Stages of the chirp, one behind the other in every spring. They set how far apart the lows
/// and the highs of an echo arrive: about 0.2 ms a stage between 500 Hz and 3 kHz
const CHIRP_STAGES: usize = 24;
/// The stages hand over to each other so many times, a sample late each time
const CHIRP_HAND_OVERS: usize = CHIRP_STAGES - 1;
/// The frequency the chirp holds back the most: below it, the higher the later. It is what is
/// left of an echo last, the drip
const CHIRP_HZ: f32 = 3700.0;
/// How much more the chirp holds back `CHIRP_HZ` than the lows: (1 + gain)^2 / (1 - gain)^2 times
const CHIRP_GAIN: f32 = 0.6;

// Every second line of a voicing that is not springs is read at a place that drifts slowly back
// and forth by this much, each at its own rate. The resonances of the network move with it, so
// none stands out as a tone
const MOD_DEPTH_MS: f32 = 0.3;
const MOD_HZ: [f32; LINES / 2] = [0.37, 0.53, 0.71, 0.89];
const MOD_START: [f32; LINES / 2] = [0.0, 0.25, 0.5, 0.75];

// Only what is above this goes into the reverb: low notes stay tight
const LOW_CUT_HZ: f32 = 150.0;

// The decay time is the one at this frequency, in the middle of what a guitar has
const DECAY_HZ: f64 = 1000.0;
// The lows may last this much longer than that, and no more. With a short decay the
// low-pass below takes so much at `DECAY_HZ` that making up for all of it would leave the
// lows ringing on
const LOW_STRETCH: f64 = 1.12;
/// Where a voicing's `damping_ratio` holds
const DAMPING_HZ: f64 = 5000.0;

// Which way round the input goes into each line, and each line into the two outputs. The
// output patterns have nothing in common, so left and right are unrelated; neither is a
// pattern the mixing of the lines would gather into one line
const INPUT_SIGNS: [f32; LINES] = [1.0, 1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0];
const LEFT_SIGNS: [f32; LINES] = [1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, -1.0];
const RIGHT_SIGNS: [f32; LINES] = [1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0];
// Which way round each spring is heard on the two sides: all four on both, and half of them the
// other way round on the other side. Chosen with the lengths of the springs, for sides that are
// unrelated and as loud as each other
const SPRINGS_LEFT: [f32; LINES] = [1.0, 1.0, -1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
const SPRINGS_RIGHT: [f32; LINES] = [1.0, -1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0];
// In front of the amp the two sides become one, and half of the lines would cancel in it. There
// both sides are one of these, all the lines: of all ways round, the ones whose tail is the most
// evenly loud against Room's over three recordings, decays from 0.3 to 6 s and hosts at 44.1 and
// 48 kHz. Room keeps its own two, as it always was
const PLATE_FRONT: [f32; LINES] = [1.0, 1.0, 1.0, -1.0, 1.0, 1.0, 1.0, -1.0];
const SPRINGS_FRONT: [f32; LINES] = [1.0, -1.0, -1.0, 1.0, 0.0, 0.0, 0.0, 0.0];

// The decay at which `Heard::wet_gain` is the level of the tail. A longer tail holds more energy;
// turning it down by the fourth root of the decay takes back half of that (in dB), so the Decay
// dial is not a volume dial as well
const LEVEL_REFERENCE_S: f32 = 2.0;

// The decay is read once per this many samples and the gains move in straight lines between
const TICK: usize = 32;
const DECAY_SMOOTH_MS: f32 = 60.0;
// In seconds
const DECAY_SETTLED: f32 = 1e-3;
// How fast the mix follows its dial
const DIAL_SMOOTH_MS: f32 = 20.0;
const DIAL_SETTLED: f32 = 1e-5;
// Fade of the input to the network when the reverb is switched, and of the tail when its voicing is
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
    /// More side: what the reverb sounds like (#731)
    pub voicing: ReverbVoicing,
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
            voicing: ReverbVoicing::Room,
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
    voicing: ReverbVoicing,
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

// The buffers of the diffusers and lines are as long as the longest voicing needs. A voicing uses
// the first `len` samples of each, and the rest of them are zeros
struct Diffuser {
    buffer: Vec<f32>,
    len: usize,
    position: usize,
}

impl Diffuser {
    fn process(&mut self, input: f32, gain: f32) -> f32 {
        let delayed = self.buffer[self.position];
        let output = delayed - gain * input;
        self.buffer[self.position] = audible(input + gain * output);
        self.position = if self.position + 1 == self.len { 0 } else { self.position + 1 };
        output
    }
}

struct Line {
    buffer: Vec<f32>,
    len: usize,
    write: usize,
    // In samples. A line that stays put is exactly this long
    delay: usize,
}

impl Line {
    fn push(&mut self, sample: f32) {
        self.buffer[self.write] = sample;
        self.write = if self.write + 1 == self.len { 0 } else { self.write + 1 };
    }
}

/// One sample of every spring
type Coils = [f32; SPRINGS];

/// What makes a spring a spring: a chain of `CHIRP_STAGES` allpasses in every spring's loop, each
/// one stretched (its delay is `1 / (2 * CHIRP_HZ)`), so that the lows come through first and what
/// is near `CHIRP_HZ` last. An echo that has been round twice has been through it twice, and is
/// spread out twice as far.
///
/// The stages hand over to each other one sample late. That is `CHIRP_HAND_OVERS` samples of delay,
/// which the lines are shorter by, and lets all stages run at once instead of one after the other
struct Chirp {
    // What the stages keep, a row per sample and a place in it per stage
    rows: Vec<[Coils; CHIRP_STAGES]>,
    at: usize,
    // So many of the stages are one sample shorter than there are rows: the delay of a stage is no
    // whole number of samples, and on average they have it
    shorter: usize,
    // What each stage gives out, behind what goes into the first: one sample ago and now, the two
    // changing places every sample
    given: [[Coils; CHIRP_STAGES + 1]; 2],
    odd: bool,
}

impl Chirp {
    fn new() -> Self {
        Self {
            rows: Vec::new(),
            at: 0,
            shorter: 0,
            given: [[[0.0; SPRINGS]; CHIRP_STAGES + 1]; 2],
            odd: false,
        }
    }

    /// Allocates. Not for the audio thread
    fn set_sample_rate(&mut self, sample_rate: f32) {
        let delay = sample_rate / (2.0 * CHIRP_HZ);
        let rows = delay.ceil() as usize;
        self.shorter = ((rows as f32 - delay) * CHIRP_STAGES as f32).round() as usize;
        self.rows = vec![[[0.0; SPRINGS]; CHIRP_STAGES]; rows];
        self.clear();
    }

    fn clear(&mut self) {
        self.rows.fill([[0.0; SPRINGS]; CHIRP_STAGES]);
        self.at = 0;
        self.given = [[[0.0; SPRINGS]; CHIRP_STAGES + 1]; 2];
        self.odd = false;
    }

    /// How long it holds a frequency back, in samples, the handing over included
    fn delay_at(&self, freq_hz: f64, sample_rate: f32) -> f64 {
        let gain = CHIRP_GAIN as f64;
        let stage = |rows: f64| {
            let turn = TAU * freq_hz / sample_rate as f64 * rows;
            rows * (1.0 - gain * gain) / (1.0 + gain * gain + 2.0 * gain * turn.cos())
        };
        let rows = self.rows.len() as f64;
        let shorter = self.shorter as f64;
        CHIRP_HAND_OVERS as f64
            + shorter * stage(rows - 1.0)
            + (CHIRP_STAGES as f64 - shorter) * stage(rows)
    }

    /// One sample of every spring. Gives what comes out, and whether nothing but zeros was kept
    #[inline]
    fn process(&mut self, input: Coils) -> (Coils, bool) {
        let next = if self.at + 1 == self.rows.len() { 0 } else { self.at + 1 };
        // A stage's input is what the one before it gave out a sample ago
        let [even, odd] = &mut self.given;
        let (given, handed) = if self.odd { (odd, even) } else { (even, odd) };
        handed[0] = input;

        // What a stage kept a whole delay ago is in the row that is written now, and for the
        // shorter stages, which have kept it one sample less, in the next
        let mut bits = 0u32;
        let mut pass = |given: &[f32; SPRINGS], kept: Coils, handed: &mut Coils| -> Coils {
            let mut new = [0.0; SPRINGS];
            for spring in 0..SPRINGS {
                new[spring] = audible(given[spring] - CHIRP_GAIN * kept[spring]);
                bits |= new[spring].to_bits();
                handed[spring] = kept[spring] + CHIRP_GAIN * new[spring];
            }
            new
        };
        for stage in 0..self.shorter {
            let kept = self.rows[next][stage];
            self.rows[self.at][stage] = pass(&handed[stage], kept, &mut given[stage + 1]);
        }
        for stage in self.shorter..CHIRP_STAGES {
            let kept = self.rows[self.at][stage];
            self.rows[self.at][stage] = pass(&handed[stage], kept, &mut given[stage + 1]);
        }
        self.at = next;
        self.odd = !self.odd;
        (given[CHIRP_STAGES], bits << 1 == 0)
    }
}

/// What a voicing needs at a sample rate, worked out off the audio thread
#[derive(Clone, Copy)]
struct Setup {
    diffuser_len: [usize; DIFFUSERS],
    line_delay: [usize; LINES],
    line_len: [usize; LINES],
    top: Option<BiquadCoeffs>,
    // The longest buffer: after this many zeros in a row the diffusers and lines hold nothing else
    idle_after: usize,
}

impl Setup {
    const NONE: Setup = Setup {
        diffuser_len: [0; DIFFUSERS],
        line_delay: [0; LINES],
        line_len: [0; LINES],
        top: None,
        idle_after: 0,
    };

    fn of(tuning: &ReverbTuning, sample_rate: f32) -> Setup {
        let samples = |time_ms: f32| (time_ms * 0.001 * sample_rate).round() as usize;
        let mut setup = Setup::NONE;
        let mut taken = Vec::new();
        for (len, &time_ms) in setup.diffuser_len.iter_mut().zip(tuning.diffuser_ms) {
            *len = prime_to(samples(time_ms), &taken);
            taken.push(*len);
        }
        // A moving line needs room for its drift and for the interpolation
        let drift = (MOD_DEPTH_MS * 0.001 * sample_rate).ceil() as usize + 4;
        for (index, &time_ms) in tuning.line_ms.iter().enumerate() {
            let (handed_over, room) = match (tuning.springs, index % 2) {
                (true, _) => (CHIRP_HAND_OVERS, 0),
                (false, 1) => (0, drift),
                (false, _) => (0, 0),
            };
            let delay = prime_to(samples(time_ms) - handed_over, &taken);
            taken.push(delay);
            setup.line_delay[index] = delay;
            setup.line_len[index] = delay + room;
        }
        let q = std::f32::consts::FRAC_1_SQRT_2;
        setup.top = match tuning.top {
            Top::Flat => None,
            Top::Lift { hz, db } => Some(BiquadCoeffs::high_shelf(hz, q, db, sample_rate)),
            Top::Cut { hz } => Some(BiquadCoeffs::lowpass(hz, q, sample_rate)),
        };
        // The diffusers are shorter than the lines, and go quiet before them
        setup.idle_after = setup.line_len.into_iter().max().unwrap_or(0);
        setup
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

/// A feedback delay network of eight lines behind six diffusers (Room, Plate), or four springs
/// (Spring). The input is the average of the channels; left and right of the tail are unrelated
pub struct Reverb {
    sample_rate: f32,
    // The voicing that plays, and what each needs at this sample rate
    voicing: ReverbVoicing,
    setups: [Setup; REVERB_VOICINGS.len()],
    // Level of the tail: 1.0, but for the fade to another voicing
    fade: f32,
    // The two sides are averaged into one channel behind this, as in front of the amp
    one_channel: bool,

    low_cut: Biquad,
    // The voicing's `Top`
    top: Biquad,
    diffusers: [Diffuser; DIFFUSERS],
    lines: [Line; LINES],
    chirp: Chirp,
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
    // Everything is zeros and at rest
    idle: bool,
}

impl Reverb {
    pub fn new() -> Self {
        let mut reverb = Self {
            sample_rate: 44100.0,
            voicing: ReverbVoicing::Room,
            setups: [Setup::NONE; REVERB_VOICINGS.len()],
            fade: 1.0,
            one_channel: false,
            low_cut: Biquad::new(),
            top: Biquad::new(),
            diffusers: std::array::from_fn(|_| Diffuser {
                buffer: Vec::new(),
                len: 0,
                position: 0,
            }),
            lines: std::array::from_fn(|_| Line { buffer: Vec::new(), len: 0, write: 0, delay: 0 }),
            chirp: Chirp::new(),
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
            idle: true,
        };
        reverb.set_sample_rate(44100.0);
        reverb
    }

    /// A reverb for where its two sides are averaged into one channel (`mono_through_stereo`), in
    /// front of the amp: as loud in every voicing there as `new` is on two
    fn on_one_channel() -> Self {
        Self { one_channel: true, ..Self::new() }
    }

    /// Allocates the delay lines. Not for the audio thread
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.setups = std::array::from_fn(|index| Setup::of(&REVERB_VOICINGS[index], sample_rate));
        // Every buffer as long as the voicing that needs the most of it
        let longest =
            |len: &dyn Fn(&Setup) -> usize| self.setups.iter().map(len).max().unwrap_or(0);
        for (index, diffuser) in self.diffusers.iter_mut().enumerate() {
            diffuser.buffer = vec![0.0; longest(&|setup| setup.diffuser_len[index])];
        }
        for (index, line) in self.lines.iter_mut().enumerate() {
            line.buffer = vec![0.0; longest(&|setup| setup.line_len[index])];
            // Written to once here, so the memory is there before the audio thread needs it
            line.buffer.fill(1.0);
            std::hint::black_box(&mut line.buffer[..]);
            line.buffer.fill(0.0);
        }
        self.chirp.set_sample_rate(sample_rate);
        self.mod_depth = MOD_DEPTH_MS * 0.001 * sample_rate;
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
        self.take_voicing(self.voicing);
        self.reset();
    }

    /// Sets the network up for a voicing. Only for when the buffers hold nothing but zeros, since
    /// each voicing uses its own share of them. Does not allocate
    fn take_voicing(&mut self, voicing: ReverbVoicing) {
        self.voicing = voicing;
        let setup = &self.setups[voicing as usize];
        for (diffuser, &len) in self.diffusers.iter_mut().zip(&setup.diffuser_len) {
            diffuser.len = len;
            diffuser.position = 0;
        }
        for (index, line) in self.lines.iter_mut().enumerate() {
            line.delay = setup.line_delay[index];
            line.len = setup.line_len[index];
            line.write = 0;
        }
        self.top.set(setup.top.unwrap_or(BiquadCoeffs::IDENTITY));
        // The next tick works the gains out anew
        self.primed = false;
        self.ramping = false;
        self.until_tick = 0;
    }

    /// Where the fade to another voicing ends: the tail has been turned down to nothing and is
    /// dropped, what waits in the pre-delay with it, and the new voicing builds from silence,
    /// the input fading in
    fn change_voicing(&mut self, voicing: ReverbVoicing) {
        self.clear();
        self.settle();
        self.take_voicing(voicing);
        self.feed = 0.0;
        self.fade = 1.0;
    }

    /// Drops the tail. Does not allocate
    pub fn reset(&mut self) {
        self.clear();
        self.pre_now = 0.0;
        self.rest();
    }

    /// Fills the buffers with zeros, as much of them as the voicing uses
    fn clear(&mut self) {
        for diffuser in &mut self.diffusers {
            diffuser.buffer[..diffuser.len].fill(0.0);
            diffuser.position = 0;
        }
        for line in &mut self.lines {
            line.buffer[..line.len].fill(0.0);
            line.write = 0;
        }
        if self.voicing.tuning().springs {
            self.chirp.clear();
        }
        self.pre.fill(0.0);
        self.pre_write = 0;
        self.pre_dirty = false;
    }

    /// For when the buffers hold nothing but zeros
    fn rest(&mut self) {
        self.settle();
        self.fade = 1.0;
        self.idle = true;
    }

    /// Puts everything but the buffers where it starts from
    fn settle(&mut self) {
        self.low_cut.reset();
        self.top.reset();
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
            .chain([(self.chirp.rows.as_ptr() as usize, self.chirp.rows.capacity())])
            .collect()
    }

    /// How the voicing's lines are heard where the reverb stands
    fn heard(&self) -> &'static Heard {
        let tuning = self.voicing.tuning();
        if self.one_channel {
            &tuning.front
        } else {
            &tuning.back
        }
    }

    /// Gains, damping and level for a decay time
    fn design(&self, decay_s: f32) -> Loop {
        let mut design = Loop::REST;
        let tuning = self.voicing.tuning();
        // Lines that mix into each other are scaled for it, springs are not; a pass through a
        // spring is the line and the chirp
        let (share, chirp) = if tuning.springs {
            (1.0, self.chirp.delay_at(DECAY_HZ, self.sample_rate))
        } else {
            ((LINES as f64).sqrt(), 0.0)
        };
        let cosine =
            (TAU * DAMPING_HZ.min(0.45 * self.sample_rate as f64) / self.sample_rate as f64).cos();
        let decay_cosine = (TAU * DECAY_HZ / self.sample_rate as f64).cos();
        for (index, line) in self.lines[..tuning.line_ms.len()].iter().enumerate() {
            let pass_s = (line.delay as f64 + chirp) / self.sample_rate as f64;
            // What a pass leaves at `DECAY_HZ`, where the decay time is the setting
            let wanted = 10.0f64.powf(-3.0 * pass_s / decay_s as f64);
            // A one-pole low-pass makes the highs die faster: its pole is where its gain at
            // `DAMPING_HZ` is `high`. It takes a little away at `DECAY_HZ` as well, which the
            // gain of the line gives back, as far as the lows can take it; a few rounds
            // settle the two
            let most = wanted.powf(1.0 / LOW_STRETCH);
            let (mut gain, mut pole) = (wanted, 0.0);
            for _ in 0..4 {
                let high = (wanted.powf(1.0 / tuning.damping_ratio) / gain).min(1.0 - 1e-9);
                let (lost, lost_at_cosine) = (1.0 - high * high, 1.0 - high * high * cosine);
                pole = (lost_at_cosine
                    - (lost_at_cosine * lost_at_cosine - lost * lost).max(0.0).sqrt())
                    / lost;
                let at_decay_hz =
                    (1.0 - pole) / (1.0 - 2.0 * pole * decay_cosine + pole * pole).sqrt();
                gain = (wanted / at_decay_hz).min(most);
            }
            design.gains[index] = (gain / share) as f32;
            design.damping[index] = (1.0 - pole) as f32;
        }
        design.level = self.heard().wet_gain * (LEVEL_REFERENCE_S / decay_s).powf(0.25);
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

    /// One sample of Room or Plate: diffusers and lines that mix into each other. Gives the tail,
    /// left and right, and whether only zeros went into the lines
    #[inline]
    fn network(&mut self, input: f64) -> (f32, f32, bool) {
        let tuning = self.voicing.tuning();
        let mut diffused = match tuning.top {
            Top::Flat => input as f32,
            _ => self.top.process(input) as f32,
        };
        for diffuser in &mut self.diffusers {
            diffused = diffuser.process(diffused, tuning.diffuser_gain);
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
                read_cubic(&moving.buffer[..moving.len], moving.write, whole, delay - whole as f32);
        }

        let (mut tail_left, mut tail_right) = (0.0, 0.0);
        let mut fed = [0.0f32; LINES];
        let [to_left, to_right] = &self.heard().sides;
        for line in 0..LINES {
            tail_left += to_left[line] * reads[line];
            tail_right += to_right[line] * reads[line];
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
        (tail_left, tail_right, quiet)
    }

    /// One sample of Spring: four lines that each repeat by themselves, through the chirp, which
    /// is heard too. Gives what `network` gives
    #[inline]
    fn springs(&mut self, input: f64) -> (f32, f32, bool) {
        let input = self.top.process(input) as f32;
        let reads = std::array::from_fn(|spring| {
            let line = &self.lines[spring];
            line.buffer[line.write]
        });
        let (echoes, mut quiet) = self.chirp.process(reads);

        let [to_left, to_right] = &self.heard().sides;
        let (mut tail_left, mut tail_right) = (0.0, 0.0);
        for (spring, echo) in echoes.into_iter().enumerate() {
            tail_left += to_left[spring] * echo;
            tail_right += to_right[spring] * echo;
            let state = &mut self.damping_state[spring];
            *state += self.current.damping[spring] * (echo - *state) + ANTI_DENORMAL;
            let sample = audible(*state * self.current.gains[spring] + input);
            quiet &= sample == 0.0;
            self.lines[spring].push(sample);
        }
        (tail_left, tail_right, quiet)
    }

    /// Adds the tail to a block in place. The network is fed the average of the channels
    pub fn process(&mut self, settings: &ReverbSettings, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        let len = left.len().min(right.len());
        let decay_s = settings.decay_s.clamp(DECAY_MIN_S, DECAY_MAX_S);
        let mix = settings.mix.clamp(0.0, 1.0);
        let more = MoreDials {
            voicing: settings.voicing,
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
                // Nothing is heard yet, so there is nothing to smooth or to fade
                if self.voicing != settings.voicing {
                    self.take_voicing(settings.voicing);
                }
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
            // Another voicing: the tail fades out, and the new one starts from silence. Back to
            // the one that plays before it is gone, and it fades in again
            if self.voicing != more.voicing {
                self.fade -= self.feed_step;
                if self.fade <= 0.0 {
                    self.change_voicing(more.voicing);
                }
            } else if self.fade < 1.0 {
                self.fade = (self.fade + self.feed_step).min(1.0);
            }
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
            let input = self.low_cut.process(input as f64);
            let (tail_left, tail_right, quiet) = if self.voicing.tuning().springs {
                self.springs(input)
            } else {
                self.network(input)
            };

            let (tail_left, tail_right) = self.toned(tail_left, tail_right);
            let level = self.mix * self.current.level * self.fade;
            left[index] += soft_limit(level * tail_left);
            right[index] += soft_limit(level * tail_right);

            self.quiet_run = if quiet { self.quiet_run + 1 } else { 0 };
            // What is still on its way through the pre-delay is not heard yet: the reverb is
            // not idle until the buffer has held nothing for its whole length
            if self.quiet_run >= self.setups[self.voicing as usize].idle_after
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
        ReverbEffect { front: Reverb::on_one_channel(), back: Reverb::new() }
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
