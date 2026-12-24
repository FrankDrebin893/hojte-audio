use crate::dsp::filters::{Biquad, BiquadCoeffs, ANTI_DENORMAL};
use crate::dsp::{db_to_gain, smoothing_coeff};
use crate::effect::{Effect, EffectSettings, Rates, CHUNK, OVERSAMPLED_CHUNK};
use crate::order::Zone;

// The limits of the gate's settings. The parameters in `lib.rs` take their ranges from these
pub const GATE_THRESHOLD_DB: [f32; 2] = [-80.0, -20.0];
pub const GATE_RELEASE_MS: [f32; 2] = [20.0, 500.0];

// From closed to fully open. Short enough to keep the pick attack, long enough not to click
pub(crate) const ATTACK_MS: f32 = 0.5;

// How long the gate stays open after the level has fallen below where it closes
const HOLD_MS: f32 = 40.0;
// ...and this long once the hand has stopped the strings (`Stop`) and the level is this far under
// the playing: there is no note left to hold on for, and a high-gain amp plays what is held as hum
// nearly as loud as the note was. Between fast palm mutes the level does not fall that far, however
// quietly they are played, so they are held together as before
const STOP_HOLD_MS: f32 = 10.0;
const STOP_HOLD_UNDER_DB: f32 = 40.0;

// The gate closes this far below the level that opens it, so a note that fades through the
// threshold does not open and close it over and over. Hiss that stays between the two keeps
// it open after a note: the narrower this is, the closer to the threshold the hiss may be
const HYSTERESIS_DB: f32 = 3.0;

// How fast the measured level falls between the peaks of a waveform. Slow enough to bridge
// the half periods of the lowest notes
const DETECTOR_RELEASE_MS: f32 = 10.0;

// The release time is the time the gain takes to fall this far. From there it is zero
const FLOOR_DB: f32 = -80.0;

// A stop is the hand muting the strings, not a note dying away by itself. What is left ringing
// after one (open strings, 25 to 35 dB under the playing, for seconds) sits right where the gate
// opens and closes, and a high-gain amp makes a drone of it. So a stop raises the level the gate
// opens over to this far under the playing, and closes the usual hysteresis below that...
const REST_UNDER_DB: f32 = 24.0;
// ...but never to more than this, so that a quiet note after a loud one opens the gate
const REST_MAX_DB: f32 = -50.0;
// The strings are playing again once the level is this far over it
const REST_OVER_DB: f32 = 6.0;
// It is a stop when the level is this far under one that falls no faster than a string left alone
const STOP_DROP_DB: f32 = 15.0;
const STOP_ALONE_DB_PER_S: f32 = 60.0;
// How fast the level that is compared falls: only a little between two peaks of the lowest notes
const STOP_LEVEL_DB_PER_S: f32 = 400.0;
// How fast the loudness of the playing is forgotten
const STOP_PLAYING_DB_PER_S: f32 = 3.0;

// The guitar's own noise (hum, buzz, hiss) is what stands still: the peaks of this many blocks this
// long in a row lie within `NOISE_SPREAD_DB`, and the later half is as loud as the earlier. Playing
// never does: over two seconds of it the peaks lie 4.3 dB apart at the least, measured on real
// takes, while hum with hiss on it stays within 2.5 dB
const NOISE_BLOCKS: usize = 50;
const NOISE_BLOCK_MS: f32 = 40.0;
const NOISE_SPREAD_DB: f32 = 3.3;
const NOISE_TREND_DB: f32 = 1.0;
// Hum is known sooner, by this many blocks in a row that are the same one period of the mains
// earlier (50 or 60 Hz) and again `MAINS_LAG_S` earlier: what is not may have this share of the
// energy. No note of a guitar in tune is on a multiple of the mains that closely
const MAINS_BLOCKS: usize = 8;
const MAINS_LAG_S: f32 = 0.1;
const MAINS_LEFT: f32 = 0.09;
// Louder than this it is not taken for noise, however still
const NOISE_MAX_DB: f32 = -40.0;
// Whatever the threshold says, the gate opens and closes at least this far over the noise's
// peaks...
const NOISE_OPEN_DB: f32 = 6.0;
const NOISE_CLOSE_DB: f32 = 3.0;
// ...until something this far under them is heard: then they were not the noise, or it is gone
const NOISE_GONE_DB: f32 = 5.0;

// A pickup squeal: a loud, pure tone high over what a guitar plays, that the speaker puts back into
// the pickup. The level alone takes it for playing and holds the gate open for good (`Squeal`)
//
// What the detector hears is the dry signal brought down to this, so the zero crossings are
// those of the tone and not of what rides on it
const SQUEAL_LOW_PASS_HZ: f32 = 12000.0;
// Every hop it looks at the last window: the frequency from the zero crossings and how much of the
// energy is at that one frequency
const SQUEAL_WINDOW_MS: f32 = 20.0;
const SQUEAL_HOP_MS: f32 = 10.0;
// It is a squeal when this many looks in a row are at least this pure (a share of the energy),
// over this frequency (the highest fretted note on 24 frets is near 1.32 kHz), within this many
// Hz of one another, over this level, and the level has not fallen by more than this since the
// look before
const SQUEAL_LOOKS: u32 = 4;
const SQUEAL_PURITY: f32 = 0.95;
const SQUEAL_MIN_HZ: f32 = 1400.0;
const SQUEAL_SPREAD_HZ: f32 = 28.0;
const SQUEAL_MIN_DB: f32 = -66.0;
const SQUEAL_FALL_DB: f32 = 3.0;
// ...and, as a second condition the spec does not give (a Departure of the pull request), the
// periods between the zero crossings may differ by no more than this share of their mean: a look
// that fails it is not measured for purity at all, which also spares the cost of that second look
// where it is plainly not a tone
const SQUEAL_REGULAR: f64 = 0.25;
// The gate closes this fast on a squeal, whatever Release says
const SQUEAL_CLOSE_MS: f32 = 5.0;
// It stays shut until the level has fallen under the reopening level, and from then on anything
// over it lifts the hold: the level of the squeal less the first of these, and never more than the
// second under the loudness of the playing before the squeal
const SQUEAL_REOPEN_UNDER_DB: f32 = 3.0;
const SQUEAL_REOPEN_PLAYING_DB: f32 = 12.0;
// How fast the loudness of the playing falls, as `STOP_PLAYING_DB_PER_S` does
const SQUEAL_PLAYING_DB_PER_S: f32 = STOP_PLAYING_DB_PER_S;

// The Gate's More side: three dials, each 0.0 to 1.0 and Off (or Full) at 0.0, where they change
// nothing. They are `gate_hum`, `gate_listen` and `gate_floor`.

// Under this a dial is Off
const MORE_OFF: f32 = 0.01;

// Hum: the dial picks the mains the canceller locks to: Off, then 50 Hz in its first half and
// 60 Hz in its second. What the mains really is, within a percent of that, it follows by itself
const MAINS_HZ: [f32; 2] = [50.0, 60.0];
// How much of each period's difference the learned hum takes in, per period of the mains: it
// is 40 dB down after about 16 periods (0.3 s)
const HUM_LEARN: f32 = 0.25;
// It learns only while nothing is played, so that a string left ringing is never taken for hum: the
// input has to be nothing but noise as `NoiseFloor` hears it, and to be no louder than this many
// times that noise's peaks, which ends the learning on the first sample of a note
const HUM_LEARN_UNDER: f32 = 1.2;
// While it is not learning, the mains drifts away from what it learned, the high harmonics first,
// and a hum taken out late is a hum put in. So it is trusted in full this long, then less and less
// until it is out of the signal this long after, and learned anew in the next pause
const HUM_TRUST_S: f32 = 1.5;
const HUM_FORGET_S: f32 = 3.0;
// The mains is never on its 50.000 Hz: the period it locks to follows what the hum does, by this
// share of how far the hum came in ahead of or behind the learned one in a period, within this
// share of the dial's frequency either way
const HUM_TRACK: f32 = 0.15;
const HUM_TRACK_RANGE: f32 = 0.01;
// ...but only once it has this many periods of the hum, before that its shape is still forming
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
    stop_hold_len: u32,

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

    // What is not playing: what rings on after a stop, and the guitar's own noise
    stop: Stop,
    // How far under the level that opens the gate it closes, as a gain
    hysteresis: f32,
    noise: NoiseFloor,
    // A pickup squeal, and the gain the gate closes by a sample on one
    squeal: Squeal,
    squeal_fall: f32,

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
            stop_hold_len: 0,
            closed_gain: 0.0,
            listen: Biquad::new(),
            listen_hz: 0.0,
            listening: false,
            hum: HumCanceller::new(),
            hum_hz: 0.0,
            hum_wanted: false,
            hum_mix: 0.0,
            hum_step: 1.0,
            stop: Stop::new(),
            hysteresis: db_to_gain(-HYSTERESIS_DB),
            noise: NoiseFloor::new(),
            squeal: Squeal::new(),
            squeal_fall: 0.0,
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
        self.stop_hold_len = (STOP_HOLD_MS * 0.001 * sample_rate).round() as u32;
        self.level_release = smoothing_coeff(DETECTOR_RELEASE_MS, sample_rate);
        self.hum_step = 1.0 / (HUM_FADE_MS * 0.001 * sample_rate).max(1.0);
        self.stop.set_sample_rate(sample_rate);
        self.noise.set_sample_rate(sample_rate);
        self.squeal.set_sample_rate(sample_rate);
        self.squeal_fall = db_to_gain(FLOOR_DB / (SQUEAL_CLOSE_MS * 0.001 * sample_rate).max(1.0));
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

    /// Takes the squeal detector out, to hear what it changes
    #[cfg(test)]
    pub fn without_squeal(mut self) -> Self {
        self.squeal.enabled = false;
        self
    }

    /// Closed, as after a long silence
    pub fn reset(&mut self) {
        self.level = 0.0;
        self.open = false;
        self.hold = 0;
        self.gain = self.closed_gain;
        self.stop.reset();
        self.noise.reset();
        self.squeal.reset();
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
        if on && !self.on {
            // It heard nothing while the gate was off
            self.squeal.reset();
        }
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
        self.process_with(detector, signal, |_, _| {});
    }

    /// `process` that leaves the gain of every sample in `gains`, for what plays the signal later
    /// than the gate (`LateGate`). All the same length
    pub fn process_telling(&mut self, detector: &[f32], signal: &mut [f32], gains: &mut [f32]) {
        debug_assert_eq!(signal.len(), gains.len());
        // What `process_with` says nothing about it leaves open
        gains.fill(1.0);
        self.process_with(detector, signal, |index, gain| gains[index] = gain);
    }

    #[inline]
    fn process_with(
        &mut self,
        detector: &[f32],
        signal: &mut [f32],
        mut tell: impl FnMut(usize, f32),
    ) {
        debug_assert_eq!(detector.len(), signal.len());
        if !self.on && self.gain == 1.0 && self.hum_mix == 0.0 {
            // Nothing to do, and switching it on finds it open with the whole hold ahead
            self.open = true;
            self.hold = self.hold_len;
            self.level = 0.0;
            self.stop.reset();
            self.squeal.reset();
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
        for (index, (&dry, sample)) in detector.iter().zip(signal.iter_mut()).enumerate() {
            let heard = dry;
            // The learned hum is out of what the detector hears and out of the signal
            let (heard, cleaned) = if hum_target > 0.0 || self.hum_mix > 0.0 {
                self.hum.process(heard, *sample)
            } else {
                (heard, *sample)
            };
            let heard =
                if self.listening { self.listen.process(heard as f64) as f32 } else { heard };
            self.noise.process(heard);
            let heard = heard.abs();
            if heard > self.level {
                self.level = heard;
            } else {
                self.level += self.level_release * (heard - self.level) + ANTI_DENORMAL;
            }

            // A pickup squeal is not playing either: the gate is held shut on it
            let squealing = self.on && self.squeal.process(dry, self.level, self.close_level);

            // What the strings leave ringing after a stop, and the guitar's own noise, are not
            // playing, wherever the threshold is
            let after_stop = self.stop.process(heard);
            let mut open_level = self.open_level.max(self.noise.open_level).max(after_stop);
            let mut close_level =
                self.close_level.max(self.noise.close_level).max(after_stop * self.hysteresis);
            if hum_target > 0.0 && !self.listening {
                // The hum that is taken out comes back when it is forgotten: that is no playing
                open_level = open_level.max(self.hum.noise.open_level);
                close_level = close_level.max(self.hum.noise.close_level);
            }
            if squealing {
                self.open = false;
                self.hold = 0;
            } else if !self.on
                || self.level >= open_level
                || (self.open && self.level >= close_level)
            {
                self.open = true;
                self.hold = self.hold_len;
            } else if self.hold > 0 {
                if after_stop > 0.0 && self.level < self.stop.playing * self.stop.silent {
                    self.hold = self.hold.min(self.stop_hold_len);
                }
                self.hold = self.hold.saturating_sub(1);
            } else {
                self.open = false;
            }

            if self.open {
                self.gain = (self.gain + self.attack_step).min(1.0);
            } else if self.gain > closed {
                self.gain *= if squealing { self.squeal_fall } else { self.release_factor };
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
            tell(index, self.gain);
        }
    }
}

/// Closes the gate on time behind an effect that plays the guitar later than it came (the pitch
/// shifter, by up to 43 ms). What such an effect gives out at a moment went through the gate that
/// much earlier: while the gate closes it is still to be closed, and what the strings and the
/// pickup make after a stop is heard for as long as the effect lags. This turns it down by what the
/// gate has closed since, so it is as quiet as the gate is now. Opening is left alone: the gate is
/// open before the note comes out of the effect
pub(crate) struct LateGate {
    // The gate's gain at the last samples, at the host's rate, the newest just before `at`
    past: Vec<f32>,
    at: usize,
}

impl LateGate {
    /// The longest an effect may lag, in ms
    const MOST_MS: f32 = 60.0;

    pub fn new() -> Self {
        Self { past: vec![1.0], at: 0 }
    }

    /// Makes room for the longest lag. Not on the audio thread
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.past.clear();
        self.past.resize((Self::MOST_MS * 0.001 * sample_rate).ceil() as usize + CHUNK, 1.0);
        self.at = 0;
    }

    pub fn reset(&mut self) {
        self.past.fill(1.0);
        self.at = 0;
    }

    /// Takes in the gate's gain for the samples of a chunk
    pub fn push(&mut self, gains: &[f32]) {
        for &gain in gains {
            self.past[self.at] = gain;
            self.at = if self.at + 1 == self.past.len() { 0 } else { self.at + 1 };
        }
    }

    /// Turns down `block`, the chunk pushed last as it leaves an effect that lags by `lag` samples
    /// of the host's rate. The block runs `factor` times as fast
    pub fn process(&self, lag: usize, factor: usize, block: &mut [f32]) {
        let room = self.past.len();
        let len = block.len() / factor;
        let lag = lag.min(room.saturating_sub(len + 1));
        // The share of a sample: what the gate is at over what it was at, never over 1
        let share = |back: usize| {
            let now = self.past[(self.at + 2 * room - back) % room];
            let then = self.past[(self.at + 2 * room - back - lag) % room];
            if now >= then && now > 0.0 {
                1.0
            } else if now > 0.0 {
                now / then
            } else {
                0.0
            }
        };
        let step = 1.0 / factor as f32;
        let mut before = share(len + 1);
        for (index, samples) in block.chunks_mut(factor).enumerate() {
            let next = share(len - index);
            if before != 1.0 || next != 1.0 {
                for (part, sample) in samples.iter_mut().enumerate() {
                    *sample *= before + (next - before) * (part + 1) as f32 * step;
                }
            }
            before = next;
        }
    }
}

/// Tells a stop (the hand on the strings) from a note that dies away, so that what is left ringing
/// after a stop is not taken for playing
struct Stop {
    // Peak levels that fall ever slower: the level now, the least a string left alone would be at,
    // and the loudness of the playing. What each is multiplied by per sample while it falls
    now: f32,
    alone: f32,
    playing: f32,
    now_fall: f32,
    alone_fall: f32,
    playing_fall: f32,
    // The constants above as gains
    drop: f32,
    under: f32,
    max: f32,
    over: f32,
    silent: f32,
    // The level that opens the gate after a stop, 0.0 while the strings are playing
    level: f32,
}

impl Stop {
    fn new() -> Self {
        Self {
            now: 0.0,
            alone: 0.0,
            playing: 0.0,
            now_fall: 0.0,
            alone_fall: 0.0,
            playing_fall: 0.0,
            drop: db_to_gain(-STOP_DROP_DB),
            under: db_to_gain(-REST_UNDER_DB),
            max: db_to_gain(REST_MAX_DB),
            over: db_to_gain(REST_OVER_DB),
            silent: db_to_gain(-STOP_HOLD_UNDER_DB),
            level: 0.0,
        }
    }

    fn set_sample_rate(&mut self, sample_rate: f32) {
        self.now_fall = db_to_gain(-STOP_LEVEL_DB_PER_S / sample_rate);
        self.alone_fall = db_to_gain(-STOP_ALONE_DB_PER_S / sample_rate);
        self.playing_fall = db_to_gain(-STOP_PLAYING_DB_PER_S / sample_rate);
    }

    fn reset(&mut self) {
        self.now = 0.0;
        self.alone = 0.0;
        self.playing = 0.0;
        self.level = 0.0;
    }

    /// The level that opens the gate after a stop, 0.0 while the strings are playing
    fn process(&mut self, heard: f32) -> f32 {
        self.now = heard.max(self.now * self.now_fall + ANTI_DENORMAL);
        self.alone = heard.max(self.alone * self.alone_fall + ANTI_DENORMAL);
        self.playing = heard.max(self.playing * self.playing_fall + ANTI_DENORMAL);
        if self.level > 0.0 {
            if self.now >= self.level * self.over {
                self.level = 0.0;
            }
        } else if self.now < self.alone * self.drop {
            let level = (self.playing * self.under).min(self.max);
            if self.now < level {
                self.level = level;
            }
        }
        self.level
    }
}

/// Finds a pickup squeal: the speaker's sound coming back into the pickup as one loud, steady,
/// pure tone high over any note of a guitar. It looks at the dry signal, not at what the gate
/// opens on, and says that the gate is to be held shut until the squeal has stopped
struct Squeal {
    sample_rate: f32,
    // A test can take the detector out
    enabled: bool,
    low_pass: Biquad,
    // The last window, written round and round, twice over (a sample at `at` and at `at` plus the
    // window), so that the window is one slice from `at` on: the oldest sample is at `at`
    ring: Vec<f32>,
    window: usize,
    at: usize,
    hop: usize,
    to_look: usize,
    // Looks in a row that could be a squeal, the frequencies they spanned and the level of the last
    looks: u32,
    lowest_hz: f32,
    highest_hz: f32,
    last_peak: f32,
    // The last look found a pure tone: what it hears is no playing
    pure: bool,
    // Written to since the last reset
    dirty: bool,
    // The loudness of the playing: the level, left out while a pure tone is heard, falling slowly
    playing: f32,
    playing_fall: f32,
    min_peak: f32,
    fall: f32,
    // Held shut, until the level has fallen under `reopen` and has then come over it again
    shut: bool,
    armed: bool,
    reopen: f32,
}

impl Squeal {
    fn new() -> Self {
        Self {
            sample_rate: 44100.0,
            enabled: true,
            low_pass: Biquad::new(),
            ring: Vec::new(),
            window: 0,
            at: 0,
            hop: 1,
            to_look: 1,
            looks: 0,
            lowest_hz: 0.0,
            highest_hz: 0.0,
            last_peak: 0.0,
            pure: false,
            dirty: false,
            playing: 0.0,
            playing_fall: 1.0,
            min_peak: db_to_gain(SQUEAL_MIN_DB),
            fall: db_to_gain(-SQUEAL_FALL_DB),
            shut: false,
            armed: false,
            reopen: 0.0,
        }
    }

    /// Makes the window here, not on the audio thread
    fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let window = (SQUEAL_WINDOW_MS * 0.001 * sample_rate).round().max(8.0) as usize;
        self.window = window;
        self.ring.clear();
        self.ring.resize(2 * window, 0.0);
        self.hop = (SQUEAL_HOP_MS * 0.001 * sample_rate).round().max(1.0) as usize;
        self.playing_fall = db_to_gain(-SQUEAL_PLAYING_DB_PER_S / sample_rate);
        self.low_pass.set(BiquadCoeffs::lowpass(SQUEAL_LOW_PASS_HZ, LISTEN_Q, sample_rate));
        self.reset();
    }

    fn reset(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.low_pass.reset();
        self.ring.iter_mut().for_each(|sample| *sample = 0.0);
        self.at = 0;
        self.to_look = self.hop;
        self.looks = 0;
        self.last_peak = 0.0;
        self.pure = false;
        self.playing = 0.0;
        self.shut = false;
        self.armed = false;
    }

    /// Hears a sample of the dry signal, with the level the gate has measured and the level it
    /// closes at. Whether the gate is to be held shut
    fn process(&mut self, dry: f32, level: f32, floor: f32) -> bool {
        if !self.enabled {
            return false;
        }
        self.dirty = true;
        let low = self.low_pass.process(dry as f64) as f32;
        self.ring[self.at] = low;
        self.ring[self.at + self.window] = low;
        self.at += 1;
        if self.at == self.window {
            self.at = 0;
        }
        self.playing *= self.playing_fall;
        if !self.pure {
            self.playing = self.playing.max(level);
        }
        self.to_look -= 1;
        if self.to_look == 0 {
            self.to_look = self.hop;
            self.look(level);
        }

        if self.shut {
            // Not a rule of the spec (a Departure of the pull request): under the gate's own
            // closing level nothing needs holding any more, so the reopening level is lifted to it
            let reopen = self.reopen.max(floor);
            if !self.armed {
                self.armed = level < reopen;
            } else if level > reopen {
                self.shut = false;
                self.looks = 0;
            }
        }
        self.shut
    }

    /// The frequency from the zero crossings of the window, and the share of its energy that is at
    /// that frequency
    fn look(&mut self, level: f32) {
        let window = self.window;
        let heard = &self.ring[self.at..self.at + window];
        let mut peak = 0.0f32;
        let mut energy = 0.0f64;
        let mut crossings = 0u32;
        let (mut first, mut last) = (0.0f64, 0.0f64);
        let mut before = 0.0f32;
        let (mut shortest, mut longest) = (f64::MAX, 0.0f64);
        for (index, &x) in heard.iter().enumerate() {
            peak = peak.max(x.abs());
            energy += (x as f64) * (x as f64);
            if index > 0 && before < 0.0 && x >= 0.0 {
                // Where the line between the two samples crosses zero
                let time = (index - 1) as f64 + (-before / (x - before)) as f64;
                if crossings == 0 {
                    first = time;
                } else {
                    shortest = shortest.min(time - last);
                    longest = longest.max(time - last);
                }
                last = time;
                crossings += 1;
            }
            before = x;
        }

        let mut hz = 0.0;
        let mut pure = false;
        // A tone's periods are all alike; noise, which is most of what is heard, is told at once
        let regular = longest - shortest
            <= SQUEAL_REGULAR * (last - first) / crossings.saturating_sub(1).max(1) as f64;
        if peak >= self.min_peak && crossings >= 3 && last > first && regular {
            hz = ((crossings - 1) as f64 / (last - first) * self.sample_rate as f64) as f32;
            if hz >= SQUEAL_MIN_HZ && hz < self.sample_rate * 0.5 {
                // The energy at that one frequency, against all of it: 1.0 for a sine
                let step = std::f64::consts::TAU * hz as f64 / self.sample_rate as f64;
                let (sin, cos) = step.sin_cos();
                let (mut re, mut im) = (1.0f64, 0.0f64);
                let (mut sum_re, mut sum_im) = (0.0f64, 0.0f64);
                for &x in heard {
                    sum_re += x as f64 * re;
                    sum_im += x as f64 * im;
                    (re, im) = (re * cos - im * sin, re * sin + im * cos);
                }
                let at_hz = 2.0 * (sum_re * sum_re + sum_im * sum_im) / (window as f64 * energy);
                pure = at_hz >= SQUEAL_PURITY as f64;
            }
        }
        self.pure = pure;
        if !pure {
            self.looks = 0;
            return;
        }

        let continues = self.looks > 0
            && peak >= self.last_peak * self.fall
            && hz.max(self.highest_hz) - hz.min(self.lowest_hz) <= SQUEAL_SPREAD_HZ;
        if continues {
            self.looks += 1;
            self.lowest_hz = self.lowest_hz.min(hz);
            self.highest_hz = self.highest_hz.max(hz);
        } else {
            self.looks = 1;
            self.lowest_hz = hz;
            self.highest_hz = hz;
        }
        self.last_peak = peak;

        if self.looks >= SQUEAL_LOOKS && !self.shut {
            self.shut = true;
            self.armed = false;
            let mut reopen = level * db_to_gain(-SQUEAL_REOPEN_UNDER_DB);
            if self.playing > 0.0 {
                reopen = reopen.min(self.playing * db_to_gain(-SQUEAL_REOPEN_PLAYING_DB));
            }
            self.reopen = reopen;
        }
    }
}

/// Finds the noise the guitar makes by itself, by its standing still, so that it neither opens the
/// gate nor holds it open where the threshold is set under it
struct NoiseFloor {
    // The peaks of the last blocks, oldest at `at`, and the block being heard
    peaks: [f32; NOISE_BLOCKS],
    at: usize,
    peak: f32,
    left: u32,
    block_len: u32,
    // What was heard over the last `MAINS_LAG_S`, and how many samples back a period of 50 and of
    // 60 Hz is
    past: Vec<f32>,
    now: usize,
    lags: [usize; 2],
    // The energy of the block, what is left of it after taking away what was heard each of the lags
    // and all of `past` earlier, and how many blocks in a row it was hum
    energy: f32,
    changed: [f32; 2],
    changed_long: f32,
    hum_blocks: usize,
    // Whether nothing but noise was heard in the blocks up to now
    still: bool,
    // The noise's peak level and where the gate opens and closes over it, 0.0 while there is none
    level: f32,
    open_level: f32,
    close_level: f32,
}

impl NoiseFloor {
    fn new() -> Self {
        Self {
            peaks: [0.0; NOISE_BLOCKS],
            at: 0,
            peak: 0.0,
            left: 1,
            block_len: 1,
            past: vec![0.0],
            now: 0,
            lags: [0; 2],
            energy: 0.0,
            changed: [0.0; 2],
            changed_long: 0.0,
            hum_blocks: 0,
            still: false,
            level: 0.0,
            open_level: 0.0,
            close_level: 0.0,
        }
    }

    /// Not on the audio thread: it makes room for what it compares with
    fn set_sample_rate(&mut self, sample_rate: f32) {
        self.past.clear();
        self.past.resize((MAINS_LAG_S * sample_rate).round() as usize, 0.0);
        self.lags = MAINS_HZ.map(|hz| (sample_rate / hz).round() as usize);
        self.block_len = ((NOISE_BLOCK_MS * 0.001 * sample_rate).round() as u32).max(1);
    }

    fn reset(&mut self) {
        self.peaks = [0.0; NOISE_BLOCKS];
        self.at = 0;
        self.peak = 0.0;
        self.left = self.block_len;
        self.past.fill(0.0);
        self.now = 0;
        self.energy = 0.0;
        self.changed = [0.0; 2];
        self.changed_long = 0.0;
        self.hum_blocks = 0;
        self.still = false;
        self.set_level(0.0);
    }

    fn set_level(&mut self, level: f32) {
        self.level = level;
        self.open_level = level * db_to_gain(NOISE_OPEN_DB);
        self.close_level = level * db_to_gain(NOISE_CLOSE_DB);
    }

    fn process(&mut self, heard: f32) {
        let len = self.past.len();
        for (changed, lag) in self.changed.iter_mut().zip(self.lags) {
            let at = if self.now >= lag { self.now - lag } else { self.now + len - lag };
            let change = heard - self.past[at];
            *changed += change * change;
        }
        let change = heard - self.past[self.now];
        self.changed_long += change * change;
        self.energy += heard * heard;
        self.past[self.now] = heard;
        self.now = if self.now + 1 == len { 0 } else { self.now + 1 };

        self.peak = self.peak.max(heard.abs());
        self.left -= 1;
        if self.left == 0 {
            self.end_block();
        }
    }

    fn end_block(&mut self) {
        let peak = std::mem::take(&mut self.peak);
        self.left = self.block_len;
        self.peaks[self.at] = peak;
        self.at = (self.at + 1) % NOISE_BLOCKS;

        let left = MAINS_LEFT * std::mem::take(&mut self.energy);
        let [at_50, at_60] = std::mem::take(&mut self.changed);
        let hum = std::mem::take(&mut self.changed_long) < left && at_50.min(at_60) < left;
        self.hum_blocks = if hum { (self.hum_blocks + 1).min(MAINS_BLOCKS) } else { 0 };

        // From the newest block back: as many as it takes for hum, or all of them
        let blocks = if self.hum_blocks == MAINS_BLOCKS { MAINS_BLOCKS } else { NOISE_BLOCKS };
        let (mut low, mut high) = (f32::MAX, 0.0f32);
        let mut halves = [0.0f32; 2];
        for back in 1..=blocks {
            let peak = self.peaks[(self.at + NOISE_BLOCKS - back) % NOISE_BLOCKS];
            low = low.min(peak);
            high = high.max(peak);
            halves[usize::from(back > blocks / 2)] += peak;
        }
        let [later, earlier] = halves;
        self.still = low > 0.0
            && high <= db_to_gain(NOISE_MAX_DB)
            && high <= low * db_to_gain(NOISE_SPREAD_DB)
            && earlier.max(later) <= earlier.min(later) * db_to_gain(NOISE_TREND_DB);
        if self.still {
            self.set_level(high);
        } else if peak < self.level * db_to_gain(-NOISE_GONE_DB) {
            self.set_level(0.0);
        }
    }
}

/// The hum of the mains as it is learned: its waveform over one period of the mains, however many
/// harmonics it has, kept in bins and nudged a little towards what comes in at each phase of it, so
/// that what is the same every period (the hum) stays and what is not averages out. There is one
/// for what the detector hears and one for the signal (they have different gains), on one clock:
/// the learned hum is taken out of what comes in, every harmonic of it. It learns only while
/// nothing is played, so a note is neither learned nor coloured, and what it learned fades out
/// again under long playing, before the mains has drifted off it. It follows a mains that is not
/// quite where the dial says by shortening or lengthening the period, and where the period is not a
/// whole number of samples the phase between two bins is interpolated
struct HumCanceller {
    // The waveforms, with room for the longest period of the mains the dial reaches
    detector: Vec<f32>,
    signal: Vec<f32>,
    // The period in samples, and where in it the next sample is
    period: f32,
    at: f32,
    // The periods learned since it started
    learned: f32,
    // Whether what comes in, the hum with it, stands still: nobody is playing
    noise: NoiseFloor,
    // How much of the learned hum is taken out: over 1.0 all of it. What it loses a sample while
    // not learning, and where it starts from
    trust: f32,
    trust_step: f32,
    // The period the dial asked for, and over the period so far: how much the hum's shape came in
    // off the learned one (error times the learned shape's slope) and the slope's size
    nominal: f32,
    drift: f32,
    slope: f32,
}

impl HumCanceller {
    // 1.0 is reached after `HUM_TRUST_S` and 0.0 after `HUM_FORGET_S`
    const TRUST: f32 = HUM_FORGET_S / (HUM_FORGET_S - HUM_TRUST_S);

    fn new() -> Self {
        Self {
            detector: Vec::new(),
            signal: Vec::new(),
            period: 0.0,
            at: 0.0,
            learned: 0.0,
            noise: NoiseFloor::new(),
            trust: 0.0,
            trust_step: 0.0,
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
        self.noise.set_sample_rate(sample_rate);
        self.trust_step = Self::TRUST / (HUM_FORGET_S * sample_rate);
    }

    /// Locks to a mains of `hz`, knowing nothing of its hum
    fn tune(&mut self, hz: f32, sample_rate: f32) {
        self.nominal = sample_rate / hz;
        self.reset();
    }

    /// Forgets the hum
    fn reset(&mut self) {
        self.noise.reset();
        self.period = self.nominal;
        self.forget();
    }

    /// Forgets the hum's shape, not its frequency
    fn forget(&mut self) {
        self.detector.fill(0.0);
        self.signal.fill(0.0);
        self.at = 0.0;
        self.learned = 0.0;
        self.trust = 0.0;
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
        self.noise.process(heard);
        let learning = self.noise.still && heard.abs() <= HUM_LEARN_UNDER * self.noise.level;
        if learning {
            if self.trust <= 0.0 {
                self.forget();
            }
            self.trust = Self::TRUST;
        } else if self.trust <= 0.0 {
            return (heard, signal);
        } else {
            self.trust -= self.trust_step;
        }

        let bins = (self.period.ceil() as usize).min(self.detector.len());
        let low = self.at as usize;
        let high = if low + 1 >= bins { 0 } else { low + 1 };
        let share = self.at - low as f32;
        let (own, next) = (1.0 - share, share);
        let est_heard = self.detector[low] * own + self.detector[high] * next;
        let est_signal = self.signal[low] * own + self.signal[high] * next;
        if learning {
            let left_heard = heard - est_heard;
            let left_signal = signal - est_signal;
            // How far the hum is off the learned one: it came in this far ahead (in samples) if
            // the error is that times the learned shape's slope
            let slope = self.detector[high] - self.detector[low];
            self.drift += left_heard * slope;
            self.slope += slope * slope;
            self.detector[low] += HUM_LEARN * own * left_heard;
            self.detector[high] += HUM_LEARN * next * left_heard;
            self.signal[low] += HUM_LEARN * own * left_signal;
            self.signal[high] += HUM_LEARN * next * left_signal;
        } else {
            self.drift = 0.0;
            self.slope = 0.0;
        }

        self.at += 1.0;
        if self.at >= self.period {
            self.at -= self.period;
            if learning {
                self.learned += 1.0;
            }
            // A shorter period than the one learned shows as the hum coming in ahead
            if self.learned > HUM_TRACK_AFTER && self.slope > 1e-18 {
                let ahead = (self.drift / self.slope).clamp(-2.0, 2.0);
                self.period = (self.period - HUM_TRACK * ahead).clamp(
                    self.nominal * (1.0 - HUM_TRACK_RANGE),
                    self.nominal * (1.0 + HUM_TRACK_RANGE),
                );
            }
            self.drift = 0.0;
            self.slope = 0.0;
        }
        let trust = self.trust.clamp(0.0, 1.0);
        (heard - trust * est_heard, signal - trust * est_signal)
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
    use crate::test_util::{palm_mutes, peak, pluck, set_rms_db, sine, to_db, Noise, Pluck};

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

    /// Hum over the threshold, a whole buzz of it, does not hold the gate open, with Hum or
    /// without: it closes before the note and after it, and opens on the note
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
        for dial in [0.0, hum_dial(50.0)] {
            let trace = play(dial);
            assert!(
                trace[at(0.7)..144_000].iter().all(|&gain| gain == 0.0),
                "closed before the note"
            );
            assert!(trace[144_000..148_000].contains(&1.0), "it opened on the note");
            assert_eq!(*trace.last().unwrap(), 0.0, "closed after it");
        }
    }

    /// Hum just over the closing level is known for hum a third of a second after a note; with
    /// Listen the detector never hears it, and the gate closes sooner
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
        let closed = |trace: &[f32]| trace.iter().position(|&gain| gain == 0.0).unwrap();
        let (_, without) = play(0.0);
        // With Listen near 300 Hz it closes after the note, and was closed before it
        let (before, after) = play(listen_dial(300.0));
        assert!(before.iter().all(|&gain| gain == 0.0));
        assert_eq!(*after.last().unwrap(), 0.0);
        assert!(closed(&after) < closed(&without), "{} {}", closed(&after), closed(&without));
    }

    /// A string at `level` that loses `db_per_s`
    fn string(freq: f32, level: f32, db_per_s: f32, seconds: f32) -> Vec<f32> {
        let len = (seconds * SAMPLE_RATE) as usize;
        let mut tone = mix(&[(freq, 0.7 * level), (2.0 * freq, 0.3 * level)], len);
        for (index, sample) in tone.iter_mut().enumerate() {
            *sample *= db_to_gain(-db_per_s * index as f32 / SAMPLE_RATE);
        }
        tone
    }

    fn add(to: &mut [f32], from: usize, what: &[f32]) {
        for (sum, sample) in to[from..].iter_mut().zip(what) {
            *sum += sample;
        }
    }

    fn at(seconds: f32) -> usize {
        (seconds * SAMPLE_RATE) as usize
    }

    /// The strings are stopped by the hand, and the open ones ring on for seconds, over the
    /// threshold: the gate closes on the stop and stays closed. A note that fades to the same level
    /// by itself is let through down to the threshold
    #[test]
    fn test_what_rings_on_after_a_stop_does_not_hold_the_gate_open() {
        for threshold_db in [-80.0, -63.0] {
            // A chord at -26 dBFS for a second, stopped in 50 ms, over open strings at -58 dBFS
            let mut input = string(196.0, db_to_gain(-26.0), 6.0, 1.0);
            let stopping = input.len();
            input.extend(
                string(196.0, db_to_gain(-32.0), 600.0, 0.05)
                    .iter()
                    .copied()
                    .chain(vec![0.0; at(3.0)]),
            );
            let ringing: Vec<f32> = [82.41, 146.8, 246.9]
                .map(|freq| string(freq, db_to_gain(-68.0), 2.0, 4.0))
                .iter()
                .fold(vec![0.0; at(4.0)], |mut sum, string| {
                    add(&mut sum, 0, string);
                    sum
                });
            add(&mut input, 0, &ringing);
            let trace = gain_trace(&mut new_gate(threshold_db, 90.0), &input);
            assert!(trace[at(0.01)..stopping].iter().all(|&gain| gain == 1.0));
            let after = &trace[stopping + at(0.4)..];
            assert!(after.iter().all(|&gain| gain == 0.0), "{threshold_db} dB: open after a stop");
        }

        // The same chord left to fade: open until it is under the threshold
        let input = string(196.0, db_to_gain(-26.0), 12.0, 4.0);
        let trace = gain_trace(&mut new_gate(-63.0, 90.0), &input);
        assert!(trace[at(0.01)..at(3.0)].iter().all(|&gain| gain == 1.0));
    }

    /// Once the strings are stopped there is no note left to hold on for: the gate starts to close
    /// `STOP_HOLD_MS` after the level is `STOP_HOLD_UNDER_DB` under the playing. A note that fades
    /// by itself is held on for `HOLD_MS` as before
    #[test]
    fn test_a_stop_is_not_held_on_for_as_long_as_a_note_that_fades() {
        // From the level at `close_db` until the gate moves, in ms
        let held_ms = |input: &[f32], close_db: f32| {
            let mut gate = new_gate(-63.0, 90.0);
            let mut under = None;
            for (index, &sample) in input.iter().enumerate() {
                let mut one = [1.0];
                gate.process(&[sample], &mut one);
                if index < at(0.1) || gate.level >= db_to_gain(close_db) {
                    under = None;
                } else if under.is_none() {
                    under = Some(index);
                }
                if index > at(0.1) && one[0] < 1.0 {
                    return (index - under.unwrap()) as f32 / SAMPLE_RATE * 1000.0;
                }
            }
            panic!("the gate never closed");
        };
        let mut stopped = string(82.41, db_to_gain(-20.0), 6.0, 0.5);
        stopped.extend(string(82.41, db_to_gain(-23.0), 300.0, 0.5));
        let held = held_ms(&stopped, to_db(peak(&stopped)) - STOP_HOLD_UNDER_DB - 1.5);
        assert!(held <= STOP_HOLD_MS + 0.1, "Held for {held} ms after a stop");

        let held = held_ms(&string(330.0, db_to_gain(-40.0), 30.0, 2.0), -63.0 - HYSTERESIS_DB);
        assert!((held - HOLD_MS).abs() < 1.0, "Held for {held} ms after a note that faded");
    }

    /// Fast palm mutes are stops too, but there is a next one to hold on for: the gate stays open
    /// through a bar of them at any loudness
    #[test]
    fn test_fast_palm_mutes_are_held_together_however_loud() {
        let mutes = palm_mutes(SAMPLE_RATE, 1.2);
        for peak_db in [-12.0, -16.0, -20.0, -24.0, -30.0] {
            let scale = db_to_gain(peak_db) / peak(&mutes);
            let input: Vec<f32> = mutes.iter().map(|&sample| sample * scale).collect();
            let trace = gain_trace(&mut new_gate(-63.0, 90.0), &input);
            assert!(trace[at(0.01)..].iter().all(|&gain| gain == 1.0), "{peak_db} dBFS: chopped");
        }
    }

    /// Behind an effect that lags, the signal has the gain the gate had then: it is brought to the
    /// one the gate has now, at any lag, block and rate, also where Floor keeps the gate from
    /// closing
    #[test]
    fn test_the_late_gate_brings_a_late_signal_to_the_gain_of_now() {
        for closed in [0.0f32, 0.1] {
            // Open, closing over 0.1 s, closed, then open again within a millisecond
            let gains: Vec<f32> = (0..at(0.4))
                .map(|index| {
                    let seconds = index as f32 / SAMPLE_RATE;
                    if seconds < 0.1 {
                        1.0
                    } else if seconds < 0.3 {
                        let gain = db_to_gain(-800.0 * (seconds - 0.1));
                        if gain < 1e-4 {
                            closed
                        } else {
                            gain.max(closed)
                        }
                    } else {
                        (closed + (seconds - 0.3) * 1000.0).min(1.0)
                    }
                })
                .collect();
            for (lag, factor) in [(0, 4), (511, 4), (2047, 4), (511, 1)] {
                let mut late = LateGate::new();
                late.set_sample_rate(SAMPLE_RATE);
                let mut heard: Vec<f32> = Vec::new();
                for (chunk, now) in gains.chunks(CHUNK).enumerate() {
                    late.push(now);
                    let mut block: Vec<f32> = (0..now.len() * factor)
                        .map(|index| {
                            let index = chunk * CHUNK + index / factor;
                            if index < lag {
                                1.0
                            } else {
                                gains[index - lag]
                            }
                        })
                        .collect();
                    late.process(lag, factor, &mut block);
                    heard.extend(block.iter().skip(factor - 1).step_by(factor));
                }
                for (index, (&heard, &now)) in heard.iter().zip(&gains).enumerate() {
                    let then = if index < lag { 1.0 } else { gains[index - lag] };
                    // Never louder than it came: a gate that opens is not opened again
                    let wanted = now.min(then);
                    assert!(
                        (heard - wanted).abs() < 1e-4,
                        "Lag {lag}, {factor}x, sample {index}: {heard}, not {wanted}"
                    );
                }
            }
        }
    }

    /// After a stop a note opens the gate as fast as before, also one 20 dB quieter than what was
    /// stopped, and rings out as long as it would have
    #[test]
    fn test_a_quiet_note_after_a_stop_opens_the_gate_and_rings_out() {
        let mut input = string(110.0, db_to_gain(-20.0), 6.0, 1.0);
        input.extend(vec![0.0; at(0.5)]);
        let from = input.len();
        input.extend(string(330.0, db_to_gain(-40.0), 12.0, 3.0));
        let trace = gain_trace(&mut new_gate(-63.0, 90.0), &input);
        assert_eq!(trace[from - 1], 0.0);
        let plain = gain_trace(&mut new_gate(-63.0, 90.0), &input[from..]);
        let opened = |trace: &[f32]| trace.iter().position(|&gain| gain == 1.0).unwrap();
        assert!(opened(&trace[from..]) <= opened(&plain) + at(0.001));
        let last = |trace: &[f32]| trace.iter().rposition(|&gain| gain == 1.0).unwrap();
        assert!(last(&trace[from..]) >= at(1.8), "closed after {}", last(&trace[from..]));
        assert_eq!(last(&trace[from..]), last(&plain));
    }

    /// Palm mutes, and notes picked quietly and evenly for seconds, are playing, not noise,
    /// whatever the string: the A strings are what repeats most like the mains does
    #[test]
    fn test_quiet_even_picking_is_not_taken_for_noise() {
        for freq in [82.41, 98.0, 110.0, 146.83, 196.0, 220.0, 246.94, 329.63, 440.0] {
            let mut input = vec![0.0; at(6.0)];
            let mut pick = 0.0;
            while pick < 5.8 {
                let from = at(pick);
                input[from..].fill(0.0);
                add(&mut input, from, &string(freq, db_to_gain(-44.0), 30.0, 0.25));
                pick += 0.25;
            }
            let trace = gain_trace(&mut new_gate(-60.0, 90.0), &input);
            let open = &trace[at(0.05)..at(5.7)];
            assert!(open.iter().all(|&gain| gain == 1.0), "{freq} Hz closes the gate");
            // One of them left to ring
            let one = string(freq, db_to_gain(-44.0), 4.0, 3.0);
            let trace = gain_trace(&mut new_gate(-60.0, 90.0), &one);
            assert!(trace[at(0.01)..at(2.9)].iter().all(|&gain| gain == 1.0), "{freq} Hz, held");
        }
    }

    /// Hiss over the threshold shuts the gate once it has stood still for two seconds, and hum far
    /// sooner, at either mains; a note over them opens it, and it closes soon after the note
    #[test]
    fn test_the_guitars_own_noise_shuts_the_gate_wherever_the_threshold_is() {
        let len = at(8.0);
        for (name, noise, known) in [
            ("hiss", hiss(-72.0, len), 3.5),
            ("50 Hz", buzz(50.0, 40, 0.002, len), 0.6),
            ("60 Hz", buzz(60.0, 40, 0.002, len), 0.6),
            (
                "hum and hiss",
                {
                    let mut both = buzz(50.02, 40, 0.002, len);
                    add(&mut both, 0, &hiss(-76.0, len));
                    both
                },
                0.6,
            ),
        ] {
            let mut input = noise;
            add(&mut input, at(5.0), &string(196.0, 0.05, 40.0, 1.5));
            let trace = gain_trace(&mut new_gate(-80.0, 90.0), &input);
            assert!(trace[at(known)..at(5.0)].iter().all(|&gain| gain == 0.0), "{name} before");
            assert_eq!(trace[at(5.01)], 1.0, "{name}: the note opens it");
            assert_eq!(trace[at(5.3)], 1.0, "{name}: the note is held");
            assert!(trace[at(6.7)..].iter().all(|&gain| gain == 0.0), "{name} after");
        }
    }

    /// Hum does not learn strings that ring on in a pause, which it then would put into the playing
    #[test]
    fn test_hum_does_not_learn_strings_that_ring_on() {
        let input: Vec<f32> = [(82.41, -60.0), (110.0, -62.0), (246.94, -64.0)]
            .map(|(freq, level)| string(freq, db_to_gain(level), 3.0, 4.0))
            .iter()
            .fold(vec![0.0; at(4.0)], |mut sum, string| {
                add(&mut sum, 0, string);
                sum
            });
        let mut gate = new_gate(-100.0, 100.0);
        gate.set_more(hum_dial(50.0), 0.0, 0.0);
        let out = run(&mut gate, &input);
        assert_eq!(out[480..], input[480..]);
    }

    /// Under long playing the mains drifts off what Hum learned: it lets go of it, and never puts
    /// in more than there was
    #[test]
    fn test_hum_never_adds_noise_under_long_playing() {
        let len = at(14.0);
        // A second of 50 Hz, then 50.06 Hz under a note for 10 s, then a pause
        let mut phase = 0.0f64;
        let hum: Vec<f32> = (0..len)
            .map(|index| {
                phase += if index < at(1.0) { 50.0 } else { 50.06 } / SAMPLE_RATE as f64;
                (1..=30)
                    .map(|n| 0.002 / n as f64 * (std::f64::consts::TAU * n as f64 * phase).sin())
                    .sum::<f64>() as f32
            })
            .collect();
        let note = string(330.0, 0.1, 1.0, 10.0);
        let mut input = hum.clone();
        add(&mut input, at(1.0), &note);
        let mut gate = new_gate(-100.0, 100.0);
        gate.set_more(hum_dial(50.0), 0.0, 0.0);
        let mut left = run(&mut gate, &input);
        let inverse: Vec<f32> = note.iter().map(|sample| -sample).collect();
        add(&mut left, at(1.0), &inverse);
        let against =
            |from: f32, to: f32| rms_db(&left[at(from)..at(to)]) - rms_db(&hum[at(from)..at(to)]);
        assert!(against(1.01, 1.1) < -10.0, "{} dB just after it is learned", against(1.01, 1.1));
        for second in 1..11 {
            let more = against(second as f32 + 0.01, second as f32 + 1.0);
            assert!(more < 1.0, "{more} dB in second {second}");
        }
        assert!(against(4.1, 11.0).abs() < 0.01, "it is let go of");
        assert!(against(12.5, 14.0) < -30.0, "learned anew: {} dB", against(12.5, 14.0));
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

    /// The bench's gate (`amp_bench --gate-thresh-db`) is the chain's: it takes the hiss between
    /// notes out of what the amp plays, and its gain trace is the gain the gate has on those
    /// samples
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
