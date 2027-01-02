//! Distortion pedal: hard and thick. All of the guitar goes into one firm clipper, with no clean
//! signal beside it (the Drive keeps some up to Drive 6). What makes its character is that the
//! gain in front of the clipper cannot be both high and wide: with little Dist it is bright and
//! gritty, and the further it is turned up the more it narrows round 1 kHz, which makes it thick
//! instead of fizzy. Three dials, Dist, Tone and Level, and Tight on its More side

use crate::dsp::filters::{Biquad, BiquadCoeffs, OnePoleHp, OnePoleLp};
use crate::dsp::shaper::HardClipper;
use crate::dsp::{curve, db_to_gain, lerp, Ramp};
use crate::effect::EffectSettings;
use crate::stomp::{pole, sweep, Dials, Stomp, Voice};

/// Gain into the clipper in dB with Dist at 0 and at 10, for the low end
const LOW_DB: [f32; 2] = [16.0, 50.0];
/// The same for what is over `EDGE_HZ`
const EDGE_DB: [f32; 2] = [26.0, 62.0];
/// Where the gain goes over from the one to the other
const EDGE_HZ: f32 = 1500.0;

/// The gain times the bandwidth it is had at, in Hz: where the gain falls off again is this over
/// the gain at the top, within `BAND_HZ`
const GAIN_BANDWIDTH_HZ: f32 = 0.6e6;
/// The lowest and the highest place the gain may fall off at
const BAND_HZ: [f32; 2] = [900.0, 12_000.0];

/// The clipper is straight up to here
const KNEE: f32 = 0.30;
/// And gives out no more than this, a short bend over the knee
const CEILING: f32 = 0.42;

/// Corner of the low cut in front of the clipping (two poles) with Tight at Off and at 10
const TIGHT_HZ: [f32; 2] = [30.0, 320.0];

/// Corner of the low-pass behind the clipping with Tone at 0 and at 10
const TONE_HZ: [f32; 2] = [500.0, 8000.0];
/// Corner of the low-pass behind it that is always there, which takes the fizz
const FIZZ_HZ: f32 = 7500.0;

/// What is under this is no sound of a guitar, and behind the clipping it is taken out
const RUMBLE_HZ: f32 = 30.0;

/// Output gain in dB with Level at 0 and at 10
const LEVEL_DB: [f32; 2] = [-20.0, 20.0];

/// Added across Dist (evenly spaced points), so that the pedal is about as loud as switched off at
/// Level 5 wherever it stands, for a guitar at `PEDAL_DI_DB`. Tight needs none
const DIST_TRIM_DB: &[f32] = &[-11.1, -12.5, -13.1, -13.4, -13.7];
/// The same across Tone
const TONE_TRIM_DB: &[f32] = &[4.5, 1.9, 0.0, -1.2, -1.8];

/// What the pedal is told: its switch and its dials, 0.0 to 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistortionSettings {
    pub on: bool,
    pub dist: f32,
    pub tone: f32,
    pub level: f32,
    /// The More side's: how much of the low end is kept out of the clipping, 0.0 for none
    pub tight: f32,
}

impl Default for DistortionSettings {
    fn default() -> Self {
        Self { on: false, dist: 0.5, tone: 0.5, level: 0.5, tight: 0.0 }
    }
}

impl EffectSettings for DistortionSettings {
    fn is_on(&self) -> bool {
        self.on
    }

    fn pushes_the_amp(&self) -> bool {
        self.on
    }
}

/// The pedal as the chain plays it
pub type Distortion = Stomp<DistortionVoice>;

/// One channel of the pedal
pub struct DistortionVoice {
    rate: f32,
    tight: [OnePoleHp; 2],
    tight_coeff: Ramp,
    edge: OnePoleHp,
    // How much of what is over `EDGE_HZ` is added to the rest
    edge_share: Ramp,
    band: OnePoleLp,
    band_coeff: Ramp,
    gain: Ramp,
    clipper: HardClipper,
    rumble: OnePoleHp,
    tone: OnePoleLp,
    tone_coeff: Ramp,
    fizz: Biquad,
    level: Ramp,
}

impl Voice for DistortionVoice {
    type Settings = DistortionSettings;

    fn new() -> Self {
        let mut clipper = HardClipper::new();
        clipper.set_shape(KNEE, CEILING);
        clipper.reset(0.0);
        Self {
            rate: 176_400.0,
            tight: [OnePoleHp::new(); 2],
            tight_coeff: Ramp::new(0.0),
            edge: OnePoleHp::new(),
            edge_share: Ramp::new(0.0),
            band: OnePoleLp::new(),
            band_coeff: Ramp::new(1.0),
            gain: Ramp::new(1.0),
            clipper,
            rumble: OnePoleHp::new(),
            tone: OnePoleLp::new(),
            tone_coeff: Ramp::new(1.0),
            fizz: Biquad::new(),
            level: Ramp::new(1.0),
        }
    }

    fn dials(settings: &DistortionSettings) -> Dials {
        let &DistortionSettings { dist, tone, level, tight, .. } = settings;
        [dist, tone, level, tight, 0.0, 0.0]
    }

    fn set_sample_rate(&mut self, rate: f32) {
        self.rate = rate;
        self.edge.set(EDGE_HZ, rate);
        self.rumble.set(RUMBLE_HZ, rate);
        self.fizz.set(BiquadCoeffs::lowpass(FIZZ_HZ, 0.707, rate));
        self.reset();
    }

    fn reset(&mut self) {
        for filter in self.tight.iter_mut().chain([&mut self.edge, &mut self.rumble]) {
            filter.reset();
        }
        self.band.reset();
        self.tone.reset();
        self.fizz.reset();
        self.clipper.reset(0.0);
    }

    fn set(&mut self, dials: &Dials, steps: u32) {
        let [dist, tone, level, tight, ..] = *dials;
        let low = db_to_gain(lerp(LOW_DB[0], LOW_DB[1], dist));
        let edge = db_to_gain(lerp(EDGE_DB[0], EDGE_DB[1], dist));
        let band_hz = (GAIN_BANDWIDTH_HZ / edge).clamp(BAND_HZ[0], BAND_HZ[1]);
        self.gain.set_target(low, steps);
        self.edge_share.set_target(edge / low - 1.0, steps);
        self.band_coeff.set_target(pole(band_hz, self.rate), steps);
        self.tight_coeff.set_target(pole(sweep(TIGHT_HZ, tight), self.rate), steps);
        self.tone_coeff.set_target(pole(sweep(TONE_HZ, tone), self.rate), steps);
        let level_db = lerp(LEVEL_DB[0], LEVEL_DB[1], level)
            + curve(DIST_TRIM_DB, dist)
            + curve(TONE_TRIM_DB, tone);
        self.level.set_target(db_to_gain(level_db), steps);
    }

    fn process(&mut self, block: &mut [f32]) {
        for sample in block {
            let tight = self.tight_coeff.next();
            let mut signal = *sample;
            for filter in &mut self.tight {
                filter.set_coeff(tight);
                signal = filter.process(signal);
            }
            let edged = signal + self.edge_share.next() * self.edge.process(signal);
            self.band.set_coeff(self.band_coeff.next());
            let driven = self.band.process(edged) * self.gain.next();
            let clipped = self.rumble.process(self.clipper.process(driven));
            self.tone.set_coeff(self.tone_coeff.next());
            let toned = self.fizz.process(self.tone.process(clipped) as f64) as f32;
            *sample = toned * self.level.next();
        }
    }
}
