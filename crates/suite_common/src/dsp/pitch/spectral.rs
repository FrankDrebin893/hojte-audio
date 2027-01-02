//! The shifter's engine: one channel, at a rate of 44.1 to 48 kHz.
//!
//! Every `hop` samples the last `FRAME` samples are taken as a spectrum, the spectrum is moved,
//! and the newest `chunk` samples of the result are overlap-added to the output. The window on
//! the input is long and lopsided: it rises over most of the frame and falls over the last half
//! chunk, so the spectrum has the resolution of a long frame while the output only waits for
//! the chunk. That is the latency: one chunk.
//!
//! Moving the spectrum has two parts, and their sum is the whole frame:
//!
//! 1. The steady partials. A second, symmetric window over the same samples gives a spectrum
//!    in which the partials of a chord stand apart; its peaks, with the frequency read from
//!    their phase, are the tracks. Each track is fitted to the lopsided frame as a sinusoid
//!    (its lobe is known: the transform of the window), taken out, and put back at its shifted
//!    frequency. The lopsided window has wide skirts, and this is what keeps a partial's skirt
//!    from being moved with its neighbour
//! 2. What is left (attacks, noise, partials the tracker has not caught yet or that bend). It
//!    is cut into regions around its peaks and each region is moved as it is, by what its own
//!    frequency or its track says
//!
//! Both parts keep the guitar's tone where it is: the pickup's treble, the body, and the peaks
//! and dips that come of where the string is picked and where the pickup sits. On one string
//! those are the same in Hz whatever fret is played, so what is moved from one frequency to
//! another is scaled by the tone there over the tone here, and the frame keeps its power.
//!
//! - The steady partials are scaled by the tone as the partials themselves show it, overtone by
//!   overtone (`tone`). The dips of a low string are 600 Hz apart: a tone smoothed over most of an
//!   octave does not see them, and a shifted note then sounds as if it was picked and heard at
//!   another place on the string, nearer the neck (bassy, dull) going down and nearer the
//!   bridge (thin) going up
//! - What is left has no partials to read. It is scaled by the frame's envelope, its power
//!   smoothed over 30 % of the frequency to either side, and at the low end, which that is too
//!   wide to see, by a curve (`low_end`)
//! - Against real notes that still leaves too much bass in the body of what goes down and too
//!   little in what goes up. A tilt of the partials' low end makes up for most of it (`tilt`)
//! - The tone of a real note changes as it rings, and not in the same way at every fret. What was
//!   just picked and what has rung for a while are scaled for that, each bin by its age (`age`)
//!
//! The gains are held over a few hundred ms. Partials that lie close beat, a chord is full of
//! them, and a gain that followed them would make the whole chord waver with them.
//!
//! A frame is longer than a muted note's end, so the engine lets a stopped note ring on for a
//! while. The output is therefore held to the level of what was played at that moment (`guard`).
//!
//! Each track and each region carries a rotation that runs on from frame to frame, so a
//! partial leaves one chunk in the phase the next one takes it up in. A track that does not
//! fit the frame is left to the second part, which moves it by the same amount and rotation,
//! so the two parts agree where they meet.
//!
//! At a pick the rotations start over. All overtones of a string leave the pick in step, which is
//! what makes it a click and the note's waves pulses. With the rotations they happen to have they
//! would come out scattered over the chunk, and the note would start softly: in 4 ms at the
//! default latency and 8 ms at the longest, where a real one takes 1 to 3. So for as long as a
//! pick (`pick`) is in the chunk, whatever it started is rotated by what its shift makes of the
//! time since the pick: nothing at the pick itself. A string that was ringing already, which has
//! no more in it after the pick than before, keeps its rotation (`find_risen`).
//!
//! Nothing here allocates after `Engine::new`.

use super::age::Age;
use super::pick::PickFinder;
use super::tone::Tone;
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

/// Samples in a frame. At 48 kHz its bins are 11.7 Hz apart, which tells the partials of a
/// chord on the low strings apart (41 Hz between a low E and the B above it)
pub const FRAME: usize = 4096;
const BINS: usize = FRAME / 2 + 1;

/// The chunk lengths there are windows for: the latency of the engine, in samples
pub const CHUNKS: [usize; 4] = [256, 512, 1024, 2048];

/// Shortest hop between frames, which bounds the work: 375 frames a second at 48 kHz
pub const LEAST_HOP: usize = 128;

/// The tracker looks every this many samples
const TRACK_HOP: usize = 512;

/// A sinusoid's lobe is taken out and put back this many bins to either side of it
const LOBE: usize = 32;

/// Points of the lobe table per bin
const LOBE_STEPS: usize = 32;
const LOBE_TABLE: usize = 2 * LOBE * LOBE_STEPS + 1;

/// Most partials followed at once. A six-string chord has about 150 below 6 kHz
pub const MAX_TRACKS: usize = 256;

/// A tracker peak counts when its frequency lies this close to its bin, in bins
const TRACK_NEAR_BIN: f32 = 0.6;

/// A tracker peak has to be this much of the largest one (-70 dB), and this large (-88 dBFS)
const TRACK_FLOOR: f32 = 0.000_316;
const TRACK_LEAST: f32 = 0.000_01 * FRAME as f32;

/// A track is the same partial as before when it has moved less than this, in bins
const TRACK_SAME: f32 = 0.5;

/// A region goes with a track when its own frequency lies this close to the track's, in bins
const REGION_NEAR_TRACK: f32 = 1.5;

/// A region's own frequency is believed up to this far from its peak, in bins
const REGION_REACH: f32 = 8.0;

/// Rounds of the fit: each takes every track once, with the others as they stand
const FIT_ROUNDS: usize = 2;

/// A track is left to the residual when this share of it or more is left around its peak
const FIT_WORST: f32 = 0.5;

/// A track's lobe is taken out down to this share of the largest bin of the frame (-70 dB)
const LOBE_FLOOR: f32 = 0.000_316;

/// Input below this for a whole frame is silence: the frame is not worked out
const SILENCE: f32 = 1.0e-7;

/// The envelope at a bin is the frame's power averaged over this share of its frequency to
/// either side, and at least `ENVELOPE_LEAST` bins (235 Hz at 48 kHz): wide enough that the
/// harmonics of the lowest string and their gaps average out, narrow enough to keep the
/// guitar's own tone (its pickup's treble, its body), which is where it is in Hz whatever note
/// is played
const ENVELOPE_SHARE: f32 = 0.3;
const ENVELOPE_LEAST: f32 = 20.0;

/// How far the envelope goes towards the frame's each frame. Below 1 it is a mean over the
/// last few frames, which keeps the beating of neighbouring partials out of the gains
const ENVELOPE_FOLLOW: f32 = 0.5;

/// Most a bin is raised or lowered by to keep the envelope (12 dB), before the scale that keeps
/// the frame's power
const ENVELOPE_MOST: f32 = 4.0;

/// Where the low end of a guitar has fallen by 3 dB, in bins (130 Hz halfway between 44.1 and
/// 48 kHz). See `low_end`
const LOW_END: f32 = 11.6;

/// Most the low end's curve raises or lowers what is moved (4.6 dB). Only shifts of more than
/// about half an octave reach it: an octave down keeps some of its weight, and a chord there
/// stays as clean as the tests ask
const LOW_END_MOST: f32 = 1.7;

/// The tilt in dB per octave for the first semitone, down and up: most of it is for the bass that
/// is too much going down
const TILT_DOWN: f32 = 0.4;
const TILT_UP: f32 = 0.25;
/// How the tilt and the gains by age grow with the semitones: each adds less, they are largest at
/// half of this many, and an octave has less than five. Measured from two to seven; an octave down
/// with more of it is not as clean as the tests ask
const SEMITONES_TURN: f32 = 15.0;
/// The bins the tilt ends at (47 and 800 Hz at 48 kHz), and the one it leaves as it is (400 Hz).
/// Further up it brings a note no closer to the real one
const TILT_LEAST: f32 = 4.0;
const TILT_TOP: f32 = 68.0;
const TILT_MIDDLE: f32 = 34.0;

/// How long a partial's gain and the scale that keeps the frame's power are held, in samples
/// (250 and 400 ms at 48 kHz): longer than the slow beats of a chord
const GAIN_HOLD: f32 = 12000.0;
const POWER_HOLD: f64 = 19200.0;

/// Both are let go when the held power is this much over the frame's (10 dB): more than the
/// beats of a chord, so it is the end of something loud
const LET_GO: f64 = 10.0;
/// A frame with less than this share of the power of the one before it is still falling. Both
/// this and the next are per frame, and frames are 1.3 to 10.7 ms apart, by the latency
const FALLING: f64 = 0.9;
/// With less than this share something in it is being stopped, be it slowly
const STOPPING: f64 = 0.97;

/// The guard works in blocks of this many samples, a whole number of them to every hop
const GUARD_BLOCK: usize = 32;

/// How far to either side of a moment the guard looks for how loud the playing was, in samples
/// (9 ms at 48 kHz): with the block a whole wave of 55 Hz, a low string dropped to A. Picked hard
/// at the bridge such a string is all but silent between its pulses, and a guard that fits
/// between them chops the note. Less would leave a shorter tail after a stop
const GUARD_REACH: usize = 424;

/// How far over the playing's the peaks of the output may go (12 dB): the partials of a shifted
/// note fall together in other ways than the played note's. A note that was stopped is soon more
/// than that under anything left of it, so less gains nothing
const GUARD_MOST: f32 = 4.0;

/// What `region_track` has for a region that goes with no track
const NO_TRACK: usize = usize::MAX;

/// What a pick started is found by the power from a pick on against that from before it, over
/// this many samples to either side at the most, and of the least it can be read from
const PICK_MOST: usize = 1024;
const PICK_LEAST: usize = 40;
/// Kept clear of the pick before it, and after it taken with it
const PICK_CLEAR: usize = 24;
const PICK_EDGE: usize = 8;
/// With this much more power after it (9 dB) something is the pick's
const PICK_RISE: f32 = 8.0;

/// Largest sample taken in (60 dB over full scale)
const INPUT_MOST: f32 = 1000.0;

const INPUT_LEN: usize = 2 * FRAME;
const INPUT_MASK: usize = INPUT_LEN - 1;
const OUTPUT_LEN: usize = FRAME;
const OUTPUT_MASK: usize = OUTPUT_LEN - 1;

/// The windows of one chunk length
struct Window {
    chunk: usize,
    hop: usize,
    /// On the input: rises over the frame, falls over the last half chunk
    analysis: Vec<f32>,
    /// On the chunk of the output. With `analysis` it adds up to 1 over the hops, and it
    /// carries the scale of the inverse transform
    synthesis: Vec<f32>,
    /// Transform of `analysis` around the middle of the chunk, from -LOBE to LOBE bins
    lobe: Vec<Complex32>,
    /// Largest value of the lobe from each whole number of bins outwards, as a share of its top
    skirt: Vec<f32>,
    /// Power of a sinusoid of amplitude 1 over the bins of its lobe
    power: f32,
}

/// What every engine shares: made once, read only
struct Tables {
    windows: Vec<Window>,
    /// The tracker's window, a Hann over the frame
    tracker: Vec<f32>,
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut planner = RealFftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(FRAME);
        let inverse = planner.plan_fft_inverse(FRAME);

        // The lobe is read off a transform of the window padded to LOBE_STEPS frames
        let padded = FRAME * LOBE_STEPS;
        let fine = planner.plan_fft_forward(padded);
        let mut time = vec![0.0_f32; padded];
        let mut spectrum = fine.make_output_vec();

        let windows = CHUNKS
            .iter()
            .map(|&chunk| {
                let half = chunk / 2;
                let rise = FRAME - half;
                // What the two windows multiply to on the chunk: a Hann, which adds up to a
                // constant over the hops
                let product = |i: usize| 0.5 - 0.5 * (TAU * (i as f32 + 0.5) / chunk as f32).cos();
                let analysis: Vec<f32> = (0..FRAME)
                    .map(|m| {
                        if m < rise {
                            0.5 - 0.5 * (PI * (m as f32 + 0.5) / rise as f32).cos()
                        } else {
                            product(m - (FRAME - chunk)).sqrt()
                        }
                    })
                    .collect();
                // Four hops to a chunk, two for the shortest: a hop is never under LEAST_HOP
                let hop = (chunk / 4).max(LEAST_HOP);
                let scale = 2.0 * hop as f32 / (chunk as f32 * FRAME as f32);
                let synthesis: Vec<f32> =
                    (0..chunk).map(|i| scale * product(i) / analysis[FRAME - chunk + i]).collect();

                let centre = FRAME - half;
                time.fill(0.0);
                for (m, &value) in analysis.iter().enumerate() {
                    time[(m + padded - centre) % padded] = value;
                }
                fine.process(&mut time, &mut spectrum).unwrap();
                let lobe: Vec<Complex32> = (0..LOBE_TABLE)
                    .map(|i| {
                        let steps = i as isize - (LOBE * LOBE_STEPS) as isize;
                        let value = spectrum[steps.unsigned_abs()];
                        if steps < 0 {
                            value.conj()
                        } else {
                            value
                        }
                    })
                    .collect();

                let top = lobe[LOBE * LOBE_STEPS].norm();
                let mut skirt = vec![0.0_f32; LOBE + 1];
                for bins in (0..LOBE).rev() {
                    let from = (LOBE + bins) * LOBE_STEPS;
                    let here = lobe[from..from + LOBE_STEPS]
                        .iter()
                        .map(|value| value.norm() / top)
                        .fold(0.0, f32::max);
                    skirt[bins] = here.max(skirt[bins + 1]);
                }

                let power = lobe.iter().step_by(LOBE_STEPS).map(|value| value.norm_sqr()).sum();
                Window { chunk, hop, analysis, synthesis, lobe, skirt, power }
            })
            .collect();

        let tracker =
            (0..FRAME).map(|m| 0.5 - 0.5 * (TAU * (m as f32 + 0.5) / FRAME as f32).cos()).collect();

        Tables { windows, tracker, forward, inverse }
    })
}

/// The lobe of a sinusoid `distance` bins away (less than LOBE)
#[inline]
fn lobe_at(table: &[Complex32], distance: f32) -> Complex32 {
    let position = (distance + LOBE as f32) * LOBE_STEPS as f32;
    let index = (position as usize).min(LOBE_TABLE - 2);
    let frac = position - index as f32;
    table[index] * (1.0 - frac) + table[index + 1] * frac
}

/// Adds a sinusoid of the complex amplitude `amp` at `freq` bins to a spectrum: its lobe, and
/// where it is low enough the lobe of its mirror image below zero. The lobe is followed out
/// to where it has fallen below `floor`
fn add_sinusoid(
    spectrum: &mut [Complex32],
    window: &Window,
    amp: Complex32,
    freq: f32,
    floor: f32,
) {
    let table = &window.lobe[..];
    let size = amp.norm() * table[LOBE * LOBE_STEPS].norm();
    let mut reach = LOBE - 1;
    while reach > 2 && size * window.skirt[reach] < floor {
        reach -= 1;
    }
    let base = freq.round() as isize;
    let reach = reach as isize;
    let first = (base - reach).max(0);
    let last = (base + reach).min(BINS as isize - 1);
    if first <= last {
        // One bin on is LOBE_STEPS table entries on, at the same fraction
        let position = (first as f32 - freq + LOBE as f32) * LOBE_STEPS as f32;
        let mut index = (position as usize).min(LOBE_TABLE - 2);
        let frac = position - index as f32;
        for bin in first..=last {
            if index + 1 >= LOBE_TABLE {
                break;
            }
            let value = table[index] * (1.0 - frac) + table[index + 1] * frac;
            spectrum[bin as usize] += amp * value;
            index += LOBE_STEPS;
        }
    }
    if freq < reach as f32 {
        let image = amp.conj();
        let mut bin = 0;
        while bin as f32 + freq < reach as f32 && bin < BINS {
            spectrum[bin] += image * lobe_at(table, bin as f32 + freq);
            bin += 1;
        }
    }
}

/// An angle brought back to -PI..PI
#[inline]
fn wrap(angle: f32) -> f32 {
    angle - TAU * (angle / TAU).round()
}

#[inline]
fn turned(angle: f32) -> Complex32 {
    let (sin, cos) = angle.sin_cos();
    Complex32::new(cos, sin)
}

/// The power of a guitar's low end at `freq` bins, against what it is well above it. A string is
/// picked, and heard by its pickup, a few centimetres from the bridge. That is a small part of
/// the wave of a low partial, so the lower the partial the less of it there is, at the same place
/// in Hz whatever fret is played. The curve and its corner are fitted to a modelled guitar that
/// plays the same phrases at both pitches
#[inline]
fn low_end(freq: f32) -> f32 {
    let below = LOW_END / freq.max(1.0);
    1.0 / (1.0 + below * below * below)
}

/// The semitones of a shift, each counting less than the one before it: see `SEMITONES_TURN`
pub fn semitones_that_count(ratio: f32) -> f32 {
    let semitones = 12.0 * ratio.log2();
    semitones * (1.0 - semitones.abs() / SEMITONES_TURN)
}

/// What the tone still leaves wrong, the same way for every pickup: the body of a note moved down
/// has too much bass against its middle, and of a note moved up too little. A shorter string loses
/// its overtones sooner, and in a chord a partial that lands where another string is strong is
/// taken for one of that string's. A tilt by the semitones of the shift, for the partial at `freq`
/// bins. Only the partials get it, so the start of a note does not
fn tilt(ratio: f32, freq: f32) -> f32 {
    let octaves = ((ratio * freq).clamp(TILT_LEAST, TILT_TOP) / TILT_MIDDLE).log2();
    let semitones = semitones_that_count(ratio);
    let most = if semitones < 0.0 { TILT_DOWN } else { TILT_UP };
    let per_octave = most * semitones;
    (-per_octave * octaves / 20.0 * std::f32::consts::LOG2_10).exp2()
}

/// Index of the value of a rising list nearest to `value`
fn nearest(list: &[f32], value: f32) -> usize {
    let above = list.partition_point(|&entry| entry < value);
    if above == 0 {
        0
    } else if above == list.len() || value - list[above - 1] <= list[above] - value {
        above - 1
    } else {
        above
    }
}

/// The steady partials: frequency in bins (rising), the rotation each has run up, the one it
/// would have without the last pick, its amplitude in the last frame, the gain that keeps the
/// tone, the frames that gain is made of, and that gain with the one for its age
struct Tracks {
    len: usize,
    freq: Vec<f32>,
    turn: Vec<f32>,
    kept: Vec<f32>,
    amp: Vec<Complex32>,
    gain: Vec<f32>,
    frames: Vec<f32>,
    aged: Vec<f32>,
}

impl Tracks {
    fn new() -> Self {
        Self {
            len: 0,
            freq: vec![0.0; MAX_TRACKS],
            turn: vec![0.0; MAX_TRACKS],
            kept: vec![0.0; MAX_TRACKS],
            amp: vec![Complex32::ZERO; MAX_TRACKS],
            gain: vec![1.0; MAX_TRACKS],
            frames: vec![0.0; MAX_TRACKS],
            aged: vec![1.0; MAX_TRACKS],
        }
    }
}

/// The scale that keeps the power of what some gains are put on. It is made of the power of many
/// frames: one that followed the beats of the strongest partials would make everything else
/// waver with them
struct Level {
    scale: f32,
    /// What the gains do to the power, the sum of the power that is made of, the last frame's,
    /// and whether the frames are falling after something loud
    change: f64,
    sum: f64,
    last: f64,
    falling: bool,
}

impl Level {
    fn new() -> Self {
        Self { scale: 1.0, change: 1.0, sum: 0.0, last: 0.0, falling: false }
    }

    /// Takes a frame's power before and after the gains. `slow`: the share a frame has at least
    fn hold(&mut self, before: f64, after: f64, slow: f64) {
        if before == 0.0 {
            return;
        }
        // Something loud is over: what is left once the frame has stopped falling is on its own
        let over = slow * self.sum > LET_GO * before;
        self.falling = over || (self.falling && before < FALLING * self.last);
        self.last = before;
        if self.falling {
            self.sum = 0.0;
        }
        // A mean of the frames, each counting by its power, that forgets in time all the same
        self.sum = (1.0 - slow) * self.sum + before;
        let follow = (before / self.sum).max(slow);
        self.change += follow * (after / before - self.change);
        self.scale = (1.0 / self.change.max(1.0e-6)).sqrt() as f32;
    }
}

/// One channel of the shifter
pub struct Engine {
    window: usize,
    /// Output frequency over input frequency
    ratio: f32,

    input: Vec<f32>,
    input_pos: usize,
    output: Vec<f32>,
    output_pos: usize,
    since_frame: usize,
    since_track: usize,
    // The tracker has a frame from one look before to read frequencies against
    primed: bool,
    quiet: usize,

    time: Vec<f32>,
    scratch: Vec<Complex32>,
    /// The frame, then what is left of it without the tracks
    spectrum: Vec<Complex32>,
    /// The frame before, whole
    previous: Vec<Complex32>,
    tracked: Vec<Complex32>,
    tracked_previous: Vec<Complex32>,
    /// The tracks as the fit has them
    model: Vec<Complex32>,
    shifted: Vec<Complex32>,
    magnitude: Vec<f32>,
    /// Running sum of the frame's power, then its smoothed power (the envelope)
    summed: Vec<f64>,
    envelope: Vec<f32>,
    /// What keeps the envelope where it is, for what is moved from each bin
    gain: Vec<f32>,
    /// The part of it that keeps the guitar's low end, worked out when the ratio changes
    low_gain: Vec<f32>,
    /// The gain of what each bin has that is not a track, and the track its region goes with (or
    /// `NO_TRACK`)
    region_gain: Vec<f32>,
    region_track: Vec<usize>,
    /// What keeps the power of the tracks, and of the rest
    track_level: Level,
    rest_level: Level,
    /// The last frame's power
    power: f64,
    /// The tone as the partials show it, and how long ago what is in each bin was picked
    tone: Tone,
    age: Age,

    /// What the output is held down by, its change per sample, and the peaks of the last two
    /// blocks of output
    guard: f32,
    guard_step: f32,
    guard_peaks: [f32; 2],

    // What each bin was moved by (in bins) and rotated by in the last frame, and in this one
    bin_shift: Vec<f32>,
    bin_turn: Vec<f32>,
    next_shift: Vec<f32>,
    next_turn: Vec<f32>,

    tracks: Tracks,
    found: Tracks,

    picks: PickFinder,
    /// Samples from the last pick to the middle of the chunk, while the pick is in the chunk
    from_pick: Option<f32>,
    /// For every bin whether the pick started what is there
    risen: Vec<bool>,
}

impl Engine {
    pub fn new() -> Self {
        let tables = tables();
        let scratch = tables.forward.get_scratch_len().max(tables.inverse.get_scratch_len()).max(1);
        Self {
            window: 1,
            ratio: 1.0,
            input: vec![0.0; INPUT_LEN],
            input_pos: 0,
            output: vec![0.0; OUTPUT_LEN],
            output_pos: 0,
            since_frame: 0,
            since_track: 0,
            primed: false,
            quiet: 0,
            time: vec![0.0; FRAME],
            scratch: vec![Complex32::ZERO; scratch],
            spectrum: vec![Complex32::ZERO; BINS],
            previous: vec![Complex32::ZERO; BINS],
            tracked: vec![Complex32::ZERO; BINS],
            tracked_previous: vec![Complex32::ZERO; BINS],
            model: vec![Complex32::ZERO; BINS],
            shifted: vec![Complex32::ZERO; BINS],
            magnitude: vec![0.0; BINS],
            summed: vec![0.0; BINS + 1],
            envelope: vec![0.0; BINS],
            gain: vec![1.0; BINS],
            low_gain: vec![1.0; BINS],
            region_gain: vec![1.0; BINS],
            region_track: vec![NO_TRACK; BINS],
            track_level: Level::new(),
            rest_level: Level::new(),
            power: 0.0,
            tone: Tone::new(FRAME),
            age: Age::new(BINS),
            guard: 1.0,
            guard_step: 0.0,
            guard_peaks: [0.0; 2],
            bin_shift: vec![0.0; BINS],
            bin_turn: vec![0.0; BINS],
            next_shift: vec![0.0; BINS],
            next_turn: vec![0.0; BINS],
            tracks: Tracks::new(),
            found: Tracks::new(),
            picks: PickFinder::new(),
            from_pick: None,
            risen: vec![false; BINS],
        }
    }

    /// Index of the window in use, into `CHUNKS`
    pub fn window(&self) -> usize {
        self.window
    }

    /// Takes another chunk length. The output starts over: see `restart`
    pub fn set_window(&mut self, window: usize) {
        self.window = window.min(CHUNKS.len() - 1);
        self.restart();
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio;
        for (bin, gain) in self.low_gain.iter_mut().enumerate() {
            let bin = bin as f32;
            *gain = (low_end(ratio * bin) / low_end(bin))
                .sqrt()
                .clamp(1.0 / LOW_END_MOST, LOW_END_MOST);
        }
        self.age.set_ratio(ratio);
        // The gains held so far are another shift's
        self.track_level.sum = 0.0;
        self.rest_level.sum = 0.0;
        self.tracks.frames.fill(0.0);
    }

    /// Forgets the input as well as the output
    pub fn reset(&mut self) {
        self.input.fill(0.0);
        self.picks = PickFinder::new();
        self.quiet = FRAME;
        self.restart();
    }

    /// Starts the output over: nothing of an earlier frame is heard, and the first chunk
    /// fades in. The input is kept, so the first frame already has a past
    pub fn restart(&mut self) {
        self.output.fill(0.0);
        self.since_frame = 0;
        self.since_track = TRACK_HOP;
        self.primed = false;
        self.previous.fill(Complex32::ZERO);
        self.tracked_previous.fill(Complex32::ZERO);
        self.bin_shift.fill(0.0);
        self.bin_turn.fill(0.0);
        self.envelope.fill(0.0);
        self.track_level = Level::new();
        self.rest_level = Level::new();
        self.power = 0.0;
        self.guard = 1.0;
        self.guard_step = 0.0;
        self.guard_peaks = [0.0; 2];
        self.tracks.len = 0;
        self.risen.fill(false);
        self.age.reset();
    }

    /// Takes a sample in without working anything out, for while the engine is not heard
    pub fn feed(&mut self, sample: f32) {
        self.push(sample);
    }

    pub fn process(&mut self, sample: f32) -> f32 {
        self.push(sample);
        self.since_frame += 1;
        self.since_track += 1;
        if self.since_frame >= tables().windows[self.window].hop {
            self.since_frame = 0;
            if self.quiet < FRAME {
                self.frame();
            }
        }
        if self.since_frame.is_multiple_of(GUARD_BLOCK) {
            self.guard();
        }
        self.guard += self.guard_step;
        let output = self.output[self.output_pos] * self.guard;
        self.output[self.output_pos] = 0.0;
        self.output_pos = (self.output_pos + 1) & OUTPUT_MASK;
        output
    }

    /// Address and capacity of every buffer
    pub fn buffers(&self) -> Vec<(usize, usize)> {
        let reals = [
            &self.input,
            &self.output,
            &self.time,
            &self.magnitude,
            &self.envelope,
            &self.gain,
            &self.low_gain,
            &self.region_gain,
            &self.bin_shift,
            &self.bin_turn,
            &self.next_shift,
            &self.next_turn,
            &self.tracks.freq,
            &self.tracks.turn,
            &self.tracks.kept,
            &self.tracks.gain,
            &self.tracks.frames,
            &self.tracks.aged,
            &self.found.freq,
            &self.found.turn,
            &self.found.kept,
            &self.found.gain,
            &self.found.frames,
            &self.found.aged,
        ];
        let complexes = [
            &self.scratch,
            &self.spectrum,
            &self.previous,
            &self.tracked,
            &self.tracked_previous,
            &self.model,
            &self.shifted,
            &self.tracks.amp,
            &self.found.amp,
        ];
        // In the order of their addresses: frames swap some of these among themselves
        let mut all: Vec<(usize, usize)> = reals
            .iter()
            .map(|buffer| (buffer.as_ptr() as usize, buffer.capacity()))
            .chain(complexes.iter().map(|buffer| (buffer.as_ptr() as usize, buffer.capacity())))
            .chain(std::iter::once((self.summed.as_ptr() as usize, self.summed.capacity())))
            .chain(std::iter::once((
                self.region_track.as_ptr() as usize,
                self.region_track.capacity(),
            )))
            .chain(std::iter::once((self.risen.as_ptr() as usize, self.risen.capacity())))
            .chain(self.tone.buffers())
            .chain(self.age.buffers())
            .collect();
        all.sort_unstable();
        all
    }

    #[inline]
    fn push(&mut self, sample: f32) {
        // A sample that is not a number, or so large that its spectrum would not be one,
        // would stay in the rotations the frames hand on: it is taken as silence, or held
        // to a size no signal has
        let sample = if sample.is_finite() { sample.clamp(-INPUT_MOST, INPUT_MOST) } else { 0.0 };
        self.input[self.input_pos] = sample;
        self.input_pos = (self.input_pos + 1) & INPUT_MASK;
        self.picks.push(sample);
        self.quiet = if sample.abs() < SILENCE { (self.quiet + 1).min(FRAME) } else { 0 };
    }

    /// Holds the next block of the output to the level of what was played at that moment. A note
    /// that is muted is in the frames until it has left them, and without this it is heard in
    /// the gap after it, 30 to 40 dB down: nothing clean, and a tail through a distortion
    fn guard(&mut self) {
        let peak = |buffer: &[f32], from: usize, len: usize| {
            let mask = buffer.len() - 1;
            (0..len).map(|i| buffer[from.wrapping_add(i) & mask].abs()).fold(0.0, f32::max)
        };
        // Every sample of the coming block is final: a hop is a whole number of blocks
        let coming = peak(&self.output, self.output_pos, GUARD_BLOCK);
        let most = self.guard_peaks.iter().copied().fold(coming, f32::max);
        self.guard_peaks = [coming, self.guard_peaks[0]];

        // The shortest chunk has not heard that far ahead, and looks further back instead
        let wave = GUARD_BLOCK + 2 * GUARD_REACH;
        let back = (tables().windows[self.window].chunk + GUARD_REACH).max(wave);
        let played = peak(&self.input, self.input_pos.wrapping_sub(back), wave);
        let allowed = played * GUARD_MOST;
        let target = if most > allowed { allowed / most } else { 1.0 };
        self.guard_step = (target - self.guard) / GUARD_BLOCK as f32;
    }

    /// Works out one frame and adds its chunk to the output
    fn frame(&mut self) {
        let tables = tables();
        let window = &tables.windows[self.window];
        let (chunk, hop) = (window.chunk, window.hop);
        let centre = FRAME - chunk / 2;
        let oldest = self.input_pos.wrapping_sub(FRAME);

        // The frame, turned so that the middle of the chunk is its time zero: what is done to
        // the spectrum then holds best where the chunk is
        for (j, slot) in self.time.iter_mut().enumerate() {
            let m = (j + centre) & (FRAME - 1);
            *slot = self.input[oldest.wrapping_add(m) & INPUT_MASK] * window.analysis[m];
        }
        tables
            .forward
            .process_with_scratch(&mut self.time, &mut self.spectrum, &mut self.scratch)
            .unwrap();
        for (magnitude, value) in self.magnitude.iter_mut().zip(&self.spectrum) {
            *magnitude = value.norm();
        }

        self.envelope_gains();

        if self.since_track >= TRACK_HOP {
            self.track(oldest, self.since_track);
            self.since_track = 0;
        }

        let since_pick = self.picks.since();
        self.from_pick =
            (since_pick < chunk + hop).then_some(since_pick as f32 - (chunk / 2) as f32);
        // The longer a pick is ago the better it can be told what it started. Once it is past the
        // middle of the chunk most of it has been heard
        if since_pick < chunk / 2 + hop {
            self.find_risen(since_pick);
        }

        // Every track runs on by a hop: its rotation, and the phase its amplitude is taken up at
        let per_bin = TAU * hop as f32 / FRAME as f32;
        for j in 0..self.tracks.len {
            let freq = self.tracks.freq[j];
            let shift = (self.ratio - 1.0) * freq;
            self.tracks.amp[j] *= turned(per_bin * freq);
            let turn = wrap(self.tracks.turn[j] + per_bin * shift);
            let kept = wrap(self.tracks.kept[j] + per_bin * shift);
            (self.tracks.turn[j], self.tracks.kept[j]) = match self.from_pick {
                // Nothing is known of it yet that a pick before it did not say
                _ if since_pick < hop => (turn, turn),
                None => (turn, turn),
                Some(_) => (kept, kept),
            };
            if let Some(turn) = self.turn_from_pick(freq.round() as usize, shift) {
                self.tracks.turn[j] = turn;
            }
        }

        self.age.hear(hop, &self.magnitude);
        self.regions(hop);
        self.previous.copy_from_slice(&self.spectrum);
        let floor = LOBE_FLOOR * self.magnitude.iter().copied().fold(0.0, f32::max);
        self.fit(window, floor);
        self.track_gains(hop);
        self.keep_power(window);

        // The shifted frame: the tracks at their new frequencies, and the rest moved by region
        self.shifted.fill(Complex32::ZERO);
        for j in 0..self.tracks.len {
            let amp = self.tracks.amp[j];
            let target = self.ratio * self.tracks.freq[j];
            if amp != Complex32::ZERO && target > 0.5 && target < BINS as f32 - 1.5 {
                let gain = self.track_level.scale * self.tracks.aged[j];
                let amp = amp * turned(self.tracks.turn[j]) * gain;
                add_sinusoid(&mut self.shifted, window, amp, target, floor);
            }
        }
        let mut turn = f32::NAN;
        let mut rotation = Complex32::ZERO;
        for bin in 0..BINS {
            let shift = self.next_shift[bin];
            let whole = shift.floor();
            let frac = shift - whole;
            // A region has one rotation for all its bins
            if self.next_turn[bin] != turn {
                turn = self.next_turn[bin];
                rotation = turned(turn);
            }
            let value = self.spectrum[bin] * rotation * self.region_gain[bin];
            let target = bin as isize + whole as isize;
            for (target, weight) in [(target, 1.0 - frac), (target + 1, frac)] {
                if target >= BINS as isize {
                    continue;
                }
                // What is moved below zero comes back up as its mirror image
                if target >= 0 {
                    self.shifted[target as usize] += value * weight;
                } else if (-target as usize) < BINS {
                    self.shifted[-target as usize] += value.conj() * weight;
                }
            }
        }
        std::mem::swap(&mut self.bin_shift, &mut self.next_shift);
        std::mem::swap(&mut self.bin_turn, &mut self.next_turn);

        self.shifted[0].im = 0.0;
        self.shifted[BINS - 1].im = 0.0;
        tables
            .inverse
            .process_with_scratch(&mut self.shifted, &mut self.time, &mut self.scratch)
            .unwrap();
        for i in 0..chunk {
            let j = (i + FRAME - chunk / 2) & (FRAME - 1);
            self.output[(self.output_pos + i) & OUTPUT_MASK] += self.time[j] * window.synthesis[i];
        }
    }

    /// The rotation of what is at a bin and moves by `shift` bins, if a pick in the chunk
    /// started it
    fn turn_from_pick(&self, bin: usize, shift: f32) -> Option<f32> {
        let from_pick = self.from_pick.filter(|_| self.risen[bin.min(BINS - 1)])?;
        Some(wrap(TAU * (shift * from_pick / FRAME as f32).fract()))
    }

    /// Says for every bin whether there is more in it since the pick than there was before it
    fn find_risen(&mut self, since_pick: usize) {
        let tables = tables();
        let len = since_pick.saturating_sub(PICK_CLEAR).min(PICK_MOST);
        if len < PICK_LEAST {
            self.risen.fill(false);
            return;
        }
        let pick = self.input_pos.wrapping_sub(1 + since_pick);
        let before = pick.wrapping_sub(PICK_CLEAR + len);
        let after = pick.wrapping_sub(PICK_EDGE);
        for (from, side) in [(before, &mut self.model), (after, &mut self.shifted)] {
            self.time.fill(0.0);
            for (i, slot) in self.time[..len].iter_mut().enumerate() {
                let window = 0.5 - 0.5 * (TAU * (i as f32 + 0.5) / len as f32).cos();
                *slot = self.input[from.wrapping_add(i) & INPUT_MASK] * window;
            }
            tables.forward.process_with_scratch(&mut self.time, side, &mut self.scratch).unwrap();
        }
        for ((risen, before), after) in self.risen.iter_mut().zip(&self.model).zip(&self.shifted) {
            *risen = after.norm_sqr() > PICK_RISE * before.norm_sqr();
        }
    }

    /// The frame's envelope (its power smoothed over a width that grows with frequency), and
    /// for every bin the gain that brings what is moved from it to the envelope where it
    /// lands, and to the guitar's low end there. These are the gains of what is not a track
    fn envelope_gains(&mut self) {
        self.summed[0] = 0.0;
        for bin in 0..BINS {
            self.summed[bin + 1] = self.summed[bin] + f64::from(self.magnitude[bin]).powi(2);
        }
        let mut top = 0.0_f32;
        for bin in 0..BINS {
            let half = (ENVELOPE_SHARE * bin as f32).max(ENVELOPE_LEAST) as usize;
            let first = bin.saturating_sub(half);
            let last = (bin + half + 1).min(BINS);
            let power = ((self.summed[last] - self.summed[first]) / (last - first) as f64) as f32;
            let power = self.envelope[bin] + ENVELOPE_FOLLOW * (power - self.envelope[bin]);
            self.envelope[bin] = power;
            top = top.max(power);
        }
        let floor = top * 1.0e-9 + f32::MIN_POSITIVE;
        for bin in 0..BINS {
            let target = self.ratio * bin as f32;
            let gain = if target < (BINS - 1) as f32 {
                let index = target as usize;
                let frac = target - index as f32;
                let there = self.envelope[index] * (1.0 - frac) + self.envelope[index + 1] * frac;
                (there.max(floor) / self.envelope[bin].max(floor))
                    .sqrt()
                    .clamp(1.0 / ENVELOPE_MOST, ENVELOPE_MOST)
            } else {
                1.0
            };
            self.gain[bin] = gain * self.low_gain[bin];
        }
    }

    /// The gain of every track: the tone where it lands over the tone where it is, as the
    /// tracks of this frame show it. A track's gain is the mean of what its first frames say,
    /// and later moves slowly. What a track leaves in the frame has the track's gain as well: where
    /// a note stops or starts inside the frame the two cancel, and with gains of their own they
    /// would not. A track that has not fitted a frame yet has no gain to give
    fn track_gains(&mut self, hop: usize) {
        self.tone.clear();
        for j in 0..self.tracks.len {
            self.tone.add(self.tracks.freq[j], self.tracks.amp[j].norm_sqr());
        }
        self.tone.read();
        let slow = 1.0 - (-(hop as f32) / GAIN_HOLD).exp();
        for j in 0..self.tracks.len {
            if self.tracks.amp[j] == Complex32::ZERO {
                continue;
            }
            let freq = self.tracks.freq[j];
            let wanted = self.tone.gain(freq, self.ratio * freq) * tilt(self.ratio, freq);
            self.tracks.frames[j] += 1.0;
            let follow = slow.max(1.0 / self.tracks.frames[j]);
            self.tracks.gain[j] *= (wanted / self.tracks.gain[j]).powf(follow);
        }
        // Age changes faster than the tone is held for
        for j in 0..self.tracks.len {
            let bin = (self.tracks.freq[j].round() as usize).min(BINS - 1);
            self.tracks.aged[j] = self.tracks.gain[j] * self.age.gain(bin);
        }
        // What is left gets the same: the partials of a note that is bent are in it for a moment
        for (bin, gain) in self.region_gain.iter_mut().enumerate() {
            *gain *= self.age.gain(bin);
        }
        // A track without a gain yet has none to share with the region beside it
        for track in &mut self.region_track {
            if *track != NO_TRACK && self.tracks.frames[*track] == 0.0 {
                *track = NO_TRACK;
            }
        }
    }

    /// Scales every gain so that the frame keeps its power: the tracks, with what they leave in
    /// the frame, by theirs, and the rest by its own. With one scale for both, a note would
    /// start at a level made for its attack
    fn keep_power(&mut self, window: &Window) {
        let (mut before, mut after) = ([0.0_f64; 2], [0.0_f64; 2]);
        let mut add = |part: usize, power: f32, gain: f32| {
            before[part] += f64::from(power);
            after[part] += f64::from(power) * f64::from(gain).powi(2);
        };
        let (tracked, rest) = (0, 1);
        for (amp, gain) in self.tracks.amp.iter().zip(&self.tracks.aged).take(self.tracks.len) {
            add(tracked, amp.norm_sqr() * window.power, *gain);
        }
        for (bin, value) in self.spectrum.iter().enumerate() {
            match self.region_track[bin] {
                NO_TRACK => add(rest, value.norm_sqr(), self.region_gain[bin]),
                track => add(tracked, value.norm_sqr(), self.tracks.aged[track]),
            }
        }
        let slow = 1.0 - (-(window.hop as f64) / POWER_HOLD).exp();
        self.track_level.hold(before[tracked], after[tracked], slow);
        self.rest_level.hold(before[rest], after[rest], slow);
        if self.track_level.falling {
            self.tracks.frames.fill(0.0);
        }
        // Under a note that rings the rest is mostly noise, and is not raised over the note
        let share = (before[tracked] / (before[tracked] + before[rest]).max(1.0e-30)) as f32;
        let over = (self.rest_level.scale - self.track_level.scale).max(0.0);
        let rest_scale = self.rest_level.scale - share * over;

        // What is beside a track has that track's gain while a note is being stopped, so that the
        // two go on cancelling in what comes after it. At other times it can be the next note's
        // pick, or other strings', and gets no more than its own
        let power = before[tracked] + before[rest];
        let stopping = power < STOPPING * self.power;
        self.power = power;
        for (gain, &track) in self.region_gain.iter_mut().zip(&self.region_track) {
            *gain *= rest_scale;
            if track != NO_TRACK {
                let beside = self.tracks.aged[track] * self.track_level.scale;
                *gain = if stopping { beside } else { beside.min(*gain) };
            }
        }
    }

    /// Frequency of what is in a bin, in bins, from how far its phase has come since the
    /// frame `hop` samples before
    #[inline]
    fn frequency(now: Complex32, before: Complex32, bin: usize, hop: usize) -> f32 {
        let advance = (now * before.conj()).arg();
        let expected = TAU * ((bin * hop) % FRAME) as f32 / FRAME as f32;
        bin as f32 + wrap(advance - expected) * FRAME as f32 / (TAU * hop as f32)
    }

    /// Finds the steady partials in a symmetric window over the frame. A partial that was
    /// there before keeps its rotation and amplitude, a new one takes up the rotation of the
    /// bin it appears in
    fn track(&mut self, oldest: usize, hop: usize) {
        let tables = tables();
        for (m, slot) in self.time.iter_mut().enumerate() {
            *slot = self.input[oldest.wrapping_add(m) & INPUT_MASK] * tables.tracker[m];
        }
        tables
            .forward
            .process_with_scratch(&mut self.time, &mut self.tracked, &mut self.scratch)
            .unwrap();

        let largest = self.tracked.iter().map(|value| value.norm_sqr()).fold(0.0, f32::max).sqrt();
        let least = (largest * TRACK_FLOOR).max(TRACK_LEAST);
        let size = |bin: usize| self.tracked[bin].norm_sqr();

        // Frequencies are read against the look one hop before. Without one (a start, or
        // silence in between) there are no tracks until the next look
        let peaks = if self.primed && hop == TRACK_HOP { 2..BINS - 2 } else { 0..0 };
        self.primed = true;

        self.found.len = 0;
        let mut old = 0;
        for bin in peaks {
            let here = size(bin);
            let is_peak = here > least * least
                && here > size(bin - 1)
                && here > size(bin - 2)
                && here >= size(bin + 1)
                && here >= size(bin + 2);
            if !is_peak || self.found.len == MAX_TRACKS {
                continue;
            }
            let freq = Self::frequency(self.tracked[bin], self.tracked_previous[bin], bin, hop);
            if (freq - bin as f32).abs() >= TRACK_NEAR_BIN {
                continue;
            }
            // Both lists rise, so the nearest old track is found by walking on
            while old + 1 < self.tracks.len
                && (self.tracks.freq[old + 1] - freq).abs() <= (self.tracks.freq[old] - freq).abs()
            {
                old += 1;
            }
            let j = self.found.len;
            self.found.freq[j] = freq;
            if old < self.tracks.len && (self.tracks.freq[old] - freq).abs() < TRACK_SAME {
                self.found.turn[j] = self.tracks.turn[old];
                self.found.kept[j] = self.tracks.kept[old];
                self.found.amp[j] = self.tracks.amp[old];
                self.found.gain[j] = self.tracks.gain[old];
                self.found.frames[j] = self.tracks.frames[old];
            } else {
                self.found.turn[j] = self.bin_turn[bin];
                self.found.kept[j] = self.bin_turn[bin];
                self.found.amp[j] = Complex32::ZERO;
                self.found.gain[j] = 1.0;
                self.found.frames[j] = 0.0;
            }
            self.found.len += 1;
        }
        std::mem::swap(&mut self.tracks, &mut self.found);
        std::mem::swap(&mut self.tracked, &mut self.tracked_previous);
    }

    /// Cuts the frame into regions around its peaks and says for every bin how far it moves
    /// and by what it is rotated (`next_shift`, `next_turn`)
    fn regions(&mut self, hop: usize) {
        let per_bin = TAU * hop as f32 / FRAME as f32;
        let tracks = &self.tracks.freq[..self.tracks.len];
        let is_peak = |bin: usize| {
            let here = self.magnitude[bin];
            bin >= 2
                && bin + 2 < BINS
                && here > self.magnitude[bin - 1]
                && here > self.magnitude[bin - 2]
                && here >= self.magnitude[bin + 1]
                && here >= self.magnitude[bin + 2]
        };

        let mut start = 0;
        let mut peak = (0..BINS).find(|&bin| is_peak(bin));
        if peak.is_none() {
            // Nothing stands out: the frame moves as one, by what its bins would
            self.region_gain.copy_from_slice(&self.gain);
            self.region_track.fill(NO_TRACK);
            for bin in 0..BINS {
                self.next_shift[bin] = (self.ratio - 1.0) * bin as f32;
                let shift = self.next_shift[bin];
                let on = 0.5 * per_bin * (self.bin_shift[bin] + shift);
                self.next_turn[bin] = self
                    .turn_from_pick(bin, shift)
                    .unwrap_or_else(|| wrap(self.bin_turn[bin] + on));
            }
            return;
        }
        while let Some(bin) = peak {
            // The region ends at the lowest bin before the next peak, or at the top
            let next = (bin + 1..BINS).find(|&other| is_peak(other));
            let end = match next {
                Some(other) => {
                    let mut lowest = bin;
                    for between in bin..=other {
                        if self.magnitude[between] < self.magnitude[lowest] {
                            lowest = between;
                        }
                    }
                    lowest
                }
                None => BINS,
            };

            let mut freq = Self::frequency(self.spectrum[bin], self.previous[bin], bin, hop);
            if (freq - bin as f32).abs() >= REGION_REACH || freq <= 0.5 {
                freq = bin as f32;
            }
            let from = (freq.round() as usize).min(BINS - 1);
            let mut shift = (self.ratio - 1.0) * freq;
            let on = 0.5 * per_bin * (self.bin_shift[from] + shift);
            let mut turn =
                self.turn_from_pick(bin, shift).unwrap_or_else(|| wrap(self.bin_turn[from] + on));
            let mut track = NO_TRACK;
            if !tracks.is_empty() {
                let j = nearest(tracks, freq);
                if (tracks[j] - freq).abs() < REGION_NEAR_TRACK {
                    shift = (self.ratio - 1.0) * tracks[j];
                    turn = self.tracks.turn[j];
                    track = j;
                }
            }
            self.next_shift[start..end].fill(shift);
            self.next_turn[start..end].fill(turn);
            self.region_gain[start..end].fill(self.gain[bin]);
            self.region_track[start..end].fill(track);
            start = end;
            peak = next;
        }
    }

    /// Fits every track to the frame as a sinusoid and takes it out: `model` is the tracks,
    /// `spectrum` what is left
    fn fit(&mut self, window: &Window, floor: f32) {
        let lobe = &window.lobe[..];
        self.model.fill(Complex32::ZERO);
        let usable = |freq: f32| freq > 1.5 && freq < BINS as f32 - 3.0;
        for j in 0..self.tracks.len {
            if !usable(self.tracks.freq[j]) {
                self.tracks.amp[j] = Complex32::ZERO;
            } else if self.tracks.amp[j] != Complex32::ZERO {
                add_sinusoid(
                    &mut self.model,
                    window,
                    self.tracks.amp[j],
                    self.tracks.freq[j],
                    floor,
                );
            }
        }

        // The three bins at a track's peak, with everything else the model has taken out,
        // say what the track is
        let around = |freq: f32| {
            let peak = freq.round() as usize;
            let weights = [
                lobe_at(lobe, (peak - 1) as f32 - freq),
                lobe_at(lobe, peak as f32 - freq),
                lobe_at(lobe, (peak + 1) as f32 - freq),
            ];
            let energy: f32 = weights.iter().map(|weight| weight.norm_sqr()).sum();
            (peak, weights, energy)
        };
        for _ in 0..FIT_ROUNDS {
            for j in 0..self.tracks.len {
                let freq = self.tracks.freq[j];
                if !usable(freq) {
                    continue;
                }
                let (peak, weights, energy) = around(freq);
                let amp = self.tracks.amp[j];
                let mut sum = Complex32::ZERO;
                for (i, weight) in weights.iter().enumerate() {
                    let bin = peak - 1 + i;
                    let alone = self.spectrum[bin] - self.model[bin] + amp * weight;
                    sum += weight.conj() * alone;
                }
                let fitted = sum / energy;
                add_sinusoid(&mut self.model, window, fitted - amp, freq, floor);
                self.tracks.amp[j] = fitted;
            }
        }

        // A track the frame does not agree with (it has ended, it bends, it was never one)
        // goes back into what is left
        for j in 0..self.tracks.len {
            let freq = self.tracks.freq[j];
            let amp = self.tracks.amp[j];
            if !usable(freq) || amp == Complex32::ZERO {
                continue;
            }
            let (peak, _, energy) = around(freq);
            let left: f32 = (peak - 1..=peak + 1)
                .map(|bin| (self.spectrum[bin] - self.model[bin]).norm_sqr())
                .sum();
            if left > FIT_WORST * amp.norm_sqr() * energy {
                add_sinusoid(&mut self.model, window, -amp, freq, floor);
                self.tracks.amp[j] = Complex32::ZERO;
            }
        }

        for (value, model) in self.spectrum.iter_mut().zip(&self.model) {
            *value -= model;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_tilt_takes_bass_off_what_goes_down() {
        // By where it lands, in Hz
        let db = |semitones: f32, hz: f32| {
            let ratio = (semitones / 12.0).exp2();
            20.0 * tilt(ratio, hz / ratio * FRAME as f32 / 48000.0).log10()
        };
        // Four semitones have 2.9 times the tilt of the first
        for (semitones, an_octave) in [(-4.0, -TILT_DOWN * 2.93), (4.0, TILT_UP * 2.93)] {
            assert!(db(semitones, 400.0).abs() < 0.05);
            let (low, top) = (db(semitones, 100.0), db(semitones, 800.0));
            assert!((low - 2.0 * an_octave).abs() < 0.05, "{semitones}: {low:.2} dB at 100 Hz");
            assert!((top + an_octave).abs() < 0.05, "{semitones}: {top:.2} dB at 800 Hz");
            assert!((db(semitones, 3200.0) - top).abs() < 0.05);
        }
        assert_eq!(tilt(1.0, 20.0), 1.0);
        // An octave has less of it than five semitones
        assert!(db(-12.0, 100.0) > db(-5.0, 100.0) + 0.5);
    }

    /// A string that rings, its pitch moved by `cents`
    fn string(hz: f32, t: f32, cents: f32) -> f32 {
        let wave = hz * t + hz * cents / 1200.0 * std::f32::consts::LN_2;
        let partials = (6000.0 / hz) as usize;
        let sum: f32 =
            (1..partials).map(|n| (TAU * (n as f32 * wave).fract()).sin() / n as f32).sum();
        0.1 * (-t).exp() * sum
    }

    #[test]
    fn test_what_rings_is_not_picked_again() {
        // At every chunk length. The short ones take the pulses of a low string one by one, and a
        // note that is bent or has vibrato moves into bins where there was nothing of it. `cents`
        // is the pitch added up over the time: vibrato of 30 cents to either side, 5.5 a second
        let vibrato = |t: f32| 30.0 * (1.0 - (TAU * 5.5 * t).cos()) / (TAU * 5.5);
        let still = |_: f32| 0.0;
        let bend = |t: f32| {
            let bent = (t - 1.2).clamp(0.0, 0.15);
            200.0 * (bent * bent / 0.3 + (t - 1.35).max(0.0))
        };
        type Played<'a> = (&'a str, &'a [f32], &'a dyn Fn(f32) -> f32);
        let played: [Played; 6] = [
            ("a low E", &[82.4], &still),
            ("a low B", &[61.7], &still),
            ("a power chord", &[82.4, 123.5, 164.8], &still),
            ("a barre chord", &[82.4, 123.5, 164.8, 207.7, 246.9, 329.6], &still),
            ("vibrato", &[146.8], &vibrato),
            ("a bend", &[146.8], &bend),
        ];
        for (name, notes, cents) in played {
            for window in 0..CHUNKS.len() {
                let mut engine = Engine::new();
                engine.set_window(window);
                engine.set_ratio(0.8);
                for i in 0..72000 {
                    let t = i as f32 / 48000.0;
                    engine.process(notes.iter().map(|&hz| string(hz, t, cents(t))).sum());
                    // From 1.1 s on, when all of it has rung for a second: 600 Hz to 2.5 kHz
                    if i < 52800 || i % 1000 > 0 {
                        continue;
                    }
                    for bin in 51..213 {
                        let (new, rung) = engine.age.of(bin);
                        assert!(
                            new < 0.1 && rung > 0.9,
                            "{name}, chunks of {}: bin {bin} is new by {new:.2} at {t:.2} s",
                            CHUNKS[window]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_what_rang_before_a_restart_is_not_new() {
        // The shift is switched on, or another latency taken, while a chord rings. And a note that
        // is played right after is new all the same
        let chord = |t: f32| string(82.4, t, 0.0) + string(123.5, t, 0.0);
        for window in 0..CHUNKS.len() {
            let mut engine = Engine::new();
            engine.set_ratio(0.8);
            for i in 0..48000 {
                engine.feed(chord(i as f32 / 48000.0));
            }
            engine.set_window(window);
            let mut play = |from: usize, to: usize, note: f32| {
                for i in from..to {
                    let t = i as f32 / 48000.0;
                    engine.process(chord(t) + note * string(329.6, t - 1.1, 0.0));
                }
                (51..213)
                    .map(|bin| engine.age.of(bin))
                    .fold((0.0, 1.0), |most, (new, rung)| (new.max(most.0), rung.min(most.1)))
            };
            let (new, rung) = play(48000, 52800, 0.0);
            assert!(new < 0.1 && rung > 0.9, "chunks of {}: new by {new:.2}", CHUNKS[window]);
            let (new, _) = play(52800, 55200, 3.0);
            assert!(new > 0.5, "chunks of {}: the note is new by {new:.2}", CHUNKS[window]);
        }
    }
}
