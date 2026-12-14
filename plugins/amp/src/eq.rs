//! EQ pedal: three bands to shape the tone, Low and High as shelves and Mid as a bell whose
//! centre Freq sweeps, and a Low cut and a High cut in front of them. Each band's dial is 0.0 to
//! 1.0 (shown 0 to 10) around a flat middle, a band at its middle is skipped; each cut's dial is
//! Off at 0.0 and cuts more as it goes up, and a cut that is Off is skipped too. With all three
//! bands flat and both cuts Off the signal passes untouched. Runs in front of the amp on one
//! channel or behind the cabinet on two, and sounds the same in both

use crate::dsp::filters::{BiquadCoeffs, GlidingBiquad};
use crate::dsp::lerp;
use crate::effect::{Effect, EffectSettings, Rates};
use crate::order::Zone;

pub mod match_curve;
use match_curve::{band_hz, MatchCurve, BANDS, BAND_Q};

/// What a band does with its dial at either end, in dB: the dial's middle is flat
pub const GAIN_DB: f32 = 12.0;

/// The corner of the Low shelf and of the High shelf, in Hz
pub const LOW_HZ: f32 = 100.0;
pub const HIGH_HZ: f32 = 4000.0;

/// Where Mid is centred with Freq at either end, in Hz. The sweep is by octaves
pub const MID_HZ: [f32; 2] = [200.0, 5000.0];

/// Where the corner of the Low cut (a high-pass) is with its dial at the top, and just above Off,
/// in Hz, and likewise the High cut (a low-pass). The sweep is by octaves
pub const LOW_CUT_HZ: [f32; 2] = [30.0, 400.0];
pub const HIGH_CUT_HZ: [f32; 2] = [16_000.0, 2_000.0];

// The cuts have the slope of a Butterworth filter, 12 dB an octave, as the shelves do
const CUT_Q: f32 = 0.707;
// A cut dial under this is Off
const CUT_OFF: f32 = 0.01;

// Shelves with the slope of a Butterworth filter: no bump before the corner. The bell is
// wide enough to be a tone control and not a notch
const SHELF_Q: f32 = 0.707;
const MID_Q: f32 = 0.9;

// A dial this close to its middle is flat: 0.01 dB is a thousandth of a turn
const FLAT_DB: f32 = 0.01;

// A switch fades over this long, and a dial's change is followed over this long
const FADE_MS: f32 = 10.0;
const GLIDE_MS: f32 = 20.0;

// A band that has become flat runs on for this many samples after its coefficients have
// arrived at the identity: its state is then zero and it can be left out
const FLUSH: u32 = 3;

/// What a Low or High dial (0.0 to 1.0) is, in dB
pub fn band_db(dial: f32) -> f32 {
    let db = lerp(-GAIN_DB, GAIN_DB, dial.clamp(0.0, 1.0));
    if db.abs() < FLAT_DB {
        0.0
    } else {
        db
    }
}

/// Where Freq (0.0 to 1.0) puts the centre of Mid, in Hz
pub fn mid_hz(dial: f32) -> f32 {
    MID_HZ[0] * (MID_HZ[1] / MID_HZ[0]).powf(dial.clamp(0.0, 1.0))
}

/// Where Low cut (0.0 to 1.0) puts its corner, in Hz: None while it is Off (under 0.01)
pub fn low_cut_hz(dial: f32) -> Option<f32> {
    cut_hz(dial, LOW_CUT_HZ)
}

/// Where High cut (0.0 to 1.0) puts its corner, in Hz: None while it is Off (under 0.01)
pub fn high_cut_hz(dial: f32) -> Option<f32> {
    cut_hz(dial, HIGH_CUT_HZ)
}

fn cut_hz(dial: f32, [first, last]: [f32; 2]) -> Option<f32> {
    let dial = dial.clamp(0.0, 1.0);
    (dial >= CUT_OFF).then(|| first * (last / first).powf(dial))
}

/// What the knobs say, read once per call. The EQ follows the values itself
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSettings {
    pub on: bool,
    /// The dials, 0.0 to 1.0, flat at 0.5
    pub low: f32,
    pub mid: f32,
    /// The centre of Mid, 0.0 to 1.0: see `mid_hz`
    pub freq: f32,
    pub high: f32,
    /// The cuts, 0.0 to 1.0, Off at 0.0 and cutting more as they go up: see `low_cut_hz`
    pub low_cut: f32,
    pub high_cut: f32,
    /// The curve of Match (#625), set by the editor from a recording, and how much of it is
    /// applied, 0.0 to 1.0. A flat curve, or none of it, leaves the signal untouched
    pub match_curve: MatchCurve,
    pub match_amount: f32,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            on: false,
            low: 0.5,
            mid: 0.5,
            freq: 0.5,
            high: 0.5,
            low_cut: 0.0,
            high_cut: 0.0,
            match_curve: MatchCurve::FLAT,
            match_amount: 1.0,
        }
    }
}

pub struct Eq {
    // Low, Mid and High, each with a filter for either channel
    bands: [[GlidingBiquad; 2]; 3],
    // What the filters were designed for: the gain of each band in dB, and the centre of Mid.
    // NaN until designed, so that the first design is made
    designed: [f32; 4],
    // The Low cut and the High cut, each with a filter for either channel, in front of the bands.
    // A cut comes in and goes out by a crossfade of 20 ms between the signal and what the
    // filter makes of it (`cut_mix`), the filter standing at its corner all the while: a
    // glide of the coefficients between the identity and a corner near the lowest or the
    // highest end of the sweep lets the filter's state out as a bump
    cuts: [[GlidingBiquad; 2]; 2],
    // The corner each cut was designed for in Hz, 0.0 for Off; NaN until designed
    cut_designed: [f32; 2],
    // Whether the cut is asked for, and how much of it is heard (0.0 to 1.0)
    cut_on: [bool; 2],
    cut_mix: [f32; 2],
    // A band whose filter is the identity, and how many samples it still has to run before it
    // can be left out
    flat: [bool; 3],
    keep: [u32; 3],
    // Match (#625): a bell for each band of the curve, behind the three bands, with a filter for
    // either channel. What each was designed for (dB, NaN until designed), whether it is the
    // identity, and how many samples it still has to run before it can be left out
    matched: [[GlidingBiquad; 2]; BANDS],
    match_designed: [f32; BANDS],
    match_flat: [bool; BANDS],
    match_keep: [u32; BANDS],
    // Share of the pedal in its output: 0.0 switched off, 1.0 on
    mix: f32,
    fade_step: f32,
    glide_steps: u32,
    cut_step: f32,
    rate: f32,
    // Off and faded out: the signal is left alone
    idle: bool,
}

impl Eq {
    /// Allocates nothing: the filters are a few numbers each
    pub fn new() -> Self {
        let mut eq = Self {
            bands: [[GlidingBiquad::new(); 2]; 3],
            designed: [f32::NAN; 4],
            cuts: [[GlidingBiquad::new(); 2]; 2],
            cut_designed: [f32::NAN; 2],
            cut_on: [false; 2],
            cut_mix: [0.0; 2],
            flat: [true; 3],
            keep: [0; 3],
            matched: [[GlidingBiquad::new(); 2]; BANDS],
            match_designed: [f32::NAN; BANDS],
            match_flat: [true; BANDS],
            match_keep: [0; BANDS],
            mix: 0.0,
            fade_step: 1.0,
            glide_steps: 1,
            cut_step: 1.0,
            rate: 48_000.0,
            idle: true,
        };
        eq.set_sample_rate(48_000.0);
        eq
    }

    /// The rate the pedal runs at, which starts it over. Never allocates: it may be called on
    /// the audio thread when the pedal is moved between its two places
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.rate = sample_rate;
        self.fade_step = 1.0 / (FADE_MS * 0.001 * sample_rate);
        self.glide_steps = ((GLIDE_MS * 0.001 * sample_rate).round() as u32).max(1);
        self.cut_step = 1.0 / self.glide_steps as f32;
        self.reset();
    }

    /// As after a long time switched off. A pedal that is on fades in again
    pub fn reset(&mut self) {
        self.mix = 0.0;
        self.idle = true;
    }

    /// True while the pedal is off and has faded out: the next block comes out as it goes in
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// In front of the amp: one channel, at the amp's oversampled rate
    pub fn process_mono(&mut self, settings: &EqSettings, block: &mut [f32]) {
        self.process(settings, [block]);
    }

    /// Behind the cabinet: two channels at the host's rate
    pub fn process_stereo(&mut self, settings: &EqSettings, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        let len = left.len().min(right.len());
        self.process(settings, [&mut left[..len], &mut right[..len]]);
    }

    /// Designs the filters of the bands whose dials have moved, to be arrived at in `steps`
    /// samples (at once with none)
    fn design(&mut self, settings: &EqSettings, steps: u32) {
        let (low, mid, high) =
            (band_db(settings.low), band_db(settings.mid), band_db(settings.high));
        let hz = mid_hz(settings.freq);
        let rate = self.rate;
        // A flat Mid has no centre to follow
        let mid_moved = mid != self.designed[1] || (mid != 0.0 && hz != self.designed[2]);
        let designs: [(bool, f32, BiquadCoeffs); 3] = [
            (low != self.designed[0], low, BiquadCoeffs::low_shelf(LOW_HZ, SHELF_Q, low, rate)),
            (mid_moved, mid, BiquadCoeffs::peak(hz, MID_Q, mid, rate)),
            (
                high != self.designed[3],
                high,
                BiquadCoeffs::high_shelf(HIGH_HZ, SHELF_Q, high, rate),
            ),
        ];
        for (band, (moved, db, coeffs)) in designs.into_iter().enumerate() {
            if !moved {
                continue;
            }
            let coeffs = if db == 0.0 { BiquadCoeffs::IDENTITY } else { coeffs };
            for filter in &mut self.bands[band] {
                filter.set(coeffs, steps);
            }
            self.flat[band] = db == 0.0;
            if self.flat[band] {
                self.keep[band] = steps + FLUSH;
            }
        }
        self.designed = [low, mid, if mid != 0.0 { hz } else { self.designed[2] }, high];
        self.design_cuts(settings, steps);
        self.design_match(settings, steps);
    }

    /// Designs the bells of Match whose gain has moved, to be arrived at in `steps` samples
    fn design_match(&mut self, settings: &EqSettings, steps: u32) {
        let gains = settings.match_curve.applied(settings.match_amount);
        for (band, db) in gains.into_iter().enumerate() {
            if db == self.match_designed[band] {
                continue;
            }
            self.match_designed[band] = db;
            let coeffs = if db == 0.0 {
                BiquadCoeffs::IDENTITY
            } else {
                BiquadCoeffs::peak(band_hz(band), BAND_Q, db, self.rate)
            };
            for filter in &mut self.matched[band] {
                filter.set(coeffs, steps);
            }
            self.match_flat[band] = db == 0.0;
            if db == 0.0 {
                self.match_keep[band] = steps + FLUSH;
            }
        }
    }

    /// Designs the cuts whose dials have moved. A cut that comes in starts from rest at its
    /// corner and is faded in; one that goes out is left at its corner and faded out; one that
    /// stays moves its corner in `steps` samples. With no steps (the pedal wakes) it is at once
    /// as the dial says
    fn design_cuts(&mut self, settings: &EqSettings, steps: u32) {
        let rate = self.rate;
        let hzs = [low_cut_hz(settings.low_cut), high_cut_hz(settings.high_cut)];
        for (cut, hz) in hzs.into_iter().enumerate() {
            let hz = hz.unwrap_or(0.0);
            if hz == self.cut_designed[cut] {
                continue;
            }
            self.cut_designed[cut] = hz;
            self.cut_on[cut] = hz != 0.0;
            if hz == 0.0 {
                if steps == 0 {
                    self.cut_mix[cut] = 0.0;
                }
                continue;
            }
            let coeffs = if cut == 0 {
                BiquadCoeffs::highpass(hz, CUT_Q, rate)
            } else {
                BiquadCoeffs::lowpass(hz, CUT_Q, rate)
            };
            let running = self.cut_mix[cut] > 0.0 && steps > 0;
            for filter in &mut self.cuts[cut] {
                if running {
                    filter.set(coeffs, steps);
                } else {
                    filter.reset();
                    filter.set(coeffs, 0);
                }
            }
            if steps == 0 {
                self.cut_mix[cut] = 1.0;
            }
        }
    }

    /// False if the block is to be left alone. Wakes a pedal that was idle and is switched on
    fn awake(&mut self, settings: &EqSettings) -> bool {
        if self.idle && !settings.on {
            return false;
        }
        if self.idle {
            // Nothing is heard yet, so there is nothing to glide
            for filter in self.bands.iter_mut().flatten() {
                filter.reset();
            }
            self.designed = [f32::NAN; 4];
            self.cut_designed = [f32::NAN; 2];
            self.cut_mix = [0.0; 2];
            for filter in self.matched.iter_mut().flatten() {
                filter.reset();
            }
            self.match_designed = [f32::NAN; BANDS];
            self.design(settings, 0);
            self.keep = [0; 3];
            self.match_keep = [0; BANDS];
            self.mix = 0.0;
            self.idle = false;
        } else {
            self.design(settings, self.glide_steps);
        }
        true
    }

    fn process<const N: usize>(&mut self, settings: &EqSettings, mut channels: [&mut [f32]; N]) {
        if !self.awake(settings) {
            return;
        }
        let len = channels[0].len();
        // The bands that do something now, or still have something of it in them
        let run: [bool; 3] = std::array::from_fn(|band| !self.flat[band] || self.keep[band] > 0);
        for keep in &mut self.keep {
            *keep = keep.saturating_sub(len as u32);
        }
        let run_match: [bool; BANDS] =
            std::array::from_fn(|band| !self.match_flat[band] || self.match_keep[band] > 0);
        for keep in &mut self.match_keep {
            *keep = keep.saturating_sub(len as u32);
        }
        let any_match = run_match.contains(&true);
        // The cuts that are asked for or still fading out
        let run_cut: [bool; 2] =
            std::array::from_fn(|cut| self.cut_on[cut] || self.cut_mix[cut] > 0.0);
        let target = if settings.on { 1.0 } else { 0.0 };
        for index in 0..len {
            if self.mix != target {
                self.mix = (self.mix + self.fade_step.copysign(target - self.mix)).clamp(0.0, 1.0);
            }
            if self.mix == 0.0 && !settings.on {
                // Faded out: the rest of the block is the input itself
                self.idle = true;
                return;
            }
            for cut in 0..2 {
                if run_cut[cut] {
                    let aim = if self.cut_on[cut] { 1.0 } else { 0.0 };
                    let mix = &mut self.cut_mix[cut];
                    if *mix != aim {
                        *mix = (*mix + self.cut_step.copysign(aim - *mix)).clamp(0.0, 1.0);
                    }
                }
            }
            if !run.contains(&true) && !run_cut.contains(&true) && !any_match {
                continue;
            }
            for (channel, samples) in channels.iter_mut().enumerate() {
                let dry = samples[index];
                let mut wet = dry as f64;
                for cut in 0..2 {
                    if run_cut[cut] {
                        let cut_wet = self.cuts[cut][channel].process(wet);
                        let share = self.cut_mix[cut] as f64;
                        wet = if share >= 1.0 { cut_wet } else { wet + share * (cut_wet - wet) };
                    }
                }
                for (band, filters) in self.bands.iter_mut().enumerate() {
                    if run[band] {
                        wet = filters[channel].process(wet);
                    }
                }
                if any_match {
                    for (band, filters) in self.matched.iter_mut().enumerate() {
                        if run_match[band] {
                            wet = filters[channel].process(wet);
                        }
                    }
                }
                let wet = wet as f32;
                samples[index] = if self.mix >= 1.0 { wet } else { dry + self.mix * (wet - dry) };
            }
        }
    }
}

impl EffectSettings for EqSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

impl Effect for Eq {
    type Settings = EqSettings;

    fn new() -> Self {
        Eq::new()
    }

    fn set_up(&mut self, zone: Zone, rates: Rates) {
        self.set_sample_rate(rates.in_zone(zone));
    }

    fn put_away(&mut self) {
        self.reset();
    }

    fn is_idle(&self) -> bool {
        true
    }

    fn process_front(&mut self, settings: &EqSettings, block: &mut [f32]) {
        self.process_mono(settings, block);
    }

    fn process_back(&mut self, settings: &EqSettings, left: &mut [f32], right: &mut [f32]) {
        self.process_stereo(settings, left, right);
    }
}

#[cfg(test)]
mod tests;
