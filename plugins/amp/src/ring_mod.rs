//! Ring Mod pedal: the guitar multiplied by a steady tone. Every note comes out as two others, one
//! as far over the tone as the note is high and one as far under it, which belong to no key: bells,
//! robots and broken radios. With the tone under about 30 Hz it is no tone but a shake. Without a
//! note there is nothing to multiply, so the tone itself is never heard. Three dials, Freq, Mix
//! and Level, and on its More side Sweep, which has the tone wander, and how fast (Speed)

use crate::dsp::filters::OnePoleHp;
use crate::dsp::{curve, db_to_gain, lerp, Ramp};
use crate::effect::EffectSettings;
use crate::stomp::{sweep, Dials, Stomp, Voice};
use std::f32::consts::{FRAC_PI_2, SQRT_2};

/// The tone with Freq at 0 and at 10
const FREQ_HZ: [f32; 2] = [20.0, 4000.0];

/// How far the tone wanders to either side of Freq with Sweep at 10, in octaves, and how many
/// times a second it goes there and back with Speed at 0 and at 10
const SWEEP_OCTAVES: f32 = 1.0;
const SPEED_HZ: [f32; 2] = [0.2, 10.0];

/// A note near the tone comes out as one near 0 Hz. What is under this is no sound of a guitar,
/// and is taken out
const RUMBLE_HZ: f32 = 30.0;

/// Output gain in dB with Level at 0 and at 10
const LEVEL_DB: [f32; 2] = [-12.0, 12.0];

/// Added to what was multiplied across Freq (evenly spaced points), so that with Level at 5 it is
/// about as loud as the guitar: the higher the tone, the more of what comes out lies where the
/// ear hears best
const FREQ_TRIM_DB: &[f32] = &[0.0, 0.0, 0.0, 0.0, 0.1, 0.2, 0.0, -0.3, -1.1, -2.2, -3.0];

/// The tone at a position of the Freq dial, in Hz
pub fn freq_hz(dial: f32) -> f32 {
    sweep(FREQ_HZ, dial)
}

/// How often the tone wanders there and back at a position of the Speed dial, in Hz
pub fn speed_hz(dial: f32) -> f32 {
    sweep(SPEED_HZ, dial)
}

/// What the pedal is told: its switch and its dials, 0.0 to 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingModSettings {
    pub on: bool,
    pub freq: f32,
    /// 0.0 the guitar alone, 1.0 what was multiplied alone
    pub mix: f32,
    pub level: f32,
    /// The More side's: how far the tone wanders, 0.0 for not at all, and how fast
    pub sweep: f32,
    pub speed: f32,
}

impl Default for RingModSettings {
    fn default() -> Self {
        Self { on: false, freq: 0.5, mix: 0.5, level: 0.5, sweep: 0.0, speed: 0.0 }
    }
}

impl EffectSettings for RingModSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

/// The pedal as the chain plays it
pub type RingMod = Stomp<RingModVoice>;

/// One channel of the pedal
pub struct RingModVoice {
    // Turns per sample at 1 Hz
    turns_per_hz: f64,
    // Where in its turn the tone is, 0.0 to 1.0, and how far ahead of that this channel hears it
    turn: f64,
    ahead: f64,
    hz: Ramp,
    // Where the wandering is in its turn, how far it goes in octaves and how fast
    wander: f64,
    octaves: Ramp,
    wander_hz: Ramp,
    rumble: OnePoleHp,
    dry: Ramp,
    wet: Ramp,
    level: Ramp,
}

/// The sine of a place in its turn
fn sine_at(turn: f64) -> f32 {
    (turn * std::f64::consts::TAU).sin() as f32
}

/// One sample on
fn step(turn: &mut f64, by: f64) {
    *turn += by;
    if *turn >= 1.0 {
        *turn -= 1.0;
    }
}

impl Voice for RingModVoice {
    type Settings = RingModSettings;

    fn new() -> Self {
        Self {
            turns_per_hz: 1.0 / 176_400.0,
            turn: 0.0,
            ahead: 0.0,
            hz: Ramp::new(FREQ_HZ[0]),
            wander: 0.0,
            octaves: Ramp::new(0.0),
            wander_hz: Ramp::new(SPEED_HZ[0]),
            rumble: OnePoleHp::new(),
            dry: Ramp::new(1.0),
            wet: Ramp::new(0.0),
            level: Ramp::new(1.0),
        }
    }

    /// The right channel hears the tone a quarter turn ahead, as with the other pedals that
    /// move the sound: what was multiplied is wide and the guitar stays in the middle
    fn take_channel(&mut self, channel: usize) {
        self.ahead = 0.25 * channel as f64;
    }

    fn dials(settings: &RingModSettings) -> Dials {
        let &RingModSettings { freq, mix, level, sweep, speed, .. } = settings;
        [freq, mix, level, sweep, speed, 0.0]
    }

    fn set_sample_rate(&mut self, rate: f32) {
        self.turns_per_hz = 1.0 / rate as f64;
        self.rumble.set(RUMBLE_HZ, rate);
        self.reset();
    }

    fn reset(&mut self) {
        self.turn = 0.0;
        self.wander = 0.0;
        self.rumble.reset();
    }

    fn set(&mut self, dials: &Dials, steps: u32) {
        let [freq, mix, level, sweep, speed, _] = *dials;
        self.hz.set_target(freq_hz(freq), steps);
        self.octaves.set_target(sweep * SWEEP_OCTAVES, steps);
        self.wander_hz.set_target(speed_hz(speed), steps);
        // The two have nothing in common, so their powers add up: a quarter of a circle keeps
        // the sum the same. Times a sine halves the power, which the root of two makes up for
        let (share, rest) = (mix * FRAC_PI_2).sin_cos();
        self.dry.set_target(if mix >= 1.0 { 0.0 } else { rest }, steps);
        self.wet.set_target(share * SQRT_2 * db_to_gain(curve(FREQ_TRIM_DB, freq)), steps);
        self.level.set_target(db_to_gain(lerp(LEVEL_DB[0], LEVEL_DB[1], level)), steps);
    }

    fn process(&mut self, block: &mut [f32]) {
        for sample in block {
            let octaves = self.octaves.next();
            let mut hz = self.hz.next();
            if octaves > 0.0 {
                hz *= (octaves * sine_at(self.wander)).exp2();
            }
            step(&mut self.wander, self.wander_hz.next() as f64 * self.turns_per_hz);
            let tone = sine_at(self.turn + self.ahead);
            step(&mut self.turn, hz as f64 * self.turns_per_hz);
            let ring = self.rumble.process(*sample * tone);
            let mixed = *sample * self.dry.next() + ring * self.wet.next();
            *sample = mixed * self.level.next();
        }
    }
}

#[cfg(test)]
mod tests;
