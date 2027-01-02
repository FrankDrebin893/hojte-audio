//! Rotary: a speaker cabinet that spins. What is over 800 Hz leaves a horn that turns, so it
//! comes nearer and goes away again: its pitch, its level and its brightness move together, and it
//! comes back off the walls of the cabinet with a movement of its own. What is under it leaves a
//! drum that turns the other way, which moves its level and hardly its pitch. The two have a slow
//! speed and a fast one and take their time between them, the light horn about a second and the
//! heavy drum about five. Unlike the other modulation pedals it is all there is to hear: no dry
//! signal goes beside it. Behind the cabinet two microphones listen to it from either side of its
//! front, in front of the amp one

use super::lfo::sine_of;
use super::line::ModLine;
use super::{middle, Dial, Fade};
use crate::dsp::filters::{Biquad, BiquadCoeffs, OnePoleHp, OnePoleLp, ANTI_DENORMAL};
use crate::dsp::oversample::{factor_for, Oversampler, MAX_FACTOR};
use crate::dsp::shaper::AsymClipper;
use crate::dsp::{curve, db_to_gain, lerp};
use crate::effect::{Effect, EffectSettings, Rates};
use crate::order::Zone;

// Turns a second, slow and fast, with Speed at 5: 48 and 400 turns a minute for the horn, 40
// and 340 for the drum
const HORN_HZ: [f32; 2] = [0.8, 6.7];
const DRUM_HZ: [f32; 2] = [0.67, 5.7];
// What Speed at 10 multiplies both with, and at 0 divides them by
const SPEED_SPAN: f32 = 1.7;

// A rotor has gone 95 % of the way to its new speed after three of these, speeding up and
// slowing down, with Ramp at 5
const HORN_RAMP_S: [f32; 2] = [0.35, 0.55];
const DRUM_RAMP_S: [f32; 2] = [1.6, 1.3];
// What Ramp at 10 multiplies them with, and at 0 divides them by
const RAMP_SPAN: f32 = 4.0;

// Where the highs and the lows part
const SPLIT_HZ: f32 = 800.0;

// The horn comes this much nearer and goes this much further away than its middle with Depth at
// 10, as a delay: 14 cm
const HORN_SWING_MS: f32 = 0.4;
// The same of the drum, which is a wide opening and no point that moves: 4 cm
const DRUM_SWING_MS: f32 = 0.12;

// How the horn is heard: what comes from it straight, and off the cabinet's two sides and its
// back. How much later each comes, and how loud with Depth at 10
const WALL_MS: [f32; 4] = [0.0, 1.13, 1.94, 1.47];
const WALL_LEVEL: [f32; 4] = [1.0, 0.13, 0.18, 0.11];

// What is lost of the horn when it points away, with Depth at 10: a share of what is under
// `BEAM_HZ`, and more of what is over it, which leaves the horn as a beam
const HORN_LOSS: [f32; 2] = [0.5, 0.72];
const BEAM_HZ: f32 = 2400.0;
// The same of the drum, under and over `THROB_HZ`: the lowest notes go round it
const DRUM_LOSS: [f32; 2] = [0.2, 0.8];
const THROB_HZ: f32 = 220.0;

// The horn's own sound: it rings a little here, and has no top
const HORN_RING_HZ: f32 = 1900.0;
const HORN_RING_DB: f32 = 2.5;
const HORN_TOP_HZ: f32 = 6500.0;

// Where the microphones stand, in turns from the front: one, or two a quarter of a turn apart
const ONE_MIC: [f32; 1] = [0.0];
const TWO_MICS: [f32; 2] = [-0.125, 0.125];

// How far down the horn is with Horn at 0, and the drum with Horn at 10, in dB
const BALANCE_DB: f32 = 24.0;

// Gain into the amplifier with Drive at 0.1 and at 10, in dB, and where it tops out
const GROWL_DB: [f32; 2] = [-9.0, 30.0];
const GROWL_LIMITS: [f32; 2] = [0.75, 0.55];
// What is under this behind it is no sound of a guitar
const RUMBLE_HZ: f32 = 30.0;

// Added across Depth, Horn and Drive (evenly spaced points), so that the pedal is about as loud
// as switched off wherever they stand, for a guitar at `PEDAL_DI_DB`
const DEPTH_TRIM_DB: &[f32] = &[-0.8, 0.2, 1.3, 2.4, 3.3];
const HORN_TRIM_DB: &[f32] = &[5.0, 2.8, 0.0, 1.7, 2.7];
const DRIVE_TRIM_DB: &[f32] = &[9.0, -0.3, -8.4, -13.8, -16.7];

// How fast Depth is followed: the pitch bends while the horn's swing changes
const DEPTH_SMOOTH_MS: f32 = 150.0;

// A delay is read at least this many samples back
const NEAREST: f64 = 2.0;

// How long the delays and the filters hear what is played before anything of them is heard: the
// longest way a sound takes through the cabinet is under 3 ms
const FILL_MS: f32 = 6.0;

/// The pedal works in pieces of at most this many samples
const PIECE: usize = 32;

/// What the dials say, read once per call. The pedal smooths the values itself
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotarySettings {
    pub on: bool,
    /// The fast speed instead of the slow one
    pub fast: bool,
    /// Both speeds together, 0.0 to 1.0, 0.5 the cabinet's own
    pub speed: f32,
    /// How long the rotors take from one speed to the other, 0.0 to 1.0, 0.5 the cabinet's own
    pub ramp: f32,
    /// How much of the movement is heard, 0.0 to 1.0
    pub depth: f32,
    /// The horn against the drum, 0.0 to 1.0
    pub horn: f32,
    /// The More side's: how hard the cabinet's amplifier is pushed, 0.0 for not at all
    pub drive: f32,
}

impl Default for RotarySettings {
    fn default() -> Self {
        Self { on: false, fast: false, speed: 0.5, ramp: 0.5, depth: 0.5, horn: 0.5, drive: 0.0 }
    }
}

/// `1.0` at 0.5, `span` at 1.0 and one over it at 0.0
fn spread(span: f32, position: f32) -> f32 {
    span.powf(2.0 * position.clamp(0.0, 1.0) - 1.0)
}

/// A switch whose sound starts from nothing: that hears the input for a moment (`FILL_MS`) before
/// it is faded in, so that none of it jumps from silence to what is played while it is heard
struct Entrance {
    mix: Fade,
    fill: u32,
    // Samples to go until it fades in
    left: u32,
    running: bool,
}

impl Entrance {
    fn new() -> Self {
        Self { mix: Fade::new(), fill: 0, left: 0, running: false }
    }

    fn set_sample_rate(&mut self, sample_rate: f32) {
        self.mix.set_sample_rate(sample_rate);
        self.fill = (FILL_MS * 0.001 * sample_rate) as u32;
        self.stop();
    }

    /// Out at once, for when nothing is heard of it
    fn stop(&mut self) {
        self.mix.snap(false);
        self.running = false;
    }

    /// Whether it starts now, and what it switches must start from nothing
    fn starts(&mut self, on: bool) -> bool {
        let starts = on && !self.running;
        if starts {
            self.running = true;
            self.left = self.fill;
        }
        starts
    }

    /// The share of what it switches in the next sample. It sets out and arrives gently: the drum's
    /// low notes come later than the input's, and a straight line's corners between the two tick
    fn next(&mut self, on: bool) -> f32 {
        if on && self.left > 0 {
            self.left -= 1;
            return 0.0;
        }
        let mix = self.mix.next(on);
        self.running = on || !self.mix.is_out();
        mix * mix * (3.0 - 2.0 * mix)
    }
}

/// What turns: the horn or the drum
struct Rotor {
    // Slow and fast, in turns a second
    speeds_hz: [f32; 2],
    // How long it takes to speed up and to slow down
    ramps_s: [f32; 2],
    // Where in its turn it is, 0.0 to 1.0, and how fast it turns. In f64: at the highest
    // sample rates the steps are too small for f32
    turn: f64,
    hz: f64,
    samples_a_second: f64,
    seconds_a_sample: f64,
    // Where its speed is going, and how much of the way it goes in a sample, up and down
    target_hz: f64,
    coeffs: [f64; 2],
}

impl Rotor {
    fn new(speeds_hz: [f32; 2], ramps_s: [f32; 2]) -> Self {
        Self {
            speeds_hz,
            ramps_s,
            turn: 0.0,
            hz: 0.0,
            samples_a_second: 48_000.0,
            seconds_a_sample: 1.0 / 48_000.0,
            target_hz: 0.0,
            coeffs: [1.0; 2],
        }
    }

    fn follow(&mut self, settings: &RotarySettings) {
        let own = self.speeds_hz[usize::from(settings.fast)];
        self.target_hz = (own * spread(SPEED_SPAN, settings.speed)) as f64;
        let slower = spread(RAMP_SPAN, settings.ramp);
        self.coeffs = self
            .ramps_s
            .map(|ramp_s| -(-1.0 / ((ramp_s * slower) as f64 * self.samples_a_second)).exp_m1());
    }

    /// At the speed it is going to at once, for when nothing was heard of it
    fn start(&mut self) {
        self.turn = 0.0;
        self.hz = self.target_hz;
    }

    /// One sample on
    fn step(&mut self) {
        let coeff = self.coeffs[usize::from(self.target_hz < self.hz)];
        self.hz += coeff * (self.target_hz - self.hz);
        self.turn += self.hz * self.seconds_a_sample;
        if self.turn >= 1.0 {
            self.turn -= 1.0;
        }
    }

    /// How far it faces a microphone `mic` turns from the front (1.0 straight, -1.0 away), and how
    /// far a wall a quarter turn on
    fn faces(&self, mic: f32) -> (f32, f32) {
        let wrapped = |turn: f32| if turn >= 1.0 { turn - 1.0 } else { turn };
        let turn = wrapped(self.turn as f32 + if mic > 0.0 { 1.0 - mic } else { -mic });
        (sine_of(wrapped(turn + 0.25)), sine_of(turn))
    }
}

/// The two halves of the sound, whose difference has every frequency at its level: two one-poles
/// in a row each, in f64
#[derive(Default)]
struct Split {
    ic1: f64,
    ic2: f64,
    a1: f64,
    a2: f64,
    a3: f64,
}

impl Split {
    fn set_sample_rate(&mut self, sample_rate: f32) {
        let g = (std::f64::consts::PI * SPLIT_HZ as f64 / sample_rate as f64).tan();
        self.a1 = 1.0 / (1.0 + g * (g + 2.0));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    fn reset(&mut self) {
        (self.ic1, self.ic2) = (0.0, 0.0);
    }

    /// What is under `SPLIT_HZ` and what is over it
    fn process(&mut self, input: f32) -> (f32, f32) {
        let input = input as f64;
        let v3 = input - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let low = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1 + ANTI_DENORMAL as f64;
        self.ic2 = 2.0 * low - self.ic2 + ANTI_DENORMAL as f64;
        (low as f32, (input - 2.0 * v1 - low) as f32)
    }
}

/// The cabinet's own tube amplifier: one soft clipper, at a raised rate. With Drive at 0 it is
/// not there
struct Growl {
    clipper: AsymClipper,
    oversampler: Oversampler,
    // Samples it clips at per sample it is called with: 1 in front of the amp, whose
    // oversampling it is inside
    factor: usize,
    rumble: OnePoleHp,
    gain: Dial,
    level: Dial,
    entrance: Entrance,
}

impl Growl {
    fn new() -> Self {
        let mut clipper = AsymClipper::new();
        clipper.set_limits(GROWL_LIMITS[0], GROWL_LIMITS[1]);
        clipper.set_second_order(true);
        clipper.reset(0.0);
        Self {
            clipper,
            oversampler: Oversampler::new(),
            factor: 1,
            rumble: OnePoleHp::new(),
            gain: Dial::new(),
            level: Dial::new(),
            entrance: Entrance::new(),
        }
    }

    fn set_sample_rate(&mut self, sample_rate: f32, oversampled_here: bool) {
        let factor = factor_for(sample_rate);
        self.oversampler.set_factor(factor);
        self.factor = if oversampled_here { factor } else { 1 };
        self.rumble.set(RUMBLE_HZ, sample_rate);
        self.gain.set_sample_rate(sample_rate);
        self.level.set_sample_rate(sample_rate);
        self.entrance.set_sample_rate(sample_rate);
    }

    /// `block` is at most `PIECE` samples
    fn process(&mut self, drive: f32, block: &mut [f32]) {
        let on = drive > 0.0;
        if !self.entrance.running && !on {
            return;
        }
        // On its way out it stays where it was
        let gain_db = lerp(GROWL_DB[0], GROWL_DB[1], drive);
        let gain = if on { db_to_gain(gain_db) } else { self.gain.value() };
        let level = if on { db_to_gain(curve(DRIVE_TRIM_DB, drive)) } else { self.level.value() };
        if self.entrance.starts(on) {
            self.gain.snap(gain);
            self.level.snap(level);
            self.clipper.reset(0.0);
            self.oversampler.reset();
            self.rumble.reset();
        }
        let mut wet = [0.0f32; PIECE];
        let wet = &mut wet[..block.len()];
        for (wet, &sample) in wet.iter_mut().zip(block.iter()) {
            *wet = self.gain.next(gain) * sample;
        }
        if self.factor == 1 {
            for sample in wet.iter_mut() {
                *sample = self.clipper.process(*sample);
            }
        } else {
            let mut high = [0.0f32; PIECE * MAX_FACTOR];
            let high = &mut high[..wet.len() * self.factor];
            self.oversampler.upsample(wet, high);
            for sample in high.iter_mut() {
                *sample = self.clipper.process(*sample);
            }
            self.oversampler.downsample(high, wet);
        }
        for (sample, &wet) in block.iter_mut().zip(wet.iter()) {
            let wet = self.level.next(level) * self.rumble.process(wet);
            *sample += self.entrance.next(on) * (wet - *sample);
        }
    }
}

pub struct Rotary {
    growl: Growl,
    split: Split,
    ring: Biquad,
    top: Biquad,
    // What the horn and the drum give out, before they move it
    horn_line: ModLine,
    drum_line: ModLine,
    horn: Rotor,
    drum: Rotor,
    // One a microphone
    beam: [OnePoleLp; 2],
    throb: [OnePoleLp; 2],

    // Share of the pedal in the output: 1.0 on, 0.0 off, which is the input itself
    entrance: Entrance,
    // Where the dials are, on their way to the settings
    depth: Dial,
    horn_gain: Dial,
    drum_gain: Dial,

    // Samples in a millisecond
    per_ms: f64,
}

impl Rotary {
    /// Allocates every buffer the pedal will ever need, for rates up to `MAX_RATE_HZ`
    pub fn new() -> Self {
        let longest_wall = WALL_MS.iter().fold(0.0f32, |longest, &wall| longest.max(wall));
        let mut rotary = Self {
            growl: Growl::new(),
            split: Split::default(),
            ring: Biquad::new(),
            top: Biquad::new(),
            horn_line: ModLine::new(longest_wall + 2.0 * HORN_SWING_MS),
            drum_line: ModLine::new(HORN_SWING_MS + 2.0 * DRUM_SWING_MS),
            horn: Rotor::new(HORN_HZ, HORN_RAMP_S),
            drum: Rotor::new(DRUM_HZ, DRUM_RAMP_S),
            beam: [OnePoleLp::new(); 2],
            throb: [OnePoleLp::new(); 2],
            entrance: Entrance::new(),
            depth: Dial::new(),
            horn_gain: Dial::new(),
            drum_gain: Dial::new(),
            per_ms: 48.0,
        };
        rotary.set_sample_rate(48_000.0, true);
        rotary
    }

    /// The rate the pedal is called at, and whether it raises that rate itself for its amplifier
    /// (behind the cabinet) or is called at a raised rate already (in front of the amp). It starts
    /// the pedal over. Never allocates: it may be called on the audio thread when the pedal is
    /// moved between its two places
    pub fn set_sample_rate(&mut self, sample_rate: f32, oversampled_here: bool) {
        self.growl.set_sample_rate(sample_rate, oversampled_here);
        self.split.set_sample_rate(sample_rate);
        self.ring.set(BiquadCoeffs::peak(HORN_RING_HZ, 1.0, HORN_RING_DB, sample_rate));
        self.top.set(BiquadCoeffs::lowpass(HORN_TOP_HZ, 0.7, sample_rate));
        for rotor in [&mut self.horn, &mut self.drum] {
            rotor.samples_a_second = sample_rate as f64;
            rotor.seconds_a_sample = 1.0 / sample_rate as f64;
        }
        for (beam, throb) in self.beam.iter_mut().zip(&mut self.throb) {
            beam.set(BEAM_HZ, sample_rate);
            throb.set(THROB_HZ, sample_rate);
        }
        self.entrance.set_sample_rate(sample_rate);
        self.depth.set_time(DEPTH_SMOOTH_MS, sample_rate);
        self.horn_gain.set_sample_rate(sample_rate);
        self.drum_gain.set_sample_rate(sample_rate);
        self.per_ms = 0.001 * sample_rate as f64;
    }

    /// As after a long time switched off. Does not allocate
    pub fn reset(&mut self) {
        self.entrance.stop();
    }

    /// For a pedal that is switched on after nothing was heard of it
    fn start(&mut self, settings: &RotarySettings, [horn_gain, drum_gain]: [f32; 2]) {
        self.growl.entrance.stop();
        self.split.reset();
        self.ring.reset();
        self.top.reset();
        self.horn_line.keep_newest(0);
        self.drum_line.keep_newest(0);
        self.horn.start();
        self.drum.start();
        for filter in self.beam.iter_mut().chain(&mut self.throb) {
            filter.reset();
        }
        self.depth.snap(settings.depth.clamp(0.0, 1.0));
        self.horn_gain.snap(horn_gain);
        self.drum_gain.snap(drum_gain);
    }

    /// In front of the amp: one channel, at the amp's oversampled rate
    pub fn process_mono(&mut self, settings: &RotarySettings, block: &mut [f32]) {
        self.process(settings, ONE_MIC, [block]);
    }

    /// Behind the cabinet: two channels at the host's rate
    pub fn process_stereo(
        &mut self,
        settings: &RotarySettings,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        debug_assert_eq!(left.len(), right.len());
        let len = left.len().min(right.len());
        self.process(settings, TWO_MICS, [&mut left[..len], &mut right[..len]]);
    }

    /// What microphone number `channel`, `mic` turns from the front, hears of the horn and the drum
    #[inline]
    fn heard(&mut self, channel: usize, mic: f32, depth: f32) -> (f32, f32) {
        let (front, side) = self.horn.faces(mic);
        let swing = self.per_ms * (HORN_SWING_MS * depth) as f64;
        // What is under the beam and what is in it, over the ways the horn is heard
        let (mut under, mut beam) = (0.0, 0.0);
        for (wall, facing) in [front, side, -front, -side].into_iter().enumerate() {
            let away = 0.5 - 0.5 * facing;
            let later = self.per_ms * WALL_MS[wall] as f64;
            let heard = self.horn_line.read(NEAREST + later + swing * (1.0 - facing as f64));
            // The walls are heard of as much as of the movement: a cabinet that stands still is
            // no comb filter
            let level = if wall == 0 { 1.0 } else { WALL_LEVEL[wall] * depth };
            under += level * (1.0 - HORN_LOSS[0] * depth * away) * heard;
            beam += level * (1.0 - HORN_LOSS[1] * depth * away * (2.0 - away)) * heard;
        }
        let horn = self.beam[channel].process(under - beam) + beam;

        // The drum turns the other way, and is as far away as the horn is on the average
        let (facing, _) = self.drum.faces(-mic);
        let away = 0.5 - 0.5 * facing;
        let own = self.per_ms * (DRUM_SWING_MS * depth) as f64;
        let heard = self.drum_line.read(NEAREST + swing + own * (1.0 - facing as f64));
        let round = (1.0 - DRUM_LOSS[0] * depth * away) * heard;
        let throb = (1.0 - DRUM_LOSS[1] * depth * away) * heard;
        (horn, self.throb[channel].process(round - throb) + throb)
    }

    fn process<const N: usize>(
        &mut self,
        settings: &RotarySettings,
        mics: [f32; N],
        mut channels: [&mut [f32]; N],
    ) {
        if !self.entrance.running && !settings.on {
            return;
        }
        let (depth, horn) = (settings.depth.clamp(0.0, 1.0), settings.horn.clamp(0.0, 1.0));
        let trim_db = curve(DEPTH_TRIM_DB, depth) + curve(HORN_TRIM_DB, horn);
        let down_db = |position: f32| BALANCE_DB * (2.0 * position - 1.0).max(0.0).powi(2);
        let gains = [1.0 - horn, horn].map(|position| db_to_gain(trim_db - down_db(position)));
        self.horn.follow(settings);
        self.drum.follow(settings);

        let len = channels[0].len();
        let mut done = 0;
        while done < len {
            if self.entrance.starts(settings.on) {
                self.start(settings, gains);
            }
            let piece = PIECE.min(len - done);
            let mut input = [0.0f32; PIECE];
            let input = &mut input[..piece];
            for (index, sample) in input.iter_mut().enumerate() {
                *sample = middle(&channels, done + index);
            }
            self.growl.process(settings.drive.clamp(0.0, 1.0), input);
            for (index, &sample) in input.iter().enumerate() {
                let (low, high) = self.split.process(sample);
                let high = self.top.process(self.ring.process(high as f64)) as f32;
                let depth = self.depth.next(depth);
                let horn_gain = self.horn_gain.next(gains[0]);
                let drum_gain = self.drum_gain.next(gains[1]);
                let mix = self.entrance.next(settings.on);
                for (number, channel) in channels.iter_mut().enumerate() {
                    let (horn, drum) = self.heard(number, mics[number], depth);
                    // The two halves are a half turn apart where they meet (`Split`)
                    let heard = drum_gain * drum - horn_gain * horn;
                    let sample = &mut channel[done + index];
                    *sample += mix * (heard - *sample);
                }
                self.horn_line.push(high);
                self.drum_line.push(low);
                self.horn.step();
                self.drum.step();
                if !self.entrance.running {
                    // Faded out: what is left of the block is the input
                    return;
                }
            }
            done += piece;
        }
    }

    /// Address and capacity of every buffer, for checking that nothing is allocated anew
    #[cfg(test)]
    pub(crate) fn buffers(&self) -> Vec<(usize, usize)> {
        vec![self.horn_line.buffer(), self.drum_line.buffer()]
    }
}

impl EffectSettings for RotarySettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

impl Effect for Rotary {
    type Settings = RotarySettings;

    fn new() -> Self {
        Rotary::new()
    }

    fn set_up(&mut self, zone: Zone, rates: Rates) {
        self.set_sample_rate(rates.in_zone(zone), zone == Zone::Back);
    }

    fn put_away(&mut self) {
        self.reset();
    }

    /// Always: what is in it is 3 ms long, which is no tail
    fn is_idle(&self) -> bool {
        true
    }

    fn process_front(&mut self, settings: &RotarySettings, block: &mut [f32]) {
        self.process_mono(settings, block);
    }

    fn process_back(&mut self, settings: &RotarySettings, left: &mut [f32], right: &mut [f32]) {
        self.process_stereo(settings, left, right);
    }
}

#[cfg(test)]
mod tests;
