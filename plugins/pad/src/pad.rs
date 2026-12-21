use std::f32::consts::PI;

use suite_common::dsp::{advance, note_hz, sine, Hall, HallShape, Noise, Svf};

pub const VOLUME_MIN_DB: f32 = -40.0;
pub const VOLUME_MAX_DB: f32 = 12.0;
pub const VOLUME_DEFAULT_DB: f32 = -6.0;
pub const ATTACK_MIN_S: f32 = 0.01;
pub const ATTACK_MAX_S: f32 = 6.0;
pub const RELEASE_MIN_S: f32 = 0.05;
pub const RELEASE_MAX_S: f32 = 10.0;
pub const CUTOFF_MIN_HZ: f32 = 150.0;
pub const CUTOFF_MAX_HZ: f32 = 8000.0;
pub const DETUNE_MAX_CENTS: f32 = 30.0;
pub const REVERB_DECAY_MIN_S: f32 = 1.0;
pub const REVERB_DECAY_MAX_S: f32 = 20.0;
pub const SHIMMER_MAX: f32 = 0.6;
/// What the mod wheel adds at its top: octaves of cutoff, and shimmer level
pub const WHEEL_OCTAVES: f32 = 2.0;
pub const WHEEL_SHIMMER: f32 = 0.3;
/// How far the pitch-bend wheel goes at its end, in semitones
pub const BEND_MIN: i32 = 1;
pub const BEND_MAX: i32 = 12;
pub const BEND_DEFAULT: f32 = 2.0;

/// Everything the pedal sets except Volume, as the plugin reads it once per block
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PadSettings {
    /// Time to swell to full level
    pub attack_s: f32,
    /// Time to fall by 40 dB once a key is let go
    pub release_s: f32,
    /// Where the filter of a middle C stands once the note has swelled
    pub cutoff_hz: f32,
    /// How far the outer two saws are from the middle one
    pub detune_cents: f32,
    /// 0.0-1.0: noise in each voice
    pub breath: f32,
    /// 0.0-1.0: how far the filters wander
    pub motion: f32,
    /// 0.0-1.0: level of the pad itself
    pub dry: f32,
    pub chorus_on: bool,
    pub chorus: f32,
    pub reverb: f32,
    /// Time for the tail to fall by 60 dB
    pub reverb_decay_s: f32,
    pub shimmer_on: bool,
    /// 0.0-0.6: how much of the tail comes back an octave up
    pub shimmer: f32,
    /// Semitones the pitch-bend wheel goes at its end, up and down. A setting of the player's
    /// keyboard, not of a sound
    pub bend: f32,
}

impl Default for PadSettings {
    fn default() -> Self {
        Self {
            attack_s: 1.5,
            release_s: 3.5,
            cutoff_hz: 1600.0,
            detune_cents: 9.0,
            breath: 0.18,
            motion: 0.35,
            dry: 0.45,
            chorus_on: true,
            chorus: 0.6,
            reverb: 0.6,
            reverb_decay_s: 7.0,
            shimmer_on: true,
            shimmer: 0.3,
            bend: BEND_DEFAULT,
        }
    }
}

const VOICES: usize = 12;
// A voice under this is finished and can be given away
const ENV_FLOOR: f32 = 0.00001;
const ENV_FREE: f32 = 0.0001;
// The filters are set this often, counted across the host's blocks
const CONTROL_SAMPLES: u32 = 32;
// How quickly a switch is followed
const SWITCH_MS: f32 = 20.0;
// Time constant of the mod wheel's smoothing
const WHEEL_SMOOTHING_MS: f32 = 30.0;
// Time constant of the pitch-bend's smoothing, so that a wheel sending coarse steps does not
// make steps in pitch
const BEND_SMOOTHING_S: f32 = 0.005;
// Damping of the voice filters (1 / Q)
const FILTER_K: f32 = 1.25;

#[derive(Clone, Copy, Default)]
struct Voice {
    note: Option<u8>,
    held: bool,
    // Let go by its key but kept sounding by the sustain pedal (`held` stays up with it)
    pedal: bool,
    env: f32,
    freq_hz: f32,
    velocity: f32,
    // Three saws and a slow wobble of its own
    phases: [f32; 3],
    wobble: f32,
    // Filter coefficients, and its state for left and right
    a: [f32; 3],
    left: [f32; 2],
    right: [f32; 2],
}

/// The step that takes the corner off a saw at its jump (PolyBLEP)
fn blep(phase: f32, step: f32) -> f32 {
    if phase < step {
        let t = phase / step;
        t + t - t * t - 1.0
    } else if phase > 1.0 - step {
        let t = (phase - 1.0) / step;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

fn saw(phase: &mut f32, step: f32) -> f32 {
    advance(phase, step);
    2.0 * *phase - 1.0 - blep(*phase, step)
}

/// A slow ambient pad: twelve voices of three detuned saws and breath through filters that
/// open as the note swells, a chorus, and a large hall whose tail feeds back an octave up.
pub struct ShimmerPad {
    sample_rate: f32,
    settings: PadSettings,
    noise: Noise,
    voices: [Voice; VOICES],
    control: u32,
    attack: f32,
    release: f32,
    detune: f32,
    // One slow wobble for every filter
    drift: f32,

    chorus_left: Vec<f32>,
    chorus_right: Vec<f32>,
    chorus_mask: usize,
    chorus_write: usize,
    chorus_phases: [f32; 2],

    hall: Hall,

    // The tail, read back at twice the speed through two windows that take turns
    shimmer_line: Vec<f32>,
    shimmer_mask: usize,
    shimmer_write: usize,
    shimmer_window: usize,
    shimmer_delay: usize,
    shimmer_hp: Svf,
    shimmer_lp: Svf,
    shimmer_feedback: f32,

    // Where the switches are, as gains that fade
    chorus_gain: f32,
    shimmer_gain: f32,
    switch_step: f32,
    out_hps: [Svf; 2],

    // The mod wheel, 0.0-1.0, as it was set and as it is followed, a step every control tick
    wheel_target: f32,
    wheel: f32,
    wheel_follow: f32,
    // The pitch-bend wheel, -1.0 to 1.0, and the bend it makes in semitones, smoothed a sample at
    // a time, with the ratio every saw's step is multiplied by
    bend_wheel: f32,
    bend_st: f32,
    bend_ratio: f32,
    bend_smoothing: f32,
    // The sustain pedal (or the Hold switch): down keeps every key that is let go
    sustain: bool,
}

impl ShimmerPad {
    pub fn new() -> Self {
        let mut pad = Self {
            sample_rate: 44100.0,
            settings: PadSettings::default(),
            noise: Noise::new(1),
            voices: [Voice::default(); VOICES],
            control: 0,
            attack: 1.0,
            release: 0.0,
            detune: 1.0,
            drift: 0.0,
            chorus_left: Vec::new(),
            chorus_right: Vec::new(),
            chorus_mask: 0,
            chorus_write: 0,
            chorus_phases: [0.0, 0.37],
            hall: Hall::new(HallShape {
                lines: [2171.0, 2539.0, 2927.0, 3331.0, 3719.0, 4177.0, 4621.0, 5059.0],
                sweep: 7.0,
                sweep_hz: 0.12,
                damp_hz: 5200.0,
            }),
            shimmer_line: Vec::new(),
            shimmer_mask: 0,
            shimmer_write: 0,
            shimmer_window: 2,
            shimmer_delay: 0,
            shimmer_hp: Svf::new(),
            shimmer_lp: Svf::new(),
            shimmer_feedback: 0.0,
            chorus_gain: 1.0,
            shimmer_gain: 1.0,
            switch_step: 1.0,
            out_hps: [Svf::new(), Svf::new()],
            wheel_target: 0.0,
            wheel: 0.0,
            wheel_follow: 1.0,
            bend_wheel: 0.0,
            bend_st: 0.0,
            bend_ratio: 1.0,
            bend_smoothing: 1.0,
            sustain: false,
        };
        pad.set_sample_rate(44100.0);
        pad
    }

    /// Allocates the delay lines. Not for the audio thread.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;

        // The chorus reaches back 17.5 ms at most
        let size = ((0.02 * sample_rate) as usize + 4).next_power_of_two();
        self.chorus_left = vec![0.0; size];
        self.chorus_right = vec![0.0; size];
        self.chorus_mask = size - 1;
        self.chorus_write = 0;

        self.shimmer_window = 2 * ((0.09 * sample_rate) as usize / 2);
        let size = (self.shimmer_window + 4).next_power_of_two();
        self.shimmer_line = vec![0.0; size];
        self.shimmer_mask = size - 1;
        self.shimmer_write = 0;
        self.shimmer_delay = 0;
        self.shimmer_hp.set(450.0, 0.7, sample_rate);
        self.shimmer_lp.set(6500.0, 0.7, sample_rate);

        self.hall.set_sample_rate(sample_rate);
        self.switch_step = 1.0 / (SWITCH_MS * 0.001 * sample_rate);
        self.wheel_follow =
            1.0 - (-(CONTROL_SAMPLES as f32) / (WHEEL_SMOOTHING_MS * 0.001 * sample_rate)).exp();
        self.bend_smoothing = 1.0 - (-1.0 / (BEND_SMOOTHING_S * sample_rate)).exp();
        for filter in &mut self.out_hps {
            filter.set(35.0, 0.7, sample_rate);
        }
        self.apply_settings();
        self.reset();
    }

    /// Silence at once: voices, chorus, hall and shimmer. Allocates nothing. The mod wheel and the
    /// sustain pedal stay where they are: they are where a hand and a foot are, not sound
    pub fn reset(&mut self) {
        self.voices = [Voice::default(); VOICES];
        self.control = 0;
        self.chorus_left.fill(0.0);
        self.chorus_right.fill(0.0);
        self.shimmer_line.fill(0.0);
        self.shimmer_feedback = 0.0;
        self.hall.reset();
        for filter in
            [&mut self.shimmer_hp, &mut self.shimmer_lp].into_iter().chain(&mut self.out_hps)
        {
            filter.reset();
        }
        self.chorus_gain = if self.settings.chorus_on { 1.0 } else { 0.0 };
        self.shimmer_gain = if self.settings.shimmer_on { 1.0 } else { 0.0 };
    }

    /// The mod wheel, 0.0-1.0: opens the filter and lifts the shimmer, followed over about 30 ms
    pub fn set_wheel(&mut self, value: f32) {
        self.wheel_target = value.clamp(0.0, 1.0);
    }

    /// Where the pitch-bend wheel is: -1.0 all the way down, 0.0 at centre, 1.0 all the way up.
    /// Every voice bends by `wheel * bend` semitones, followed over about 5 ms
    pub fn set_bend_wheel(&mut self, wheel: f32) {
        self.bend_wheel = wheel.clamp(-1.0, 1.0);
    }

    /// One sample of the bend's smoothing, towards where the wheel is
    fn smooth_bend(&mut self) {
        let target = self.bend_wheel * self.settings.bend;
        if self.bend_st == target {
            return;
        }
        let moved = self.bend_st + (target - self.bend_st) * self.bend_smoothing;
        // There, rather than ever nearer (and not stuck a step short, where a step is smaller than
        // a float's own: a bend of 12 st at a high rate): at centre the saws are exactly as unbent
        self.bend_st =
            if moved == self.bend_st || (moved - target).abs() < 1e-5 { target } else { moved };
        self.bend_ratio = if self.bend_st == 0.0 { 1.0 } else { (self.bend_st / 12.0).exp2() };
    }

    /// Once per block
    pub fn set(&mut self, settings: &PadSettings) {
        if *settings != self.settings {
            self.settings = *settings;
            self.apply_settings();
        }
    }

    fn apply_settings(&mut self) {
        let rate = self.sample_rate;
        let settings = &self.settings;
        // The swell is there after three of its time constants, the release 40 dB down after 4.6
        self.attack = 1.0 - (-1.0 / (settings.attack_s.max(ATTACK_MIN_S) / 3.0 * rate)).exp();
        self.release = (-1.0 / (settings.release_s.max(RELEASE_MIN_S) / 4.6 * rate)).exp();
        self.detune = 2.0f32.powf(settings.detune_cents / 1200.0);
        self.hall.set_decay(settings.reverb_decay_s);
    }

    /// Velocity is 0.0-1.0
    pub fn note_on(&mut self, note: u8, velocity: f32) {
        if velocity <= 0.0 {
            return self.note_off(note);
        }
        let voices = &self.voices;
        let sounding = |voice: &Voice| voice.held || voice.env > ENV_FREE;
        // The voice that already has the note; else a free one; else the quietest that is
        // let go; else the quietest of all
        let quietest = |candidates: &dyn Fn(&Voice) -> bool| {
            (0..VOICES)
                .filter(|&index| candidates(&voices[index]))
                .min_by(|&a, &b| voices[a].env.total_cmp(&voices[b].env))
        };
        let index = (0..VOICES)
            .rev()
            .find(|&index| voices[index].note == Some(note) && sounding(&voices[index]))
            .or_else(|| (0..VOICES).find(|&index| !sounding(&voices[index])))
            .or_else(|| quietest(&|voice| !voice.held))
            .or_else(|| quietest(&|_| true))
            .unwrap_or(0);

        let voice = &mut self.voices[index];
        if voice.env < ENV_FREE {
            // A voice that starts from silence starts somewhere of its own
            voice.phases = std::array::from_fn(|_| self.noise.next_unipolar());
            voice.wobble = self.noise.next_unipolar();
            voice.left = [0.0; 2];
            voice.right = [0.0; 2];
            voice.a = [0.0; 3];
        }
        voice.note = Some(note);
        voice.held = true;
        voice.pedal = false;
        voice.velocity = 0.4 + 0.6 * velocity.min(1.0);
        voice.freq_hz = note_hz(note as f32);
    }

    pub fn note_off(&mut self, note: u8) {
        for voice in &mut self.voices {
            if voice.note == Some(note) {
                if self.sustain {
                    // The pedal keeps it: it goes on sounding at full
                    voice.pedal = voice.held;
                } else {
                    voice.held = false;
                }
            }
        }
    }

    /// The sustain pedal, or the Hold switch, down (`true`) or up. A key let go while it is down
    /// stays sounding; when it comes up, those keys are let go, and keys still held by a finger
    /// stay held
    pub fn set_sustain(&mut self, down: bool) {
        if down == self.sustain {
            return;
        }
        self.sustain = down;
        if !down {
            for voice in &mut self.voices {
                if voice.pedal {
                    voice.held = false;
                    voice.pedal = false;
                }
            }
        }
    }

    /// Lets go of every note, pedal or not
    pub fn release(&mut self) {
        for voice in &mut self.voices {
            voice.held = false;
            voice.pedal = false;
        }
    }

    /// Where every voice's filter stands, a few hundred times a second
    fn set_filters(&mut self) {
        let rate = self.sample_rate;
        let settings = &self.settings;
        let elapsed = CONTROL_SAMPLES as f32 / rate;
        advance(&mut self.drift, 0.06 * elapsed);
        let drift = sine(self.drift);

        let gap = self.wheel_target - self.wheel;
        self.wheel =
            if gap.abs() < 1e-5 { self.wheel_target } else { self.wheel + gap * self.wheel_follow };
        // 1.0 at 0, so a wheel at rest leaves the cutoff as it was
        let wheel_open = 2.0f32.powf(WHEEL_OCTAVES * self.wheel);

        for (index, voice) in self.voices.iter_mut().enumerate() {
            if !voice.held && voice.env <= ENV_FLOOR {
                continue;
            }
            advance(&mut voice.wobble, 0.13 * (1.0 + 0.4 * index as f32 / VOICES as f32) * elapsed);
            // Higher notes, harder notes and notes that have swelled are more open
            let cutoff_hz = settings.cutoff_hz
                * wheel_open
                * (voice.freq_hz / 261.6).powf(0.3)
                * (0.65 + 0.35 * voice.velocity)
                * (0.45 + 0.55 * voice.env)
                * (1.0 + settings.motion * (0.4 * drift + 0.3 * sine(voice.wobble)));
            let g = (PI * cutoff_hz.clamp(60.0, rate * 0.4) / rate).tan();
            let a1 = 1.0 / (1.0 + g * (g + FILTER_K));
            voice.a = [a1, g * a1, g * g * a1];
        }
    }

    /// One stereo frame, before Volume
    pub fn process(&mut self) -> (f32, f32) {
        if self.control == 0 {
            self.set_filters();
        }
        self.control = (self.control + 1) % CONTROL_SAMPLES;

        self.smooth_bend();
        let bend = self.bend_ratio;

        let rate = self.sample_rate;
        let settings = self.settings;

        let mut left = 0.0;
        let mut right = 0.0;
        for voice in &mut self.voices {
            if !voice.held && voice.env <= ENV_FLOOR {
                continue;
            }
            voice.env = if voice.held {
                voice.env + (1.0 - voice.env) * self.attack
            } else {
                voice.env * self.release
            };

            // The wobble also bends the pitch a little
            // The bend moves the three saws together; the filter's key tracking stays at the
            // note played (`freq_hz`)
            let step = voice.freq_hz * (1.0 + 0.0012 * sine(voice.wobble)) / rate * bend;
            let low = saw(&mut voice.phases[0], step / self.detune);
            let middle = saw(&mut voice.phases[1], step);
            let high = saw(&mut voice.phases[2], step * self.detune);
            let breath = self.noise.next() * settings.breath * 1.5;
            let level = voice.env * voice.velocity;
            // The low saw leans left and the high one right
            let inputs = [
                (low * 0.8 + middle * 0.5 + high * 0.25 + breath) * level,
                (high * 0.8 + middle * 0.5 + low * 0.25 + breath) * level,
            ];

            let [a1, a2, a3] = voice.a;
            for (input, state, output) in
                [(inputs[0], &mut voice.left, &mut left), (inputs[1], &mut voice.right, &mut right)]
            {
                let v3 = input - state[1];
                let v1 = a1 * state[0] + a2 * v3;
                let v2 = state[1] + a2 * state[0] + a3 * v3;
                state[0] = 2.0 * v1 - state[0];
                state[1] = 2.0 * v2 - state[1];
                *output += v2;
            }
        }
        left *= 0.2;
        right *= 0.2;

        let target = if settings.chorus_on { 1.0 } else { 0.0 };
        self.chorus_gain += (target - self.chorus_gain).clamp(-self.switch_step, self.switch_step);
        let target = if settings.shimmer_on { 1.0 } else { 0.0 };
        self.shimmer_gain +=
            (target - self.shimmer_gain).clamp(-self.switch_step, self.switch_step);

        // Chorus: each side hears the other, delayed by a time that slowly sways
        self.chorus_write = (self.chorus_write + 1) & self.chorus_mask;
        self.chorus_left[self.chorus_write] = left;
        self.chorus_right[self.chorus_write] = right;
        advance(&mut self.chorus_phases[0], 0.21 / rate);
        advance(&mut self.chorus_phases[1], 0.29 / rate);
        let tap = |line: &[f32], delay_s: f32, phase: f32| {
            let delay = (delay_s + 0.0035 * sine(phase)) * rate;
            let whole = delay.ceil();
            let fraction = whole - delay;
            let position = self.chorus_write + line.len() - whole as usize;
            line[position & self.chorus_mask] * (1.0 - fraction)
                + line[(position + 1) & self.chorus_mask] * fraction
        };
        let swayed_left = tap(&self.chorus_left, 0.011, self.chorus_phases[0]);
        let swayed_right = tap(&self.chorus_right, 0.014, self.chorus_phases[1]);
        let chorus = settings.chorus * self.chorus_gain;
        let pad_left = left * (1.0 - 0.4 * chorus) + swayed_right * chorus * 0.8;
        let pad_right = right * (1.0 - 0.4 * chorus) + swayed_left * chorus * 0.8;

        let (hall_left, hall_right) =
            self.hall.process((pad_left + pad_right) * 0.35 + self.shimmer_feedback);

        // Shimmer: the delay shrinks by a sample each sample, which reads the tail an octave
        // up; a second reader half a window away covers the first one's jump back
        self.shimmer_write = (self.shimmer_write + 1) & self.shimmer_mask;
        self.shimmer_line[self.shimmer_write] = (hall_left + hall_right) * 0.5;
        let window = self.shimmer_window;
        self.shimmer_delay =
            if self.shimmer_delay == 0 { window - 1 } else { self.shimmer_delay - 1 };
        let other_delay = (self.shimmer_delay + window / 2) % window;
        let read = |delay: usize| {
            let fade = (PI * delay as f32 / window as f32).sin();
            self.shimmer_line
                [(self.shimmer_write + self.shimmer_line.len() - delay) & self.shimmer_mask]
                * fade
                * fade
        };
        let octave_up = read(self.shimmer_delay) + read(other_delay);
        let octave_up = self.shimmer_lp.process(self.shimmer_hp.process(octave_up).high).low;
        // The wheel lifts the level, up to the knob's own top; the switch stays the master
        let shimmer =
            (settings.shimmer + WHEEL_SHIMMER * self.wheel).min(SHIMMER_MAX.max(settings.shimmer));
        self.shimmer_feedback = (octave_up * shimmer * self.shimmer_gain * 1.2).tanh() * 0.5;

        let left = pad_left * settings.dry + hall_left * settings.reverb * 0.9;
        let right = pad_right * settings.dry + hall_right * settings.reverb * 0.9;
        (self.out_hps[0].process(left).high, self.out_hps[1].process(right).high)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use suite_common::measure::{brightness, peak, pitch_hz, rms};

    const SAMPLE_RATE: f32 = 48000.0;

    /// The voices alone, without their slow motion
    fn plain() -> PadSettings {
        PadSettings {
            attack_s: 0.05,
            release_s: 0.2,
            breath: 0.0,
            motion: 0.0,
            dry: 1.0,
            chorus_on: false,
            reverb: 0.0,
            shimmer_on: false,
            ..PadSettings::default()
        }
    }

    fn pad(settings: &PadSettings, sample_rate: f32) -> ShimmerPad {
        let mut pad = ShimmerPad::new();
        pad.set(settings);
        pad.set_sample_rate(sample_rate);
        pad
    }

    fn render(pad: &mut ShimmerPad, sample_rate: f32, seconds: f32) -> (Vec<f32>, Vec<f32>) {
        (0..(seconds * sample_rate) as usize).map(|_| pad.process()).unzip()
    }

    fn hold(settings: &PadSettings, notes: &[u8], seconds: f32) -> (Vec<f32>, Vec<f32>) {
        let mut pad = pad(settings, SAMPLE_RATE);
        for &note in notes {
            pad.note_on(note, 0.8);
        }
        render(&mut pad, SAMPLE_RATE, seconds)
    }

    #[test]
    fn test_silent_until_a_note() {
        let mut pad = pad(&PadSettings::default(), SAMPLE_RATE);
        let (left, right) = render(&mut pad, SAMPLE_RATE, 0.2);
        assert!(left.iter().chain(&right).all(|&sample| sample == 0.0));
    }

    #[test]
    fn test_notes_are_in_tune_at_every_rate() {
        for sample_rate in [44100.0, 96000.0] {
            for note in [45u8, 57, 69] {
                let settings = PadSettings { detune_cents: 0.0, ..plain() };
                let mut pad = pad(&settings, sample_rate);
                pad.note_on(note, 0.8);
                let (left, _) = render(&mut pad, sample_rate, 0.6);
                let found =
                    pitch_hz(&left[(0.3 * sample_rate) as usize..], sample_rate, 60.0, 1000.0);
                assert!(
                    (found / note_hz(note as f32) - 1.0).abs() < 0.003,
                    "Note {} at {} Hz",
                    note,
                    found
                );
            }
        }
    }

    #[test]
    fn test_swells_with_the_attack_and_fades_with_the_release() {
        let settings = PadSettings { attack_s: 1.0, release_s: 1.0, ..plain() };
        let mut pad = pad(&settings, SAMPLE_RATE);
        pad.note_on(57, 0.8);
        let (swell, _) = render(&mut pad, SAMPLE_RATE, 2.0);
        let window = |samples: &[f32], at: f32| {
            let start = (at * SAMPLE_RATE) as usize;
            rms(&samples[start..start + 4800])
        };
        // There after the attack time, and far from there after a tenth of it
        assert!(window(&swell, 0.02) < window(&swell, 1.8) * 0.4);
        assert!(window(&swell, 1.0) > window(&swell, 1.8) * 0.85);

        pad.note_off(57);
        let (fade, _) = render(&mut pad, SAMPLE_RATE, 2.0);
        let fall_db = 20.0 * (window(&fade, 1.0) / window(&swell, 1.8)).log10();
        assert!((-55.0..-32.0).contains(&fall_db), "Fell {} dB in the release time", fall_db);
        assert!(window(&fade, 1.8) < 0.0005);
    }

    #[test]
    fn test_detuned_saws_beat_and_the_sides_differ() {
        // How much the level moves over two seconds, 50 ms at a time
        let movement = |detune_cents: f32| {
            let settings = PadSettings { detune_cents, ..plain() };
            let (left, _) = hold(&settings, &[57], 3.0);
            let levels: Vec<f32> = left[48000..].chunks(2400).map(rms).collect();
            let loudest = levels.iter().fold(0.0f32, |loudest, &level| loudest.max(level));
            let quietest = levels.iter().fold(f32::MAX, |quietest, &level| quietest.min(level));
            loudest / quietest
        };
        assert!(movement(0.0) < 1.1, "Three saws in tune move by {}", movement(0.0));
        assert!(movement(20.0) > 1.3, "Detuned saws move by {}", movement(20.0));

        let (left, right) = hold(&plain(), &[57], 2.0);
        let side: Vec<f32> = left.iter().zip(&right).map(|(l, r)| l - r).collect();
        assert!(rms(&side[48000..]) > rms(&left[48000..]) * 0.2);
    }

    #[test]
    fn test_cutoff_and_velocity_open_the_filter() {
        let top = |cutoff_hz: f32, velocity: f32| {
            let mut pad = pad(&PadSettings { cutoff_hz, ..plain() }, SAMPLE_RATE);
            pad.note_on(45, velocity);
            brightness(&render(&mut pad, SAMPLE_RATE, 1.0).0[24000..])
        };
        assert!(top(6000.0, 0.8) > top(300.0, 0.8) * 5.0);
        assert!(top(1600.0, 1.0) > top(1600.0, 0.1) * 1.2);
    }

    #[test]
    fn test_thirteenth_note_takes_a_voice_and_a_repeated_note_keeps_its_own() {
        let mut pad = pad(&plain(), SAMPLE_RATE);
        for note in 48..60 {
            pad.note_on(note, 0.8);
        }
        render(&mut pad, SAMPLE_RATE, 0.3);
        assert!(pad.voices.iter().all(|voice| voice.held));

        pad.note_on(50, 0.8);
        assert_eq!(pad.voices.iter().filter(|voice| voice.note == Some(50)).count(), 1);

        // One that is let go is given away before one that is held
        pad.note_off(53);
        render(&mut pad, SAMPLE_RATE, 0.05);
        pad.note_on(72, 0.8);
        assert_eq!(pad.voices[5].note, Some(72));
        assert!(pad.voices.iter().all(|voice| voice.held));
    }

    /// A chord of `notes` held for 0.3 s, with the pedal down before it
    fn pedalled(notes: &[u8]) -> ShimmerPad {
        let mut pad = pad(&plain(), SAMPLE_RATE);
        pad.set_sustain(true);
        for &note in notes {
            pad.note_on(note, 0.8);
        }
        render(&mut pad, SAMPLE_RATE, 0.3);
        pad
    }

    #[test]
    fn test_pedal_keeps_a_released_key_at_full_and_its_up_lets_it_fall() {
        let mut pad = pedalled(&[48, 55, 60]);
        let (before, _) = render(&mut pad, SAMPLE_RATE, 0.3);
        for note in [48, 55, 60] {
            pad.note_off(note);
        }
        let (after, _) = render(&mut pad, SAMPLE_RATE, 1.0);
        assert!(pad
            .voices
            .iter()
            .filter(|voice| voice.note.is_some())
            .all(|voice| voice.env > 0.99));
        assert!(rms(&after[SAMPLE_RATE as usize / 2..]) > 0.8 * rms(&before));
        pad.set_sustain(false);
        let (fall, _) = render(&mut pad, SAMPLE_RATE, 1.5);
        assert!(peak(&fall[60000..]) < 0.0005);
    }

    #[test]
    fn test_a_key_still_held_at_pedal_up_stays() {
        let mut pad = pedalled(&[48, 55, 60]);
        pad.note_off(55);
        pad.note_off(60);
        pad.set_sustain(false);
        let (left, _) = render(&mut pad, SAMPLE_RATE, 1.5);
        let held: Vec<_> = pad.voices.iter().filter(|voice| voice.held).collect();
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].note, Some(48));
        assert!(rms(&left[60000..]) > 0.01);
    }

    #[test]
    fn test_a_struck_again_pedalled_note_reuses_its_voice() {
        let mut pad = pedalled(&[48, 52, 55, 59, 60, 62, 64, 65, 67, 69, 71, 72]);
        for note in [48, 52, 55, 59, 60, 62, 64, 65, 67, 69, 71, 72] {
            pad.note_off(note);
        }
        pad.note_on(60, 0.8);
        assert_eq!(pad.voices.iter().filter(|voice| voice.note == Some(60)).count(), 1);
        assert_eq!(pad.voices.iter().filter(|voice| voice.note == Some(72)).count(), 1);
        assert!(pad.voices.iter().all(|voice| voice.note.is_some()));
        // Struck again, it is held by the finger, and then by the pedal again
        let again = pad.voices.iter().find(|voice| voice.note == Some(60)).unwrap();
        assert!(again.held && !again.pedal);
        pad.note_off(60);
        pad.set_sustain(false);
        assert!(pad.voices.iter().all(|voice| !voice.held));
        // and one that is let go while the pedal is up
        pad.set_sustain(true);
        pad.note_on(60, 0.8);
        pad.note_off(60);
        let kept = pad.voices.iter().find(|voice| voice.note == Some(60) && voice.held).unwrap();
        assert!(kept.pedal);
    }

    #[test]
    fn test_a_chord_kept_by_the_pedal_survives_twelve_more_notes() {
        let mut pad = pedalled(&[48, 52, 55]);
        for note in [48, 52, 55] {
            pad.note_off(note);
        }
        // Nine fingers fill the free voices; the others are let go at once
        for note in 70..79 {
            pad.note_on(note, 0.8);
        }
        for note in 79..82 {
            pad.note_on(note, 0.8);
            pad.note_off(note);
            render(&mut pad, SAMPLE_RATE, 0.02);
        }
        // Three more: each takes the quietest let-go voice, which is a pedalled one only
        // when no other is left
        for note in 82..85 {
            pad.note_on(note, 0.8);
            pad.note_off(note);
            render(&mut pad, SAMPLE_RATE, 0.02);
        }
        for note in [48, 52, 55] {
            assert!(
                pad.voices.iter().any(|voice| voice.note == Some(note) && voice.held),
                "{note} was taken"
            );
        }
    }

    #[test]
    fn test_all_notes_off_ends_pedalled_voices() {
        let mut pad = pedalled(&[48, 55, 60]);
        pad.note_off(55);
        pad.release();
        assert!(pad.voices.iter().all(|voice| !voice.held && !voice.pedal));
        let (left, _) = render(&mut pad, SAMPLE_RATE, 1.5);
        assert!(peak(&left[60000..]) < 0.0005);
        // The pedal is still down, as the foot is
        pad.note_on(60, 0.8);
        pad.note_off(60);
        assert!(pad.voices.iter().any(|voice| voice.pedal));
    }

    #[test]
    fn test_pedal_up_without_pedalled_voices_changes_nothing() {
        let run = |pedal: bool| {
            let mut pad = pad(&PadSettings::default(), SAMPLE_RATE);
            for note in [48, 55, 60] {
                pad.note_on(note, 0.8);
            }
            let mut out = render(&mut pad, SAMPLE_RATE, 0.5).0;
            if pedal {
                pad.set_sustain(true);
                out.extend(render(&mut pad, SAMPLE_RATE, 0.3).0);
                pad.set_sustain(false);
            } else {
                out.extend(render(&mut pad, SAMPLE_RATE, 0.3).0);
            }
            pad.note_off(48);
            out.extend(render(&mut pad, SAMPLE_RATE, 0.5).0);
            out
        };
        assert_eq!(run(true), run(false));
    }

    #[test]
    fn test_release_lets_go_of_every_note() {
        let mut pad = pad(&plain(), SAMPLE_RATE);
        for note in [48, 55, 60] {
            pad.note_on(note, 0.8);
        }
        render(&mut pad, SAMPLE_RATE, 0.3);
        pad.release();
        let (left, _) = render(&mut pad, SAMPLE_RATE, 1.5);
        assert!(peak(&left[60000..]) < 0.0005);
    }

    #[test]
    fn test_reset_stops_voices_and_tails_at_once() {
        let mut pad = pad(&PadSettings::default(), SAMPLE_RATE);
        for note in [48, 55, 60] {
            pad.note_on(note, 0.8);
        }
        render(&mut pad, SAMPLE_RATE, 3.0);
        pad.reset();
        let (left, right) = render(&mut pad, SAMPLE_RATE, 0.5);
        assert!(left.iter().chain(&right).all(|&sample| sample == 0.0));
    }

    #[test]
    fn test_reverb_rings_on_and_shimmer_adds_an_octave() {
        let tail = |shimmer_on: bool| {
            let settings = PadSettings {
                attack_s: 0.05,
                release_s: 0.1,
                breath: 0.0,
                motion: 0.0,
                chorus_on: false,
                shimmer_on,
                shimmer: SHIMMER_MAX,
                cutoff_hz: 500.0,
                ..PadSettings::default()
            };
            let mut pad = pad(&settings, SAMPLE_RATE);
            pad.note_on(45, 0.8);
            render(&mut pad, SAMPLE_RATE, 2.0);
            pad.note_off(45);
            render(&mut pad, SAMPLE_RATE, 2.0).0
        };
        let (without, with) = (tail(false), tail(true));
        // The voice is long gone: this is the hall
        assert!(rms(&without[48000..]) > 0.0005);
        assert!(brightness(&with[48000..]) > brightness(&without[48000..]) * 1.5);
    }

    #[test]
    fn test_chorus_switch_changes_the_sound() {
        let on = hold(&PadSettings { chorus_on: true, ..plain() }, &[57], 1.0).0;
        let off = hold(&plain(), &[57], 1.0).0;
        let difference: Vec<f32> = on.iter().zip(&off).map(|(a, b)| a - b).collect();
        assert!(rms(&difference[24000..]) > rms(&off[24000..]) * 0.2);
    }

    #[test]
    fn test_output_does_not_depend_on_how_it_is_asked_for() {
        // The filters are set by a count of samples, not by the host's blocks, so two pads
        // given the same notes at the same samples play the same
        let play = |settings_every: usize| {
            let mut pad = pad(&PadSettings::default(), SAMPLE_RATE);
            let mut output = Vec::new();
            for sample in 0..24000 {
                if sample % settings_every == 0 {
                    pad.set(&PadSettings::default());
                }
                if sample == 100 {
                    pad.note_on(57, 0.8);
                }
                output.push(pad.process().0);
            }
            output
        };
        assert_eq!(play(64), play(1000));
    }

    #[test]
    fn test_output_is_bounded_with_everything_up() {
        for sample_rate in [44100.0, 192000.0] {
            let settings = PadSettings {
                attack_s: ATTACK_MIN_S,
                release_s: RELEASE_MAX_S,
                cutoff_hz: CUTOFF_MAX_HZ,
                detune_cents: DETUNE_MAX_CENTS,
                breath: 1.0,
                motion: 1.0,
                dry: 1.0,
                chorus_on: true,
                chorus: 1.0,
                reverb: 1.0,
                reverb_decay_s: REVERB_DECAY_MAX_S,
                shimmer_on: true,
                shimmer: SHIMMER_MAX,
                bend: BEND_DEFAULT,
            };
            let mut pad = pad(&settings, sample_rate);
            for note in 0..12 {
                pad.note_on(36 + note * 5, 1.0);
            }
            let (left, right) = render(&mut pad, sample_rate, 6.0);
            assert!(left.iter().chain(&right).all(|sample| sample.is_finite()));
            let level = peak(&left).max(peak(&right));
            assert!(level < 40.0, "Peak {} at {} Hz", level, sample_rate);
        }
    }

    /// A held chord with the wheel at `wheel`, which was set before the first note
    fn with_wheel(settings: &PadSettings, wheel: f32, seconds: f32) -> Vec<f32> {
        let mut pad = pad(settings, SAMPLE_RATE);
        pad.set_wheel(wheel);
        for note in [45, 52, 57] {
            pad.note_on(note, 0.8);
        }
        render(&mut pad, SAMPLE_RATE, seconds).0
    }

    #[test]
    fn test_wheel_at_zero_is_what_it_was_without_a_wheel() {
        // Everything on, so the shimmer, the chorus and the motion are all in it
        let settings = PadSettings::default();
        let without = hold(&settings, &[45, 52, 57], 3.0);
        let mut touched = pad(&settings, SAMPLE_RATE);
        touched.set_wheel(0.0);
        for note in [45, 52, 57] {
            touched.note_on(note, 0.8);
        }
        let with = render(&mut touched, SAMPLE_RATE, 3.0);
        assert!(without == with);
    }

    #[test]
    fn test_wheel_opens_the_filter() {
        let top = |wheel: f32| brightness(&with_wheel(&plain(), wheel, 1.5)[48000..]);
        let levels: Vec<f32> = [0.0, 0.25, 0.5, 0.75, 1.0].into_iter().map(top).collect();
        assert!(levels.windows(2).all(|pair| pair[1] > pair[0]), "{levels:?}");
        assert!(levels[4] > levels[0] * 2.0, "{levels:?}");
    }

    #[test]
    fn test_wheel_lifts_the_shimmer_of_the_tail_and_the_switch_stays_the_master() {
        // The voices are gone when the wheel moves, so only the shimmer can answer it
        let tail = |shimmer_on: bool, wheel: f32| {
            let settings = PadSettings {
                attack_s: 0.05,
                release_s: 0.1,
                breath: 0.0,
                motion: 0.0,
                chorus_on: false,
                shimmer_on,
                shimmer: 0.2,
                cutoff_hz: 500.0,
                ..PadSettings::default()
            };
            let mut pad = pad(&settings, SAMPLE_RATE);
            pad.note_on(45, 0.8);
            render(&mut pad, SAMPLE_RATE, 1.5);
            pad.note_off(45);
            render(&mut pad, SAMPLE_RATE, 1.5);
            pad.set_wheel(wheel);
            render(&mut pad, SAMPLE_RATE, 4.0).0
        };
        let energy = |wheel: f32| brightness(&tail(true, wheel)[96000..]);
        let levels: Vec<f32> = [0.0, 0.5, 1.0].into_iter().map(energy).collect();
        assert!(levels.windows(2).all(|pair| pair[1] > pair[0]), "{levels:?}");
        assert!(tail(false, 1.0) == tail(false, 0.0));
    }

    #[test]
    fn test_wheel_never_lifts_the_shimmer_past_the_knobs_top() {
        // The voices are gone when the wheel moves, so only the shimmer could answer it
        let settings = PadSettings { shimmer: SHIMMER_MAX, shimmer_on: true, ..plain() };
        let late = |wheel: f32| {
            let mut pad = pad(&settings, SAMPLE_RATE);
            pad.note_on(45, 0.8);
            render(&mut pad, SAMPLE_RATE, 0.5);
            pad.note_off(45);
            render(&mut pad, SAMPLE_RATE, 1.0);
            pad.set_wheel(wheel);
            render(&mut pad, SAMPLE_RATE, 1.0).0
        };
        assert!(late(1.0) == late(0.0));
    }

    #[test]
    fn test_a_step_of_the_wheel_makes_no_click() {
        // How far one sample is from the last, the most over the window
        let jump =
            |samples: &[f32]| samples.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        let settings = PadSettings { motion: 0.5, ..plain() };
        let mut stepped = pad(&settings, SAMPLE_RATE);
        for note in [45, 52, 57] {
            stepped.note_on(note, 0.8);
        }
        render(&mut stepped, SAMPLE_RATE, 1.0);
        stepped.set_wheel(1.0);
        let after = render(&mut stepped, SAMPLE_RATE, 0.5).0;
        // At rest with the wheel up, the same chord
        let steady = with_wheel(&settings, 1.0, 1.5);
        let steady = &steady[24000 + 24000..];
        assert!(jump(&after[..4800]) < jump(steady) * 1.3, "{} {}", jump(&after), jump(steady));
    }

    #[test]
    fn test_reset_leaves_the_wheel_where_it_is() {
        let mut pad = pad(&plain(), SAMPLE_RATE);
        pad.set_wheel(0.7);
        pad.reset();
        assert_eq!(pad.wheel_target, 0.7);
        pad.set_wheel(3.0);
        assert_eq!(pad.wheel_target, 1.0);
    }

    /// One note, the three saws in tune, nothing else: what the pitch tests read
    fn bare(bend: f32) -> PadSettings {
        PadSettings { detune_cents: 0.0, bend, ..plain() }
    }

    /// The pitch of `note` held for 0.6 s with the bend wheel at `wheel` (set before the note, or
    /// after it), read over the last 0.3 s
    fn bent_pitch(
        settings: &PadSettings,
        sample_rate: f32,
        note: u8,
        wheel: f32,
        early: bool,
    ) -> f32 {
        let mut pad = pad(settings, sample_rate);
        if early {
            pad.set_bend_wheel(wheel);
        }
        pad.note_on(note, 0.8);
        if !early {
            render(&mut pad, sample_rate, 0.1);
            pad.set_bend_wheel(wheel);
        }
        let (left, _) = render(&mut pad, sample_rate, 0.6);
        pitch_hz(&left[(0.3 * sample_rate) as usize..], sample_rate, 60.0, 1500.0)
    }

    #[test]
    fn test_the_bend_wheel_at_centre_is_what_it_was_without_one() {
        // Everything on, so the shimmer, the chorus and the motion are all in it
        let settings = PadSettings::default();
        let without = hold(&settings, &[45, 52, 57], 3.0);
        let mut touched = pad(&settings, SAMPLE_RATE);
        touched.set_bend_wheel(0.0);
        for note in [45, 52, 57] {
            touched.note_on(note, 0.8);
        }
        assert!(without == render(&mut touched, SAMPLE_RATE, 3.0));
        // And one that was bent and let go ends exactly at 1.0
        touched.set_bend_wheel(1.0);
        render(&mut touched, SAMPLE_RATE, 0.5);
        touched.set_bend_wheel(0.0);
        render(&mut touched, SAMPLE_RATE, 0.5);
        assert_eq!(touched.bend_ratio, 1.0);
        assert_eq!(touched.bend_st, 0.0);
    }

    #[test]
    fn test_a_held_note_bends_by_the_bend_range_at_every_rate() {
        for sample_rate in [44100.0, 48000.0, 96000.0] {
            for (bend, wheel) in [(2.0, 1.0), (2.0, -1.0), (12.0, 1.0), (12.0, -1.0), (5.0, 0.5)] {
                let settings = bare(bend);
                let want = note_hz(57.0 + wheel * bend);
                for early in [true, false] {
                    let found = bent_pitch(&settings, sample_rate, 57, wheel, early);
                    assert!(
                        (found / want - 1.0).abs() < 0.003,
                        "Bend {bend}, wheel {wheel}, early {early} at {sample_rate} Hz: {found} not {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn test_a_note_started_with_the_wheel_off_centre_is_bent_from_its_first_period() {
        let mut pad = pad(&bare(2.0), SAMPLE_RATE);
        pad.set_bend_wheel(1.0);
        // Let the bend settle with nothing sounding, then strike
        render(&mut pad, SAMPLE_RATE, 0.1);
        pad.note_on(57, 0.8);
        let (left, _) = render(&mut pad, SAMPLE_RATE, 0.5);
        // From the first 50 ms of the swell, the filter is not yet open, the pitch is
        let found = pitch_hz(&left[1200..4800], SAMPLE_RATE, 60.0, 1500.0);
        assert!((found / note_hz(59.0) - 1.0).abs() < 0.01, "{found}");
    }

    #[test]
    fn test_the_bend_comes_back_to_the_note_when_the_wheel_is_let_go() {
        let mut pad = pad(&bare(2.0), SAMPLE_RATE);
        pad.note_on(57, 0.8);
        render(&mut pad, SAMPLE_RATE, 0.2);
        pad.set_bend_wheel(1.0);
        render(&mut pad, SAMPLE_RATE, 0.3);
        pad.set_bend_wheel(0.0);
        render(&mut pad, SAMPLE_RATE, 0.3);
        assert_eq!(pad.bend_ratio, 1.0);
        let (left, _) = render(&mut pad, SAMPLE_RATE, 0.3);
        let found = pitch_hz(&left, SAMPLE_RATE, 60.0, 1500.0);
        assert!((found / note_hz(57.0) - 1.0).abs() < 0.003, "{found}");
    }

    #[test]
    fn test_a_voice_in_its_release_bends_too() {
        let settings = PadSettings { release_s: 2.0, ..bare(2.0) };
        let mut pad = pad(&settings, SAMPLE_RATE);
        pad.note_on(57, 0.8);
        render(&mut pad, SAMPLE_RATE, 0.3);
        pad.note_off(57);
        pad.set_bend_wheel(1.0);
        render(&mut pad, SAMPLE_RATE, 0.2);
        let (left, _) = render(&mut pad, SAMPLE_RATE, 0.3);
        let found = pitch_hz(&left, SAMPLE_RATE, 60.0, 1500.0);
        assert!((found / note_hz(59.0) - 1.0).abs() < 0.003, "{found}");
    }

    /// The click and step test of the bend, written before its smoothing: a wheel that jumps from
    /// 0 to 1 in one sample must not make a step in the signal bigger than the bent signal's own,
    /// and its pitch must not jump from one period to the next by more than a fraction of the bend
    #[test]
    fn test_the_bend_moves_the_pitch_smoothly() {
        for sample_rate in [44100.0, 192000.0] {
            for bend in [BEND_MIN as f32, BEND_MAX as f32] {
                let settings = bare(bend);
                let jump = |samples: &[f32]| {
                    samples.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
                };
                let mut moving = pad(&settings, sample_rate);
                moving.note_on(57, 0.8);
                render(&mut moving, sample_rate, 0.5);
                moving.set_bend_wheel(1.0);
                // The signal, and the middle saw's step in each sample (its phase's advance)
                let (mut during, mut steps) = (Vec::new(), Vec::new());
                for _ in 0..(0.1 * sample_rate) as usize {
                    let before = moving.voices[0].phases[1];
                    during.push(moving.process().0);
                    steps.push((moving.voices[0].phases[1] - before).rem_euclid(1.0));
                }
                let steady = bent_steady(&settings, sample_rate);
                assert!(
                    // (a saw's edge falls on the sample grid a little differently each time)
                    jump(&during) < jump(&steady) * 1.25,
                    "Step {} against {} at {sample_rate} Hz, bend {bend}",
                    jump(&during),
                    jump(&steady)
                );

                // The mean step of each period of the note, one after the other, from the one
                // before the wheel moved (the note's own step) on
                let period = (sample_rate / note_hz(57.0)) as usize;
                let means: Vec<f32> = steps
                    .chunks_exact(period)
                    .map(|c| c.iter().sum::<f32>() / period as f32)
                    .collect();
                assert!(means.len() > 10);
                let periods: Vec<f32> = means.iter().map(|m| 1.0 / m).collect();
                // The bend is a ratio of 2^(bend/12) in all; one period may take the bend's first
                // part (a 5 ms time constant against a period of 8 ms), never all of it at once
                let all = (bend / 12.0).exp2();
                let biggest = periods.windows(2).map(|p| p[0] / p[1]).fold(1.0f32, f32::max);
                // And the first, against the note's own period before the wheel moved
                let first = (sample_rate / note_hz(57.0)) / periods[0];
                let biggest = biggest.max(first);
                assert!(
                    biggest - 1.0 < (all - 1.0) * 0.8,
                    "Periods change by {biggest} against the whole bend {all} at {sample_rate} Hz, bend {bend}"
                );
            }
        }
    }

    /// A note with the wheel already at 1.0 and settled, for its largest step
    fn bent_steady(settings: &PadSettings, sample_rate: f32) -> Vec<f32> {
        let mut pad = pad(settings, sample_rate);
        pad.set_bend_wheel(1.0);
        pad.note_on(57, 0.8);
        render(&mut pad, sample_rate, 0.6);
        render(&mut pad, sample_rate, 0.1).0
    }

    #[test]
    fn test_the_filter_stays_where_the_note_was_played() {
        let settings = PadSettings { bend: 12.0, ..plain() };
        let mut pad = pad(&settings, SAMPLE_RATE);
        pad.note_on(57, 0.8);
        render(&mut pad, SAMPLE_RATE, 0.3);
        let before = pad.voices[0].freq_hz;
        pad.set_bend_wheel(1.0);
        render(&mut pad, SAMPLE_RATE, 0.5);
        assert_eq!(pad.voices[0].freq_hz, before);
        // A bent voice's cutoff coefficients are those of an unbent one
        let mut unbent = self::pad(&settings, SAMPLE_RATE);
        unbent.note_on(57, 0.8);
        render(&mut unbent, SAMPLE_RATE, 0.8);
        pad.set_filters();
        unbent.set_filters();
        assert_eq!(pad.voices[0].a, unbent.voices[0].a);
    }

    /// The spread of the outer saws from the middle one, in cents, read from how far each saw's
    /// phase really advances in `process` over 0.2 s with the wheel at `wheel` and settled
    fn saw_spread_cents(settings: &PadSettings, wheel: f32) -> (f32, f32) {
        let mut pad = pad(settings, SAMPLE_RATE);
        pad.set_bend_wheel(wheel);
        pad.note_on(57, 0.8);
        render(&mut pad, SAMPLE_RATE, 0.6);
        let mut travelled = [0.0f64; 3];
        for _ in 0..(0.2 * SAMPLE_RATE) as usize {
            let before = pad.voices[0].phases;
            pad.process();
            for (saw, total) in travelled.iter_mut().enumerate() {
                *total += f64::from((pad.voices[0].phases[saw] - before[saw]).rem_euclid(1.0));
            }
        }
        let cents = |saw: usize| (1200.0 * (travelled[saw] / travelled[1]).log2()) as f32;
        (cents(0), cents(2))
    }

    #[test]
    fn test_detune_is_the_same_cents_with_the_wheel_up() {
        for bend in [BEND_DEFAULT, BEND_MAX as f32] {
            let settings = PadSettings { detune_cents: 25.0, bend, ..plain() };
            let (low, high) = saw_spread_cents(&settings, 0.0);
            // The setting itself, so that the test cannot pass on a spread of nothing
            assert!((low + 25.0).abs() < 0.05 && (high - 25.0).abs() < 0.05, "{low} {high}");
            for wheel in [1.0, -1.0] {
                let (bent_low, bent_high) = saw_spread_cents(&settings, wheel);
                assert!(
                    (bent_low - low).abs() < 0.05 && (bent_high - high).abs() < 0.05,
                    "Bend {bend}, wheel {wheel}: {bent_low} and {bent_high} cents against {low} and {high}"
                );
            }
        }
    }

    #[test]
    fn test_reset_leaves_the_bend_wheel_where_it_is() {
        let mut pad = pad(&plain(), SAMPLE_RATE);
        pad.set_bend_wheel(0.7);
        pad.reset();
        assert_eq!(pad.bend_wheel, 0.7);
        pad.set_bend_wheel(3.0);
        assert_eq!(pad.bend_wheel, 1.0);
    }

    #[test]
    fn test_output_is_bounded_with_the_wheel_at_both_ends() {
        for wheel in [0.0, 1.0] {
            let settings = PadSettings {
                attack_s: ATTACK_MIN_S,
                release_s: RELEASE_MAX_S,
                cutoff_hz: CUTOFF_MAX_HZ,
                detune_cents: DETUNE_MAX_CENTS,
                breath: 1.0,
                motion: 1.0,
                dry: 1.0,
                chorus_on: true,
                chorus: 1.0,
                reverb: 1.0,
                reverb_decay_s: REVERB_DECAY_MAX_S,
                shimmer_on: true,
                shimmer: SHIMMER_MAX,
                bend: BEND_DEFAULT,
            };
            for sample_rate in [44100.0, 192000.0] {
                let mut pad = pad(&settings, sample_rate);
                pad.set_wheel(wheel);
                for note in 0..12 {
                    pad.note_on(36 + note * 5, 1.0);
                }
                let (left, right) = render(&mut pad, sample_rate, 6.0);
                assert!(left.iter().chain(&right).all(|sample| sample.is_finite()));
                let level = peak(&left).max(peak(&right));
                assert!(level < 40.0, "Peak {level} at {sample_rate} Hz, wheel {wheel}");
            }
        }
    }

    /// Level of a chord over time and the cost of twelve voices:
    ///   cargo test -p pad --release pad_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn pad_report() {
        let mut pad = pad(&PadSettings::default(), SAMPLE_RATE);
        for note in [45, 52, 57, 60, 64] {
            pad.note_on(note, 0.8);
        }
        println!("{:<10}{:>8}{:>8}{:>12}", "second", "peak", "rms", "brightness");
        for second in 0..12 {
            if second == 6 {
                pad.release();
            }
            let (left, right) = render(&mut pad, SAMPLE_RATE, 1.0);
            let mono: Vec<f32> = left.iter().zip(&right).map(|(l, r)| (l + r) * 0.5).collect();
            println!(
                "{:<10}{:>8.3}{:>8.3}{:>12.4}",
                second,
                peak(&mono),
                rms(&mono),
                brightness(&mono)
            );
        }

        let mut pad = self::pad(&PadSettings::default(), SAMPLE_RATE);
        for note in 48..60 {
            pad.note_on(note, 0.8);
        }
        let frames = 96_000;
        let started = std::time::Instant::now();
        let mut sum = 0.0;
        for _ in 0..frames {
            sum += pad.process().0;
        }
        let per_frame_ns = started.elapsed().as_nanos() as f64 / frames as f64;
        println!(
            "\nTwelve voices at 48 kHz: {:.0} ns per frame ({:.2} % of a core) ({})",
            per_frame_ns,
            per_frame_ns * 48000.0 / 1e7,
            sum.is_finite()
        );
    }

    /// Writes target/renders/pad-wheel-0.wav, -50 and -100 for listening: a held chord with
    /// the mod wheel at rest, half way and at the top, and then moved up and down through it:
    ///   cargo test -p pad --release render_wheel_wavs -- --ignored
    #[test]
    #[ignore]
    fn render_wheel_wavs() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
        std::fs::create_dir_all(&dir).unwrap();
        let volume = suite_common::dsp::db_to_gain(VOLUME_DEFAULT_DB);
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        // (file, the wheel at second 0, and a sweep up and down in the last six seconds)
        for (name, wheel, sweep) in [
            ("pad-wheel-0", 0.0, false),
            ("pad-wheel-50", 0.5, false),
            ("pad-wheel-100", 1.0, false),
            ("pad-wheel-sweep", 0.0, true),
        ] {
            let mut pad = pad(&PadSettings::default(), SAMPLE_RATE);
            pad.set_wheel(wheel);
            for note in [45, 52, 60, 64] {
                pad.note_on(note, 0.7);
            }
            let mut writer =
                hound::WavWriter::create(dir.join(format!("{name}.wav")), spec).unwrap();
            for sample in 0..SAMPLE_RATE as usize * 18 {
                let second = sample as f32 / SAMPLE_RATE;
                if sweep && second >= 6.0 {
                    // Up over three seconds and back down over three
                    let at = ((second - 6.0) / 3.0).min(2.0);
                    pad.set_wheel(if at < 1.0 { at } else { (2.0 - at).max(0.0) });
                }
                if sample == SAMPLE_RATE as usize * 12 {
                    pad.release();
                }
                let (left, right) = pad.process();
                for channel in [left, right] {
                    writer
                        .write_sample(((channel * volume).clamp(-1.0, 1.0) * 32767.0) as i16)
                        .unwrap();
                }
            }
            writer.finalize().unwrap();
        }
        println!("Wrote renders to {}", dir.display());
    }

    /// Writes target/renders/pad-sustain.wav for listening: three chords, each played short
    /// (a second) and kept by the sustain pedal, which is lifted just as the next one is struck,
    /// the way a piano's is changed:
    ///   cargo test -p pad --release render_sustain_wav -- --ignored
    #[test]
    #[ignore]
    fn render_sustain_wav() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
        std::fs::create_dir_all(&dir).unwrap();
        let rate = SAMPLE_RATE as usize;
        let volume = suite_common::dsp::db_to_gain(VOLUME_DEFAULT_DB);
        let chords: [(usize, [u8; 4]); 3] =
            [(0, [45, 52, 60, 64]), (6, [41, 53, 57, 60]), (12, [43, 50, 59, 62])];
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut pad = pad(&PadSettings::default(), SAMPLE_RATE);
        let mut writer = hound::WavWriter::create(dir.join("pad-sustain.wav"), spec).unwrap();
        for sample in 0..rate * 24 {
            for (start, notes) in chords {
                for note in notes {
                    if sample == start * rate {
                        pad.note_on(note, 0.7);
                    }
                    if sample == start * rate + rate {
                        pad.note_off(note);
                    }
                }
            }
            // Down before the first chord; changed a moment after each next chord is struck
            // (up, and down again 0.1 s later); up for good at 18 s
            match sample {
                0 => pad.set_sustain(true),
                s if s == 6 * rate + rate / 10 || s == 12 * rate + rate / 10 => {
                    pad.set_sustain(false)
                }
                s if s == 6 * rate + rate / 5 || s == 12 * rate + rate / 5 => pad.set_sustain(true),
                s if s == 18 * rate => pad.set_sustain(false),
                _ => {}
            }
            let (left, right) = pad.process();
            for channel in [left, right] {
                writer
                    .write_sample(((channel * volume).clamp(-1.0, 1.0) * 32767.0) as i16)
                    .unwrap();
            }
        }
        writer.finalize().unwrap();
        println!("Wrote renders to {}", dir.display());
    }

    /// Writes target/renders/pad.wav for listening:
    ///   cargo test -p pad --release render_wavs -- --ignored
    #[test]
    #[ignore]
    fn render_wavs() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
        std::fs::create_dir_all(&dir).unwrap();

        // Three slow chords that overlap, each held for six seconds
        let chords: [(f32, [u8; 4]); 3] =
            [(0.0, [45, 52, 60, 64]), (5.0, [41, 53, 57, 60]), (10.0, [43, 50, 59, 62])];
        let length = SAMPLE_RATE as usize * 26;
        let volume = suite_common::dsp::db_to_gain(VOLUME_DEFAULT_DB);

        let mut pad = pad(&PadSettings::default(), SAMPLE_RATE);
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(dir.join("pad.wav"), spec).unwrap();
        for sample in 0..length {
            for (start_s, notes) in chords {
                for note in notes {
                    if sample == (start_s * SAMPLE_RATE) as usize {
                        pad.note_on(note, 0.7);
                    }
                    if sample == ((start_s + 6.0) * SAMPLE_RATE) as usize {
                        pad.note_off(note);
                    }
                }
            }
            let (left, right) = pad.process();
            for channel in [left, right] {
                writer
                    .write_sample(((channel * volume).clamp(-1.0, 1.0) * 32767.0) as i16)
                    .unwrap();
            }
        }
        writer.finalize().unwrap();
        println!("Wrote renders to {}", dir.display());
    }
}
