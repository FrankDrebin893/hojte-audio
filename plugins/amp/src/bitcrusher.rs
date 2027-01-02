//! Bitcrusher pedal: the guitar as an old games console or a cheap sampler would play it. It is
//! looked at only so many times a second (Rate) and what is seen is rounded to only so many steps
//! (Bits), and held until the next look. Few looks fold the top of the sound down into notes that
//! were never played, few steps make it buzz. Four dials, Bits, Rate, Mix and Level, and on its
//! More side Sputter and Hi cut.
//!
//! The steps reach as far as the note is loud, and come down with it: it is crushed as much while
//! it dies as when it was struck. With Sputter up they stay where they are, so a note that dies
//! has ever fewer of them left and breaks up into nothing, as it did in the machines.
//!
//! What comes out is a staircase whose every step is rounded off over four samples (`Steps`), so
//! that the folding is the pedal's own and does not change with the host's rate

use crate::dsp::filters::{OnePoleHp, OnePoleLp};
use crate::dsp::{curve, db_to_gain, lerp, Ramp};
use crate::effect::EffectSettings;
use crate::stomp::{pole, sweep, Dials, Stomp, Voice};

/// Bits with the dial at 0 and at 10
const BITS: [f32; 2] = [1.0, 12.0];
/// How the dial bends on the way: most of what is heard happens at the few bits
const BITS_BEND: f32 = 1.5;

/// Looks a second with Rate at 0 and at 10
const RATE_HZ: [f32; 2] = [500.0, 32_000.0];

/// How far the steps reach with Sputter at 10, whatever is played: about the peaks of a guitar
/// recorded with room to spare
const FIXED_REACH: f32 = 0.25;

/// How fast the steps come down after a loud note
const REACH_FALL_MS: f32 = 200.0;
/// How far they reach at the least
const REACH_FLOOR: f32 = 1e-5;

/// Corner of the low-pass (two poles) on the crushed signal with Hi cut just over Off and at 10
const HIGH_CUT_HZ: [f32; 2] = [12_000.0, 1200.0];

/// Few looks fold notes down to near 0 Hz. What is under this is no sound of a guitar, and is
/// taken out
const RUMBLE_HZ: f32 = 30.0;

/// Output gain in dB with Level at 0 and at 10
const LEVEL_DB: [f32; 2] = [-12.0, 12.0];

/// Added to the crushed signal across Bits (evenly spaced points), so that with Level at 5 it is
/// about as loud as the guitar
const BITS_TRIM_DB: &[f32] = &[-1.5, -0.3, 0.0, 0.0, 0.0];
/// The same across Rate
const RATE_TRIM_DB: &[f32] = &[1.9, 1.1, 0.5, 0.7, 0.0, 0.0, 0.0, 0.0, 0.0];

/// Added to both with Mix in the middle, across Rate, and less the nearer it is to either end: the
/// fewer the looks, the less the crushed signal has in common with the guitar it is added to
const MIX_TRIM_DB: &[f32] = &[3.1, 2.5, 2.0, 1.5, 1.0, 0.5, 0.2, 0.1, 0.0];

/// The bits at a position of the Bits dial
pub fn bits(dial: f32) -> f32 {
    lerp(BITS[0], BITS[1], dial.powf(BITS_BEND))
}

/// The looks a second at a position of the Rate dial
pub fn rate_hz(dial: f32) -> f32 {
    sweep(RATE_HZ, dial)
}

/// What the pedal is told: its switch and its dials, 0.0 to 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BitcrusherSettings {
    pub on: bool,
    pub bits: f32,
    pub rate: f32,
    /// 0.0 the guitar alone, 1.0 what was crushed alone
    pub mix: f32,
    pub level: f32,
    /// The More side's: how much of a dying note breaks up, and a low-pass on what was crushed,
    /// both 0.0 for none
    pub sputter: f32,
    pub high_cut: f32,
}

impl Default for BitcrusherSettings {
    fn default() -> Self {
        Self { on: false, bits: 0.5, rate: 0.5, mix: 0.5, level: 0.5, sputter: 0.0, high_cut: 0.0 }
    }
}

impl EffectSettings for BitcrusherSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

/// The pedal as the chain plays it
pub type Bitcrusher = Stomp<BitcrusherVoice>;

/// Samples the staircase is late
const STEPS_LATE: usize = 2;
/// Samples the crushed signal is late: to see what lies between two samples it takes the one after
/// them too
const LATE: usize = STEPS_LATE + 1;

/// A staircase without the folding a plain one has: a step falls between two samples, and the two
/// samples on either side of it are moved to what a step spread over them gives there. The spread
/// is a cubic B-spline, which has next to nothing where a plain step would fold into what is heard
#[derive(Clone, Copy, Default)]
struct Steps {
    held: f32,
    // The last samples, which a step may still move, and what the last step moves the next one by
    waiting: [f32; STEPS_LATE],
    ahead: f32,
}

impl Steps {
    /// A sample with no step since the last
    #[inline]
    fn hold(&mut self) -> f32 {
        let [out, next] = self.waiting;
        self.waiting = [next, self.held + self.ahead];
        self.ahead = 0.0;
        out
    }

    /// A step to `next`, `since` samples ago (0.0 to 1.0)
    #[inline]
    fn step(&mut self, next: f32, since: f32) -> f32 {
        // How far the spread step has come `at` samples past its middle, 0.0 to 1.0
        let risen = |at: f32| 0.5 + at * (2.0 / 3.0 + at * at * (0.125 * at - 1.0 / 3.0));
        let tail = |left: f32| (left * left) * (left * left) / 24.0;
        let height = next - self.held;
        self.held = next;
        let until = 1.0 - since;
        let out = self.waiting[0] + height * tail(since);
        self.waiting = [
            self.waiting[1] + height * (1.0 - risen(until)),
            next + self.ahead + height * (risen(since) - 1.0),
        ];
        self.ahead = -height * tail(until);
        out
    }
}

/// One channel of the pedal
pub struct BitcrusherVoice {
    rate: f32,
    // Where between two looks it is, 0.0 to 1.0, and looks a sample
    turn: f64,
    looks: Ramp,
    // The guitar's last samples
    last: [f32; LATE],
    // How far the steps reach while they follow the note, and how fast they come down a sample.
    // They follow what the pedal sees and not every sample: what makes them move is then its own
    // too, and does not fold at the host's rate
    reach: f32,
    reach_fall: f32,
    sputter: Ramp,
    // Steps from zero to the end of the reach
    count: Ramp,
    steps: Steps,
    rumble: OnePoleHp,
    high_cut: [OnePoleLp; 2],
    high_cut_coeff: Ramp,
    dry: Ramp,
    wet: Ramp,
    level: Ramp,
}

impl BitcrusherVoice {
    /// What lay between the last sample but one and the last, `since` of the way back from the last
    #[inline]
    fn seen(&self, signal: f32, since: f32) -> f32 {
        let [a, b, c] = self.last;
        let at = 1.0 - since;
        // The third-order curve through the four
        let bent = (signal - a) / 6.0 + 0.5 * (b - c);
        let bow = 0.5 * (a + c) - b;
        let slope = c - a / 3.0 - 0.5 * b - signal / 6.0;
        ((bent * at + bow) * at + slope) * at + b
    }

    /// What is held of a signal that stands at `signal`, `looks` of a look a sample
    #[inline]
    fn crushed(&mut self, signal: f32, looks: f32) -> f32 {
        let fallen = self.reach * (-self.reach_fall / looks).exp();
        self.reach = fallen.max(signal.abs()).max(REACH_FLOOR);
        let sputter = self.sputter.value();
        let mut reach = self.reach;
        if sputter > 0.0 {
            reach *= (FIXED_REACH / reach).powf(sputter);
        }
        let step = reach / self.count.value();
        (signal.clamp(-reach, reach) / step).round() * step
    }
}

impl Voice for BitcrusherVoice {
    type Settings = BitcrusherSettings;

    fn new() -> Self {
        Self {
            rate: 176_400.0,
            turn: 0.0,
            looks: Ramp::new(0.1),
            last: [0.0; LATE],
            reach: REACH_FLOOR,
            reach_fall: 0.0,
            sputter: Ramp::new(0.0),
            count: Ramp::new(1.0),
            steps: Steps::default(),
            rumble: OnePoleHp::new(),
            high_cut: [OnePoleLp::new(); 2],
            high_cut_coeff: Ramp::new(1.0),
            dry: Ramp::new(1.0),
            wet: Ramp::new(0.0),
            level: Ramp::new(1.0),
        }
    }

    fn dials(settings: &BitcrusherSettings) -> Dials {
        let &BitcrusherSettings { bits, rate, mix, level, sputter, high_cut, .. } = settings;
        [bits, rate, mix, level, sputter, high_cut]
    }

    fn set_sample_rate(&mut self, rate: f32) {
        self.rate = rate;
        self.reach_fall = 1.0 / (REACH_FALL_MS * 0.001 * rate);
        self.rumble.set(RUMBLE_HZ, rate);
        self.reset();
    }

    fn reset(&mut self) {
        self.turn = 0.0;
        self.last = [0.0; LATE];
        self.reach = REACH_FLOOR;
        self.steps = Steps::default();
        self.rumble.reset();
        for filter in &mut self.high_cut {
            filter.reset();
        }
    }

    fn set(&mut self, dials: &Dials, steps: u32) {
        let [bits_dial, rate, mix, level, sputter, high_cut] = *dials;
        self.looks.set_target(rate_hz(rate) / self.rate, steps);
        self.count.set_target((bits(bits_dial) - 1.0).exp2(), steps);
        self.sputter.set_target(sputter, steps);
        // A one-pole with a coefficient of 1 passes what it gets: that is Off
        let cut = if high_cut < 0.01 { 1.0 } else { pole(sweep(HIGH_CUT_HZ, high_cut), self.rate) };
        self.high_cut_coeff.set_target(cut, steps);
        let trim = curve(BITS_TRIM_DB, bits_dial) + curve(RATE_TRIM_DB, rate);
        self.dry.set_target(1.0 - mix, steps);
        self.wet.set_target(mix * db_to_gain(trim), steps);
        let level_db = lerp(LEVEL_DB[0], LEVEL_DB[1], level)
            + 4.0 * mix * (1.0 - mix) * curve(MIX_TRIM_DB, rate);
        self.level.set_target(db_to_gain(level_db), steps);
    }

    fn process(&mut self, block: &mut [f32]) {
        for sample in block {
            let signal = *sample;
            self.count.next();
            self.sputter.next();
            let looks = self.looks.next() as f64;
            self.turn += looks;
            let stairs = if self.turn >= 1.0 {
                self.turn -= 1.0;
                // It looked between the last sample but one and the last
                let since = (self.turn / looks) as f32;
                let crushed = self.crushed(self.seen(signal, since), looks as f32);
                self.steps.step(crushed, since)
            } else {
                self.steps.hold()
            };
            let coeff = self.high_cut_coeff.next();
            let mut wet = self.rumble.process(stairs);
            for filter in &mut self.high_cut {
                filter.set_coeff(coeff);
                wet = filter.process(wet);
            }
            // The guitar waits for the stairs
            let mixed = self.last[0] * self.dry.next() + wet * self.wet.next();
            self.last = [self.last[1], self.last[2], signal];
            *sample = mixed * self.level.next();
        }
    }
}

#[cfg(test)]
mod tests;
