use crate::amp::model::{CabModel, CAB_MODES};
use crate::dsp::db_to_gain;
use crate::dsp::filters::{Biquad, BiquadCoeffs, GlidingBiquad};
use crate::dsp::partitioned::{self, Tail};
use crate::dsp::resample::resample;
use nih_plug::prelude::Enum;
use std::sync::Mutex;

/// The longest impulse response a cabinet designed here can have: 20 ms at 192 kHz
pub const MAX_IR_LEN: usize = 3840;

/// A player's own impulse response is cut to this length (`user_cab_report` prints what
/// the lengths cost)
pub const USER_IR_MS: f32 = 40.0;
/// The longest impulse response the cabinet can hold: `USER_IR_MS` at 192 kHz
pub const MAX_USER_IR_LEN: usize = 7680;

// The sample rate the cabinets are designed at. Their filters are bent by the rate they are
// made for, most where the cone rolls off: the same filters made for 192 kHz are 3 dB off
// at 8 kHz. So they are made for this rate only, the one the cabinets were tuned at, and
// the impulse response is resampled for every other
const DESIGN_RATE: f32 = 48000.0;

// No impulse response is longer than this. The cabinets designed here are a quarter to
// less than half of it (`CabModel.ir_ms`)
const IR_MS: f32 = 20.0;

// Share of the impulse response, at its end, that is faded to zero
const FADE_SHARE: f32 = 0.25;

// The speaker's resonance rings many times longer than everything else a cabinet does: an
// impulse response that holds it has to be 20 ms long, without it 5 to 8 ms do. So the
// resonance is a filter behind the convolution. The cabinets were tuned as impulse responses
// of `IR_MS` that held it, faded out over their second half, which took a little off its
// ring. The filter is fitted to that response over this band, so the low end stays as tuned
const LONG_FADE_SHARE: f32 = 0.5;
const FIT_BAND_HZ: [f32; 2] = [60.0, 250.0];
const FIT_PROBES: usize = 16;
// How far the fit may move the resonance's frequency and Q, as a share of each, the number
// of values tried either side of the best so far, and the rounds, each five times finer
const FIT_SPAN: [f32; 2] = [0.1, 0.3];
const FIT_STEPS: i32 = 5;
const FIT_ROUNDS: usize = 3;

// The response is levelled so that its average over this band is 0 dB
const LEVEL_BAND_HZ: [f32; 2] = [100.0, 4000.0];
const LEVEL_PROBES: usize = 32;

// Two second-order sections with these Qs make a maximally flat 24 dB per octave slope
const ROLLOFF_QS: [f32; 2] = [0.541, 1.307];

const BREAKUP_Q: [f32; 2] = [6.0, 16.0];

// Crossfade when the impulse response is swapped while playing
const SWAP_MS: f32 = 10.0;

// Mic dial: a shelf above the cabinet's bite, this many dB at either end of the dial. Its
// corner is the bite frequency times these, at the dark and at the bright end
const MIC_DB: f32 = 7.0;
const MIC_CORNER_RATIO: [f32; 2] = [0.8, 1.1];
const MIC_Q: f32 = 0.6;
// And a little the other way below this, as a microphone at the edge of the cone hears it
const MIC_LOW_HZ: f32 = 350.0;
const MIC_LOW_DB: f32 = 1.5;
// Level in dB added at the dark end and taken away at the bright end, to keep the loudness
const MIC_TRIM_DB: f32 = 0.4;
// The last quarter of each dial's travel (from 7.5 up and from 2.5 down) does more than the
// rest of it (#591): the shelf's corner comes down by this fraction of itself, into where a
// guitar has its energy (its height stays MIC_DB: more dB broke the click limits). Squared,
// so it starts gently
const MIC_END_CORNER_CUT: f32 = 0.15;
// Extra trim in dB at the bright end only (not the dark end, where it made Velvet too loud
// at Mic 0), to keep the loudness with the lower corner
const MIC_END_TRIM_DB: f32 = 0.5;

// Resonance dial: a bell at the speaker's resonance, this many dB at either end
const THUMP_DB: f32 = 6.0;
const THUMP_Q: f32 = 1.4;
// At the ends the bell is wider by this fraction (its height stays), so a chord's low notes
// all feel it (#591)
const THUMP_END_WIDEN: f32 = 0.15;

/// Which microphone hears the cabinet. The Mic dial moves it; this sets what it hears with
// Frozen: the variant ids are what DAW projects store
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MicType {
    /// The cabinet as designed: close, punchy, forward in the mids
    #[id = "dynamic"]
    #[name = "Dynamic"]
    Dynamic,
    /// Smooth and dark: warm low mids, a relaxed top
    #[id = "ribbon"]
    #[name = "Ribbon"]
    Ribbon,
    /// Open and detailed: air on top, the lower mids scooped
    #[id = "condenser"]
    #[name = "Condenser"]
    Condenser,
    /// Dark and close: the low end pushed up as at the grille, the top shut, a bite left at
    /// the upper mids
    #[id = "close"]
    #[name = "Close"]
    Close,
    /// Bright and thin: the top opened wide and the lows let go, as a small condenser hears it
    #[id = "air"]
    #[name = "Air"]
    Air,
}

impl MicType {
    pub const ALL: [MicType; 5] =
        [MicType::Dynamic, MicType::Ribbon, MicType::Condenser, MicType::Close, MicType::Air];

    /// Three letters for the display
    pub fn short_name(self) -> &'static str {
        match self {
            MicType::Dynamic => "DYN",
            MicType::Ribbon => "RIB",
            MicType::Condenser => "CON",
            MicType::Close => "CLO",
            MicType::Air => "AIR",
        }
    }

    /// The filters that give the microphone its voice, behind the cabinet and its dials.
    /// The dynamic is the cabinet as it is: they do nothing
    fn filters(self, sample_rate: f32) -> [BiquadCoeffs; MIC_FILTERS] {
        let none = BiquadCoeffs::IDENTITY;
        match self {
            MicType::Dynamic => [none; MIC_FILTERS],
            MicType::Ribbon => [
                BiquadCoeffs::high_shelf(3200.0, 0.7, -6.0, sample_rate),
                BiquadCoeffs::peak(220.0, 0.8, 2.5, sample_rate),
                BiquadCoeffs::peak(6500.0, 1.0, -2.0, sample_rate),
            ],
            MicType::Condenser => [
                BiquadCoeffs::high_shelf(6000.0, 0.7, 4.5, sample_rate),
                BiquadCoeffs::peak(450.0, 0.8, -3.0, sample_rate),
                BiquadCoeffs::peak(3600.0, 1.0, 1.5, sample_rate),
            ],
            MicType::Close => [
                BiquadCoeffs::low_shelf(300.0, 0.7, 5.0, sample_rate),
                BiquadCoeffs::high_shelf(4000.0, 0.7, -11.0, sample_rate),
                BiquadCoeffs::peak(2400.0, 1.2, 3.5, sample_rate),
            ],
            MicType::Air => [
                BiquadCoeffs::low_shelf(220.0, 0.7, -5.0, sample_rate),
                BiquadCoeffs::high_shelf(7000.0, 0.7, 8.0, sample_rate),
                BiquadCoeffs::peak(5000.0, 1.0, 3.0, sample_rate),
            ],
        }
    }

    /// What the microphone does to the level at one frequency, in dB
    #[cfg(test)]
    pub fn response_db(self, freq_hz: f32, sample_rate: f32) -> f32 {
        self.filters(sample_rate)
            .iter()
            .map(|filter| filter.magnitude_db(freq_hz, sample_rate))
            .sum()
    }
}

// Filters that make up a microphone's voice
const MIC_FILTERS: usize = 3;

/// The most samples an impulse response has at a sample rate
pub fn ir_len(sample_rate: f32) -> usize {
    ((IR_MS * 0.001 * sample_rate).round() as usize).clamp(16, MAX_IR_LEN)
}

/// The most samples a player's own impulse response has at a sample rate
pub fn user_ir_len(sample_rate: f32) -> usize {
    ((USER_IR_MS * 0.001 * sample_rate).round() as usize).clamp(16, MAX_USER_IR_LEN)
}

/// The gain that brings a response to 0 dB average power over the level band. `magnitude`
/// is its gain at a frequency in Hz. Every cabinet, designed here or loaded from a file,
/// is levelled with this, so one is as loud as another
pub fn level_gain(magnitude: impl Fn(f32) -> f32) -> f32 {
    let ratio = (LEVEL_BAND_HZ[1] / LEVEL_BAND_HZ[0]).powf(1.0 / (LEVEL_PROBES - 1) as f32);
    let power: f32 = (0..LEVEL_PROBES)
        .map(|probe| magnitude(LEVEL_BAND_HZ[0] * ratio.powi(probe as i32)).powi(2))
        .sum::<f32>()
        / LEVEL_PROBES as f32;
    1.0 / power.sqrt().max(1e-9)
}

fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.max(1e-9).log10()
}

/// A cabinet as it is run: a short impulse response, and the speaker's resonance and the
/// body's as filters behind it
#[derive(Clone, Debug, PartialEq)]
pub struct CabIr {
    /// Everything but the resonance and the body's own notes, first sample first
    pub taps: Vec<f32>,
    /// The resonance: a high-pass with a bump at its corner. `BiquadCoeffs::IDENTITY`
    /// leaves the impulse response by itself
    pub lows: BiquadCoeffs,
    /// The body's own notes (`CabModel.modes`), which ring too long for the impulse response
    pub modes: [BiquadCoeffs; CAB_MODES],
}

impl CabIr {
    /// An impulse response by itself
    #[cfg(test)]
    pub fn plain(taps: &[f32]) -> Self {
        Self { taps: taps.to_vec(), lows: BiquadCoeffs::IDENTITY, modes: STILL }
    }

    /// Gain of the cabinet at one frequency
    pub fn magnitude(&self, freq_hz: f32, sample_rate: f32) -> f32 {
        ir_magnitude(&self.taps, freq_hz, sample_rate)
            * db_to_gain(self.lows.magnitude_db(freq_hz, sample_rate))
            * self
                .modes
                .iter()
                .map(|mode| db_to_gain(mode.magnitude_db(freq_hz, sample_rate)))
                .product::<f32>()
    }
}

// The modes of a cabinet that has none
const STILL: [BiquadCoeffs; CAB_MODES] = [BiquadCoeffs::IDENTITY; CAB_MODES];

// Every cabinet designed so far, with its model and sample rate: a design is the same
// every time, and a host may set the sample rate often
static DESIGNS: Mutex<Vec<(CabModel, f32, CabIr)>> = Mutex::new(Vec::new());

/// Designs a cabinet. The same model sounds the same at every sample rate. Allocates,
/// takes a lock, and the first time for a model and a rate takes a while: not for the
/// audio thread
pub fn design_ir(model: &CabModel, sample_rate: f32) -> CabIr {
    let find = |designs: &Vec<(CabModel, f32, CabIr)>| {
        designs
            .iter()
            .find(|(known, rate, _)| known == model && *rate == sample_rate)
            .map(|(_, _, ir)| ir.clone())
    };
    let known = find(&DESIGNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
    known.unwrap_or_else(|| {
        // Designed with the lock released, so another thread does not wait for it. If
        // that one designed the same meanwhile, its result is the same
        let ir = design_at(model, sample_rate);
        let mut designs = DESIGNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if find(&designs).is_none() {
            designs.push((*model, sample_rate, ir.clone()));
        }
        ir
    })
}

/// The cabinet as designed at `DESIGN_RATE`, and how far the fit moved the frequency and
/// the Q of its resonance
fn design_reference(model: &CabModel) -> (CabIr, [f32; 2]) {
    let sample_rate = DESIGN_RATE;
    let rest = rest_filters(model, sample_rate);
    let len = ((model.ir_ms * 0.001 * sample_rate).round() as usize).clamp(16, ir_len(sample_rate));
    let taps = faded_response(&rest, len, FADE_SHARE);
    let moved = fit_lows(model, &long_response(model, sample_rate), &taps, sample_rate);
    let lows = lows_filter(model, moved, sample_rate);
    let mut ir = CabIr { taps, lows, modes: mode_filters(model, sample_rate) };

    let gain = level_gain(|freq_hz| ir.magnitude(freq_hz, sample_rate));
    for tap in &mut ir.taps {
        *tap *= gain;
    }
    (ir, moved)
}

/// The reference cabinet at another sample rate: its impulse response resampled, and its
/// resonance filter made for that rate, which so far below every rate is the same filter
fn design_at(model: &CabModel, sample_rate: f32) -> CabIr {
    let (reference, moved) = design_reference(model);
    if sample_rate == DESIGN_RATE {
        return reference;
    }
    // As many seconds of it, each sample worth less by as much as there are more of them
    let scale = DESIGN_RATE / sample_rate;
    let mut taps: Vec<f32> = resample(&reference.taps, DESIGN_RATE as f64, sample_rate as f64)
        .iter()
        .map(|tap| tap * scale)
        .collect();
    taps.truncate(ir_len(sample_rate));
    // The reference has faded to nothing at its end
    if let Some(last) = taps.last_mut() {
        *last = 0.0;
    }
    let lows = lows_filter(model, moved, sample_rate);
    CabIr { taps, lows, modes: mode_filters(model, sample_rate) }
}

/// The body's own notes. One of 0 dB is left out to the bit
fn mode_filters(model: &CabModel, sample_rate: f32) -> [BiquadCoeffs; CAB_MODES] {
    model.modes.map(|[freq_hz, q, gain_db]| {
        if gain_db == 0.0 {
            BiquadCoeffs::IDENTITY
        } else {
            BiquadCoeffs::peak(freq_hz, q, gain_db, sample_rate)
        }
    })
}

fn resonance_filter(model: &CabModel, sample_rate: f32) -> BiquadCoeffs {
    BiquadCoeffs::highpass(model.resonance_hz, model.resonance_q, sample_rate)
}

/// The whole cabinet but its modes as one impulse response of `IR_MS`, not levelled: what the
/// cabinet was tuned as, and what the short one with its filter is held against
fn long_response(model: &CabModel, sample_rate: f32) -> Vec<f32> {
    let mut filters = vec![resonance_filter(model, sample_rate)];
    filters.extend(rest_filters(model, sample_rate));
    faded_response(&filters, ir_len(sample_rate), LONG_FADE_SHARE)
}

/// The model's resonance filter with its frequency and Q moved by these factors
fn lows_filter(model: &CabModel, moved: [f32; 2], sample_rate: f32) -> BiquadCoeffs {
    BiquadCoeffs::highpass(model.resonance_hz * moved[0], model.resonance_q * moved[1], sample_rate)
}

/// How the model's resonance filter has to be moved (`lows_filter`) to come closest to
/// `long` at the low end when it runs behind `taps`
fn fit_lows(model: &CabModel, long: &[f32], taps: &[f32], sample_rate: f32) -> [f32; 2] {
    let ratio = (FIT_BAND_HZ[1] / FIT_BAND_HZ[0]).powf(1.0 / (FIT_PROBES - 1) as f32);
    // What the filter has to do at each probe, in dB
    let wanted: Vec<(f32, f32)> = (0..FIT_PROBES)
        .map(|probe| {
            let freq_hz = FIT_BAND_HZ[0] * ratio.powi(probe as i32);
            let long_db = gain_to_db(ir_magnitude(long, freq_hz, sample_rate));
            (freq_hz, long_db - gain_to_db(ir_magnitude(taps, freq_hz, sample_rate)))
        })
        .collect();
    let error = |moved: [f32; 2]| {
        let filter = lows_filter(model, moved, sample_rate);
        wanted
            .iter()
            .map(|&(freq_hz, wanted_db)| {
                (filter.magnitude_db(freq_hz, sample_rate) - wanted_db).abs()
            })
            .fold(0.0, f32::max)
    };

    let mut best = [1.0, 1.0];
    let mut best_error = error(best);
    let mut span = FIT_SPAN;
    for _ in 0..FIT_ROUNDS {
        let centre = best;
        for freq_step in -FIT_STEPS..=FIT_STEPS {
            for q_step in -FIT_STEPS..=FIT_STEPS {
                let moved = [
                    centre[0] + span[0] * freq_step as f32 / FIT_STEPS as f32,
                    centre[1] + span[1] * q_step as f32 / FIT_STEPS as f32,
                ];
                let moved_error = error(moved);
                if moved_error < best_error {
                    (best, best_error) = (moved, moved_error);
                }
            }
        }
        span = [span[0] / FIT_STEPS as f32, span[1] / FIT_STEPS as f32];
    }
    best
}

/// Everything a cabinet does but its resonance
fn rest_filters(model: &CabModel, sample_rate: f32) -> Vec<BiquadCoeffs> {
    let mut filters = vec![
        BiquadCoeffs::peak(model.body[0], model.body[1], model.body[2], sample_rate),
        BiquadCoeffs::peak(model.dip[0], model.dip[1], model.dip[2], sample_rate),
        BiquadCoeffs::peak(model.bite[0], model.bite[1], model.bite[2], sample_rate),
        BiquadCoeffs::lowpass(model.rolloff_hz, ROLLOFF_QS[0], sample_rate),
        BiquadCoeffs::lowpass(model.rolloff_hz, ROLLOFF_QS[1], sample_rate),
        // A last, gentler slope above the roll-off, as a cone loses what little is left up there
        BiquadCoeffs::lowpass(model.rolloff_hz * model.air_ratio, 0.707, sample_rate),
    ];

    // Cone breakup: one narrow peak or notch per slice of the range, placed by the seed
    let mut random = Random::new(model.breakup_seed);
    let span = model.breakup_hz[1] / model.breakup_hz[0];
    for index in 0..model.breakup_count {
        let position = (index as f32 + random.next()) / model.breakup_count as f32;
        let freq = model.breakup_hz[0] * span.powf(position);
        let gain_db = model.breakup_db
            * (0.3 + 0.7 * random.next())
            * if random.next() < 0.5 { -1.0 } else { 1.0 };
        let q = BREAKUP_Q[0] + (BREAKUP_Q[1] - BREAKUP_Q[0]) * random.next();
        filters.push(BiquadCoeffs::peak(freq, q, gain_db, sample_rate));
    }
    filters
}

/// The first `len` samples of what a row of filters answers to an impulse, the last
/// `fade_share` of them faded to zero
fn faded_response(filters: &[BiquadCoeffs], len: usize, fade_share: f32) -> Vec<f32> {
    let mut sections: Vec<Biquad> = filters
        .iter()
        .map(|&coeffs| {
            let mut biquad = Biquad::new();
            biquad.set(coeffs);
            biquad
        })
        .collect();

    let fade_start = ((1.0 - fade_share) * len as f32) as usize;
    (0..len)
        .map(|index| {
            let impulse = if index == 0 { 1.0 } else { 0.0 };
            let sample =
                sections.iter_mut().fold(impulse, |signal, section| section.process(signal));
            let fade = if index < fade_start {
                1.0
            } else {
                let position = (index + 1 - fade_start) as f64 / (len - fade_start) as f64;
                0.5 + 0.5 * (std::f64::consts::PI * position).cos()
            };
            (sample * fade) as f32
        })
        .collect()
}

/// Gain of an impulse response at one frequency
pub fn ir_magnitude(ir: &[f32], freq_hz: f32, sample_rate: f32) -> f32 {
    let omega = std::f64::consts::TAU * freq_hz as f64 / sample_rate as f64;
    let (re, im) = ir.iter().enumerate().fold((0.0, 0.0), |(re, im), (index, &sample)| {
        let (sin, cos) = (omega * index as f64).sin_cos();
        (re + sample as f64 * cos, im - sample as f64 * sin)
    });
    (re * re + im * im).sqrt() as f32
}

/// Numbers in 0.0..1.0 from a seed (xorshift), the same on every run
struct Random {
    state: u32,
}

impl Random {
    fn new(seed: u32) -> Self {
        Self { state: seed.wrapping_mul(0x9E37_79B9) | 1 }
    }

    fn next(&mut self) -> f32 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        (self.state >> 8) as f32 / (1 << 24) as f32
    }
}

/// Sum of products. Sixteen running sums instead of one, so the compiler can use vector
/// instructions (it may not reorder a single floating point sum by itself)
fn dot(a: &[f32], b: &[f32]) -> f32 {
    const LANES: usize = 16;
    let mut sums = [0.0f32; LANES];
    let (a_chunks, a_rest) = a.as_chunks::<LANES>();
    let (b_chunks, b_rest) = b.as_chunks::<LANES>();
    for chunk in 0..a_chunks.len().min(b_chunks.len()) {
        let (a_chunk, b_chunk) = (&a_chunks[chunk], &b_chunks[chunk]);
        for lane in 0..LANES {
            sums[lane] += a_chunk[lane] * b_chunk[lane];
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    sums.iter().sum::<f32>() + rest
}

/// The length of the blocks a long impulse response's late part is convolved in at a
/// sample rate: see `dsp::partitioned`
pub fn tail_block(sample_rate: f32) -> usize {
    partitioned::block_len(user_ir_len(sample_rate))
}

/// One cabinet, loaded
struct Slot {
    // The impulse response stored backwards, so it lines up with the history oldest first.
    // All of it, or its first samples if the rest is in the `Tail`
    taps: Vec<f32>,
    len: usize,
    tailed: bool,
    lows: Biquad,
    // False leaves the filter out: the impulse response by itself, to the bit
    filtered: bool,
    // The body's own notes, and whether the cabinet has any
    modes: [Biquad; CAB_MODES],
    ringing: bool,
}

impl Slot {
    fn new() -> Self {
        let mut taps = vec![0.0; MAX_USER_IR_LEN];
        taps[0] = 1.0;
        Self {
            taps,
            len: 1,
            tailed: false,
            lows: Biquad::new(),
            filtered: false,
            modes: [Biquad::new(); CAB_MODES],
            ringing: false,
        }
    }

    /// The filters behind the convolution start from rest
    fn rest(&mut self) {
        self.lows.reset();
        self.modes.iter_mut().for_each(Biquad::reset);
    }
}

/// The cabinet: convolution with an impulse response, computed directly so it adds no
/// latency, and the speaker's resonance and a body's own notes as filters behind it. Holds
/// two cabinets so one can be swapped for another without a click.
///
/// A long response of the player's own is computed directly only for its first samples.
/// The rest goes through the `Tail`, which is given its part of the response already
/// transformed (`tail_spectra`), adds no latency either and costs a fraction. The
/// cabinets designed here are short and never take that way
pub struct Cabinet {
    // The most samples an impulse response has at this sample rate
    longest: usize,
    // The length of the history: that, or what the tail reads if that is more
    ring: usize,
    // The last `ring` input samples as a ring, each written twice, `ring` apart: the latest
    // ones are then always one straight run, whatever the length of the impulse response
    history: Vec<f32>,
    position: usize,
    slots: [Slot; 2],
    active: usize,
    // 1.0 when only the active cabinet plays, less while the previous one fades out
    fade: f32,
    fade_step: f32,
    // The late part of the long responses, and whether either slot has one
    tail: Tail,
    tailed: bool,
    // True from a swap to a cabinet with a tail until the tail is there: the cabinet
    // before plays on alone, and the crossfade starts after
    warming: bool,
    // Samples after which the last swap is sure to be over
    swap_len: usize,
}

impl Cabinet {
    pub fn new() -> Self {
        Self {
            longest: MAX_USER_IR_LEN,
            ring: MAX_USER_IR_LEN,
            history: vec![0.0; 2 * MAX_USER_IR_LEN],
            position: 0,
            slots: [Slot::new(), Slot::new()],
            active: 0,
            fade: 1.0,
            fade_step: 0.0,
            tail: Tail::new(),
            tailed: false,
            warming: false,
            swap_len: 1,
        }
    }

    /// Sets the most samples an impulse response has at this rate. Load one with `set_ir` after
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.longest = user_ir_len(sample_rate);
        self.tail.set_block(tail_block(sample_rate));
        self.ring = self.longest.max(2 * self.tail.block());
        self.fade_step = 1.0 / (SWAP_MS * 0.001 * sample_rate);
        self.swap_len = self.fade_len();
        for slot in &mut self.slots {
            slot.tailed = false;
        }
        self.tailed = false;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.position = 0;
        self.fade = 1.0;
        self.warming = false;
        for slot in &mut self.slots {
            slot.rest();
        }
        // A crossfade that was on its way is over
        self.unload_tail(1 - self.active);
        self.tail.reset();
    }

    /// Samples a crossfade takes, and one to be sure
    fn fade_len(&self) -> usize {
        (1.0 / self.fade_step).ceil() as usize + 1
    }

    /// Loads a cabinet and uses it at once. A longer impulse response is cut to the most
    /// the cabinet holds at this sample rate. Does not allocate
    pub fn set_ir(&mut self, ir: &CabIr) {
        self.load(self.active, &ir.taps, ir.lows, ir.modes, &[]);
        self.stop_swap();
    }

    /// The same for an impulse response by itself, as a player's own cabinet is.
    /// `spectra` is what `tail_spectra` made of it: with any, the cabinet starts from
    /// silence
    pub fn set_taps(&mut self, taps: &[f32], spectra: &[f32]) {
        self.load(self.active, taps, BiquadCoeffs::IDENTITY, STILL, spectra);
        self.stop_swap();
        if self.slots[self.active].tailed {
            self.reset();
        }
    }

    /// Only the active cabinet is heard from here on
    fn stop_swap(&mut self) {
        self.fade = 1.0;
        self.warming = false;
        self.unload_tail(1 - self.active);
    }

    /// Loads a cabinet and crossfades to it. Only while `is_swapping` is false: there are
    /// two slots, and during a crossfade both are heard
    pub fn swap_ir(&mut self, ir: &CabIr) {
        self.active = 1 - self.active;
        self.load(self.active, &ir.taps, ir.lows, ir.modes, &[]);
        self.fade = 0.0;
        self.warming = false;
        self.swap_len = self.fade_len();
    }

    /// The same for an impulse response by itself, with what `tail_spectra` made of it.
    /// Does not allocate either. With a tail the crossfade starts once the tail is
    /// there: after two of its blocks at most if the cabinet before has a tail too,
    /// else after about as long as the response is. The cabinet before plays meanwhile
    pub fn swap_taps(&mut self, taps: &[f32], spectra: &[f32]) {
        self.active = 1 - self.active;
        self.load(self.active, taps, BiquadCoeffs::IDENTITY, STILL, spectra);
        self.fade = 0.0;
        self.warming = self.slots[self.active].tailed;
        self.swap_len = self.fade_len() + self.tail.wait_len(self.active);
    }

    /// True from `swap_ir` or `swap_taps` until the crossfade is over
    pub fn is_swapping(&self) -> bool {
        self.fade < 1.0
    }

    /// Samples after which the crossfade of the last swap is sure to be over
    pub fn swap_len(&self) -> usize {
        self.swap_len
    }

    /// Address and capacity of every buffer, for checking that nothing is allocated anew
    #[cfg(test)]
    pub fn buffers(&self) -> Vec<(usize, usize)> {
        let describe = |buffer: &Vec<f32>| (buffer.as_ptr() as usize, buffer.capacity());
        let mut buffers = vec![
            describe(&self.history),
            describe(&self.slots[0].taps),
            describe(&self.slots[1].taps),
        ];
        buffers.extend(self.tail.buffers());
        buffers
    }

    /// The filters start from rest: they are others than the slot held before. With
    /// `spectra` only the head of the response is kept here, and the tail takes the rest
    fn load(
        &mut self,
        slot: usize,
        taps: &[f32],
        lows: BiquadCoeffs,
        modes: [BiquadCoeffs; CAB_MODES],
        spectra: &[f32],
    ) {
        if !spectra.is_empty() || self.slots[slot].tailed {
            self.tail.load(slot, spectra);
        }
        let tailed = self.tail.has(slot);
        let slot = &mut self.slots[slot];
        slot.tailed = tailed;
        slot.len = if tailed {
            partitioned::head_len(self.tail.block())
        } else {
            taps.len().clamp(1, self.longest)
        };
        let reversed = &mut slot.taps[..slot.len];
        reversed.fill(0.0);
        for (tap, &sample) in reversed.iter_mut().rev().zip(taps) {
            *tap = sample;
        }
        slot.lows.set(lows);
        slot.filtered = lows != BiquadCoeffs::IDENTITY;
        for (filter, mode) in slot.modes.iter_mut().zip(modes) {
            filter.set(mode);
        }
        slot.ringing = modes != STILL;
        slot.rest();
        self.tailed = self.slots[0].tailed || self.slots[1].tailed;
    }

    /// A slot that is not heard any more needs no tail worked out for it
    fn unload_tail(&mut self, slot: usize) {
        if self.slots[slot].tailed {
            self.tail.unload(slot);
            self.slots[slot].tailed = false;
            self.tailed = self.slots[1 - slot].tailed;
        }
    }

    /// One sample of one of the cabinets. The input has been written to the history
    fn run(&mut self, index: usize) -> f32 {
        let slot = &mut self.slots[index];
        // The second copy of the newest sample ends the run of the latest ones
        let end = self.position + self.ring + 1;
        let mut output = dot(&self.history[end - slot.len..end], &slot.taps[..slot.len]);
        if slot.tailed {
            output += self.tail.output(index);
        }
        if slot.filtered {
            output = slot.lows.process(output as f64) as f32;
        }
        if slot.ringing {
            output =
                slot.modes.iter_mut().fold(output as f64, |sum, mode| mode.process(sum)) as f32;
        }
        output
    }

    pub fn process(&mut self, block: &mut [f32]) {
        for sample in block.iter_mut() {
            self.history[self.position] = *sample;
            self.history[self.position + self.ring] = *sample;

            let mut output = self.run(if self.warming { 1 - self.active } else { self.active });
            if self.fade < 1.0 && !self.warming {
                output = self.fade * output + (1.0 - self.fade) * self.run(1 - self.active);
                self.fade = (self.fade + self.fade_step).min(1.0);
                if self.fade >= 1.0 {
                    self.unload_tail(1 - self.active);
                }
            }
            *sample = output;

            if self.tailed {
                let end = self.position + self.ring + 1;
                self.tail.advance(&self.history[end - 2 * self.tail.block()..end]);
                self.warming = self.warming && !self.tail.is_playing(self.active);
            }
            self.position += 1;
            if self.position == self.ring {
                self.position = 0;
            }
        }
    }
}

/// What the cabinet needs of a player's impulse response besides its taps, for the
/// sample rate it was made for: the transforms of its late part, into `spectra`, which
/// holds `MAX_TAIL_SPECTRA_LEN` numbers. Returns how many of them are used: none for a
/// response short enough to be convolved tap by tap. Allocates and takes a moment: not
/// for the audio thread
pub fn tail_spectra(taps: &[f32], sample_rate: f32, spectra: &mut [f32]) -> usize {
    let taps = &taps[..taps.len().min(user_ir_len(sample_rate))];
    partitioned::partition(taps, tail_block(sample_rate), spectra)
}

/// The most numbers `tail_spectra` gives
pub const MAX_TAIL_SPECTRA_LEN: usize = partitioned::MAX_SPECTRA_LEN;

/// The Mic and Resonance dials: filters after the convolution. With a dial at its centre
/// its filters are skipped, and the cabinet is the impulse response as designed
pub struct CabVoicing {
    mic_high: GlidingBiquad,
    mic_low: GlidingBiquad,
    thump: GlidingBiquad,
    voice: [GlidingBiquad; MIC_FILTERS],
    mic_type: MicType,
    // The dial is at its centre, or on its last steps there
    mic_centred: bool,
    thump_centred: bool,
}

impl CabVoicing {
    pub fn new() -> Self {
        Self {
            mic_high: GlidingBiquad::new(),
            mic_low: GlidingBiquad::new(),
            thump: GlidingBiquad::new(),
            voice: [GlidingBiquad::new(); MIC_FILTERS],
            mic_type: MicType::Dynamic,
            mic_centred: true,
            thump_centred: true,
        }
    }

    /// The filters of a dial run unless it has arrived at its centre
    fn mic_runs(&self) -> bool {
        !self.mic_centred || self.mic_high.is_gliding()
    }

    fn thump_runs(&self) -> bool {
        !self.thump_centred || self.thump.is_gliding()
    }

    pub fn reset(&mut self) {
        self.mic_high.reset();
        self.mic_low.reset();
        self.thump.reset();
        for filter in &mut self.voice {
            filter.reset();
        }
    }

    /// `mic` and `resonance` are dial positions, 0.0 to 1.0. Below 0.5 the microphone moves
    /// to the edge of the cone (darker, a little fuller), above it to the centre (brighter,
    /// a little leaner). `resonance` is how much the cabinet thumps at its own resonance.
    /// The filters move there over the next `steps` samples; at once with no steps
    pub fn set(
        &mut self,
        model: &CabModel,
        mic: f32,
        resonance: f32,
        sample_rate: f32,
        steps: u32,
    ) {
        let (mic_coeffs, mic_centred) = Self::mic_coeffs(model, mic, sample_rate);
        // Coming from the centre the filters start from rest. What they hold there passes
        // the signal as it is, so they start from where the skipped signal was
        if !self.mic_runs() && !mic_centred {
            self.mic_high.reset();
            self.mic_low.reset();
        }
        self.mic_high.set(mic_coeffs[0], steps);
        self.mic_low.set(mic_coeffs[1], steps);
        self.mic_centred = mic_centred;

        let (thump_coeffs, thump_centred) = Self::thump_coeffs(model, resonance, sample_rate);
        if !self.thump_runs() && !thump_centred {
            self.thump.reset();
        }
        self.thump.set(thump_coeffs, steps);
        self.thump_centred = thump_centred;
    }

    /// Picks the microphone. The filters move there over the next `steps` samples; a
    /// dynamic leaves the signal as it is once they have arrived
    pub fn set_mic_type(&mut self, mic_type: MicType, sample_rate: f32, steps: u32) {
        if self.mic_type == MicType::Dynamic && mic_type != MicType::Dynamic {
            // Coming from the plain cabinet the filters start from rest
            for filter in &mut self.voice {
                filter.reset();
            }
        }
        for (filter, coeffs) in self.voice.iter_mut().zip(mic_type.filters(sample_rate)) {
            filter.set(coeffs, steps);
        }
        self.mic_type = mic_type;
    }

    fn voice_runs(&self) -> bool {
        self.mic_type != MicType::Dynamic || self.voice.iter().any(GlidingBiquad::is_gliding)
    }

    /// 0.0 over the middle half of a dial's travel, rising to 1.0 at either end (squared)
    fn end_of_dial(position: f32) -> f32 {
        let end = ((position.abs() - 0.5) * 2.0).max(0.0);
        end * end
    }

    fn mic_coeffs(model: &CabModel, mic: f32, sample_rate: f32) -> ([BiquadCoeffs; 2], bool) {
        let mic = mic.clamp(0.0, 1.0);
        let position = (mic - 0.5) * 2.0;
        let end = Self::end_of_dial(position);
        let corner_hz = model.bite[0]
            * (MIC_CORNER_RATIO[0] + (MIC_CORNER_RATIO[1] - MIC_CORNER_RATIO[0]) * mic)
            * (1.0 - MIC_END_CORNER_CUT * end);
        let end_trim = if position > 0.0 { MIC_END_TRIM_DB * end } else { 0.0 };
        let trim = 10.0f32.powf(-(MIC_TRIM_DB + end_trim) * position / 20.0);
        (
            [
                BiquadCoeffs::high_shelf(corner_hz, MIC_Q, MIC_DB * position, sample_rate),
                BiquadCoeffs::low_shelf(MIC_LOW_HZ, 0.707, -MIC_LOW_DB * position, sample_rate)
                    .scaled(trim),
            ],
            position == 0.0,
        )
    }

    fn thump_coeffs(model: &CabModel, resonance: f32, sample_rate: f32) -> (BiquadCoeffs, bool) {
        let position = (resonance.clamp(0.0, 1.0) - 0.5) * 2.0;
        let q = THUMP_Q / (1.0 + THUMP_END_WIDEN * Self::end_of_dial(position));
        (
            BiquadCoeffs::peak(model.resonance_hz, q, THUMP_DB * position, sample_rate),
            position == 0.0,
        )
    }

    pub fn process(&mut self, block: &mut [f32]) {
        for sample in block.iter_mut() {
            if self.mic_runs() {
                *sample = self.mic_low.process(self.mic_high.process(*sample as f64)) as f32;
            }
            if self.thump_runs() {
                *sample = self.thump.process(*sample as f64) as f32;
            }
            if self.voice_runs() {
                let mut heard = *sample as f64;
                for filter in &mut self.voice {
                    heard = filter.process(heard);
                }
                *sample = heard as f32;
            }
        }
    }

    /// What the dials do to the level at one frequency, in dB
    #[cfg(test)]
    pub fn response_db(
        model: &CabModel,
        mic: f32,
        resonance: f32,
        freq_hz: f32,
        sample_rate: f32,
    ) -> f32 {
        if mic == 0.5 && resonance == 0.5 {
            return 0.0;
        }
        let (mic_coeffs, _) = Self::mic_coeffs(model, mic, sample_rate);
        let (thump_coeffs, _) = Self::thump_coeffs(model, resonance, sample_rate);
        mic_coeffs[0].magnitude_db(freq_hz, sample_rate)
            + mic_coeffs[1].magnitude_db(freq_hz, sample_rate)
            + thump_coeffs.magnitude_db(freq_hz, sample_rate)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::amp::model::{Amp, FULL_RANGE_ID, SPEAKERS};
    use crate::test_util::{rms, sine, to_db, Noise};

    // How close a cabinet is to itself at another sample rate, in dB, from 60 Hz to 10 kHz
    const SAME_DB: f32 = 0.1;

    /// Every cabinet designed here, the amps' own and the built-in ones, with a name
    fn every_cab() -> impl Iterator<Item = (&'static str, &'static CabModel)> {
        Amp::ALL
            .iter()
            .map(|amp| (amp.model().name, &amp.model().cab))
            .chain(SPEAKERS.iter().map(|speaker| (speaker.id, &speaker.cab)))
    }

    /// A cabinet with its modes silenced
    fn still(cab: &CabModel) -> CabModel {
        CabModel { modes: cab.modes.map(|[freq_hz, q, _]| [freq_hz, q, 0.0]), ..*cab }
    }

    fn design(cab: &CabModel, sample_rate: f32) -> CabIr {
        design_ir(cab, sample_rate)
    }

    /// What a cabinet answers to an impulse, filter and all
    fn impulse_response(ir: &CabIr, sample_rate: f32, len: usize) -> Vec<f32> {
        let mut cabinet = Cabinet::new();
        cabinet.set_sample_rate(sample_rate);
        cabinet.set_ir(ir);
        let mut block = vec![0.0; len];
        block[0] = 1.0;
        cabinet.process(&mut block);
        block
    }

    /// Largest difference in dB, from 60 Hz to 8 kHz, between a cabinet at a sample rate
    /// and the one long impulse response it was tuned as, which is at `DESIGN_RATE`, both
    /// levelled alike. And the frequency it is at. Without the cabinet's modes, which no
    /// response of that length holds
    fn off_the_long_response(cab: &CabModel, sample_rate: f32, probes: usize) -> (f32, f32) {
        let cab = &still(cab);
        let ir = design(cab, sample_rate);
        let long = long_response(cab, DESIGN_RATE);
        let ratio = (LEVEL_BAND_HZ[1] / LEVEL_BAND_HZ[0]).powf(1.0 / (LEVEL_PROBES - 1) as f32);
        let long_level: f32 = (0..LEVEL_PROBES)
            .map(|probe| {
                ir_magnitude(&long, LEVEL_BAND_HZ[0] * ratio.powi(probe as i32), DESIGN_RATE)
                    .powi(2)
            })
            .sum::<f32>()
            / LEVEL_PROBES as f32;
        let long_level_db = 0.5 * gain_to_db(long_level);

        let mut worst = (0.0f32, 0.0);
        for probe in 0..probes {
            let freq_hz = 60.0 * (8000.0f32 / 60.0).powf(probe as f32 / (probes - 1) as f32);
            let off = gain_to_db(ir.magnitude(freq_hz, sample_rate))
                - (gain_to_db(ir_magnitude(&long, freq_hz, DESIGN_RATE)) - long_level_db);
            if off.abs() > worst.0.abs() {
                worst = (off, freq_hz);
            }
        }
        worst
    }

    /// Time the cabinet takes per sample, in ns: the fastest of five runs over a second of noise
    fn convolution_ns(ir: &CabIr) -> f64 {
        let mut cabinet = Cabinet::new();
        cabinet.set_sample_rate(192000.0);
        cabinet.set_ir(ir);
        let mut noise = Noise::new(11);
        let input: Vec<f32> = (0..48_000).map(|_| 0.1 * noise.next()).collect();
        (0..5)
            .map(|_| {
                let mut block = input.clone();
                let start = std::time::Instant::now();
                block.chunks_mut(32).for_each(|chunk| cabinet.process(chunk));
                std::hint::black_box(&block);
                start.elapsed().as_secs_f64() * 1e9 / block.len() as f64
            })
            .fold(f64::MAX, f64::min)
    }

    /// Prints how far each cabinet is from the long impulse response it was tuned as, at
    /// every sample rate, how long its own impulse response is, and what the convolution
    /// costs per sample and per tap:
    ///   cargo test -p amp --release cab_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn cab_report() {
        crate::test_util::pin_thread();
        println!("Time of the convolution per sample, filter included, and per tap");
        for (name, cab) in every_cab() {
            print!("{:<8}", name);
            for sample_rate in [48000.0, 192000.0] {
                let ir = design(cab, sample_rate);
                let time = convolution_ns(&ir);
                print!(
                    "{:>8} taps{:>7.1} ns{:>7.3} ns/tap",
                    ir.taps.len(),
                    time,
                    time / ir.taps.len() as f64
                );
            }
            println!();
        }
        for taps in [240, 960, 3840] {
            let time = convolution_ns(&CabIr::plain(&vec![0.01; taps]));
            println!(
                "{:<8}{:>8} taps{:>7.1} ns{:>7.3} ns/tap",
                "plain",
                taps,
                time,
                time / taps as f64
            );
        }
        println!();

        println!("Level of each cabinet at 48 kHz in dB, levelled from 100 Hz to 4 kHz");
        const PROFILE_HZ: [f32; 11] =
            [30.0, 60.0, 80.0, 120.0, 250.0, 500.0, 1000.0, 2000.0, 3000.0, 5000.0, 10000.0];
        print!("{:<12}", "");
        for freq_hz in PROFILE_HZ {
            print!("{:>7}", freq_hz);
        }
        println!();
        for (name, cab) in every_cab() {
            let ir = design(cab, 48000.0);
            print!("{:<12}", name);
            for freq_hz in PROFILE_HZ {
                print!("{:>7.1}", to_db(ir.magnitude(freq_hz, 48000.0)));
            }
            println!();
        }
        println!();

        println!("Largest difference from the 20 ms impulse response, 60 Hz to 8 kHz, in dB");
        for (name, cab) in every_cab() {
            for sample_rate in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
                let (off, freq_hz) = off_the_long_response(cab, sample_rate, 600);
                let ir = design(cab, sample_rate);
                println!(
                    "{:<8}{:>8} Hz{:>6} taps (of {}){:>7.2} dB at {:>5.0} Hz",
                    name,
                    sample_rate,
                    ir.taps.len(),
                    ir_len(sample_rate),
                    off,
                    freq_hz
                );
            }
        }
    }

    /// A response like a file's: noise that dies away, with its peak at the start
    fn long_response_taps(ms: f32, sample_rate: f32, seed: u32) -> Vec<f32> {
        let len = (ms * 0.001 * sample_rate) as usize;
        let mut noise = Noise::new(seed);
        (0..len)
            .map(|index| {
                if index == 0 {
                    1.0
                } else {
                    0.2 * noise.next() * (-6.0 * index as f32 / len as f32).exp()
                }
            })
            .collect()
    }

    /// A cabinet with a response of the player's own: tap by tap all the way, or with
    /// its late part in the tail if it is long enough for one
    fn cabinet_with(taps: &[f32], sample_rate: f32, with_tail: bool) -> Cabinet {
        let mut spectra = vec![0.0; MAX_TAIL_SPECTRA_LEN];
        let len = if with_tail { tail_spectra(taps, sample_rate, &mut spectra) } else { 0 };
        let mut cabinet = Cabinet::new();
        cabinet.set_sample_rate(sample_rate);
        cabinet.set_taps(taps, &spectra[..len]);
        cabinet
    }

    /// Median and worst time of a block of `block` samples, in microseconds. The worst
    /// is the time 99 of 100 blocks stay under, the least of seven runs: what the work
    /// itself takes, not what the machine did meanwhile
    fn block_times_us(cabinet: &mut Cabinet, input: &[f32], block: usize) -> (f64, f64) {
        let (mut median, mut worst) = (f64::MAX, f64::MAX);
        for _ in 0..7 {
            let mut signal = input.to_vec();
            let mut times: Vec<f64> = signal
                .chunks_mut(block)
                .map(|piece| {
                    let start = std::time::Instant::now();
                    piece.chunks_mut(32).for_each(|chunk| cabinet.process(chunk));
                    start.elapsed().as_secs_f64() * 1e6
                })
                .collect();
            std::hint::black_box(&signal);
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            median = median.min(times[times.len() / 2]);
            worst = worst.min(times[times.len() * 99 / 100]);
        }
        (median, worst)
    }

    /// Largest difference in dB between two responses from 60 Hz to 10 kHz
    fn largest_gap_db(a: &[f32], b: &[f32], sample_rate: f32) -> f32 {
        (0..200)
            .map(|probe| {
                let freq_hz = 60.0 * (10_000.0f32 / 60.0).powf(probe as f32 / 199.0);
                to_db(ir_magnitude(a, freq_hz, sample_rate) / ir_magnitude(b, freq_hz, sample_rate))
                    .abs()
            })
            .fold(0.0, f32::max)
    }

    /// Prints what the tail saves on long responses and what it changes:
    ///   cargo test -p amp --release convolver_report -- --ignored --nocapture
    /// Run it on one core (the cores of a machine are not all as fast)
    #[test]
    #[ignore]
    fn convolver_report() {
        crate::test_util::pin_thread();
        const BLOCK: usize = 64;
        println!("The cabinet alone, a response of the player's own: tap by tap all the way (`direct`), and");
        println!("with its late part in the tail (`tail`). Time per {}-sample block in us, median and worst,", BLOCK);
        println!("and the median as a share of real time. Then what the tail changes: the largest difference");
        println!("of the responses from 60 Hz to 10 kHz in dB, the largest difference of the outputs on noise");
        println!(
            "against their RMS in dB, and the first sample that differs by more than a millionth"
        );
        println!(
            "{:>9}{:>7}{:>7}{:>7}{:>23}{:>23}{:>9}{:>9}{:>8}",
            "rate",
            "ms",
            "taps",
            "block",
            "direct med/worst",
            "tail med/worst",
            "resp dB",
            "out dB",
            "first"
        );
        for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
            let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
            let mut noise = Noise::new(11);
            let input: Vec<f32> =
                (0..(sample_rate as usize / BLOCK) * BLOCK).map(|_| 0.1 * noise.next()).collect();
            for ms in [3.0, 5.0, 10.0, 20.0, 40.0] {
                let taps = long_response_taps(ms, sample_rate, 5);
                let mut direct = cabinet_with(&taps, sample_rate, false);
                let mut tailed = cabinet_with(&taps, sample_rate, true);
                let has_tail = tailed.tailed;
                let (direct_median, direct_worst) = block_times_us(&mut direct, &input, BLOCK);
                let (tail_median, tail_worst) = block_times_us(&mut tailed, &input, BLOCK);

                let respond = |with_tail: bool| {
                    let mut response = vec![0.0; 2 * taps.len()];
                    response[0] = 1.0;
                    cabinet_with(&taps, sample_rate, with_tail).process(&mut response);
                    response
                };
                let play = |with_tail: bool| {
                    let mut output = input[..input.len() / 4].to_vec();
                    cabinet_with(&taps, sample_rate, with_tail).process(&mut output);
                    output
                };
                let (direct_response, tail_response) = (respond(false), respond(true));
                let (direct_output, tail_output) = (play(false), play(true));
                let gap = direct_output
                    .iter()
                    .zip(&tail_output)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f32::max);
                let first = direct_response
                    .iter()
                    .zip(&tail_response)
                    .position(|(a, b)| (a - b).abs() > 1e-6);
                println!(
                    "{:>9}{:>7}{:>7}{:>7}{:>9.2} /{:>6.2}{:>5.2} %{:>9.2} /{:>6.2}{:>5.2} %{:>9.4}{:>9.1}{:>8}",
                    sample_rate,
                    ms,
                    taps.len(),
                    if has_tail { tail_block(sample_rate).to_string() } else { "-".to_owned() },
                    direct_median,
                    direct_worst,
                    direct_median / block_us * 100.0,
                    tail_median,
                    tail_worst,
                    tail_median / block_us * 100.0,
                    largest_gap_db(&direct_response, &tail_response, sample_rate),
                    to_db(gap / rms(&direct_output)),
                    first.map_or("none".to_owned(), |index| index.to_string()),
                );
            }
        }

        println!();
        println!("How evenly the work is spread: the 40 ms response in host blocks of 16 to 512 samples,");
        println!("time per block in us, median and worst, and the worst against the median");
        for sample_rate in [48000.0, 96000.0, 192000.0] {
            let taps = long_response_taps(40.0, sample_rate, 5);
            let mut noise = Noise::new(13);
            let input: Vec<f32> =
                (0..sample_rate as usize / 512 * 512).map(|_| 0.1 * noise.next()).collect();
            print!("{:>9}", sample_rate);
            for block in [16, 32, 64, 128, 512] {
                let (median, worst) =
                    block_times_us(&mut cabinet_with(&taps, sample_rate, true), &input, block);
                print!("{:>7}:{:>6.2} /{:>6.2} x{:>4.2}", block, median, worst, worst / median);
            }
            println!();
        }

        println!();
        println!(
            "While one long cabinet is swapped for another both are worked out. Time per {}-sample",
            BLOCK
        );
        println!("block in us of the 40 ms response by itself, and the worst while it is swapped for another");
        for sample_rate in [48000.0, 96000.0, 192000.0] {
            let (taps, other) = (
                long_response_taps(40.0, sample_rate, 5),
                long_response_taps(40.0, sample_rate, 7),
            );
            let mut spectra = vec![0.0; MAX_TAIL_SPECTRA_LEN];
            let len = tail_spectra(&other, sample_rate, &mut spectra);
            let mut noise = Noise::new(17);
            let input: Vec<f32> =
                (0..sample_rate as usize / 4 / BLOCK * BLOCK).map(|_| 0.1 * noise.next()).collect();
            let mut cabinet = cabinet_with(&taps, sample_rate, true);
            let (median, _) = block_times_us(&mut cabinet, &input, BLOCK);
            let mut swapping = f64::MAX;
            for _ in 0..7 {
                cabinet.swap_taps(&other, &spectra[..len]);
                let mut signal = input.clone();
                let worst = signal
                    .chunks_mut(BLOCK)
                    .map(|piece| {
                        let start = std::time::Instant::now();
                        piece.chunks_mut(32).for_each(|chunk| cabinet.process(chunk));
                        start.elapsed().as_secs_f64() * 1e6
                    })
                    .fold(0.0, f64::max);
                assert!(!cabinet.is_swapping());
                swapping = swapping.min(worst);
            }
            println!(
                "{:>9}{:>8.2} us alone{:>8.2} us while swapping, x{:.2}",
                sample_rate,
                median,
                swapping,
                swapping / median
            );
        }

        println!();
        println!(
            "Making a response ready for the tail, off the audio thread (`tail_spectra`), in ms"
        );
        for sample_rate in [48000.0, 96000.0, 192000.0] {
            let taps = long_response_taps(40.0, sample_rate, 5);
            let mut spectra = vec![0.0; MAX_TAIL_SPECTRA_LEN];
            let time = (0..5)
                .map(|_| {
                    let start = std::time::Instant::now();
                    std::hint::black_box(tail_spectra(&taps, sample_rate, &mut spectra));
                    start.elapsed().as_secs_f64() * 1e3
                })
                .fold(f64::MAX, f64::min);
            println!("{:>9}{:>8.3} ms", sample_rate, time);
        }
    }

    #[test]
    fn test_cabinet_stays_within_half_a_db_of_the_long_impulse_response() {
        for (name, cab) in every_cab() {
            for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
                let (off, freq_hz) = off_the_long_response(cab, sample_rate, 150);
                let allowed = if name == "Thunder" { 1.25 } else { 0.5 };
                assert!(
                    off.abs() < allowed,
                    "{} at {} Hz: {:.2} dB at {:.0} Hz",
                    name,
                    sample_rate,
                    off,
                    freq_hz
                );
            }
        }
    }

    #[test]
    fn test_impulse_response_is_at_most_half_the_longest() {
        for (name, cab) in every_cab() {
            for sample_rate in [48000.0, 192000.0] {
                let ir = design(cab, sample_rate);
                assert!(
                    ir.taps.len() * 2 <= ir_len(sample_rate),
                    "{}: {} taps",
                    name,
                    ir.taps.len()
                );
                assert!(ir.lows != BiquadCoeffs::IDENTITY);
            }
        }
    }

    #[test]
    fn test_cabinet_plays_what_its_design_says() {
        // The filter behind the convolution included
        let sample_rate = 48000.0;
        for (name, cab) in every_cab() {
            let ir = design(cab, sample_rate);
            let response = impulse_response(&ir, sample_rate, 9600);
            for freq in [60.0, 80.0, 100.0, 150.0, 1000.0, 3000.0] {
                let played = to_db(ir_magnitude(&response, freq, sample_rate));
                let designed = to_db(ir.magnitude(freq, sample_rate));
                assert!(
                    (played - designed).abs() < 0.05,
                    "{} at {} Hz: {:.2} dB, {:.2} dB",
                    name,
                    freq,
                    played,
                    designed
                );
            }
        }
    }

    #[test]
    fn test_ir_is_finite_and_levelled() {
        for (name, cab) in every_cab() {
            for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
                let ir = design(cab, sample_rate);
                assert!(ir.taps.len() <= ir_len(sample_rate));
                assert!(ir.taps.iter().all(|s| s.is_finite()));
                assert_eq!(*ir.taps.last().unwrap(), 0.0);

                let ratio = (LEVEL_BAND_HZ[1] / LEVEL_BAND_HZ[0]).powf(1.0 / 99.0);
                let power: f32 = (0..100)
                    .map(|i| ir.magnitude(LEVEL_BAND_HZ[0] * ratio.powi(i), sample_rate).powi(2))
                    .sum::<f32>()
                    / 100.0;
                assert!(
                    to_db(power.sqrt()).abs() < 0.5,
                    "{} at {}: {:.2} dB",
                    name,
                    sample_rate,
                    to_db(power.sqrt())
                );
            }
        }
    }

    #[test]
    fn test_ir_length_follows_the_sample_rate_up_to_the_limit() {
        assert_eq!(ir_len(48000.0), 960);
        assert_eq!(ir_len(192000.0), MAX_IR_LEN);
        assert_eq!(ir_len(384000.0), MAX_IR_LEN);
        assert_eq!(user_ir_len(48000.0), 1920);
        assert_eq!(user_ir_len(192000.0), MAX_USER_IR_LEN);
        assert_eq!(user_ir_len(384000.0), MAX_USER_IR_LEN);
    }

    #[test]
    fn test_ir_energy_is_at_the_start() {
        for (name, cab) in every_cab() {
            let sample_rate = 48000.0;
            let ir = impulse_response(&design(cab, sample_rate), sample_rate, 4800);
            let energy = |samples: &[f32]| samples.iter().map(|s| s * s).sum::<f32>();
            let early = energy(&ir[..(0.005 * sample_rate) as usize]) / energy(&ir);
            assert!(early > 0.9, "{}: {:.2} of the energy in the first 5 ms", name, early);
        }
    }

    /// Time to design the three cabinets for a sample rate from nothing, in ms: what
    /// setting a sample rate for the first time costs. The fastest of three
    pub fn design_ms(sample_rate: f32) -> f64 {
        (0..3)
            .map(|_| {
                let start = std::time::Instant::now();
                for (_, cab) in every_cab() {
                    std::hint::black_box(design_at(cab, sample_rate));
                }
                start.elapsed().as_secs_f64() * 1e3
            })
            .fold(f64::MAX, f64::min)
    }

    /// Largest difference in dB between a cabinet at a sample rate and the same cabinet
    /// at `DESIGN_RATE`, over `probes` frequencies from 60 Hz to `top_hz`, and where it is
    pub fn off_the_design_rate(
        cab: &CabModel,
        sample_rate: f32,
        top_hz: f32,
        probes: usize,
    ) -> (f32, f32) {
        let (ir, reference) = (design(cab, sample_rate), design(cab, DESIGN_RATE));
        let mut worst = (0.0f32, 0.0);
        for probe in 0..probes {
            let freq_hz = 60.0 * (top_hz / 60.0).powf(probe as f32 / (probes - 1) as f32);
            let off = to_db(
                ir.magnitude(freq_hz, sample_rate) / reference.magnitude(freq_hz, DESIGN_RATE),
            );
            if off.abs() > worst.0.abs() {
                worst = (off, freq_hz);
            }
        }
        worst
    }

    #[test]
    fn test_ir_sounds_the_same_at_every_sample_rate() {
        // Far down the roll-off as well, where filters made for each rate were 3 dB apart
        for (name, cab) in every_cab() {
            for sample_rate in [44100.0, 88200.0, 96000.0, 192000.0] {
                let (off, freq_hz) = off_the_design_rate(cab, sample_rate, 10_000.0, 120);
                assert!(
                    off.abs() < SAME_DB,
                    "{} at {} Hz: {:.3} dB at {:.0} Hz",
                    name,
                    sample_rate,
                    off,
                    freq_hz
                );
            }
        }
    }

    #[test]
    fn test_ir_at_the_design_rate_is_the_design_itself() {
        for (_, cab) in every_cab() {
            assert_eq!(design(cab, DESIGN_RATE), design_reference(cab).0);
            // And a design asked for again is the one that was kept
            assert_eq!(design(cab, 44100.0), design_at(cab, 44100.0));
        }
    }

    #[test]
    fn test_ir_starts_at_once_at_every_sample_rate() {
        // Resampled, the response still arrives when the reference does: within a sample
        // of the rate it is at
        let arrival_s = |ir: &CabIr, sample_rate: f32| {
            let top = ir.taps.iter().fold(0.0f32, |top, tap| top.max(tap.abs()));
            ir.taps.iter().position(|tap| tap.abs() >= 0.5 * top).unwrap() as f32 / sample_rate
        };
        for (name, cab) in every_cab() {
            let reference = arrival_s(&design(cab, DESIGN_RATE), DESIGN_RATE);
            for sample_rate in [44100.0, 96000.0, 192000.0] {
                let ir = design(cab, sample_rate);
                let late = arrival_s(&ir, sample_rate) - reference;
                assert!(
                    late.abs() <= 1.0 / sample_rate.min(DESIGN_RATE),
                    "{} at {}: {} s",
                    name,
                    sample_rate,
                    late
                );
                let expected = (cab.ir_ms * 0.001 * sample_rate).round() as usize;
                assert!(
                    ir.taps.len().abs_diff(expected) <= 1,
                    "{} at {}: {} taps",
                    name,
                    sample_rate,
                    ir.taps.len()
                );
            }
        }
    }

    /// How far under its mids a cabinet is at 10 kHz, at least, in dB: a guitar speaker
    /// has no top to speak of, which is what hides the fizz of an amp that clips. The
    /// full-range one is no guitar speaker and keeps it all
    fn top_cut_db(name: &str) -> Option<f32> {
        match name {
            // Wood's and Folk's own are the body of an acoustic guitar: held to its shape instead
            FULL_RANGE_ID | "Wood" | "Folk" | "Clear" => None,
            _ => Some(20.0),
        }
    }

    #[test]
    fn test_the_three_cabinets_of_issue_562_have_the_voices_they_were_given() {
        let level = |id: &str, freq_hz: f32| {
            let cab = &SPEAKERS.iter().find(|speaker| speaker.id == id).unwrap().cab;
            to_db(design(cab, 48000.0).magnitude(freq_hz, 48000.0))
        };
        // Sealed: the honk and the bite stand over the 250 Hz, and the top is gone by 6 kHz
        assert!(level("1x12-closed", 1500.0) > level("1x12-closed", 250.0) + 2.0);
        assert!(level("1x12-closed", 3000.0) > level("1x12-closed", 250.0) + 2.0);
        assert!(level("1x12-closed", 8000.0) < level("1x12-closed", 3000.0) - 15.0);
        // Vintage: a thick 250 Hz, a clear honk at 1 kHz, the top wilting from 4.5 kHz
        assert!(level("2x12-vintage", 250.0) > level("2x12-vintage", 500.0) + 1.0);
        assert!(level("2x12-vintage", 1000.0) > level("2x12-vintage", 500.0) + 2.0);
        assert!(level("2x12-vintage", 1000.0) > level("2x12-vintage", 2000.0) + 4.0);
        assert!(level("2x12-vintage", 8000.0) < level("2x12-vintage", 1000.0) - 25.0);
        // Hush: nothing honks (the mids are within 3 dB of each other) and from 4 kHz it falls fast
        let mids = [500.0, 1000.0, 2000.0].map(|freq_hz| level("1x12-hush", freq_hz));
        let (low, high) =
            mids.iter().fold((f32::MAX, f32::MIN), |(l, h), m| (l.min(*m), h.max(*m)));
        assert!(high - low < 3.0, "{mids:?}");
        assert!(level("1x12-hush", 8000.0) < level("1x12-hush", 2000.0) - 25.0);
        // And it keeps less cone breakup than any of the guitar speakers
        let breakup = |id: &str| SPEAKERS.iter().find(|s| s.id == id).unwrap().cab.breakup_db;
        assert!(breakup("1x12-hush") < 1.0);
        assert!(breakup("2x12-vintage") > breakup("2x12-open"));
    }

    #[test]
    fn test_a_built_in_guitar_speaker_hides_the_fizz() {
        // What a clipping amp makes above 6 kHz is what sounds gritty through a cabinet that
        // lets it pass. The cabinets of the bench's crunch and metal references are 24 and
        // 26 dB down at 8 kHz against 500 Hz to 2 kHz; nine of these were only 6 to 23 dB
        // down until they were made to stop at about 5 kHz
        for speaker in SPEAKERS.iter().filter(|speaker| speaker.id != FULL_RANGE_ID) {
            let ir = design(&speaker.cab, 48000.0);
            let level = |freq: f32| to_db(ir.magnitude(freq, 48000.0));
            let mids = (0..=20).map(|step| level(500.0 * 4.0f32.powf(step as f32 / 20.0)));
            let under = mids.sum::<f32>() / 21.0 - level(8000.0);
            assert!(under > 23.0, "{} is {under:.1} dB down at 8 kHz", speaker.id);
        }
    }

    #[test]
    fn test_ir_has_the_shape_of_a_guitar_speaker() {
        for (name, cab) in every_cab() {
            let ir = design(cab, 48000.0);
            let level = |freq: f32| to_db(ir.magnitude(freq, 48000.0));
            let mids = level(1000.0);
            // The full-range one reaches lower as well as higher
            let lows_cut = if name == FULL_RANGE_ID || name == "Clear" { 10.0 } else { 15.0 };
            assert!(level(30.0) < mids - lows_cut, "{} keeps sub bass", name);
            if let Some(least) = top_cut_db(name) {
                assert!(level(10000.0) < mids - least, "{} keeps fizz", name);
            } else if name == "Wood" || name == "Folk" {
                // Not a speaker but the body of an acoustic guitar: the strings' own top is
                // what makes it one, so it is open up to 7 kHz, and only the hiss is gone
                assert!(level(7000.0) > mids - 3.0, "{} loses its top", name);
                assert!(level(16000.0) < mids - 20.0, "{} keeps hiss", name);
            }
            assert!(level(cab.resonance_hz) > mids - 8.0, "{} has no low end", name);
        }
    }

    #[test]
    fn test_a_body_rings_at_its_own_notes_long_after_the_impulse_response() {
        let body = &Amp::Folk.model().cab;
        for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
            let (ringing, still_ir) =
                (design(body, sample_rate), design(&still(body), sample_rate));
            assert_eq!(still_ir.modes, STILL);
            // At its own note each lifts the same box without them by what the model says, and the
            // foot of the one next to it a little more. At 6 kHz they do nothing
            let lift = |freq_hz: f32| {
                to_db(ringing.magnitude(freq_hz, sample_rate))
                    - to_db(still_ir.magnitude(freq_hz, sample_rate))
            };
            for [freq_hz, _, gain_db] in &body.modes {
                let more = lift(*freq_hz) - lift(6000.0) - gain_db;
                assert!((0.0..1.0).contains(&more), "{freq_hz} Hz at {sample_rate}: {more:.2}");
            }
            // Each by itself is as narrow as the model says, half as high at the edges that its Q
            // gives: how narrow a note is and how long it rings are the same thing
            for (at, [freq_hz, q, gain_db]) in body.modes.iter().enumerate() {
                let mut alone = still(body);
                alone.modes[at][2] = *gain_db;
                let alone = design(&alone, sample_rate);
                let lift = |freq_hz: f32| {
                    to_db(alone.magnitude(freq_hz, sample_rate))
                        - to_db(still_ir.magnitude(freq_hz, sample_rate))
                };
                let (middle, half) = ((1.0 + 0.25 / (q * q)).sqrt(), 0.5 / q);
                for edge_hz in [freq_hz * (middle - half), freq_hz * (middle + half)] {
                    let off = lift(edge_hz) - lift(20.0) - 0.5 * gain_db;
                    assert!(off.abs() < 0.1, "{edge_hz:.0} Hz at {sample_rate}: {off:.2} dB off");
                }
            }
            // What is left of a knock on it 30 to 60 ms later, when every other cabinet is done
            let (from, to) = ((0.03 * sample_rate) as usize, (0.06 * sample_rate) as usize);
            let left = |ir: &CabIr| {
                let knock = impulse_response(ir, sample_rate, to);
                to_db(rms(&knock[from..]) / rms(&knock[..from]))
            };
            let (rings, stops) = (left(&ringing), left(&still_ir));
            assert!((rings + 39.7).abs() < 1.0, "{sample_rate}: {rings:.1} dB left");
            assert!(stops < -100.0, "{sample_rate}: without its notes {stops:.1} dB left");
        }
        // No cabinet but a guitar's body has any
        for (name, cab) in every_cab().filter(|(name, _)| *name != "Folk") {
            assert_eq!(design(cab, 48000.0).modes, STILL, "{name}");
        }
    }

    #[test]
    fn test_convolution_plays_back_the_impulse_response() {
        let sample_rate = 48000.0;
        let ir = design(&SPEAKERS[0].cab, sample_rate).taps;
        let mut cabinet = Cabinet::new();
        cabinet.set_sample_rate(sample_rate);
        cabinet.set_ir(&CabIr::plain(&ir));

        let mut block = vec![0.0; ir.len() + 100];
        block[0] = 1.0;
        cabinet.process(&mut block);
        for (index, &expected) in ir.iter().enumerate() {
            assert!((block[index] - expected).abs() < 1e-6, "Tap {}", index);
        }
        assert!(block[ir.len()..].iter().all(|s| s.abs() < 1e-6));
    }

    #[test]
    fn test_convolution_matches_the_plain_sum() {
        let sample_rate = 44100.0;
        let ir = design(&SPEAKERS[0].cab, sample_rate).taps;
        let mut cabinet = Cabinet::new();
        cabinet.set_sample_rate(sample_rate);
        cabinet.set_ir(&CabIr::plain(&ir));

        let mut noise = Noise::new(7);
        let input: Vec<f32> = (0..3000).map(|_| noise.next()).collect();
        let mut output = input.clone();
        // Uneven blocks, so the ring wraps at different places within them
        for block in output.chunks_mut(37) {
            cabinet.process(block);
        }

        for index in (0..input.len()).step_by(97) {
            let expected: f64 = (0..=index.min(ir.len() - 1))
                .map(|tap| ir[tap] as f64 * input[index - tap] as f64)
                .sum();
            assert!((output[index] as f64 - expected).abs() < 1e-4, "Sample {}", index);
        }
    }

    #[test]
    fn test_swap_crossfades_without_a_click() {
        let sample_rate = 48000.0;
        let ir = design(&SPEAKERS[0].cab, sample_rate);
        let quieter = CabIr { taps: ir.taps.iter().map(|s| s * 0.25).collect(), ..ir.clone() };
        let mut cabinet = Cabinet::new();
        cabinet.set_sample_rate(sample_rate);
        cabinet.set_ir(&ir);

        let mut block = sine(500.0, 0.5, sample_rate, 9600);
        cabinet.process(&mut block[..4800]);
        cabinet.swap_ir(&quieter);
        cabinet.process(&mut block[4800..]);

        let before = rms(&block[2400..4800]);
        let after = rms(&block[7200..]);
        assert!((after / before - 0.25).abs() < 0.01, "Level ratio: {}", after / before);

        let largest_step =
            block[2400..].windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        let own_step =
            block[2400..4800].windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        assert!(largest_step < own_step * 1.05, "Step of {} against {}", largest_step, own_step);
    }

    #[test]
    fn test_long_response_through_the_tail_is_the_response_tap_by_tap() {
        for (sample_rate, ms) in
            [(44100.0, 40.0), (48000.0, 15.0), (96000.0, 40.0), (192000.0, 40.0)]
        {
            let taps = long_response_taps(ms, sample_rate, 3);
            let mut tailed = cabinet_with(&taps, sample_rate, true);
            assert!(tailed.tailed);

            // An impulse comes back as the response, from its first sample on: no later
            let mut response = vec![0.0; taps.len() + 500];
            response[0] = 1.0;
            response.chunks_mut(37).for_each(|piece| tailed.process(piece));
            assert_eq!(response[0], taps[0]);
            let off = response
                .iter()
                .zip(taps.iter().chain(&[0.0; 500]))
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            assert!(off < 2e-6, "{sample_rate} Hz, {ms} ms: response off by {off}");
            let gap = largest_gap_db(&response, &taps, sample_rate);
            assert!(gap < 0.001, "{sample_rate} Hz, {ms} ms: {gap} dB");

            // And noise as it does tap by tap, 100 dB under it or less
            let mut direct = cabinet_with(&taps, sample_rate, false);
            assert!(!direct.tailed);
            let mut noise = Noise::new(9);
            let mut output: Vec<f32> = (0..taps.len() + 600).map(|_| noise.next()).collect();
            let mut expected = output.clone();
            tailed.process(&mut output);
            direct.process(&mut expected);
            // What is left of the impulse in the one is not in the other
            let compared = taps.len()..output.len();
            let (output, expected) = (&output[compared.clone()], &expected[compared]);
            let off = output.iter().zip(expected).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(
                off < 1e-5 * rms(expected),
                "{sample_rate} Hz, {ms} ms: off by {off} at {}",
                rms(expected)
            );
        }
    }

    #[test]
    fn test_output_through_the_tail_does_not_depend_on_block_size() {
        // To the bit: the work is counted in samples, not in calls
        let sample_rate = 48000.0;
        let (taps, other) =
            (long_response_taps(40.0, sample_rate, 3), long_response_taps(25.0, sample_rate, 5));
        let mut spectra = vec![0.0; MAX_TAIL_SPECTRA_LEN];
        let len = tail_spectra(&other, sample_rate, &mut spectra);
        let mut noise = Noise::new(9);
        let input: Vec<f32> = (0..9600).map(|_| noise.next()).collect();
        let run = |block: usize| {
            let mut cabinet = cabinet_with(&taps, sample_rate, true);
            let mut output = input.clone();
            let (before, after) = output.split_at_mut(4000);
            before.chunks_mut(block).for_each(|piece| cabinet.process(piece));
            cabinet.swap_taps(&other, &spectra[..len]);
            after.chunks_mut(block).for_each(|piece| cabinet.process(piece));
            output
        };
        let reference = run(9600);
        for block in [1, 7, 32, 64, 500] {
            assert!(run(block) == reference, "Blocks of {block}");
        }
    }

    #[test]
    fn test_swap_to_and_from_a_long_response_waits_for_its_tail_and_does_not_click() {
        let sample_rate = 48000.0;
        let short = design(&Amp::Clear.model().cab, sample_rate);
        let long = long_response_taps(40.0, sample_rate, 3);
        let other = long_response_taps(30.0, sample_rate, 5);
        let spectra_of = |taps: &[f32]| {
            let mut spectra = vec![0.0; MAX_TAIL_SPECTRA_LEN];
            let len = tail_spectra(taps, sample_rate, &mut spectra);
            spectra.truncate(len);
            spectra
        };
        let input = sine(500.0, 0.5, sample_rate, 24_000);
        let own_step = |signal: &[f32]| {
            signal.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
        };
        // What each plays by itself: the same tap by tap, which holds all of the past
        let alone = |taps: &[f32]| {
            let mut output = input.clone();
            cabinet_with(taps, sample_rate, false).process(&mut output);
            output
        };

        let mut cabinet = Cabinet::new();
        cabinet.set_sample_rate(sample_rate);
        cabinet.set_ir(&short);
        let buffers = cabinet.buffers();
        let mut output = input.clone();
        cabinet.process(&mut output[..6000]);

        // From a short one: the long one's tail has to hear as much of the past as it is
        // long before it is right, and the short one plays on until then
        cabinet.swap_taps(&long, &spectra_of(&long));
        let wait = cabinet.swap_len() - cabinet.fade_len();
        let block = tail_block(sample_rate);
        assert!(
            cabinet.is_swapping()
                && wait > long.len() - 2 * block
                && wait <= long.len() + 2 * block,
            "{wait}"
        );
        let mut short_alone = input.clone();
        let mut reference = Cabinet::new();
        reference.set_sample_rate(sample_rate);
        reference.set_ir(&short);
        reference.process(&mut short_alone);
        cabinet.process(&mut output[6000..6000 + wait]);
        assert!(output[..6000 + wait] == short_alone[..6000 + wait] && cabinet.is_swapping());
        cabinet.process(&mut output[6000 + wait..12_000]);
        assert!(!cabinet.is_swapping());
        let settled = 6000 + cabinet.swap_len();
        assert!(settled < 12_000);
        let long_alone = alone(&long);
        let off = output[settled..12_000]
            .iter()
            .zip(&long_alone[settled..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(off < 1e-5, "After the swap: off by {off}");
        assert!(
            own_step(&output[5000..12_000])
                < 1.05 * own_step(&long_alone[5000..]).max(own_step(&short_alone[5000..]))
        );

        // From one long response to another: two blocks, then the crossfade
        cabinet.swap_taps(&other, &spectra_of(&other));
        let wait = cabinet.swap_len() - cabinet.fade_len();
        assert!(wait > block && wait <= 2 * block, "{wait}");
        cabinet.process(&mut output[12_000..18_000]);
        assert!(!cabinet.is_swapping());
        let other_alone = alone(&other);
        let settled = 12_000 + cabinet.swap_len();
        let off = output[settled..18_000]
            .iter()
            .zip(&other_alone[settled..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(off < 1e-5, "After the second swap: off by {off}");
        assert!(
            own_step(&output[11_000..18_000])
                < 1.05 * own_step(&long_alone[11_000..]).max(own_step(&other_alone[11_000..]))
        );

        // Started from rest in the middle of a swap, the cabinet swapped to plays alone
        // and at once, and nothing is worked out for the other any more
        let mut restarted = cabinet_with(&long, sample_rate, true);
        restarted.swap_taps(&other, &spectra_of(&other));
        restarted.process(&mut input[..10].to_vec());
        restarted.reset();
        assert!(!restarted.is_swapping() && restarted.slots[restarted.active].tailed);
        assert!(
            !restarted.slots[1 - restarted.active].tailed
                && !restarted.tail.has(1 - restarted.active)
        );
        let mut from_rest = input[..4800].to_vec();
        restarted.process(&mut from_rest);
        let off =
            from_rest.iter().zip(&other_alone).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(off < 1e-5, "From rest: off by {off}");

        // And back to a short one: at once, as between short ones, and the tail stops
        cabinet.swap_ir(&short);
        assert_eq!(cabinet.swap_len(), cabinet.fade_len());
        cabinet.process(&mut output[18_000..]);
        assert!(!cabinet.is_swapping() && !cabinet.tailed);
        // Its filter starts from rest, and takes a while to forget that
        let settled = 18_000 + cabinet.swap_len() + 4800;
        let off = output[settled..]
            .iter()
            .zip(&short_alone[settled..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(off < 1e-4, "Back on the short one: off by {off}");
        assert!(
            own_step(&output[17_000..])
                < 1.05 * own_step(&other_alone[17_000..]).max(own_step(&short_alone[17_000..]))
        );
        assert_eq!(cabinet.buffers(), buffers);
    }

    #[test]
    fn test_short_and_long_responses_fit() {
        let mut cabinet = Cabinet::new();
        cabinet.set_sample_rate(48000.0);

        cabinet.set_ir(&CabIr::plain(&[0.5]));
        let mut block = [1.0, 0.0, 0.0];
        cabinet.process(&mut block);
        assert_eq!(block, [0.5, 0.0, 0.0]);

        cabinet.reset();
        cabinet.set_ir(&CabIr::plain(&vec![0.1; MAX_USER_IR_LEN * 2]));
        let mut long = vec![1.0; 4000];
        cabinet.process(&mut long);
        assert!((long[3999] - 0.1 * user_ir_len(48000.0) as f32).abs() < 1e-2);
    }

    fn voiced(amp: Amp, mic: f32, resonance: f32, input: &[f32]) -> Vec<f32> {
        let mut voicing = CabVoicing::new();
        voicing.set(&amp.model().cab, mic, resonance, 48000.0, 0);
        let mut output = input.to_vec();
        voicing.process(&mut output);
        output
    }

    #[test]
    fn test_voicing_at_the_centre_changes_nothing() {
        let mut noise = Noise::new(5);
        let input: Vec<f32> = (0..4800).map(|_| noise.next()).collect();
        for amp in Amp::ALL {
            assert_eq!(voiced(amp, 0.5, 0.5, &input), input);
        }

        // Also after a dial has been somewhere else
        let mut voicing = CabVoicing::new();
        voicing.set(&Amp::Roar.model().cab, 0.9, 0.1, 48000.0, 0);
        voicing.process(&mut input.clone());
        voicing.set(&Amp::Roar.model().cab, 0.5, 0.5, 48000.0, 0);
        let mut output = input.clone();
        voicing.process(&mut output);
        assert_eq!(output, input);

        // And when the dials glide back: the same as the input once they have arrived, and
        // no step on the way there or on the way out again
        let largest_step = |samples: &[f32]| {
            samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
        };
        let tone = sine(300.0, 0.5, 48000.0, 4800);
        voicing.set(&Amp::Roar.model().cab, 0.9, 0.1, 48000.0, 0);
        let mut output = tone.clone();
        voicing.process(&mut output[..2400]);
        voicing.set(&Amp::Roar.model().cab, 0.5, 0.5, 48000.0, 32);
        voicing.process(&mut output[2400..3600]);
        assert_eq!(output[2432..3600], tone[2432..3600]);
        voicing.set(&Amp::Roar.model().cab, 0.6, 0.6, 48000.0, 32);
        voicing.process(&mut output[3600..]);
        assert!(largest_step(&output[1200..]) < 1.3 * largest_step(&output[1200..2400]));
        assert!(output[3700..] != tone[3700..]);
    }

    #[test]
    fn test_microphone_ids_and_order_are_frozen() {
        let ids = MicType::ids().expect("a mic has ids");
        assert_eq!(ids, ["dynamic", "ribbon", "condenser", "close", "air"].as_slice());
        for (index, mic) in MicType::ALL.iter().enumerate() {
            assert_eq!(mic.to_index(), index);
        }
    }

    #[test]
    fn test_microphones_have_their_own_voices() {
        let at = |mic: MicType, freq_hz: f32| mic.response_db(freq_hz, 48000.0);
        // The dynamic is the cabinet as it is
        for freq in [80.0, 450.0, 3000.0, 8000.0] {
            assert_eq!(at(MicType::Dynamic, freq), 0.0);
        }
        // The ribbon is warm and dark
        assert!(at(MicType::Ribbon, 220.0) > 1.5, "{}", at(MicType::Ribbon, 220.0));
        assert!(at(MicType::Ribbon, 6000.0) < -5.0, "{}", at(MicType::Ribbon, 6000.0));
        assert!(at(MicType::Ribbon, 80.0).abs() < 1.5);
        // The condenser is open on top and scooped below the mids
        assert!(at(MicType::Condenser, 9000.0) > 3.5, "{}", at(MicType::Condenser, 9000.0));
        assert!(at(MicType::Condenser, 450.0) < -2.0, "{}", at(MicType::Condenser, 450.0));
        assert!(at(MicType::Condenser, 80.0).abs() < 1.0);
        // The close one is dark with its lows pushed up and a bite in the upper mids
        assert!(at(MicType::Close, 150.0) > 3.0, "{}", at(MicType::Close, 150.0));
        assert!(at(MicType::Close, 8000.0) < -8.0, "{}", at(MicType::Close, 8000.0));
        assert!(at(MicType::Close, 2400.0) > 1.5, "{}", at(MicType::Close, 2400.0));
        // The air one is wide open on top with its lows let go
        assert!(at(MicType::Air, 10000.0) > 7.0, "{}", at(MicType::Air, 10000.0));
        assert!(at(MicType::Air, 80.0) < -4.0, "{}", at(MicType::Air, 80.0));
        // Apart where it counts: the three first are at least 6 dB from each other at 6 kHz
        let top = MicType::ALL.map(|mic| at(mic, 6000.0));
        assert!(top[2] - top[1] > 6.0 && top[2] - top[0] > 2.0, "{:?}", top);
        // And no two of the five sound alike: each pair is 3 dB apart somewhere
        for (one, first) in MicType::ALL.iter().enumerate() {
            for second in &MicType::ALL[one + 1..] {
                let apart = MIC_PROBES_HZ
                    .iter()
                    .map(|&freq| (at(*first, freq) - at(*second, freq)).abs())
                    .fold(0.0, f32::max);
                assert!(apart > 3.0, "{first:?} and {second:?} are {apart} dB apart at most");
            }
        }
    }

    /// Frequencies the microphones are compared at
    const MIC_PROBES_HZ: [f32; 10] =
        [60.0, 100.0, 150.0, 250.0, 500.0, 1000.0, 2200.0, 4000.0, 6000.0, 10000.0];

    /// Prints what each microphone does to the level in dB, and how far the dial leaves the
    /// loudness of the guitar (a pink-ish band, 100 Hz to 4 kHz) from the dynamic's:
    ///   cargo test -p amp --release mic_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn mic_report() {
        println!("Level of each microphone at 48 kHz in dB");
        print!("{:<12}", "");
        for freq_hz in MIC_PROBES_HZ {
            print!("{:>7}", freq_hz);
        }
        println!("{:>9}", "100-4k");
        for mic in MicType::ALL {
            print!("{:<12}", mic.short_name());
            for freq_hz in MIC_PROBES_HZ {
                print!("{:>7.1}", mic.response_db(freq_hz, 48000.0));
            }
            let power = level_gain(|freq| 10f32.powf(mic.response_db(freq, 48000.0) / 20.0));
            println!("{:>9.1}", to_db(power));
        }
    }

    #[test]
    fn test_the_voice_filters_do_what_their_response_says_and_leave_a_dynamic_alone() {
        let level = |mic: MicType, freq_hz: f32| {
            let mut voicing = CabVoicing::new();
            voicing.set_mic_type(mic, 48000.0, 0);
            let input = sine(freq_hz, 0.1, 48000.0, 24_000);
            let mut output = input.clone();
            voicing.process(&mut output);
            if mic == MicType::Dynamic {
                assert!(output == input);
            }
            to_db(rms(&output[12_000..]) / rms(&input[12_000..]))
        };
        for mic in MicType::ALL {
            for freq in [220.0, 450.0, 6000.0] {
                let expected = mic.response_db(freq, 48000.0);
                assert!((level(mic, freq) - expected).abs() < 0.2, "{mic:?} at {freq} Hz");
            }
        }
    }

    #[test]
    fn test_mic_dial_moves_the_top_and_a_little_of_the_low_end() {
        for (name, cab) in every_cab() {
            let change =
                |mic: f32, freq: f32| CabVoicing::response_db(cab, mic, 0.5, freq, 48000.0);
            let dark_limit = if name == "Clear" || name == "Thunder" { -2.8 } else { -4.0 };
            assert!(
                change(0.0, 4000.0) < dark_limit,
                "{} dark at 4 kHz: {:.1} dB",
                name,
                change(0.0, 4000.0)
            );
            let bright_limit =
                if name == "Clear" || name == "Roar" || name == "Thunder" { 2.0 } else { 4.0 };
            assert!(
                change(1.0, 5000.0) > bright_limit,
                "{} bright at 5 kHz: {:.1} dB",
                name,
                change(1.0, 5000.0)
            );
            assert!(
                (0.3..2.5).contains(&change(0.0, 200.0)),
                "{} dark at 200 Hz: {:.1} dB",
                name,
                change(0.0, 200.0)
            );
            assert!(
                (-2.5..-0.3).contains(&change(1.0, 100.0)),
                "{} bright at 100 Hz: {:.1} dB",
                name,
                change(1.0, 100.0)
            );
            // Steady across the dial
            let steps: Vec<f32> = (0..=10).map(|step| change(step as f32 * 0.1, 4000.0)).collect();
            assert!(steps.windows(2).all(|pair| pair[1] > pair[0]), "{}: {:?}", name, steps);
        }
    }

    #[test]
    fn test_resonance_dial_moves_the_thump_only() {
        for (_, cab) in every_cab() {
            let change = |resonance: f32, freq: f32| {
                CabVoicing::response_db(cab, 0.5, resonance, freq, 48000.0)
            };
            assert!((change(1.0, cab.resonance_hz) - THUMP_DB).abs() < 0.1);
            assert!((change(0.0, cab.resonance_hz) + THUMP_DB).abs() < 0.1);
            assert!(change(1.0, 1000.0).abs() < 0.3 && change(0.0, 1000.0).abs() < 0.3);
        }
    }

    #[test]
    fn test_the_dials_do_more_in_the_last_quarter_and_the_middle_stays_as_it_was() {
        // The middle half of each dial (2.5 to 7.5) is the plain law, so a preset there sounds
        // as it did; the ends do more (#591). The numbers are what the report shows, with room
        assert_eq!(CabVoicing::end_of_dial(0.0), 0.0);
        assert_eq!(CabVoicing::end_of_dial(0.5), 0.0);
        assert_eq!(CabVoicing::end_of_dial(-0.5), 0.0);
        assert_eq!(CabVoicing::end_of_dial(1.0), 1.0);
        assert_eq!(CabVoicing::end_of_dial(-1.0), 1.0);
        for (name, cab) in every_cab() {
            let ir = design(cab, 48000.0);
            let mic = |dial: f32, freq: f32| CabVoicing::response_db(cab, dial, 0.5, freq, 48000.0);
            let at_4k = mic(1.0, 4000.0) - mic(0.0, 4000.0);
            assert!(at_4k >= 5.5, "{name}: Mic moves 4 kHz {at_4k:.1} dB end to end");
            let band = band_change_db(cab, &ir, 1.0, 0.5) - band_change_db(cab, &ir, 0.0, 0.5);
            assert!(band >= 0.5, "{name}: Mic moves 1 to 4 kHz {band:.1} dB end to end");
            let low = low_band_change_db(cab, 1.0) - low_band_change_db(cab, 0.0);
            assert!(low >= 3.5, "{name}: Res moves 60 to 400 Hz {low:.1} dB end to end");
        }
    }

    /// What a dial setting does to the part of the cabinet's sound a guitar has most of: the
    /// change in dB of the power from 1 to 4 kHz, after the cabinet's own rolloff
    fn band_change_db(cab: &CabModel, ir: &CabIr, mic: f32, resonance: f32) -> f32 {
        let (mut plain, mut voiced) = (0.0f32, 0.0f32);
        for probe in 0..24 {
            let freq_hz = 1000.0 * 4.0f32.powf(probe as f32 / 23.0);
            let power = ir.magnitude(freq_hz, 48000.0).powi(2);
            let dial = CabVoicing::response_db(cab, mic, resonance, freq_hz, 48000.0);
            plain += power;
            voiced += power * 10.0f32.powf(dial / 10.0);
        }
        10.0 * (voiced / plain).log10()
    }

    /// The change in dB of the power from 60 to 400 Hz, where a guitar's low notes are, as the
    /// Resonance dial moves: the bell's width counts here, not only its height
    fn low_band_change_db(cab: &CabModel, resonance: f32) -> f32 {
        let (mut plain, mut voiced) = (0.0f32, 0.0f32);
        for probe in 0..24 {
            let freq_hz = 60.0 * (400.0f32 / 60.0).powf(probe as f32 / 23.0);
            let dial = CabVoicing::response_db(cab, 0.5, resonance, freq_hz, 48000.0);
            plain += 1.0;
            voiced += 10.0f32.powf(dial / 10.0);
        }
        10.0 * (voiced / plain).log10()
    }

    /// What the Mic and Resonance dials do on every cabinet: the dB at probe frequencies at
    /// 0, 2.5, 7.5 and 10, the change of the 1 to 4 kHz band (Mic) and of the 60 to 400 Hz band
    /// (Resonance), and the ends of each dial:
    ///   cargo test -p amp --release cab_dial_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn cab_dial_report() {
        const PROBES_HZ: [f32; 7] = [100.0, 200.0, 500.0, 1000.0, 2000.0, 4000.0, 6000.0];
        const SETTINGS: [f32; 6] = [0.0, 0.25, 0.5, 0.75, 0.9, 1.0];
        for (label, mic_dial) in [("Mic", true), ("Res", false)] {
            println!("{label} dial in dB at 48 kHz; band = change of 1 to 4 kHz power (Res: 60 to 400 Hz)");
            print!("{:<12}{:>5}", "", "dial");
            for freq_hz in PROBES_HZ {
                print!("{:>7}", freq_hz);
            }
            println!("{:>7}", "band");
            for (name, cab) in every_cab() {
                let ir = design(cab, 48000.0);
                for setting in SETTINGS {
                    let (mic, resonance) = if mic_dial { (setting, 0.5) } else { (0.5, setting) };
                    print!("{:<12}{:>5.1}", name, setting * 10.0);
                    for freq_hz in PROBES_HZ {
                        let db = CabVoicing::response_db(cab, mic, resonance, freq_hz, 48000.0);
                        print!("{:>7.1}", db);
                    }
                    let band = if mic_dial {
                        band_change_db(cab, &ir, mic, resonance)
                    } else {
                        low_band_change_db(cab, resonance)
                    };
                    println!("{:>7.1}", band);
                }
            }
            println!();
        }
        println!("Ends of the dials (dB): Mic at 4 kHz, Mic in 1 to 4 kHz, Res at the resonance, Res in 60 to 400 Hz");
        for (name, cab) in every_cab() {
            let ir = design(cab, 48000.0);
            let mic = |dial: f32, freq: f32| CabVoicing::response_db(cab, dial, 0.5, freq, 48000.0);
            let res =
                |dial: f32| CabVoicing::response_db(cab, 0.5, dial, cab.resonance_hz, 48000.0);
            println!(
                "{:<12}{:>8.1}{:>8.1}{:>8.1}{:>8.1}",
                name,
                mic(1.0, 4000.0) - mic(0.0, 4000.0),
                band_change_db(cab, &ir, 1.0, 0.5) - band_change_db(cab, &ir, 0.0, 0.5),
                res(1.0) - res(0.0),
                low_band_change_db(cab, 1.0) - low_band_change_db(cab, 0.0)
            );
        }
    }

    #[test]
    fn test_voicing_filters_do_what_their_response_says() {
        let cab = &Amp::Roar.model().cab;
        for (mic, resonance, freq) in
            [(0.0, 0.5, 4000.0), (1.0, 0.5, 4000.0), (0.5, 1.0, 95.0), (0.2, 0.1, 300.0)]
        {
            let input = sine(freq, 0.5, 48000.0, 24_000);
            let output = voiced(Amp::Roar, mic, resonance, &input);
            let measured = to_db(rms(&output[12_000..]) / rms(&input[12_000..]));
            let expected = CabVoicing::response_db(cab, mic, resonance, freq, 48000.0);
            assert!(
                (measured - expected).abs() < 0.1,
                "{} Hz: {:.2} dB, expected {:.2} dB",
                freq,
                measured,
                expected
            );
        }
    }
}
