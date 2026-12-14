use crate::dsp::filters::{Biquad, BiquadCoeffs, ANTI_DENORMAL};
use crate::dsp::{db_to_gain, smoothing_coeff};
use crate::effect::{Effect, EffectSettings, Rates, OVERSAMPLED_CHUNK};
use crate::order::Zone;

// The limits of the gate's settings. The parameters in `lib.rs` take their ranges from these
pub const GATE_THRESHOLD_DB: [f32; 2] = [-80.0, -20.0];
pub const GATE_RELEASE_MS: [f32; 2] = [20.0, 500.0];

// From closed to fully open. Short enough to keep the pick attack, long enough not to click
const ATTACK_MS: f32 = 0.5;

// How long the gate stays open after the level has fallen below where it closes
const HOLD_MS: f32 = 40.0;

// The gate closes this far below the level that opens it, so a note that fades through the
// threshold does not open and close it over and over. Hiss that stays between the two keeps
// it open after a note: the narrower this is, the closer to the threshold the hiss may be
const HYSTERESIS_DB: f32 = 3.0;

// How fast the measured level falls between the peaks of a waveform. Slow enough to bridge
// the half periods of the lowest notes
const DETECTOR_RELEASE_MS: f32 = 10.0;

// The release time is the time the gain takes to fall this far. From there it is zero
const FLOOR_DB: f32 = -80.0;

// The Gate's More side: three dials, each 0.0 to 1.0 and Off (or Full) at 0.0, so a gate from
// before plays as it did, to the bit. They are `gate_hum`, `gate_listen` and `gate_floor`.

// Under this a dial is Off
const MORE_OFF: f32 = 0.01;

// Hum: the dial picks the mains the canceller locks to: Off, then 50 Hz in its first half and
// 60 Hz in its second. What the mains really is, within a percent of that, it follows by itself
const MAINS_HZ: [f32; 2] = [50.0, 60.0];
// How much of each period's difference the learned hum takes in, per period of the mains: it
// is 40 dB down after about 16 periods (0.3 s). It learns only while the playing is quiet
const HUM_LEARN: f32 = 0.25;
// It stops learning while the playing is this many times louder than the hum it has learned, so
// that a note, whose partials sit exactly on a multiple of the mains now and then (the A string's
// 550 Hz is the 11th of 50 Hz), is never learned and taken out. It sees the level over this long
// a fall, which the 20 ms of a period of the mains does not move
const HUM_FREEZE_OVER: f32 = 1.6;
const HUM_LEVEL_FALL_MS: f32 = 150.0;
// While it is not learning, the playing it allows grows by 6 dB in this long (up to this many
// times), so that a hum that grew is not left out of the learning for good
const HUM_LEVEL_CREEP_S: f32 = 10.0;
const HUM_LEVEL_CREEP_MAX: f32 = 16.0;
// Before it knows a hum (its level is under `HUM_KNOWN`) it learns from what is under
// `HUM_BOOT`: hum is never that loud at the input, a note always is
const HUM_BOOT: f32 = 0.01;
const HUM_KNOWN: f32 = 0.0005;
// ...for this many periods of the hum at the least, however loud it has learned it to be, because
// the level of a hum half learned says little of how loud it is
const HUM_BOOT_PERIODS: f32 = 15.0;
// The mains is never on its 50.000 Hz: the period it locks to follows what the hum does, by this
// share of how far the hum came in ahead of or behind the learned one in a period, within this
// share of the dial's frequency either way
const HUM_TRACK: f32 = 0.15;
const HUM_TRACK_RANGE: f32 = 0.01;
// ...but only once it has this many periods of the hum, before that its shape is still forming
const HUM_TRACK_UNDER: f32 = 1.15;
const HUM_TRACK_CALM: f32 = 8.0;
const HUM_TRACK_AFTER: f32 = 8.0;
// The cancelled signal goes in and out by a crossfade this long, so switching does not click
const HUM_FADE_MS: f32 = 20.0;

// Listen: the corner in Hz of the high-pass the detector hears the guitar through, from the
// dial's lowest to its highest, on a log scale. 12 dB an octave
const LISTEN_HZ: [f32; 2] = [100.0, 1000.0];
const LISTEN_Q: f32 = 0.707;

// Floor: how far down the gate closes, from the dial's lowest to its highest. At 0.0 it closes
// all the way
const FLOOR_DB_RANGE: [f32; 2] = [60.0, 6.0];

/// The mains Hum (0.0 to 1.0) locks to, in Hz: None while it is Off (under 0.01), 50 Hz in the
/// first half of the dial, 60 Hz in the second
pub fn hum_hz(dial: f32) -> Option<f32> {
    let dial = dial.clamp(0.0, 1.0);
    if dial < MORE_OFF {
        None
    } else if dial < 0.5 {
        Some(MAINS_HZ[0])
    } else {
        Some(MAINS_HZ[1])
    }
}

/// The dial position (0.0 to 1.0) for a mains in Hz: the middle of its half. Anything between the
/// two is the nearer one
pub fn hum_dial(hz: f32) -> f32 {
    if (hz - MAINS_HZ[0]).abs() <= (hz - MAINS_HZ[1]).abs() {
        0.25
    } else {
        0.75
    }
}

/// Where Listen (0.0 to 1.0) puts the corner of the detector's high-pass, in Hz: None while Off
pub fn listen_hz(dial: f32) -> Option<f32> {
    let dial = dial.clamp(0.0, 1.0);
    (dial >= MORE_OFF).then(|| LISTEN_HZ[0] * (LISTEN_HZ[1] / LISTEN_HZ[0]).powf(dial))
}

/// How many dB down the gate closes at Floor (0.0 to 1.0): None while it closes all the way
pub fn floor_db(dial: f32) -> Option<f32> {
    let dial = dial.clamp(0.0, 1.0);
    (dial >= MORE_OFF).then(|| FLOOR_DB_RANGE[0] + (FLOOR_DB_RANGE[1] - FLOOR_DB_RANGE[0]) * dial)
}

/// Noise gate. Listens to one signal (the plugin's input) and turns another one down (the
/// same input after the input gain), so the threshold means dBFS at the plugin's input.
/// No lookahead: it adds no latency
pub struct Gate {
    sample_rate: f32,
    on: bool,
    open_level: f32,
    close_level: f32,
    attack_step: f32,
    // The gain is multiplied by this per sample while the gate closes
    release_factor: f32,
    release_ms: f32,
    hold_len: u32,

    // Where the gate rests when closed: 0.0, or the gain of the Floor dial
    closed_gain: f32,

    // Listen: the detector's high-pass, and whether it is in the path
    listen: Biquad,
    listen_hz: f32,
    listening: bool,

    // Hum: one learned hum for what the detector hears and one for the signal (they have
    // different gains), the mix of the cancelled signal (0.0 to 1.0), what it moves by a
    // sample, and what the dial last asked for (0.0 for Off)
    hum: HumCanceller,
    hum_hz: f32,
    hum_wanted: bool,
    hum_mix: f32,
    hum_step: f32,

    // Peak level of the detector signal
    level: f32,
    level_release: f32,
    open: bool,
    hold: u32,
    gain: f32,
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

impl Gate {
    pub fn new() -> Self {
        let mut gate = Self {
            sample_rate: 44100.0,
            on: true,
            open_level: 0.0,
            close_level: 0.0,
            attack_step: 1.0,
            release_factor: 0.0,
            release_ms: f32::NAN,
            hold_len: 0,
            closed_gain: 0.0,
            listen: Biquad::new(),
            listen_hz: 0.0,
            listening: false,
            hum: HumCanceller::new(),
            hum_hz: 0.0,
            hum_wanted: false,
            hum_mix: 0.0,
            hum_step: 1.0,
            level: 0.0,
            level_release: 1.0,
            open: false,
            hold: 0,
            gain: 0.0,
        };
        gate.set_sample_rate(44100.0);
        gate.set(true, -60.0, 100.0);
        gate
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.attack_step = 1.0 / (ATTACK_MS * 0.001 * sample_rate).max(1.0);
        self.hold_len = (HOLD_MS * 0.001 * sample_rate).round() as u32;
        self.level_release = smoothing_coeff(DETECTOR_RELEASE_MS, sample_rate);
        self.hum_step = 1.0 / (HUM_FADE_MS * 0.001 * sample_rate).max(1.0);
        // Made here, not on the audio thread: room for the longest period of the mains
        self.hum.size_for(sample_rate);
        // The filter and the learned hum are made for the rate again
        self.listen_hz = 0.0;
        self.hum_hz = 0.0;
        let release_ms = self.release_ms;
        self.release_ms = f32::NAN;
        self.set_release(release_ms);
        self.reset();
    }

    /// Closed, as after a long silence
    pub fn reset(&mut self) {
        self.level = 0.0;
        self.open = false;
        self.hold = 0;
        self.gain = self.closed_gain;
        self.listen.reset();
        self.hum.reset();
        self.hum_mix = 0.0;
    }

    /// The More side: the three dials, each 0.0 to 1.0 and Off (Full for Floor) at 0.0.
    /// Hum learns the hum of the mains, every harmonic of it, and takes it out of the signal and
    /// out of what the detector hears, so hum does not hold the gate open; Listen takes the low
    /// end out of what the detector hears; Floor lets the gate close only so far
    pub fn set_more(&mut self, hum: f32, listen: f32, floor: f32) {
        // The detector's high-pass: reset when it comes in, so it starts from rest
        match listen_hz(listen) {
            Some(hz) => {
                if hz != self.listen_hz {
                    if !self.listening {
                        self.listen.reset();
                    }
                    self.listen.set(BiquadCoeffs::highpass(hz, LISTEN_Q, self.sample_rate));
                    self.listen_hz = hz;
                }
                self.listening = true;
            }
            None => {
                self.listening = false;
                self.listen_hz = 0.0;
            }
        }

        // The hum: a new mains frequency starts learning from nothing
        let hz = hum_hz(hum);
        self.hum_wanted = hz.is_some();
        if let Some(hz) = hz {
            if hz != self.hum_hz {
                self.hum.tune(hz, self.sample_rate);
                self.hum_hz = hz;
            }
        }

        let closed = floor_db(floor).map_or(0.0, |db| db_to_gain(-db));
        if closed != self.closed_gain {
            self.closed_gain = closed;
            self.gain = self.gain.max(closed);
        }
    }

    /// `threshold_db` is the level in dBFS that opens the gate; `release_ms` the time it
    /// takes to close. Switched off, the gate opens and stays open
    pub fn set(&mut self, on: bool, threshold_db: f32, release_ms: f32) {
        self.on = on;
        self.open_level = db_to_gain(threshold_db);
        self.close_level = db_to_gain(threshold_db - HYSTERESIS_DB);
        self.set_release(release_ms);
    }

    fn set_release(&mut self, release_ms: f32) {
        if release_ms != self.release_ms && release_ms.is_finite() {
            self.release_ms = release_ms;
            let samples = (release_ms * 0.001 * self.sample_rate).max(1.0);
            self.release_factor = db_to_gain(FLOOR_DB / samples);
        }
    }

    /// Fully open at once if the gate is switched off: for the start of playing, when
    /// there is nothing to fade from
    pub fn snap(&mut self) {
        if !self.on {
            self.open = true;
            self.hold = self.hold_len;
            self.gain = 1.0;
        }
    }

    /// The gain the gate is at, 0.0 closed to 1.0 open
    pub fn gain(&self) -> f32 {
        if self.closed_gain > 0.0 {
            // From where it rests (the Floor) to open, so the lamp reads it as it reads a gate
            // that closes all the way
            ((self.gain - self.closed_gain) / (1.0 - self.closed_gain)).max(0.0)
        } else {
            self.gain
        }
    }

    /// Follows `detector` and turns `signal` down. Both the same length
    pub fn process(&mut self, detector: &[f32], signal: &mut [f32]) {
        debug_assert_eq!(detector.len(), signal.len());
        if !self.on && self.gain == 1.0 && self.hum_mix == 0.0 {
            // Nothing to do, and switching it on finds it open with the whole hold ahead
            self.open = true;
            self.hold = self.hold_len;
            self.level = 0.0;
            return;
        }

        let floor = db_to_gain(FLOOR_DB);
        let closed = self.closed_gain;
        // The hum is out of the signal while the gate is on and Hum is not Off, and for as long
        // as its crossfade takes to go out; the detector does not hear it while it is asked for
        let hum_target = if self.on && self.hum_wanted { 1.0 } else { 0.0 };
        if self.hum_mix == 0.0 && hum_target > 0.0 {
            // Coming in: it learns the hum from nothing, not from what it held when it went out
            self.hum.reset();
        }
        for (&heard, sample) in detector.iter().zip(signal.iter_mut()) {
            // The learned hum is out of what the detector hears and out of the signal
            let (heard, cleaned) = if hum_target > 0.0 || self.hum_mix > 0.0 {
                self.hum.process(heard, *sample)
            } else {
                (heard, *sample)
            };
            let heard =
                if self.listening { self.listen.process(heard as f64) as f32 } else { heard };
            let heard = heard.abs();
            if heard > self.level {
                self.level = heard;
            } else {
                self.level += self.level_release * (heard - self.level) + ANTI_DENORMAL;
            }

            if !self.on
                || self.level >= self.open_level
                || (self.open && self.level >= self.close_level)
            {
                self.open = true;
                self.hold = self.hold_len;
            } else if self.hold > 0 {
                self.hold -= 1;
            } else {
                self.open = false;
            }

            if self.open {
                self.gain = (self.gain + self.attack_step).min(1.0);
            } else if self.gain > closed {
                self.gain *= self.release_factor;
                if self.gain < closed.max(floor) {
                    self.gain = closed;
                }
            }
            if self.hum_mix != hum_target || hum_target > 0.0 {
                if self.hum_mix < hum_target {
                    self.hum_mix = (self.hum_mix + self.hum_step).min(hum_target);
                } else if self.hum_mix > hum_target {
                    self.hum_mix = (self.hum_mix - self.hum_step).max(hum_target);
                }
                *sample += self.hum_mix * (cleaned - *sample);
            }
            *sample *= self.gain;
        }
    }
}

/// The hum of the mains as it is learned: its waveform over one period of the mains, however many
/// harmonics it has, kept in bins and nudged a little towards what comes in at each phase of it, so
/// that what is the same every period (the hum) stays and what is not (the playing) averages out.
/// There is one for what the detector hears and one for the signal (they have different gains), on
/// one clock: the learned hum is taken out of what comes in, every harmonic of it, and the comb
/// that makes has teeth under two hertz wide, so a note is not coloured. It learns only while the
/// playing is quiet next to the hum it knows, follows a mains that is not quite where the dial
/// says by shortening or lengthening the period, and where the period is not a whole number of
/// samples the phase between two bins is interpolated
struct HumCanceller {
    // The waveforms, with room for the longest period of the mains the dial reaches
    detector: Vec<f32>,
    signal: Vec<f32>,
    // The period in samples, and where in it the next sample is
    period: f32,
    at: f32,
    // The periods learned since it started
    learned: f32,
    // The level of what the detector hears (the peaks, falling over `HUM_LEVEL_FALL_MS`), and the
    // level of the hum it has learned: it learns while the first is not over `HUM_FREEZE_OVER`
    // times the second
    level: f32,
    hum_level: f32,
    allow: f32,
    // Periods in a row heard as hum alone, and whether this one has been so far
    calm: f32,
    calm_now: bool,
    // Per sample: how far the levels fall, and how far `allow` creeps up (a multiplier)
    fall: f32,
    creep: f32,
    // The period the dial asked for, and over the period so far: how much the hum's shape came in
    // off the learned one (error times the learned shape's slope) and the slope's size
    nominal: f32,
    drift: f32,
    slope: f32,
}

impl HumCanceller {
    fn new() -> Self {
        Self {
            detector: Vec::new(),
            signal: Vec::new(),
            period: 0.0,
            at: 0.0,
            learned: 0.0,
            level: 0.0,
            hum_level: 0.0,
            allow: 1.0,
            calm: 0.0,
            calm_now: true,
            fall: 1.0,
            creep: 1.0,
            nominal: 0.0,
            drift: 0.0,
            slope: 0.0,
        }
    }

    /// Room for the longest period, at `sample_rate`. Not on the audio thread
    fn size_for(&mut self, sample_rate: f32) {
        let room = (sample_rate / MAINS_HZ[0] * (1.0 + HUM_TRACK_RANGE)).ceil() as usize + 3;
        self.detector.clear();
        self.detector.resize(room, 0.0);
        self.signal.clear();
        self.signal.resize(room, 0.0);
        self.period = 0.0;
        self.nominal = 0.0;
        self.at = 0.0;
        self.fall = 1.0 / (HUM_LEVEL_FALL_MS * 0.001 * sample_rate).max(1.0);
        self.creep = 2.0f32.powf(1.0 / (HUM_LEVEL_CREEP_S * sample_rate).max(1.0));
    }

    /// Locks to a mains of `hz`, knowing nothing of its hum
    fn tune(&mut self, hz: f32, sample_rate: f32) {
        self.nominal = sample_rate / hz;
        self.reset();
    }

    /// Forgets the hum
    fn reset(&mut self) {
        self.detector.fill(0.0);
        self.signal.fill(0.0);
        self.at = 0.0;
        self.learned = 0.0;
        self.level = 0.0;
        self.hum_level = 0.0;
        self.allow = 1.0;
        self.calm = 0.0;
        self.calm_now = true;
        self.period = self.nominal;
        self.drift = 0.0;
        self.slope = 0.0;
    }

    /// What the detector hears and the signal, each without the hum learned so far; learns from
    /// what is left of the detector's, and the signal learns with it
    fn process(&mut self, heard: f32, signal: f32) -> (f32, f32) {
        // Not locked to anything yet (the dial was never on): as they are
        if self.period < 2.0 {
            return (heard, signal);
        }
        let bins = (self.period.ceil() as usize).min(self.detector.len());
        let low = self.at as usize;
        let high = if low + 1 >= bins { 0 } else { low + 1 };
        let share = self.at - low as f32;
        let (own, next) = (1.0 - share, share);
        let est_heard = self.detector[low] * own + self.detector[high] * next;
        let est_signal = self.signal[low] * own + self.signal[high] * next;
        let left_heard = heard - est_heard;
        let left_signal = signal - est_signal;

        // Whether the playing is over the hum: if so, nothing is learned. A hum it does not know
        // yet is learned from what is no louder than a hum can be
        let size = heard.abs();
        if size > self.level {
            self.level = size;
        } else {
            self.level += self.fall * (size - self.level);
        }
        let known = est_heard.abs();
        if known > self.hum_level {
            self.hum_level = known;
        } else {
            self.hum_level += self.fall * (known - self.hum_level);
        }
        if self.level > HUM_TRACK_UNDER * self.hum_level {
            self.calm_now = false;
        }
        let learning = if self.hum_level < HUM_KNOWN || self.learned < HUM_BOOT_PERIODS {
            self.level <= HUM_BOOT
        } else {
            self.level <= HUM_FREEZE_OVER * self.allow * self.hum_level
        };
        if learning {
            self.allow = 1.0;
            // How far the hum is off the learned one: it came in this far ahead (in samples) if
            // the error is that times the learned shape's slope
            let slope = self.detector[high] - self.detector[low];
            // ... judged only from what is hum alone
            self.drift += left_heard * slope;
            self.slope += slope * slope;
            self.detector[low] += HUM_LEARN * own * left_heard;
            self.detector[high] += HUM_LEARN * next * left_heard;
            self.signal[low] += HUM_LEARN * own * left_signal;
            self.signal[high] += HUM_LEARN * next * left_signal;
        } else {
            self.allow = (self.allow * self.creep).min(HUM_LEVEL_CREEP_MAX);
            self.drift = 0.0;
            self.slope = 0.0;
        }

        self.at += 1.0;
        if self.at >= self.period {
            self.at -= self.period;
            self.learned += 1.0;
            self.calm = if self.calm_now { self.calm + 1.0 } else { 0.0 };
            self.calm_now = true;
            // A shorter period than the one learned shows as the hum coming in ahead
            if self.learned > HUM_TRACK_AFTER && self.calm >= HUM_TRACK_CALM && self.slope > 1e-18 {
                let ahead = (self.drift / self.slope).clamp(-2.0, 2.0);
                self.period = (self.period - HUM_TRACK * ahead).clamp(
                    self.nominal * (1.0 - HUM_TRACK_RANGE),
                    self.nominal * (1.0 + HUM_TRACK_RANGE),
                );
            }
            self.drift = 0.0;
            self.slope = 0.0;
        }
        (left_heard, left_signal)
    }
}

/// What the gate is told: the switch and the two dials, as the chain reads them
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct GateSettings {
    pub on: bool,
    pub threshold_db: f32,
    pub release_ms: f32,
    /// The More side, 0.0 to 1.0, Off (Full) at 0.0: see `hum_hz`, `listen_hz`, `floor_db`
    pub hum: f32,
    pub listen: f32,
    pub floor: f32,
}

impl EffectSettings for GateSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

impl Effect for Gate {
    type Settings = GateSettings;

    fn new() -> Self {
        Gate::new()
    }

    /// The gate stands in front of the amp only: its one instance runs at the oversampled rate
    fn set_sample_rate(&mut self, rates: Rates) {
        self.set_sample_rate(rates.oversampled);
    }

    fn set_up(&mut self, _zone: Zone, _rates: Rates) {
        self.reset();
        self.snap();
    }

    fn put_away(&mut self) {
        self.reset();
    }

    fn is_idle(&self) -> bool {
        true
    }

    fn tell(&mut self, settings: Option<&GateSettings>, _zone: Zone, _steps: u32, snap: bool) {
        match settings {
            Some(GateSettings { on, threshold_db, release_ms, hum, listen, floor }) => {
                self.set_more(*hum, *listen, *floor);
                self.set(
                    *on,
                    threshold_db.clamp(GATE_THRESHOLD_DB[0], GATE_THRESHOLD_DB[1]),
                    release_ms.clamp(GATE_RELEASE_MS[0], GATE_RELEASE_MS[1]),
                );
                if snap {
                    self.snap();
                }
            }
            None => {
                self.set_more(0.0, 0.0, 0.0);
                self.set(false, GATE_THRESHOLD_DB[0], GATE_RELEASE_MS[0]);
            }
        }
    }

    fn process_front(&mut self, _settings: &GateSettings, block: &mut [f32]) {
        let mut detector = [0.0f32; OVERSAMPLED_CHUNK];
        detector[..block.len()].copy_from_slice(block);
        self.process(&detector[..block.len()], block);
    }

    /// The gate stands in front of the amp only
    fn process_back(&mut self, _settings: &GateSettings, _left: &mut [f32], _right: &mut [f32]) {}
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::test_util::{peak, pluck, set_rms_db, sine, Noise, Pluck};

    const SAMPLE_RATE: f32 = 48000.0;

    fn new_gate(threshold_db: f32, release_ms: f32) -> Gate {
        let mut gate = Gate::new();
        gate.set_sample_rate(SAMPLE_RATE);
        gate.set(true, threshold_db, release_ms);
        gate
    }

    /// The gate's gain for every sample of `input`
    pub fn gain_trace(gate: &mut Gate, input: &[f32]) -> Vec<f32> {
        input
            .iter()
            .map(|&sample| {
                let mut one = [1.0];
                gate.process(&[sample], &mut one);
                one[0]
            })
            .collect()
    }

    /// How often the gate went from fully open to closing, or back to fully open
    pub fn transitions(trace: &[f32]) -> usize {
        let mut open = false;
        let mut count = 0;
        for &gain in trace {
            if open && gain < 1.0 {
                open = false;
                count += 1;
            } else if !open && gain == 1.0 {
                open = true;
                count += 1;
            }
        }
        count
    }

    /// One low string left to ring, peaking at -12 dBFS
    pub fn decaying_note(sample_rate: f32, seconds: f32) -> Vec<f32> {
        let mut note = pluck(82.41, Pluck::OPEN, 5, sample_rate, (seconds * sample_rate) as usize);
        let top = peak(&note);
        for sample in &mut note {
            *sample *= 0.25 / top;
        }
        note
    }

    /// White noise at a level in dBFS RMS
    pub fn hiss(level_db: f32, len: usize) -> Vec<f32> {
        let mut noise = Noise::new(21);
        let mut samples: Vec<f32> = (0..len).map(|_| noise.next()).collect();
        set_rms_db(&mut samples, level_db);
        samples
    }

    #[test]
    fn test_opens_fast_on_a_note_and_closes_after_it() {
        let mut gate = new_gate(-50.0, 100.0);
        let mut input = vec![0.0; 4800];
        input.extend(sine(110.0, 0.1, SAMPLE_RATE, 24_000));
        input.extend(vec![0.0; 24_000]);
        let trace = gain_trace(&mut gate, &input);

        assert!(trace[..4800].iter().all(|&gain| gain == 0.0));
        // Open within a millisecond of the level crossing the threshold
        let crossing = input.iter().position(|s| s.abs() >= db_to_gain(-50.0)).unwrap();
        let opened = trace.iter().position(|&gain| gain == 1.0).unwrap();
        assert!(
            opened - crossing <= (0.001 * SAMPLE_RATE) as usize,
            "Opened after {} samples",
            opened - crossing
        );
        assert!(trace[opened..28_800].iter().all(|&gain| gain == 1.0));

        // Held, then closed all the way within the hold, the detector's fall and the release
        let end = 28_800;
        assert_eq!(trace[end + (0.03 * SAMPLE_RATE) as usize], 1.0);
        let closed = trace[end..].iter().position(|&gain| gain == 0.0).unwrap();
        let limit = ((HOLD_MS + 100.0 + 8.0 * DETECTOR_RELEASE_MS) * 0.001 * SAMPLE_RATE) as usize;
        assert!(closed <= limit, "Closed after {} samples", closed);
        assert!(trace[end + closed..].iter().all(|&gain| gain == 0.0));
        assert_eq!(transitions(&trace), 2);
    }

    #[test]
    fn test_release_time_is_the_time_to_close() {
        let closing_ms = |release_ms: f32| {
            let mut gate = new_gate(-50.0, release_ms);
            let mut input = sine(110.0, 0.1, SAMPLE_RATE, 9600);
            input.extend(vec![0.0; 48_000]);
            let trace = gain_trace(&mut gate, &input);
            let start = trace[9600..].iter().position(|&gain| gain < 1.0).unwrap();
            let end = trace[9600..].iter().position(|&gain| gain == 0.0).unwrap();
            (end - start) as f32 / SAMPLE_RATE * 1000.0
        };
        for release_ms in [20.0, 100.0, 500.0] {
            let measured = closing_ms(release_ms);
            assert!(
                (measured - release_ms).abs() < 0.03 * release_ms + 0.1,
                "{} ms: {} ms",
                release_ms,
                measured
            );
        }
    }

    #[test]
    fn test_does_not_chatter_on_a_decaying_note() {
        let note = decaying_note(SAMPLE_RATE, 6.0);
        for threshold_db in [-60.0, -50.0, -40.0, -30.0] {
            for release_ms in [20.0, 100.0, 500.0] {
                let trace = gain_trace(&mut new_gate(threshold_db, release_ms), &note);
                assert!(
                    transitions(&trace) <= 2,
                    "{} dB, {} ms: {} transitions",
                    threshold_db,
                    release_ms,
                    transitions(&trace)
                );
                assert_eq!(trace[2400], 1.0);
            }
        }
    }

    #[test]
    fn test_closes_below_where_it_opens() {
        // A level between the two: not enough to open the gate, enough to keep it open
        let between = db_to_gain(-50.0 - 0.5 * HYSTERESIS_DB);
        let quiet = sine(440.0, between, SAMPLE_RATE, 24_000);
        let trace = gain_trace(&mut new_gate(-50.0, 100.0), &quiet);
        assert!(trace.iter().all(|&gain| gain == 0.0));

        let mut gate = new_gate(-50.0, 100.0);
        gain_trace(&mut gate, &sine(440.0, 0.1, SAMPLE_RATE, 4800));
        let trace = gain_trace(&mut gate, &quiet);
        assert!(trace.iter().all(|&gain| gain == 1.0));
    }

    /// A note, then hiss whose peaks are `below_db` under the threshold: the level that is
    /// left to hold the gate open. How long after the note the gate has closed for good, in
    /// seconds, or None if it is still open at the end
    fn closed_after_hiss(below_db: f32) -> Option<f32> {
        let threshold_db = -50.0;
        let mut input = sine(110.0, 0.1, SAMPLE_RATE, 24_000);
        let mut noise = hiss(-70.0, 96_000);
        let scale = db_to_gain(threshold_db - below_db) / peak(&noise);
        noise.iter_mut().for_each(|sample| *sample *= scale);
        input.extend(noise);
        let trace = gain_trace(&mut new_gate(threshold_db, 100.0), &input);
        let after = trace[24_000..].iter().rposition(|&gain| gain > 0.0)?;
        (after + 1 < trace.len() - 24_000).then_some((after + 1) as f32 / SAMPLE_RATE)
    }

    #[test]
    fn test_hiss_under_the_threshold_does_not_hold_the_gate_open_after_a_note() {
        // Hiss that never opens the gate by itself shuts it behind a note, however close to
        // the threshold its peaks come, down to the margin of the hysteresis
        for below_db in [4.0, 6.0, 10.0] {
            let closed = closed_after_hiss(below_db);
            assert!(
                closed.is_some_and(|seconds| seconds < 0.6),
                "Peaks {below_db} dB under the threshold: closed after {closed:?} s"
            );
        }
    }

    #[test]
    fn test_hiss_below_the_threshold_stays_out() {
        let noise = hiss(-70.0, 48_000);
        let trace = gain_trace(&mut new_gate(-60.0, 100.0), &noise);
        assert!(trace.iter().all(|&gain| gain == 0.0));
    }

    #[test]
    fn test_switched_off_it_is_open_and_exact() {
        let mut gate = new_gate(-20.0, 100.0);
        gate.set(false, -20.0, 100.0);
        gate.snap();
        let input = hiss(-70.0, 4800);
        let mut output = input.clone();
        gate.process(&input, &mut output);
        assert_eq!(input, output);

        // Switched on under the threshold it closes smoothly, and off again it opens fast
        gate.set(true, -20.0, 20.0);
        let trace = gain_trace(&mut gate, &input);
        assert_eq!(trace[0], 1.0);
        assert!(trace.windows(2).all(|pair| pair[1] <= pair[0] && pair[0] - pair[1] < 0.02));
        assert_eq!(*trace.last().unwrap(), 0.0);

        gate.set(false, -20.0, 20.0);
        let trace = gain_trace(&mut gate, &input);
        assert!(trace.windows(2).all(|pair| pair[1] - pair[0] < 0.05));
        assert_eq!(trace[(0.001 * SAMPLE_RATE) as usize], 1.0);
    }

    #[test]
    fn test_level_does_not_decay_into_denormals() {
        let mut gate = new_gate(-60.0, 100.0);
        gain_trace(&mut gate, &sine(110.0, 0.5, SAMPLE_RATE, 4800));
        gain_trace(&mut gate, &vec![0.0; 480_000]);
        assert!(gate.level == 0.0 || gate.level.is_normal(), "Level: {:e}", gate.level);
        assert_eq!(gate.gain(), 0.0);
    }

    // The More side: Hum, Listen and Floor

    /// Mixes sines at the given frequencies and amplitudes
    fn mix(parts: &[(f32, f32)], len: usize) -> Vec<f32> {
        let mut out = vec![0.0; len];
        for &(freq, level) in parts {
            for (sum, sample) in out.iter_mut().zip(sine(freq, level, SAMPLE_RATE, len)) {
                *sum += sample;
            }
        }
        out
    }

    fn run(gate: &mut Gate, input: &[f32]) -> Vec<f32> {
        let mut out = input.to_vec();
        gate.process(input, &mut out);
        out
    }

    fn listen_dial(hz: f32) -> f32 {
        (hz / LISTEN_HZ[0]).ln() / (LISTEN_HZ[1] / LISTEN_HZ[0]).ln()
    }

    #[test]
    fn test_the_more_dials_are_off_at_zero_and_hum_picks_the_mains() {
        assert_eq!((hum_hz(0.0), listen_hz(0.0), floor_db(0.0)), (None, None, None));
        assert_eq!((hum_hz(0.009), listen_hz(0.009), floor_db(0.009)), (None, None, None));
        assert_eq!(
            (hum_hz(0.01), hum_hz(0.49), hum_hz(0.5), hum_hz(1.0)),
            (Some(50.0), Some(50.0), Some(60.0), Some(60.0))
        );
        for mains in MAINS_HZ {
            assert_eq!(hum_hz(hum_dial(mains)), Some(mains));
        }
        // Between the two it is the nearer one
        assert_eq!(hum_dial(54.0), hum_dial(50.0));
        assert_eq!(hum_dial(57.0), hum_dial(60.0));
        assert_eq!(listen_hz(1.0), Some(LISTEN_HZ[1]));
        assert!((floor_db(0.01).unwrap() - 59.5).abs() < 0.1);
        assert!((floor_db(1.0).unwrap() - 6.0).abs() < 1e-4);
    }

    /// A hum: the mains and `harmonics` multiples of it falling off as 1/n, `peak` at the mains
    fn buzz(mains: f32, harmonics: usize, peak: f32, len: usize) -> Vec<f32> {
        let parts: Vec<(f32, f32)> =
            (1..=harmonics).map(|n| (mains * n as f32, peak / n as f32)).collect();
        mix(&parts, len)
    }

    fn rms_db(samples: &[f32]) -> f32 {
        crate::test_util::to_db(crate::test_util::rms(samples))
    }

    /// Hum learns the whole buzz of the mains, forty harmonics of it, and takes it out of the
    /// signal, at either mains
    #[test]
    fn test_hum_learns_the_whole_buzz_and_takes_it_out() {
        for mains in MAINS_HZ {
            let mut gate = new_gate(-100.0, 100.0);
            gate.set_more(hum_dial(mains), 0.0, 0.0);
            let hum = buzz(mains, 40, 0.003, 96_000);
            let out = run(&mut gate, &hum);
            // From the second second on, 40 dB down at the least
            let down = rms_db(&out[48_000..]) - rms_db(&hum[48_000..]);
            assert!(down < -40.0, "{mains} Hz: {down} dB");
            // And the first period of it is let through as it came: there was nothing to learn from
            assert_eq!(out[0], hum[0]);
        }
    }

    /// The mains is not on its 50.000 Hz: the hum is followed
    #[test]
    fn test_hum_follows_a_mains_that_is_off_the_dial() {
        for off in [-0.1, -0.05, 0.02, 0.05, 0.1] {
            let mut gate = new_gate(-100.0, 100.0);
            gate.set_more(hum_dial(50.0), 0.0, 0.0);
            let hum = buzz(50.0 + off, 30, 0.003, 144_000);
            let out = run(&mut gate, &hum);
            let down = rms_db(&out[96_000..]) - rms_db(&hum[96_000..]);
            assert!(down < -30.0, "{off} Hz off: {down} dB");
        }
    }

    /// A mains that keeps drifting, slowly, as it does, is followed too
    #[test]
    fn test_hum_follows_a_mains_that_drifts() {
        let mut gate = new_gate(-100.0, 100.0);
        gate.set_more(hum_dial(50.0), 0.0, 0.0);
        let len = 288_000;
        // 49.95 Hz to 50.07 Hz over six seconds, by its phase
        let mut phase = 0.0f64;
        let hum: Vec<f32> = (0..len)
            .map(|i| {
                let hz = 49.95 + 0.12 * i as f64 / len as f64;
                phase += hz / SAMPLE_RATE as f64;
                (1..=20)
                    .map(|n| 0.003 / n as f64 * (std::f64::consts::TAU * n as f64 * phase).sin())
                    .sum::<f64>() as f32
            })
            .collect();
        let out = run(&mut gate, &hum);
        let down = rms_db(&out[96_000..]) - rms_db(&hum[96_000..]);
        assert!(down < -25.0, "{down} dB");
    }

    /// A note on top of the hum is let through as it is, whatever its pitch, even the A string
    /// whose partials are on the multiples of 50 Hz (the 5th of the 110 Hz is the 11th of 50 Hz)
    #[test]
    fn test_hum_leaves_a_note_alone_even_where_its_partials_sit_on_the_mains() {
        for (name, freq) in [
            ("E2", 82.41),
            ("G2", 98.0),
            ("A2", 110.0),
            ("B2", 123.47),
            ("E3", 164.81),
            ("A3", 220.0),
            ("E4", 329.63),
        ] {
            let mut note = pluck(freq, Pluck::OPEN, 5, SAMPLE_RATE, 96_000);
            let top = peak(&note);
            for sample in &mut note {
                *sample *= 0.25 / top;
            }
            // A second of hum to learn from, then the note on it
            let hum = buzz(50.0, 20, 0.003, 144_000);
            let mut input = hum.clone();
            for (sample, note) in input[48_000..].iter_mut().zip(&note) {
                *sample += note;
            }
            let mut gate = new_gate(-100.0, 100.0);
            gate.set_more(hum_dial(50.0), 0.0, 0.0);
            let out = run(&mut gate, &input);
            let (from, to) = (48_000 + 4800, 48_000 + 96_000);
            let left: Vec<f32> =
                out[from..to].iter().zip(&note[4800..]).map(|(out, note)| out - note).collect();
            let under = rms_db(&left) - rms_db(&note[4800..]);
            assert!(under < -25.0, "{name}: {under} dB under the note");
        }
    }

    /// Hum on with no hum there (a quiet room, the mains in the hum's place a hiss): a note is let
    /// through as it is, whatever its pitch
    #[test]
    fn test_hum_changes_nothing_in_a_signal_without_hum() {
        let mut note = pluck(110.0, Pluck::OPEN, 5, SAMPLE_RATE, 96_000);
        let top = peak(&note);
        for sample in &mut note {
            *sample *= 0.25 / top;
        }
        let mut input = hiss(-90.0, 48_000);
        input.extend(note.iter().copied());
        let mut gate = new_gate(-100.0, 100.0);
        gate.set_more(hum_dial(50.0), 0.0, 0.0);
        let out = run(&mut gate, &input);
        let left: Vec<f32> =
            out[48_000..].iter().zip(&note).map(|(out, note)| out - note).collect();
        assert!(rms_db(&left) - rms_db(&note) < -40.0, "{} dB", rms_db(&left) - rms_db(&note));
    }

    /// Hum switched on while a note is ringing does not mistake the note for hum
    #[test]
    fn test_hum_switched_on_under_a_note_does_not_learn_the_note() {
        let mut note = pluck(110.0, Pluck::OPEN, 5, SAMPLE_RATE, 96_000);
        let top = peak(&note);
        for sample in &mut note {
            *sample *= 0.25 / top;
        }
        let mut gate = new_gate(-100.0, 100.0);
        gate.set_more(hum_dial(50.0), 0.0, 0.0);
        let out = run(&mut gate, &note);
        let left: Vec<f32> = out.iter().zip(&note).map(|(out, note)| out - note).collect();
        // The loud part of the note is not touched; it is only the tail, once it is hum-quiet,
        // that it may learn from
        assert!(rms_db(&left[..48_000]) - rms_db(&note[..48_000]) < -40.0);
    }

    #[test]
    fn test_hum_comes_in_and_goes_out_without_a_click() {
        let mut gate = new_gate(-100.0, 100.0);
        let mut tone = buzz(50.0, 10, 0.01, 96_000);
        for (sample, note) in tone.iter_mut().zip(sine(329.63, 0.3, SAMPLE_RATE, 96_000)) {
            *sample += note;
        }
        let steepest = |signal: &[f32]| {
            signal.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
        };
        let own = steepest(&tone) * 1.2;
        let mut out = Vec::new();
        for (index, block) in tone.chunks(480).enumerate() {
            // On from 0.5 s to 1.5 s
            let hum = if (50..150).contains(&index) { hum_dial(50.0) } else { 0.0 };
            gate.set_more(hum, 0.0, 0.0);
            let mut chunk = block.to_vec();
            gate.process(block, &mut chunk);
            out.extend(chunk);
        }
        // Skip the first 20 ms, where the gate opens
        assert!(steepest(&out[1000..]) <= own, "{} against {own}", steepest(&out[1000..]));
        // And with Hum Off again the signal is the gate's alone
        gate.set_more(0.0, 0.0, 0.0);
        let after = run(&mut gate, &tone);
        assert_eq!(&after[4800..], &tone[4800..]);
    }

    /// The gate with Hum on does not touch a signal while it is switched off
    #[test]
    fn test_hum_is_out_of_the_signal_while_the_gate_is_switched_off() {
        let mut gate = new_gate(-60.0, 100.0);
        gate.set_more(hum_dial(50.0), 0.0, 0.0);
        gate.set(false, -60.0, 100.0);
        gate.snap();
        let input = mix(&[(50.0, 0.1), (329.63, 0.1)], 48_000);
        let out = run(&mut gate, &input);
        assert_eq!(&out[4800..], &input[4800..]);
    }

    /// Hum over the threshold, a whole buzz of it, holds the gate open after a note. With Hum on
    /// the gate does not hear it: it closes before the note and after it, and opens on the note
    #[test]
    fn test_hum_does_not_hold_the_gate_open() {
        // Peaks about -46 dBFS at the mains, with the buzz on top: over -60 dBFS everywhere
        let hum = buzz(50.0, 40, 0.005, 288_000);
        let mut note = mix(&[(329.63, 0.3), (660.0, 0.1)], 48_000);
        for (index, sample) in note.iter_mut().enumerate() {
            *sample *= (-(index as f32) / SAMPLE_RATE * 6.0).exp();
        }
        let mut input = hum.clone();
        for (sample, note) in input[144_000..].iter_mut().zip(&note) {
            *sample += note;
        }
        let play = |hum_dial: f32| {
            let mut gate = new_gate(-60.0, 50.0);
            gate.set_more(hum_dial, 0.0, 0.0);
            // The gate's gain a sample at a time, off a signal that is nothing but zeros (the
            // trace helper's constant would be taken for hum)
            input
                .iter()
                .map(|&sample| {
                    gate.process(&[sample], &mut [0.0]);
                    gate.gain()
                })
                .collect::<Vec<f32>>()
        };
        // Without Hum it never closes, or opens again on the note: it was open for the hum
        let trace = play(0.0);
        assert_eq!(*trace.last().unwrap(), 1.0);
        assert!(trace[48_000..144_000].iter().all(|&gain| gain == 1.0));
        // With Hum it has closed before the note, opens on it and has closed again after it
        let trace = play(hum_dial(50.0));
        assert_eq!(trace[48_000..144_000].last().copied(), Some(0.0), "closed before the note");
        assert!(trace[144_000..148_000].contains(&1.0), "it opened on the note");
        assert_eq!(*trace.last().unwrap(), 0.0, "closed after it");
    }

    /// Hum just over the closing level keeps the gate open after a note; with Listen the
    /// detector does not hear it, and the gate closes
    #[test]
    fn test_listen_lets_the_gate_close_over_hum_that_would_hold_it_open() {
        // 50 and 100 Hz at about -50 dBFS peak: over where the gate closes (-63 dBFS)
        let hum = |len| mix(&[(50.0, 0.0015), (100.0, 0.0015)], len);
        let play = |listen: f32| {
            let mut gate = new_gate(-60.0, 50.0);
            gate.set_more(0.0, listen, 0.0);
            let mut input = hum(4800);
            let mut note = mix(&[(329.63, 0.3), (660.0, 0.1)], 24_000);
            for (index, sample) in note.iter_mut().enumerate() {
                *sample *= (-(index as f32) / SAMPLE_RATE * 6.0).exp();
            }
            for (sample, hum) in note.iter_mut().zip(hum(24_000)) {
                *sample += hum;
            }
            input.extend(note);
            input.extend(hum(96_000));
            let trace = gain_trace(&mut gate, &input);
            (trace[..4800].to_vec(), trace[28_800..].to_vec())
        };
        // Without Listen the hum holds the gate open once a note has opened it
        let (_, after) = play(0.0);
        assert_eq!(*after.last().unwrap(), 1.0);
        // With Listen near 300 Hz it closes after the note, and was closed before it
        let (before, after) = play(listen_dial(300.0));
        assert!(before.iter().all(|&gain| gain == 0.0));
        assert_eq!(*after.last().unwrap(), 0.0);
    }

    /// A note still opens the gate through Listen, fast, a low one by its upper partials
    #[test]
    fn test_listen_still_opens_on_a_note_and_a_low_note() {
        let mut gate = new_gate(-50.0, 100.0);
        gate.set_more(0.0, listen_dial(300.0), 0.0);
        let mut input = vec![0.0; 4800];
        input.extend(mix(&[(82.41, 0.1), (247.2, 0.05), (329.6, 0.05), (412.0, 0.05)], 9600));
        let trace = gain_trace(&mut gate, &input);
        let opened = trace.iter().position(|&gain| gain == 1.0).expect("it opened");
        assert!(opened < 4800 + (0.01 * SAMPLE_RATE) as usize, "opened after {opened}");
    }

    /// Floor lets the gate close only to the dB it says: the signal rests there, the lamp reads
    /// closed, and the gate opens from there to the full signal
    #[test]
    fn test_floor_stops_the_gate_at_that_level_and_opens_from_there() {
        for dial in [0.01, 0.5, 1.0] {
            let rest = db_to_gain(-floor_db(dial).unwrap());
            let mut gate = new_gate(-50.0, 50.0);
            gate.set_more(0.0, 0.0, dial);
            // A constant 0.0005 (-66 dBFS) is under the threshold: closed, at the floor
            let held = run(&mut gate, &vec![0.0005; 48_000]);
            assert!((held[47_999] / 0.0005 - rest).abs() < rest * 1e-3, "{dial}: {}", held[47_999]);
            assert!(gate.gain() < 1e-3, "the lamp reads {}", gate.gain());
            // A note opens it all the way
            let out = run(&mut gate, &sine(220.0, 0.2, SAMPLE_RATE, 4800));
            assert!((peak(&out[2400..]) / 0.2 - 1.0).abs() < 0.01);
            assert_eq!(gate.gain(), 1.0);
            // It never goes under the floor on the way down
            let tail = run(&mut gate, &vec![0.0005; 96_000]);
            assert!(tail.iter().all(|&s| s / 0.0005 >= rest * 0.999), "{dial}");
        }
    }

    /// With every More dial at 0.0 the gate is the gate it was, to the bit
    #[test]
    fn test_with_the_more_dials_at_zero_the_gate_is_as_it_was() {
        let input: Vec<f32> = decaying_note(SAMPLE_RATE, 1.0)
            .into_iter()
            .chain(hiss(-70.0, 24_000))
            .chain(sine(110.0, 0.1, SAMPLE_RATE, 9600))
            .collect();
        let mut plain = new_gate(-50.0, 100.0);
        let mut more = new_gate(-50.0, 100.0);
        more.set_more(0.0, 0.0, 0.0);
        assert_eq!(run(&mut plain, &input), run(&mut more, &input));
        assert_eq!(plain.gain(), more.gain());
    }

    /// The bench's gate (`amp_bench --gate-thresh-db`) is the chain's: it takes the hiss between notes out
    /// of what the amp plays, and its gain trace is the gain the gate has on those samples
    #[test]
    fn test_the_bench_gates_the_take_as_the_chain_does() {
        use crate::bench::{gate_gain_trace, parse_amp_name, render_buffer, RenderConfig};
        let model = *parse_amp_name("thunder").unwrap().model();
        let mut take = decaying_note(SAMPLE_RATE, 0.5);
        let gap = take.len();
        take.extend(hiss(-72.0, 24_000));
        let plain = RenderConfig { gain: 0.8, ..RenderConfig::default() };
        let gated = RenderConfig { gate: Some((-60.0, 100.0)), ..plain.clone() };
        let before = render_buffer(&take, SAMPLE_RATE, &model, &plain).unwrap();
        let after = render_buffer(&take, SAMPLE_RATE, &model, &gated).unwrap();
        let tail = |x: &[f32]| rms_db(&x[x.len() - 12_000..]);
        assert!(tail(&after) < tail(&before) - 20.0, "{} against {}", tail(&after), tail(&before));
        // The note itself comes through
        let note = |x: &[f32]| rms_db(&x[2000..6000]);
        assert!((note(&after) - note(&before)).abs() < 1.0);
        let trace = gate_gain_trace(&take, SAMPLE_RATE, -60.0, 100.0);
        assert_eq!(trace.len(), take.len());
        assert_eq!(trace[4000], 1.0);
        assert!(trace[trace.len() - 1] < 0.001, "{} after {gap} samples", trace[trace.len() - 1]);
    }

    /// The gate's cost, for the gate track's CPU guard: nanoseconds a sample at 48 kHz, the best of
    /// seven runs over ten seconds of a note and hiss
    ///
    ///   cargo test -p amp --release gate_cpu_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn gate_cpu_report() {
        let mut input = decaying_note(SAMPLE_RATE, 2.0);
        input.extend(hiss(-70.0, 96_000 * 4));
        let mut best = f64::MAX;
        for _ in 0..7 {
            let mut gate = new_gate(-60.0, 100.0);
            let mut signal = input.clone();
            let start = std::time::Instant::now();
            for (heard, out) in input.chunks(64).zip(signal.chunks_mut(64)) {
                gate.process(heard, out);
            }
            let ns = start.elapsed().as_secs_f64() * 1e9 / input.len() as f64;
            std::hint::black_box(&signal);
            best = best.min(ns);
        }
        println!("gate_cpu_ns_per_sample {best:.3}");
    }
}
