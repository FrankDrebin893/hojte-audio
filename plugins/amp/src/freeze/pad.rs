//! Plays a chord that was read (`chord.rs`) on and on: a sine for every tone of it, which starts
//! where the string's own tone is and from there keeps its level. Nothing is repeated, so there is
//! no loop to hear. Standing still it would sound like an organ: with Motion every tone drifts a
//! little in level, in pitch and between the two sides, each in a time of its own.

use super::chord::{ear, Chord, TONES};
use std::f32::consts::{PI, TAU};

/// The sines are worked out this many at a time
pub const LANES: usize = 8;
const GROUPS: usize = TONES / LANES;
const _: () = assert!(TONES.is_multiple_of(LANES));

/// The most samples that are asked for at once
pub const MOST: usize = crate::effect::OVERSAMPLED_CHUNK;

/// How far the tones drift with Motion at 10: in level (a share of it), in pitch (cents) and
/// between the left and the right channel (radians each way). Halfway is a quarter of it
const DRIFT_LEVEL: f32 = 0.55;
const DRIFT_CENTS: f32 = 11.0;
const DRIFT_SIDES: f32 = 1.9;

/// The times the drifts take for one turn, in seconds: each tone has its own between these
const DRIFT_S: [f32; 2] = [3.0, 14.0];

/// Where Tone stands between the caught sound and its dark and bright ends: the corner of a low
/// cut of two poles from 5 to 10, and of a high cut of two poles from 5 to 0, in Hz
const LOW_CUT_HZ: [f32; 2] = [20.0, 700.0];
const HIGH_CUT_HZ: [f32; 2] = [14_000.0, 320.0];

/// A chord that is in the way is gone in this time
const CUT_MS: f32 = 20.0;

/// What Tone takes away is made up for in level, so that the chord stays as loud, by this at most
const MOST_MAKEUP: f32 = 5.0;

/// How the dials shape the chord: Tone and Motion, 0.0 to 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub tone: f32,
    pub motion: f32,
}

/// The sines of one channel: where each is in the plane, and what takes it a sample on, which is a
/// turn and a little growth
struct Sines {
    re: [[f32; LANES]; GROUPS],
    im: [[f32; LANES]; GROUPS],
    step_re: [[f32; LANES]; GROUPS],
    step_im: [[f32; LANES]; GROUPS],
}

impl Sines {
    const fn new() -> Self {
        let rows = [[0.0; LANES]; GROUPS];
        Self { re: rows, im: rows, step_re: rows, step_im: rows }
    }

    /// Adds `groups` groups of sines up into `sums`, a sum a lane
    fn add_to(&mut self, groups: usize, sums: &mut [[f32; LANES]]) {
        for group in 0..groups {
            let (mut re, mut im) = (self.re[group], self.im[group]);
            let (step_re, step_im) = (self.step_re[group], self.step_im[group]);
            for sum in sums.iter_mut() {
                for lane in 0..LANES {
                    sum[lane] += re[lane];
                    let on = re[lane] * step_re[lane] - im[lane] * step_im[lane];
                    im[lane] = re[lane] * step_im[lane] + im[lane] * step_re[lane];
                    re[lane] = on;
                }
            }
            (self.re[group], self.im[group]) = (re, im);
        }
    }
}

/// How a tone drifts: three slow turns (level, pitch, sides), 0.0 to 1.0, and how far each goes a
/// second. Negative ones turn backwards
#[derive(Clone, Copy, Default)]
struct Drift {
    turn: [f32; 3],
    per_s: [f32; 3],
}

/// How a chord comes and goes
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fade {
    Silent,
    /// How far it has come, 0.0 to 1.0
    Rising(f32),
    /// The gain it falls from, and how far it has come
    Falling(f32, f32),
    /// The same, out of the way of another: in `CUT_MS`, whatever the dial says
    Cut(f32, f32),
}

/// A held chord
pub struct Pad {
    chord: Chord,
    drifts: [Drift; TONES],
    sines: [Sines; 2],
    fade: Fade,
    // Where the sides were at the last `steer`, in radians
    apart: [f32; TONES],
    // What makes the chord as loud as it was asked to be
    gain: f32,
    sample_rate: f32,
}

impl Pad {
    pub fn new() -> Self {
        Self {
            chord: Chord::new(),
            drifts: [Drift::default(); TONES],
            sines: [Sines::new(), Sines::new()],
            fade: Fade::Silent,
            apart: [0.0; TONES],
            gain: 1.0,
            sample_rate: 48_000.0,
        }
    }

    /// Silent, at the rate it is to play at
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.fade = Fade::Silent;
    }

    pub fn is_silent(&self) -> bool {
        self.fade == Fade::Silent
    }

    pub fn is_falling(&self) -> bool {
        matches!(self.fade, Fade::Falling(..) | Fade::Cut(..))
    }

    /// How loud it is of what it can be
    pub fn share(&self) -> f32 {
        match self.fade {
            Fade::Silent => 0.0,
            Fade::Rising(at) => rise(at),
            Fade::Falling(from, at) | Fade::Cut(from, at) => fall(from, at),
        }
    }

    /// Takes a chord and begins to rise with it, from silence, `gain` times as loud as it was
    /// read. `steer` has to follow
    pub fn start(&mut self, chord: &Chord, gain: f32) {
        self.chord.clone_from(chord);
        self.gain = gain;
        self.fade = Fade::Rising(0.0);
        self.apart = [0.0; TONES];
        // The same numbers for every chord: what is played twice sounds the same twice
        let mut seed = 0x02f6_e2b1_u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        for drift in &mut self.drifts {
            // From the middle, one way or the other, so the chord starts as it was
            drift.turn = [0.0; 3];
            drift.per_s = std::array::from_fn(|_| {
                let way = if random() < 0.5 { -1.0 } else { 1.0 };
                way / (DRIFT_S[0] + random() * (DRIFT_S[1] - DRIFT_S[0]))
            });
        }
        for channel in 0..2 {
            let sines = &mut self.sines[channel];
            for index in 0..TONES {
                let (group, lane) = (index / LANES, index % LANES);
                let tone = &self.chord.tones[index];
                let level = if index < self.chord.count { tone.level[channel] } else { 0.0 };
                let (sin, cos) = tone.phase[channel].sin_cos();
                sines.re[group][lane] = level * cos;
                sines.im[group][lane] = level * sin;
                sines.step_re[group][lane] = 0.0;
                sines.step_im[group][lane] = 0.0;
            }
        }
    }

    /// Begins to fall from where it is
    pub fn let_go(&mut self) {
        if !self.is_falling() && !self.is_silent() {
            self.fade = Fade::Falling(self.share(), 0.0);
        }
    }

    /// Falls out of the way of another chord
    pub fn cut(&mut self) {
        if !matches!(self.fade, Fade::Silent | Fade::Cut(..)) {
            self.fade = Fade::Cut(self.share(), 0.0);
        }
    }

    /// Sets every tone on its way to where it is to be `steps` samples from here, which has to be
    /// where the next call comes
    pub fn steer(&mut self, shape: Shape, channels: usize, steps: usize) {
        let drift =
            0.25 * (shape.motion * 2.0).min(1.0) + 0.75 * (shape.motion * 2.0 - 1.0).max(0.0);
        let sides = if channels == 2 { drift * DRIFT_SIDES } else { 0.0 };
        let seconds = steps as f32 / self.sample_rate;
        let gains = self.tone_gains(shape.tone);
        let count = self.chord.count;
        for index in 0..count {
            let (group, lane) = (index / LANES, index % LANES);
            let tone = &self.chord.tones[index];
            let turns = &mut self.drifts[index];
            let [level, pitch, side] = std::array::from_fn(|way| {
                turns.turn[way] = (turns.turn[way] + turns.per_s[way] * seconds).rem_euclid(1.0);
                (TAU * turns.turn[way]).sin()
            });
            let level = gains[index] * (1.0 + drift * DRIFT_LEVEL * level);
            // A cent is a ratio of 1.00058
            let hz = tone.hz * (1.0 + 0.000_578 * drift * DRIFT_CENTS * pitch);
            let angle = TAU * hz / self.sample_rate;
            let apart = sides * side;
            let parting = 0.5 * (apart - self.apart[index]) / steps as f32;
            self.apart[index] = apart;
            for channel in 0..channels {
                let sines = &mut self.sines[channel];
                let (re, im) = (sines.re[group][lane], sines.im[group][lane]);
                let now = re.hypot(im);
                let wanted = tone.level[channel] * level;
                // What grows `now` to `wanted` in `steps` steps. One that has no level has none
                let growth =
                    if now > 1e-12 { ((wanted / now).ln() / steps as f32).exp() } else { 0.0 };
                let angle = if channel == 0 { angle + parting } else { angle - parting };
                let (sin, cos) = angle.sin_cos();
                sines.step_re[group][lane] = growth * cos;
                sines.step_im[group][lane] = growth * sin;
            }
        }
    }

    /// The gain of each tone with Tone at `tone`, which leaves the chord as loud as it is at 5
    fn tone_gains(&self, tone: f32) -> [f32; TONES] {
        let bright = (2.0 * tone - 1.0).max(0.0);
        let dark = (1.0 - 2.0 * tone).max(0.0);
        let low_cut = LOW_CUT_HZ[0] * (LOW_CUT_HZ[1] / LOW_CUT_HZ[0]).powf(bright);
        let high_cut = HIGH_CUT_HZ[0] * (HIGH_CUT_HZ[1] / HIGH_CUT_HZ[0]).powf(dark);
        let mut gains = [0.0; TONES];
        let (mut whole, mut left) = (0.0f32, 0.0f32);
        for (gain, tone) in gains.iter_mut().zip(&self.chord.tones[..self.chord.count]) {
            let squared =
                1.0 / ((1.0 + (low_cut / tone.hz).powi(4)) * (1.0 + (tone.hz / high_cut).powi(4)));
            let heard = (tone.level[0].powi(2) + tone.level[1].powi(2)) * ear(tone.hz);
            whole += heard;
            left += heard * squared;
            *gain = squared.sqrt();
        }
        let makeup = (whole / left.max(1e-20)).sqrt().min(MOST_MAKEUP);
        gains.map(|gain| gain * makeup)
    }

    /// Adds the next samples of the chord to `left` and, behind the cabinet, `right`. One that
    /// rises or falls goes on by `fade_step` a sample
    pub fn add_to(&mut self, fade_step: f32, left: &mut [f32], right: Option<&mut [f32]>) {
        if self.is_silent() {
            return;
        }
        let len = left.len();
        let cut_step = 1.0 / (CUT_MS * 0.001 * self.sample_rate);
        let mut shares = [0.0f32; MOST];
        for share in &mut shares[..len] {
            self.fade = match self.fade {
                Fade::Rising(at) => Fade::Rising((at + fade_step).min(1.0)),
                Fade::Falling(from, at) if at + fade_step < 1.0 => {
                    Fade::Falling(from, at + fade_step)
                }
                Fade::Cut(from, at) if at + cut_step < 1.0 => Fade::Cut(from, at + cut_step),
                _ => Fade::Silent,
            };
            *share = self.gain * self.share();
        }
        let groups = self.chord.count.div_ceil(LANES);
        for (channel, block) in [Some(left), right].into_iter().flatten().enumerate() {
            let mut sums = [[0.0f32; LANES]; MOST];
            self.sines[channel].add_to(groups, &mut sums[..len]);
            for ((sample, sum), share) in block.iter_mut().zip(&sums).zip(&shares) {
                *sample += share * sum.iter().sum::<f32>();
            }
        }
    }
}

/// The gain of a chord that has come `at` (0.0 to 1.0) of its way up: fast at first
fn rise(at: f32) -> f32 {
    if at < 1.0 {
        (0.5 * PI * set_off(at)).sin()
    } else {
        1.0
    }
}

/// And of one that has come `at` of its way down `from` a gain: slow at the end, where it is heard
fn fall(from: f32, at: f32) -> f32 {
    from * (1.0 - set_off(at)).powi(2)
}

/// `at` from 0.0 to 1.0, but without the corner at the start, which in a fade of 20 ms is a
/// faint tick
fn set_off(at: f32) -> f32 {
    1.1 * at * at / (0.1 + at)
}
