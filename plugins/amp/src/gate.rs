use crate::dsp::filters::{Biquad, BiquadCoeffs, GlidingBiquad, ANTI_DENORMAL};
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

// Hum: where the notch's fundamental is, from the dial's lowest to its highest, in Hz. The
// mains are 50 Hz or 60 Hz; near either the dial snaps to it, so it can be hit by hand
const HUM_HZ: [f32; 2] = [45.0, 65.0];
const HUM_SNAP_HZ: f32 = 1.5;
const MAINS_HZ: [f32; 2] = [50.0, 60.0];
// A notch for the mains and each of its next 11 multiples, up to about 600 Hz: the buzz of a
// single coil is the mains and a long row of harmonics, not only the first few
const HUM_NOTCHES: usize = 12;
// Every notch is this wide in Hz (-3 dB), so the higher ones do not eat into the notes: 4 Hz is
// narrow enough to leave the open low E (82 Hz), the A (110 Hz) and everything between the
// multiples alone, the open G (98 Hz) dips about 3 dB, and wide enough that the grid
// drifting a little still lands in it (0.2 Hz off at 100 Hz is 20 dB down)
const HUM_BANDWIDTH_HZ: f32 = 4.0;
// ...and never wider than this Q allows, so the first notches are not wider than the others
const HUM_Q_MIN: f32 = 12.0;
// The notches go in and out by a crossfade this long, so switching them does not click
const HUM_FADE_MS: f32 = 20.0;
// ...and a notch that is moved glides this long
const HUM_GLIDE_MS: f32 = 20.0;

// Listen: the corner in Hz of the high-pass the detector hears the guitar through, from the
// dial's lowest to its highest, on a log scale. 12 dB an octave
const LISTEN_HZ: [f32; 2] = [100.0, 1000.0];
const LISTEN_Q: f32 = 0.707;

// Floor: how far down the gate closes, from the dial's lowest to its highest. At 0.0 it closes
// all the way
const FLOOR_DB_RANGE: [f32; 2] = [60.0, 6.0];

/// Where Hum (0.0 to 1.0) puts the notch's fundamental, in Hz: None while it is Off. Within
/// `HUM_SNAP_HZ` of 50 Hz or 60 Hz it is exactly that
pub fn hum_hz(dial: f32) -> Option<f32> {
    let dial = dial.clamp(0.0, 1.0);
    if dial < MORE_OFF {
        return None;
    }
    let hz = HUM_HZ[0] * (HUM_HZ[1] / HUM_HZ[0]).powf(dial);
    Some(MAINS_HZ.into_iter().find(|mains| (hz - mains).abs() <= HUM_SNAP_HZ).unwrap_or(hz))
}

/// The dial position (0.0 to 1.0) of a fundamental in Hz: the inverse of `hum_hz`
pub fn hum_dial(hz: f32) -> f32 {
    ((hz / HUM_HZ[0]).ln() / (HUM_HZ[1] / HUM_HZ[0]).ln()).clamp(MORE_OFF, 1.0)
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

    // Hum: the notches, the mix of the notched signal (0.0 to 1.0), what it moves by a sample,
    // and what the dial last asked for (0.0 for Off)
    notches: [GlidingBiquad; HUM_NOTCHES],
    hum_hz: f32,
    hum_wanted: bool,
    hum_mix: f32,
    hum_step: f32,
    hum_glide: u32,

    // Peak level of the detector signal
    level: f32,
    level_release: f32,
    open: bool,
    hold: u32,
    gain: f32,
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
            notches: [GlidingBiquad::new(); HUM_NOTCHES],
            hum_hz: 0.0,
            hum_wanted: false,
            hum_mix: 0.0,
            hum_step: 1.0,
            hum_glide: 0,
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
        self.hum_glide = (HUM_GLIDE_MS * 0.001 * sample_rate).round() as u32;
        // Both filters are designed for the rate again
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
        for notch in &mut self.notches {
            notch.reset();
        }
        self.hum_mix = 0.0;
    }

    /// The More side: the three dials, each 0.0 to 1.0 and Off (Full for Floor) at 0.0.
    /// Hum puts notches on the mains and its harmonics in the signal; Listen takes the low end
    /// out of what the detector hears, so hum does not hold the gate open; Floor lets the gate
    /// close only so far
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

        // The notches: a new frequency glides there, unless they were out of the signal
        let hz = hum_hz(hum);
        self.hum_wanted = hz.is_some();
        if let Some(hz) = hz {
            if hz != self.hum_hz {
                let steps =
                    if self.hum_mix > 0.0 && self.hum_hz != 0.0 { self.hum_glide } else { 0 };
                for (index, notch) in self.notches.iter_mut().enumerate() {
                    if steps == 0 {
                        notch.reset();
                    }
                    let at = hz * (index + 1) as f32;
                    // A harmonic too near the top of the band is left out
                    let coeffs = if at < self.sample_rate * 0.4 {
                        BiquadCoeffs::notch(
                            at,
                            (at / HUM_BANDWIDTH_HZ).max(HUM_Q_MIN),
                            self.sample_rate,
                        )
                    } else {
                        BiquadCoeffs::IDENTITY
                    };
                    notch.set(coeffs, steps);
                }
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
        // The notches are in the signal while the gate is on and Hum is not Off, and for as
        // long as their crossfade takes to go out
        let hum_target = if self.on && self.hum_wanted { 1.0 } else { 0.0 };
        if self.hum_mix == 0.0 && hum_target > 0.0 {
            // Coming in: from rest, not from what the notches held when they went out
            for notch in &mut self.notches {
                notch.reset();
            }
        }
        for (&heard, sample) in detector.iter().zip(signal.iter_mut()) {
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
                let mut notched = *sample as f64;
                for notch in &mut self.notches {
                    notched = notch.process(notched);
                }
                if self.hum_mix < hum_target {
                    self.hum_mix = (self.hum_mix + self.hum_step).min(hum_target);
                } else if self.hum_mix > hum_target {
                    self.hum_mix = (self.hum_mix - self.hum_step).max(hum_target);
                }
                *sample += self.hum_mix * (notched as f32 - *sample);
            }
            *sample *= self.gain;
        }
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
    use crate::test_util::{level_at, peak, pluck, set_rms_db, sine, Noise, Pluck};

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
    fn test_the_more_dials_are_off_at_zero_and_snap_to_the_mains() {
        assert_eq!((hum_hz(0.0), listen_hz(0.0), floor_db(0.0)), (None, None, None));
        assert_eq!((hum_hz(0.009), listen_hz(0.009), floor_db(0.009)), (None, None, None));
        assert!(hum_hz(0.01).unwrap() >= 45.0 && hum_hz(1.0).unwrap() <= 65.0);
        for mains in MAINS_HZ {
            // The dial's own position for a mains frequency, and a bit either side of it
            let at = hum_dial(mains);
            assert_eq!(hum_hz(at), Some(mains));
            assert_eq!(hum_hz(at + 0.02), Some(mains));
            assert_eq!(hum_hz(at - 0.02), Some(mains));
        }
        // Between the two it is a plain frequency, rising with the dial
        let (a, b) = (hum_hz(0.5).unwrap(), hum_hz(0.6).unwrap());
        assert!(a > 52.0 && b > a && b < 58.0, "{a} {b}");
        assert_eq!(listen_hz(1.0), Some(LISTEN_HZ[1]));
        assert!((floor_db(0.01).unwrap() - 59.5).abs() < 0.1);
        assert!((floor_db(1.0).unwrap() - 6.0).abs() < 1e-4);
    }

    /// Hum takes the mains and eleven harmonics out of the signal, a whole buzz, and leaves the notes
    #[test]
    fn test_hum_takes_the_mains_and_its_harmonics_out_and_leaves_the_notes() {
        for mains in MAINS_HZ {
            let mut gate = new_gate(-80.0, 100.0);
            gate.set_more(hum_dial(mains), 0.0, 0.0);
            let note = (329.63, 0.1);
            let hum: Vec<(f32, f32)> =
                (1..=HUM_NOTCHES).map(|n| (mains * n as f32, 0.02)).collect();
            let mut parts = hum.clone();
            parts.push(note);
            let out = run(&mut gate, &mix(&parts, 48_000));
            let tail = &out[24_000..];
            for &(freq, level) in &hum {
                let left = level_at(tail, SAMPLE_RATE, freq);
                assert!(left < level * 0.03, "{freq} Hz: {left} of {level}");
            }
            let kept = level_at(tail, SAMPLE_RATE, note.0);
            assert!((kept / note.1 - 1.0).abs() < 0.02, "the note went from {} to {kept}", note.1);
        }
    }

    /// The notches stand where the dial says, not on both mains, and the low strings are left
    /// alone: the open G (98 Hz), 2 Hz under the 100 Hz notch, is the one that dips
    #[test]
    fn test_hum_set_for_50_hz_leaves_60_hz_and_the_low_strings_alone() {
        let mut gate = new_gate(-80.0, 100.0);
        gate.set_more(hum_dial(50.0), 0.0, 0.0);
        let out =
            run(&mut gate, &mix(&[(60.0, 0.1), (82.41, 0.1), (110.0, 0.1), (98.0, 0.1)], 48_000));
        for freq in [60.0, 82.41, 110.0] {
            let kept = level_at(&out[24_000..], SAMPLE_RATE, freq);
            assert!(kept > 0.1 * 0.95, "{freq} Hz fell to {kept}");
        }
        let g = level_at(&out[24_000..], SAMPLE_RATE, 98.0);
        assert!(g > 0.1 * 0.6, "the G fell to {g}");
    }

    #[test]
    fn test_hum_comes_in_and_goes_out_without_a_click() {
        let mut gate = new_gate(-80.0, 100.0);
        let tone = mix(&[(329.63, 0.3), (50.0, 0.05)], 96_000);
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
}
