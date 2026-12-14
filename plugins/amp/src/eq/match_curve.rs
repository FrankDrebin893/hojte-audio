//! Match a tone (#625): the EQ takes on a curve that brings what the player plays toward the
//! long-term spectrum of a recording. Three parts, none of which allocates on the audio thread:
//!
//! - `Spectrum` and the `Listener`: the long-term power in `BANDS` third-octave bands from 80 Hz
//!   to 8 kHz, found by a bank of band-pass filters. The audio thread's `Listener` leaves the
//!   sums in the atomics of a `SpectrumReading` that the editor reads (and clears) when it wants,
//!   and does nothing at all while nobody listens. A recording's spectrum is found by the same
//!   bank, offline (`Spectrum::of`)
//! - `MatchCurve`: the gain in dB at each of those bands, worked out in the editor from the two
//!   spectra (`MatchCurve::between`) and set on the pedal as a fixed-size bank of bells
//! - `StoredMatch`: the curve as the plugin saves it (`eq_match_curve`) with one step of Undo

// The editor's control (the second milestone of #625) is what calls most of this: until it is
// built only the audio thread and the tests do
#![cfg_attr(not(test), allow(dead_code))]

use crate::dsp::filters::{Biquad, BiquadCoeffs};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

/// How many bands: every third of an octave from 80 Hz to 8 kHz
pub const BANDS: usize = 21;

/// The Q of every band, bell and band-pass alike: one that is a third of an octave wide
pub const BAND_Q: f32 = 4.32;

/// The most a band is set to, up or down, in dB: what an EQ band does at the end of its dial
pub const MAX_DB: f32 = super::GAIN_DB;

/// A curve whose band is under this many dB from flat is flat there (0.01 dB, as the EQ's bands)
const FLAT_DB: f32 = 0.01;

/// A band this far under the loudest of a spectrum is not believed: it is read as this much (dB)
const FLOOR_DB: f32 = 50.0;

/// The smoothing taps over neighbouring bands (they sum to 1): a recording is not a pink noise,
/// and a single band that sticks out should not become a notch or a spike
const SMOOTH: [f32; 3] = [0.1, 0.8, 0.1];

/// How many times the bells' gains are corrected: a bell has a skirt that reaches its neighbours,
/// so each step corrects what the sum of all of them still misses
const SOLVE_STEPS: usize = 60;

/// How much of each step's miss is corrected at once (under 1, so the solve settles)
const SOLVE_DAMPING: f32 = 0.7;

/// Under this much total power (mean square) a spectrum is silence, and nothing is matched to it
const SILENCE: f64 = 1e-12;

/// The centre of band `index` in Hz: 10^(1.9 + 0.1 index), 79.4 Hz up to 7.94 kHz
pub fn band_hz(index: usize) -> f32 {
    10.0f32.powf(1.9 + 0.1 * index as f32)
}

/// The power in each band of a piece of sound (mean square of what the band lets through)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spectrum {
    pub power: [f64; BANDS],
}

impl Spectrum {
    pub const SILENT: Spectrum = Spectrum { power: [0.0; BANDS] };

    /// The spectrum of a recording at `sample_rate`, found by the same bank the audio thread
    /// listens with. Allocates nothing, but is the editor's to call, not the audio thread's
    pub fn of(samples: &[f32], sample_rate: f32) -> Self {
        let mut bank = Bank::new();
        bank.set_sample_rate(sample_rate);
        let mut sums = [0.0f64; BANDS];
        bank.feed(samples, &mut sums);
        Self::from_sums(&sums, samples.len() as u64)
    }

    fn from_sums(sums: &[f64; BANDS], samples: u64) -> Self {
        let mut power = [0.0; BANDS];
        if samples > 0 {
            for (power, sum) in power.iter_mut().zip(sums) {
                *power = sum / samples as f64;
            }
        }
        Self { power }
    }

    /// The loudest band
    fn loudest(&self) -> f64 {
        self.power.iter().copied().fold(0.0, f64::max)
    }

    /// Whether there is nothing in it to match to
    pub fn is_silent(&self) -> bool {
        self.loudest() < SILENCE
    }

    /// Each band in dB, a band far under the loudest read as `FLOOR_DB` under it
    fn db(&self) -> [f32; BANDS] {
        let floor = self.loudest() * 10f64.powf(-FLOOR_DB as f64 / 10.0);
        self.power.map(|power| (10.0 * power.max(floor).log10()) as f32)
    }
}

/// How many band-pass stages one band of the bank has. One stage has a skirt that falls only 6 dB an
/// octave, and on a sound that is as steep as a guitar's what a band hears of the loud bands beside
/// it drowns what a change in its own does (a known EQ was found a third of its size); three in a
/// row fall 18 dB an octave
const STAGES: usize = 3;

/// The Q of each stage, chosen so that the three together are as wide at -3 dB as one stage of
/// `BAND_Q`: a third of an octave
const STAGE_Q: f32 = BAND_Q * 0.509;

/// The band-pass filters of the bank: one for each band, in double precision like the EQ's
struct Bank {
    filters: [[Biquad; STAGES]; BANDS],
}

impl Bank {
    fn new() -> Self {
        Self { filters: [[Biquad::new(); STAGES]; BANDS] }
    }

    /// Designs the filters and clears them. Never allocates
    fn set_sample_rate(&mut self, sample_rate: f32) {
        for (index, stages) in self.filters.iter_mut().enumerate() {
            for filter in stages {
                filter.set(BiquadCoeffs::bandpass(band_hz(index), STAGE_Q, sample_rate));
                filter.reset();
            }
        }
    }

    fn reset(&mut self) {
        self.filters.iter_mut().flatten().for_each(Biquad::reset);
    }

    /// Adds the squares of what each band lets through to `sums`
    fn feed(&mut self, block: &[f32], sums: &mut [f64; BANDS]) {
        for &sample in block {
            let input = sample as f64;
            for (stages, sum) in self.filters.iter_mut().zip(sums.iter_mut()) {
                let out = stages.iter_mut().fold(input, |signal, filter| filter.process(signal));
                *sum += out * out;
            }
        }
    }
}

/// What the audio thread leaves for the editor: the sums of the bands' squares and how many
/// samples they are of. Only the audio thread writes the sums (the editor asks it to clear them),
/// and nobody waits for anybody
pub struct SpectrumReading {
    listening: AtomicBool,
    clear: AtomicBool,
    samples: AtomicU64,
    sums: [AtomicU64; BANDS],
}

impl SpectrumReading {
    pub fn new() -> Self {
        Self {
            listening: AtomicBool::new(false),
            clear: AtomicBool::new(false),
            samples: AtomicU64::new(0),
            sums: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }

    /// Starts over and listens to what the player plays, until `stop`
    pub fn start(&self) {
        self.clear.store(true, Ordering::Release);
        self.listening.store(true, Ordering::Release);
    }

    /// Stops listening, leaving what was heard to be read
    pub fn stop(&self) {
        self.listening.store(false, Ordering::Release);
    }

    pub fn is_listening(&self) -> bool {
        self.listening.load(Ordering::Acquire)
    }

    /// How many samples of the player's sound the reading holds
    pub fn samples(&self) -> u64 {
        self.samples.load(Ordering::Relaxed)
    }

    /// What was heard since `start`: its spectrum, silent if nothing was
    pub fn spectrum(&self) -> Spectrum {
        // The count goes in last and is read first, so the sums are never of fewer samples
        let samples = self.samples.load(Ordering::Acquire);
        let sums =
            std::array::from_fn(|band| f64::from_bits(self.sums[band].load(Ordering::Relaxed)));
        Spectrum::from_sums(&sums, samples)
    }
}

/// The audio thread's side of a `SpectrumReading`: the filters, and the one place that writes
pub struct Listener {
    bank: Bank,
    reading: Arc<SpectrumReading>,
}

impl Listener {
    /// Allocates (the shared reading): not for the audio thread
    pub fn new() -> Self {
        Self { bank: Bank::new(), reading: Arc::new(SpectrumReading::new()) }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.bank.set_sample_rate(sample_rate);
    }

    /// What the editor reads
    pub fn reading(&self) -> Arc<SpectrumReading> {
        self.reading.clone()
    }

    /// Takes in a block of the player's sound. Costs nothing while the editor is not listening;
    /// never allocates
    pub fn listen(&mut self, block: &[f32]) {
        if self.reading.clear.swap(false, Ordering::AcqRel) {
            self.bank.reset();
            self.reading.samples.store(0, Ordering::Relaxed);
            for sum in &self.reading.sums {
                sum.store(0, Ordering::Relaxed);
            }
        }
        if !self.reading.listening.load(Ordering::Acquire) {
            return;
        }
        let mut sums = [0.0f64; BANDS];
        self.bank.feed(block, &mut sums);
        for (stored, sum) in self.reading.sums.iter().zip(sums) {
            let total = f64::from_bits(stored.load(Ordering::Relaxed)) + sum;
            stored.store(total.to_bits(), Ordering::Relaxed);
        }
        self.reading.samples.fetch_add(block.len() as u64, Ordering::Release);
    }
}

/// The gain in dB of each band's bell. All zeros is flat
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatchCurve {
    pub db: [f32; BANDS],
}

impl Default for MatchCurve {
    fn default() -> Self {
        Self::FLAT
    }
}

impl MatchCurve {
    pub const FLAT: MatchCurve = MatchCurve { db: [0.0; BANDS] };

    /// Whether every band is flat
    pub fn is_flat(&self) -> bool {
        self.db.iter().all(|db| db.abs() < FLAT_DB)
    }

    /// The gain of each band when `amount` (0.0 to 1.0) of the curve is applied: a band within
    /// 0.01 dB of flat is flat
    pub fn applied(&self, amount: f32) -> [f32; BANDS] {
        // A NaN amount (not reachable from a parameter) plays as none of the curve
        let amount = if amount.is_finite() { amount.clamp(0.0, 1.0) } else { 0.0 };
        self.db.map(|db| {
            let db = db * amount;
            if db.abs() < FLAT_DB {
                0.0
            } else {
                db
            }
        })
    }

    /// The curve that brings `played` toward `reference` when the pedal runs at `sample_rate`:
    /// the difference of the two spectra in dB with its mean taken out (so that the level of the
    /// recording does not matter), lightly smoothed over neighbouring bands, kept within what the
    /// EQ's bands do, and then turned into the gains of bells that, laid on one another, make that
    /// curve at the centres of the bands. None when either is silent
    pub fn between(played: &Spectrum, reference: &Spectrum, sample_rate: f32) -> Option<Self> {
        if played.is_silent() || reference.is_silent() {
            return None;
        }
        let (played, reference) = (played.db(), reference.db());
        let mut wanted: [f32; BANDS] = std::array::from_fn(|band| reference[band] - played[band]);
        let mean = wanted.iter().sum::<f32>() / BANDS as f32;
        wanted.iter_mut().for_each(|db| *db -= mean);
        let smooth: [f32; BANDS] = std::array::from_fn(|band| {
            let before = wanted[band.saturating_sub(1)];
            let after = wanted[(band + 1).min(BANDS - 1)];
            (SMOOTH[0] * before + SMOOTH[1] * wanted[band] + SMOOTH[2] * after)
                .clamp(-MAX_DB, MAX_DB)
        });
        Some(Self::of_response(&smooth, sample_rate))
    }

    /// The bells whose sum makes `wanted` (dB) at the centres of the bands. A bell is at its
    /// own gain at its own centre and a part of it at the neighbours', so each step moves every
    /// bell by what the sum still misses
    fn of_response(wanted: &[f32; BANDS], sample_rate: f32) -> Self {
        let mut db = *wanted;
        for _ in 0..SOLVE_STEPS {
            let made = Self { db }.response_at_centres(sample_rate);
            for band in 0..BANDS {
                db[band] =
                    (db[band] + SOLVE_DAMPING * (wanted[band] - made[band])).clamp(-MAX_DB, MAX_DB);
            }
        }
        Self { db }
    }

    /// What the bells make together at the centre of each band, in dB
    pub fn response_at_centres(&self, sample_rate: f32) -> [f32; BANDS] {
        let coeffs: [BiquadCoeffs; BANDS] = std::array::from_fn(|band| {
            BiquadCoeffs::peak(band_hz(band), BAND_Q, self.db[band], sample_rate)
        });
        std::array::from_fn(|at| {
            coeffs.iter().map(|coeffs| coeffs.magnitude_db(band_hz(at), sample_rate)).sum()
        })
    }
}

/// The curve as the project saves it (`eq_match_curve`), with one step of Undo that is not
/// saved. The audio thread reads it without waiting for the editor that sets it
pub struct StoredMatch {
    now: [AtomicU32; BANDS],
    before: [AtomicU32; BANDS],
    can_undo: AtomicBool,
}

impl StoredMatch {
    pub fn new() -> Self {
        Self {
            now: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            before: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            can_undo: AtomicBool::new(false),
        }
    }

    pub fn get(&self) -> MatchCurve {
        MatchCurve {
            db: std::array::from_fn(|band| f32::from_bits(self.now[band].load(Ordering::Relaxed))),
        }
    }

    /// Sets the curve (the editor's Match), keeping the one it replaces for `undo`
    pub fn put(&self, curve: MatchCurve) {
        let old = self.get();
        for (stored, db) in self.before.iter().zip(old.db) {
            stored.store(db.to_bits(), Ordering::Relaxed);
        }
        self.can_undo.store(true, Ordering::Relaxed);
        self.store(curve);
    }

    /// Whether there is a curve to go back to
    pub fn can_undo(&self) -> bool {
        self.can_undo.load(Ordering::Relaxed)
    }

    /// Goes back to the curve before the last `put`, once
    pub fn undo(&self) {
        if self.can_undo.swap(false, Ordering::Relaxed) {
            let before = MatchCurve {
                db: std::array::from_fn(|band| {
                    f32::from_bits(self.before[band].load(Ordering::Relaxed))
                }),
            };
            self.store(before);
        }
    }

    // A value that is not a number or is too far out is kept to what an EQ band does
    fn store(&self, curve: MatchCurve) {
        for (stored, db) in self.now.iter().zip(curve.db) {
            let db = if db.is_finite() { db.clamp(-MAX_DB, MAX_DB) } else { 0.0 };
            stored.store(db.to_bits(), Ordering::Relaxed);
        }
    }
}

/// Saved as the list of the bands' gains in dB. A list of another length (a state from another
/// build) is read as far as it goes, the rest flat; a state without one is flat
impl nih_plug::params::persist::PersistentField<'_, Vec<f32>> for StoredMatch {
    fn set(&self, new_value: Vec<f32>) {
        let mut curve = MatchCurve::FLAT;
        for (db, new) in curve.db.iter_mut().zip(new_value) {
            *db = new;
        }
        // A state being loaded is no step to go back from
        self.store(curve);
        self.can_undo.store(false, Ordering::Relaxed);
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&Vec<f32>) -> R,
    {
        f(&self.get().db.to_vec())
    }
}

#[cfg(test)]
mod tests;
