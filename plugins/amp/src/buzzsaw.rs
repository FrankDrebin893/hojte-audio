//! Buzzsaw pedal: a grinding wall of metal distortion. Two clippers in a row, a notch of silence
//! round zero that makes what is left buzz, and behind them two dials that push the growl at the
//! bottom (Low) and the bite in the upper mids (High) a long way. With Dist up to 5 what is left
//! between the notes falls into that notch; further up the gain lifts it over, hum and all. Four
//! dials, Dist, Low, High and Level, and Tight on its More side

use crate::dsp::filters::{Biquad, BiquadCoeffs, GlidingBiquad, OnePoleHp, OnePoleLp};
use crate::dsp::pair::Pair;
use crate::dsp::shaper::{AsymClipper, HardClipper};
use crate::dsp::{curve, db_to_gain, lerp, Ramp};
use crate::effect::EffectSettings;
use crate::stomp::{pole, sweep, Dials, Stomp, Voice};

/// Gain into the first clipper in dB with Dist at 0 and at 10
const DIST_DB: [f32; 2] = [10.0, 44.0];
/// Gain into the second clipper in dB
const SECOND_DB: f32 = 18.0;

/// Middle of the broad lift of the mids in front of the clipping
const PUSH_HZ: f32 = 900.0;
/// How much it lifts them
const PUSH_DB: f32 = 6.0;

/// Where the first clipper tops out, upwards and downwards
const FIRST_LIMITS: [f32; 2] = [0.45, 0.6];
/// Where the second one does
const SECOND_LIMITS: [f32; 2] = [0.5, 0.5];

/// What the second clipper gives out is silenced up to the first of these, and has lost the second
/// of them from a little above it on
const CORE: [f32; 2] = [0.05, 0.065];

/// Corner of the low cut in front of the clipping (two poles) with Tight at Off and at 10
const TIGHT_HZ: [f32; 2] = [45.0, 320.0];

/// Between the clippers: what the first leaves of an offset is taken out, and its fizz
const BETWEEN_HZ: [f32; 2] = [70.0, 6000.0];

/// Middle of the peak Low turns
const GROWL_HZ: f32 = 105.0;
/// How narrow that peak is
const GROWL_Q: f32 = 0.7;
/// How high it is with Low at 0 and at 10
const GROWL_DB: [f32; 2] = [-4.0, 18.0];

/// What is under this is no sound of a guitar, and behind the clipping it is taken out
const RUMBLE_HZ: f32 = 30.0;

/// Middles of the two peaks side by side that High turns
const BITE_HZ: [f32; 2] = [960.0, 1300.0];
/// How narrow each of them is
const BITE_Q: f32 = 1.4;
/// How high each is with High at 0 and at 10
const BITE_DB: [f32; 2] = [-4.0, 9.0];

/// The top is rounded off here, steeply
const FIZZ_HZ: f32 = 6000.0;
/// The two sections that do it, a fourth-order Butterworth together
const FIZZ_Q: [f32; 2] = [0.5412, 1.3066];

/// Output gain in dB with Level at 0 and at 10
const LEVEL_DB: [f32; 2] = [-20.0, 20.0];

/// Added across Dist (evenly spaced points), so that the pedal is about as loud as switched off at
/// Level 5 wherever it stands, for a guitar at `PEDAL_DI_DB`. Tight needs none
const DIST_TRIM_DB: &[f32] = &[-15.8, -16.7, -17.2, -17.6, -17.8];
/// The same across Low
const LOW_TRIM_DB: &[f32] = &[0.7, 0.4, 0.0, -0.7, -1.8];
/// The same across High
const HIGH_TRIM_DB: &[f32] = &[3.9, 2.3, 0.0, -3.2, -7.0];
/// And this much with Low and High both at the same end, as much less with them at opposite ones:
/// the loudness of two peaks is not the sum of what each of them does on its own
const BOTH_TRIM_DB: f32 = 0.8;

/// What the pedal is told: its switch and its dials, 0.0 to 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuzzsawSettings {
    pub on: bool,
    pub dist: f32,
    pub low: f32,
    pub high: f32,
    pub level: f32,
    /// The More side's: how much of the low end is kept out of the clipping, 0.0 for none
    pub tight: f32,
}

impl Default for BuzzsawSettings {
    fn default() -> Self {
        Self { on: false, dist: 0.5, low: 0.5, high: 0.5, level: 0.5, tight: 0.0 }
    }
}

impl EffectSettings for BuzzsawSettings {
    fn is_on(&self) -> bool {
        self.on
    }

    fn pushes_the_amp(&self) -> bool {
        self.on
    }
}

/// The pedal as the chain plays it
pub type Buzzsaw = Stomp<BuzzsawVoice>;

/// One channel of the pedal
pub struct BuzzsawVoice {
    rate: f32,
    tight: [OnePoleHp; 2],
    tight_coeff: Ramp,
    push: Biquad,
    gain: Ramp,
    first: AsymClipper,
    between: (OnePoleHp, OnePoleLp),
    second: AsymClipper,
    core: HardClipper,
    // The last sample into `core`, whose output is a sample late
    last: f32,
    rumble: OnePoleHp,
    growl: GlidingBiquad,
    bite: [GlidingBiquad; 2],
    fizz: [Biquad; 2],
    level: Ramp,
}

fn clipper([up, down]: [f32; 2]) -> AsymClipper {
    let mut clipper = AsymClipper::new();
    clipper.set_limits(up, down);
    clipper.set_second_order(true);
    clipper.reset(0.0);
    clipper
}

impl Voice for BuzzsawVoice {
    type Settings = BuzzsawSettings;

    fn new() -> Self {
        let mut core = HardClipper::new();
        core.set_shape(CORE[0], CORE[1]);
        core.reset(0.0);
        Self {
            rate: 176_400.0,
            tight: [OnePoleHp::new(); 2],
            tight_coeff: Ramp::new(0.0),
            push: Biquad::new(),
            gain: Ramp::new(1.0),
            first: clipper(FIRST_LIMITS),
            between: (OnePoleHp::new(), OnePoleLp::new()),
            second: clipper(SECOND_LIMITS),
            core,
            last: 0.0,
            rumble: OnePoleHp::new(),
            growl: GlidingBiquad::new(),
            bite: [GlidingBiquad::new(); 2],
            fizz: [Biquad::new(); 2],
            level: Ramp::new(1.0),
        }
    }

    fn dials(settings: &BuzzsawSettings) -> Dials {
        let &BuzzsawSettings { dist, low, high, level, tight, .. } = settings;
        [dist, low, high, level, tight, 0.0]
    }

    fn set_sample_rate(&mut self, rate: f32) {
        self.rate = rate;
        self.push.set(BiquadCoeffs::peak(PUSH_HZ, 0.5, PUSH_DB, rate));
        self.between.0.set(BETWEEN_HZ[0], rate);
        self.between.1.set(BETWEEN_HZ[1], rate);
        self.rumble.set(RUMBLE_HZ, rate);
        for (section, q) in self.fizz.iter_mut().zip(FIZZ_Q) {
            section.set(BiquadCoeffs::lowpass(FIZZ_HZ, q, rate));
        }
        self.reset();
    }

    fn reset(&mut self) {
        for filter in &mut self.tight {
            filter.reset();
        }
        self.push.reset();
        self.between.0.reset();
        self.between.1.reset();
        self.first.reset(0.0);
        self.second.reset(0.0);
        self.core.reset(0.0);
        self.last = 0.0;
        self.rumble.reset();
        self.growl.reset();
        for filter in &mut self.bite {
            filter.reset();
        }
        for filter in &mut self.fizz {
            filter.reset();
        }
    }

    fn set(&mut self, dials: &Dials, steps: u32) {
        let [dist, low, high, level, tight, _] = *dials;
        self.gain.set_target(db_to_gain(lerp(DIST_DB[0], DIST_DB[1], dist)), steps);
        self.tight_coeff.set_target(pole(sweep(TIGHT_HZ, tight), self.rate), steps);
        let growl_db = lerp(GROWL_DB[0], GROWL_DB[1], low);
        self.growl.set(BiquadCoeffs::peak(GROWL_HZ, GROWL_Q, growl_db, self.rate), steps);
        let bite_db = lerp(BITE_DB[0], BITE_DB[1], high);
        for (filter, hz) in self.bite.iter_mut().zip(BITE_HZ) {
            filter.set(BiquadCoeffs::peak(hz, BITE_Q, bite_db, self.rate), steps);
        }
        let level_db = lerp(LEVEL_DB[0], LEVEL_DB[1], level)
            + curve(DIST_TRIM_DB, dist)
            + curve(LOW_TRIM_DB, low)
            + curve(HIGH_TRIM_DB, high)
            + BOTH_TRIM_DB * (2.0 * low - 1.0) * (2.0 * high - 1.0);
        self.level.set_target(db_to_gain(level_db), steps);
    }

    fn process(&mut self, block: &mut [f32]) {
        let second_gain = db_to_gain(SECOND_DB);
        debug_assert!(block.len().is_multiple_of(2));
        for pair in block.as_chunks_mut::<2>().0 {
            for sample in pair.iter_mut() {
                let tight = self.tight_coeff.next();
                let mut signal = *sample;
                for filter in &mut self.tight {
                    filter.set_coeff(tight);
                    signal = filter.process(signal);
                }
                *sample = self.push.process(signal as f64) as f32 * self.gain.next();
            }
            let clipped = self.first.process_pair(Pair::new(pair[0] as f64, pair[1] as f64));
            let mut between = [clipped.first() as f32, clipped.second() as f32];
            for sample in &mut between {
                let centred = self.between.0.process(*sample);
                *sample = self.between.1.process(centred) * second_gain;
            }
            let clipped = self.second.process_pair(Pair::new(between[0] as f64, between[1] as f64));
            // What is over the core: the signal less itself held under `CORE`. The clipper gives
            // that out a sample late, so the signal waits for it
            let [first, second] = [clipped.first() as f32, clipped.second() as f32];
            let small = self.core.process_pair([first, second]);
            let cored = [self.last - small[0], first - small[1]];
            self.last = second;
            for (sample, cored) in pair.iter_mut().zip(cored) {
                let mut signal = self.growl.process(self.rumble.process(cored) as f64);
                for filter in &mut self.bite {
                    signal = filter.process(signal);
                }
                for filter in &mut self.fizz {
                    signal = filter.process(signal);
                }
                *sample = signal as f32 * self.level.next();
            }
        }
    }
}
