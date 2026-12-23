use std::f32::consts::TAU;

use suite_common::dsp::{advance, note_hz, sine, Hall, HallShape, Svf};

pub const VOLUME_MIN_DB: f32 = -40.0;
pub const VOLUME_MAX_DB: f32 = 12.0;
pub const VOLUME_DEFAULT_DB: f32 = -8.0;
pub const DECAY_MIN_S: f32 = 0.3;
pub const DECAY_MAX_S: f32 = 10.0;
pub const ATTACK_MIN_MS: f32 = 0.5;
pub const ATTACK_MAX_MS: f32 = 50.0;
pub const DELAY_MIN_MS: f32 = 50.0;
pub const DELAY_MAX_MS: f32 = 1500.0;
pub const FEEDBACK_MAX: f32 = 0.9;
pub const REVERB_DECAY_MIN_S: f32 = 0.5;
pub const REVERB_DECAY_MAX_S: f32 = 20.0;
/// How far the pitch-bend wheel goes at its end, in semitones
pub const BEND_MIN: i32 = 1;
pub const BEND_MAX: i32 = 12;
pub const BEND_DEFAULT: f32 = 2.0;

/// Everything the pedal sets except Volume, as the plugin reads it once per block
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BellSettings {
    /// 0.0-1.0: how much glass there is in the strike
    pub brightness: f32,
    /// Time for the A above middle C to fall by 40 dB; lower bells ring longer
    pub decay_s: f32,
    pub attack_ms: f32,
    /// 0.0-1.0: level of the bells themselves
    pub dry: f32,
    pub delay_on: bool,
    pub delay_ms: f32,
    /// Level of each echo against the one before
    pub delay_feedback: f32,
    pub delay_mix: f32,
    pub reverb_on: bool,
    /// Time for the tail to fall by 60 dB
    pub reverb_decay_s: f32,
    pub reverb_mix: f32,
    /// Semitones the pitch-bend wheel goes at its end, up and down. A setting of the player's
    /// keyboard, not of a sound
    pub bend: f32,
}

impl Default for BellSettings {
    fn default() -> Self {
        Self {
            brightness: 0.45,
            decay_s: 3.0,
            attack_ms: 6.0,
            dry: 0.55,
            delay_on: true,
            delay_ms: 445.0,
            delay_feedback: 0.45,
            delay_mix: 0.35,
            reverb_on: true,
            reverb_decay_s: 6.0,
            reverb_mix: 0.5,
            bend: BEND_DEFAULT,
        }
    }
}

const VOICES: usize = 12;
// A bell under this is finished
const ENV_FLOOR: f32 = 0.000005;
// Time constant of the glass in a strike
const GLASS_DECAY_S: f32 = 0.35;
// How quickly a switch and the delay time are followed
const SWITCH_MS: f32 = 10.0;
const TIME_GLIDE_MS: f32 = 60.0;
// Time constant of the mod wheel's smoothing
const WHEEL_SMOOTHING_MS: f32 = 30.0;
// Time constant of the pitch-bend's smoothing, so that a wheel sending coarse steps does not
// make steps in pitch
const BEND_SMOOTHING_S: f32 = 0.005;

#[derive(Clone, Copy, Default)]
struct Bell {
    freq_hz: f32,
    carrier: f32,
    modulator: f32,
    octave: f32,
    env: f32,
    // How far the modulator bends the carrier: the glass, which fades before the tone does
    glass: f32,
    attack: f32,
    velocity: f32,
    decay: f32,
    pan: f32,
    // Which strike this was, counted from the first
    strike: u64,
}

/// Soft glassy bells: twelve voices of two-operator FM with an octave partial, into a
/// ping-pong delay and a large hall.
pub struct GlassBells {
    sample_rate: f32,
    settings: BellSettings,
    bells: [Bell; VOICES],
    strikes: u64,
    attack_step: f32,
    glass_decay: f32,

    echo_left: Vec<f32>,
    echo_right: Vec<f32>,
    echo_mask: usize,
    echo_write: usize,
    echo_damped: [f32; 2],
    // In samples; glides to where the knob is
    echo_time: f32,
    echo_time_target: f32,
    echo_glide: f32,

    hall: Hall,
    // Where the switches are, as gains that fade
    delay_gain: f32,
    reverb_gain: f32,
    switch_step: f32,
    out_hps: [Svf; 2],

    // The mod wheel, 0.0-1.0, as it was set and as it is followed, a step every sample
    wheel_target: f32,
    wheel: f32,
    wheel_follow: f32,
    // The pitch-bend wheel, -1.0 to 1.0, and the bend it makes in semitones, smoothed a sample at
    // a time, with the ratio every bell's step is multiplied by
    bend_wheel: f32,
    bend_st: f32,
    bend_ratio: f32,
    bend_smoothing: f32,
}

impl GlassBells {
    pub fn new() -> Self {
        let mut bells = Self {
            sample_rate: 44100.0,
            settings: BellSettings::default(),
            bells: [Bell::default(); VOICES],
            strikes: 0,
            attack_step: 1.0,
            glass_decay: 0.0,
            echo_left: Vec::new(),
            echo_right: Vec::new(),
            echo_mask: 0,
            echo_write: 0,
            echo_damped: [0.0; 2],
            echo_time: 0.0,
            echo_time_target: 0.0,
            echo_glide: 1.0,
            hall: Hall::new(HallShape {
                lines: [1777.0, 2053.0, 2399.0, 2687.0, 3001.0, 3329.0, 3697.0, 4001.0],
                sweep: 6.0,
                sweep_hz: 0.1,
                damp_hz: 6000.0,
            }),
            delay_gain: 1.0,
            reverb_gain: 1.0,
            switch_step: 1.0,
            out_hps: [Svf::new(), Svf::new()],
            wheel_target: 0.0,
            wheel: 0.0,
            wheel_follow: 1.0,
            bend_wheel: 0.0,
            bend_st: 0.0,
            bend_ratio: 1.0,
            bend_smoothing: 1.0,
        };
        bells.set_sample_rate(44100.0);
        bells
    }

    /// Allocates the delay lines. Not for the audio thread.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        let size = ((DELAY_MAX_MS * 0.001 * sample_rate) as usize + 8).next_power_of_two();
        self.echo_left = vec![0.0; size];
        self.echo_right = vec![0.0; size];
        self.echo_mask = size - 1;
        self.echo_write = 0;
        self.echo_glide = 1.0 - (-1.0 / (TIME_GLIDE_MS * 0.001 * sample_rate)).exp();
        self.switch_step = 1.0 / (SWITCH_MS * 0.001 * sample_rate);
        self.glass_decay = (-1.0 / (GLASS_DECAY_S * sample_rate)).exp();
        self.wheel_follow = 1.0 - (-1.0 / (WHEEL_SMOOTHING_MS * 0.001 * sample_rate)).exp();
        self.bend_smoothing = 1.0 - (-1.0 / (BEND_SMOOTHING_S * sample_rate)).exp();
        self.hall.set_sample_rate(sample_rate);
        for filter in &mut self.out_hps {
            filter.set(80.0, 0.7, sample_rate);
        }
        self.apply_settings();
        self.echo_time = self.echo_time_target;
        self.reset();
    }

    /// Silence at once: bells, echoes and hall. Allocates nothing. The mod wheel stays where it
    /// is: it is where a hand is, not sound
    pub fn reset(&mut self) {
        self.bells = [Bell::default(); VOICES];
        self.echo_left.fill(0.0);
        self.echo_right.fill(0.0);
        self.echo_damped = [0.0; 2];
        self.hall.reset();
        for filter in &mut self.out_hps {
            filter.reset();
        }
        self.delay_gain = if self.settings.delay_on { 1.0 } else { 0.0 };
        self.reverb_gain = if self.settings.reverb_on { 1.0 } else { 0.0 };
    }

    /// The mod wheel, 0.0-1.0: raises Brightness for the bells struck from now on, followed over
    /// about 30 ms
    pub fn set_wheel(&mut self, value: f32) {
        self.wheel_target = value.clamp(0.0, 1.0);
    }

    /// Where the pitch-bend wheel is: -1.0 all the way down, 0.0 at centre, 1.0 all the way up.
    /// Every bell, ringing or struck from now on, bends by `wheel * bend` semitones, followed
    /// over about 5 ms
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
        // a float's own: a bend of 12 st at a high rate): at centre the bells are exactly as unbent
        self.bend_st =
            if moved == self.bend_st || (moved - target).abs() < 1e-5 { target } else { moved };
        self.bend_ratio = if self.bend_st == 0.0 { 1.0 } else { (self.bend_st / 12.0).exp2() };
    }

    /// Once per block
    pub fn set(&mut self, settings: &BellSettings) {
        if *settings != self.settings {
            self.settings = *settings;
            self.apply_settings();
        }
    }

    fn apply_settings(&mut self) {
        let rate = self.sample_rate;
        self.attack_step = 1.0 / (self.settings.attack_ms.max(ATTACK_MIN_MS) * 0.001 * rate);
        self.echo_time_target =
            (self.settings.delay_ms * 0.001 * rate).min((self.echo_left.len() - 4) as f32);
        self.hall.set_decay(self.settings.reverb_decay_s);
    }

    /// Velocity is 0.0-1.0. A bell rings out by itself: letting go of the key does nothing
    pub fn note_on(&mut self, note: u8, velocity: f32) {
        if velocity <= 0.0 {
            return;
        }
        let velocity = velocity.min(1.0);
        let freq_hz = note_hz(note as f32);
        // Lower bells ring longer
        let decay_s = self.settings.decay_s / 4.6 * (440.0 / freq_hz).powf(0.35);

        // A bell that has rung out, or else the one struck longest ago
        let index = (0..VOICES)
            .find(|&index| self.bells[index].env <= ENV_FLOOR)
            .or_else(|| (0..VOICES).min_by_key(|&index| self.bells[index].strike))
            .unwrap_or(0);
        self.strikes += 1;
        // A full wheel reaches the top whatever the knob says
        let brightness = self.settings.brightness + self.wheel * (1.0 - self.settings.brightness);
        self.bells[index] = Bell {
            freq_hz,
            carrier: 0.0,
            modulator: 0.0,
            octave: 0.0,
            env: 0.00001,
            glass: (0.6 + 2.4 * brightness) * (0.4 + 0.6 * velocity),
            attack: 0.0,
            velocity,
            decay: (-1.0 / (decay_s * self.sample_rate)).exp(),
            // Each note has its own place between the speakers
            pan: 0.5 + 0.35 * (note as f32 * 2.1).sin(),
            strike: self.strikes,
        };
    }

    /// One stereo frame, before Volume
    pub fn process(&mut self) -> (f32, f32) {
        let gap = self.wheel_target - self.wheel;
        self.wheel =
            if gap.abs() < 1e-5 { self.wheel_target } else { self.wheel + gap * self.wheel_follow };
        self.smooth_bend();
        let bend = self.bend_ratio;
        let rate = self.sample_rate;
        let settings = &self.settings;

        let mut left = 0.0;
        let mut right = 0.0;
        for bell in &mut self.bells {
            if bell.env <= ENV_FLOOR {
                continue;
            }
            if bell.attack < 1.0 {
                bell.attack = (bell.attack + self.attack_step).min(1.0);
            }
            // The modulator and the octave partial are made from the same step, so the glass
            // keeps its shape on a bent bell
            let step = bell.freq_hz / rate * bend;
            advance(&mut bell.carrier, step);
            advance(&mut bell.modulator, step * 3.5);
            advance(&mut bell.octave, step * 2.0);
            let tone = (TAU * bell.carrier + bell.glass * sine(bell.modulator)).sin()
                + 0.18 * sine(bell.octave) * bell.glass;
            let sample = tone * bell.env * bell.attack * bell.velocity;
            // Full level until the strike has faded in, then the decay
            if bell.attack >= 1.0 {
                bell.env *= bell.decay;
            } else {
                bell.env = 1.0;
            }
            bell.glass *= self.glass_decay;
            left += sample * (1.0 - bell.pan);
            right += sample * bell.pan;
        }
        left *= 0.35;
        right *= 0.35;

        let target = if settings.delay_on { 1.0 } else { 0.0 };
        self.delay_gain += (target - self.delay_gain).clamp(-self.switch_step, self.switch_step);
        let target = if settings.reverb_on { 1.0 } else { 0.0 };
        self.reverb_gain += (target - self.reverb_gain).clamp(-self.switch_step, self.switch_step);

        let (echo_left, echo_right) = self.ping_pong(left, right);
        let settings = &self.settings;

        let (hall_left, hall_right) =
            self.hall.process((left + right) * 0.3 + (echo_left + echo_right) * 0.25);

        let wet = settings.reverb_mix * self.reverb_gain;
        let left = left * settings.dry + echo_left * settings.delay_mix + hall_left * wet;
        let right = right * settings.dry + echo_right * settings.delay_mix + hall_right * wet;
        (self.out_hps[0].process(left).high, self.out_hps[1].process(right).high)
    }

    /// Ping-pong delay: the bells go in on the left and bounce to the right and back. Returns
    /// the echoes of this frame, faded by the Delay switch
    fn ping_pong(&mut self, left: f32, right: f32) -> (f32, f32) {
        let settings = &self.settings;
        self.echo_time += (self.echo_time_target - self.echo_time) * self.echo_glide;
        self.echo_write = (self.echo_write + 1) & self.echo_mask;
        let whole = self.echo_time.ceil();
        let fraction = whole - self.echo_time;
        let position = self.echo_write + self.echo_left.len() - whole as usize;
        let (first, second) = (position & self.echo_mask, (position + 1) & self.echo_mask);
        let delayed_left =
            self.echo_left[first] * (1.0 - fraction) + self.echo_left[second] * fraction;
        let delayed_right =
            self.echo_right[first] * (1.0 - fraction) + self.echo_right[second] * fraction;
        // Each bounce is a little darker
        self.echo_damped[0] += (delayed_left - self.echo_damped[0]) * 0.35;
        self.echo_damped[1] += (delayed_right - self.echo_damped[1]) * 0.35;
        self.echo_left[self.echo_write] =
            (left + right) * 0.5 + self.echo_damped[1] * settings.delay_feedback;
        self.echo_right[self.echo_write] = self.echo_damped[0] * settings.delay_feedback;
        (self.echo_damped[0] * self.delay_gain, self.echo_damped[1] * self.delay_gain)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use suite_common::measure::{brightness, decay_time_s, peak, rms, zero_crossing_freq};

    const SAMPLE_RATE: f32 = 48000.0;

    /// Noise through the delay alone at `time_ms`, with its feedback and the darkening of
    /// each bounce: the left echoes, then the right
    pub(crate) fn echoes(time_ms: f32) -> (Vec<f32>, Vec<f32>) {
        let mut noise = suite_common::dsp::Noise::new(7);
        let input: Vec<f32> = (0..SAMPLE_RATE as usize).map(|_| 0.3 * noise.next()).collect();
        through_the_delay(time_ms, &input)
    }

    /// Where the first echo of an impulse lands, in ms, through the delay at `time_ms`
    pub(crate) fn first_echo_ms(time_ms: f32) -> f32 {
        let mut impulse = vec![0.0; (1.6 * SAMPLE_RATE) as usize];
        impulse[0] = 1.0;
        let (left, _) = through_the_delay(time_ms, &impulse);
        let first = (1..left.len()).max_by(|&a, &b| left[a].abs().total_cmp(&left[b].abs()));
        first.unwrap() as f32 / SAMPLE_RATE * 1000.0
    }

    /// `input`, in the middle, through the ping-pong delay at `time_ms`
    fn through_the_delay(time_ms: f32, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let settings =
            BellSettings { delay_ms: time_ms, delay_feedback: 0.45, ..BellSettings::default() };
        let mut bells = bells(&settings, SAMPLE_RATE);
        input.iter().map(|&sample| bells.ping_pong(sample, sample)).unzip()
    }

    /// The bells alone
    fn plain() -> BellSettings {
        BellSettings { delay_on: false, reverb_on: false, dry: 1.0, ..BellSettings::default() }
    }

    fn bells(settings: &BellSettings, sample_rate: f32) -> GlassBells {
        let mut bells = GlassBells::new();
        bells.set(settings);
        bells.set_sample_rate(sample_rate);
        bells
    }

    fn render(bells: &mut GlassBells, sample_rate: f32, seconds: f32) -> (Vec<f32>, Vec<f32>) {
        (0..(seconds * sample_rate) as usize).map(|_| bells.process()).unzip()
    }

    fn strike(
        settings: &BellSettings,
        note: u8,
        velocity: f32,
        seconds: f32,
    ) -> (Vec<f32>, Vec<f32>) {
        let mut bells = bells(settings, SAMPLE_RATE);
        bells.note_on(note, velocity);
        render(&mut bells, SAMPLE_RATE, seconds)
    }

    #[test]
    fn test_silent_until_a_note() {
        let mut bells = bells(&BellSettings::default(), SAMPLE_RATE);
        let (left, right) = render(&mut bells, SAMPLE_RATE, 0.2);
        assert!(left.iter().chain(&right).all(|&sample| sample == 0.0));
    }

    #[test]
    fn test_bells_are_in_tune_at_every_rate() {
        for sample_rate in [44100.0, 96000.0] {
            for note in [57u8, 69, 81] {
                let settings = BellSettings { decay_s: 8.0, ..plain() };
                let mut bells = bells(&settings, sample_rate);
                bells.note_on(note, 0.8);
                let (left, _) = render(&mut bells, sample_rate, 3.0);
                // Once the glass has gone the carrier is what is left
                let found = zero_crossing_freq(&left[(2.5 * sample_rate) as usize..], sample_rate);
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
    fn test_decay_follows_the_knob_and_low_bells_ring_longer() {
        let decay = |decay_s: f32, note: u8| {
            let settings = BellSettings { decay_s, ..plain() };
            decay_time_s(&strike(&settings, note, 0.8, decay_s * 3.0).0, SAMPLE_RATE, -40.0)
        };
        // The knob is the time the A above middle C takes to fall by 40 dB
        assert!((decay(1.0, 69) - 1.0).abs() < 0.15, "{} s", decay(1.0, 69));
        assert!((decay(3.0, 69) - 3.0).abs() < 0.4, "{} s", decay(3.0, 69));
        assert!(decay(1.0, 45) > decay(1.0, 69) * 1.3);
    }

    #[test]
    fn test_velocity_and_brightness_add_glass() {
        let glass = |brightness: f32, velocity: f32| {
            let settings = BellSettings { brightness, ..plain() };
            self::brightness(&strike(&settings, 60, velocity, 0.2).0)
        };
        assert!(glass(1.0, 0.8) > glass(0.0, 0.8) * 2.0);
        assert!(glass(0.45, 1.0) > glass(0.45, 0.2) * 1.3);
    }

    #[test]
    fn test_twelve_bells_ring_together_and_the_thirteenth_takes_the_oldest() {
        let mut bells = bells(&plain(), SAMPLE_RATE);
        for note in 60..72 {
            bells.note_on(note, 0.8);
        }
        assert!(bells.bells.iter().all(|bell| bell.env > ENV_FLOOR));
        bells.note_on(84, 0.8);
        assert_eq!(bells.bells[0].freq_hz, note_hz(84.0));
        assert_eq!(bells.bells[1].freq_hz, note_hz(61.0));
    }

    #[test]
    fn test_a_new_bell_takes_one_that_has_rung_out_before_one_that_rings() {
        // Eleven long bells around one short one, which is done first
        let mut bells = bells(&BellSettings { decay_s: 8.0, ..plain() }, SAMPLE_RATE);
        for note in 60..65 {
            bells.note_on(note, 0.8);
        }
        bells.set(&BellSettings { decay_s: DECAY_MIN_S, ..plain() });
        bells.note_on(96, 0.8);
        bells.set(&BellSettings { decay_s: 8.0, ..plain() });
        for note in 66..72 {
            bells.note_on(note, 0.8);
        }
        render(&mut bells, SAMPLE_RATE, 1.5);
        assert!(bells.bells[5].env <= ENV_FLOOR);
        assert_eq!(bells.bells.iter().filter(|bell| bell.env > ENV_FLOOR).count(), 11);

        bells.note_on(84, 0.8);
        assert_eq!(bells.bells[5].freq_hz, note_hz(84.0));
        assert_eq!(bells.bells.iter().filter(|bell| bell.env > ENV_FLOOR).count(), 12);
    }

    #[test]
    fn test_reset_stops_bells_and_tails_at_once() {
        let mut bells = bells(&BellSettings::default(), SAMPLE_RATE);
        bells.note_on(69, 0.8);
        render(&mut bells, SAMPLE_RATE, 1.0);
        bells.reset();
        let (left, right) = render(&mut bells, SAMPLE_RATE, 0.5);
        assert!(left.iter().chain(&right).all(|&sample| sample == 0.0));
    }

    #[test]
    fn test_delay_bounces_from_left_to_right() {
        let settings = BellSettings {
            reverb_on: false,
            dry: 0.0,
            delay_mix: 1.0,
            delay_ms: 400.0,
            decay_s: 0.3,
            ..BellSettings::default()
        };
        // A bell that sits in the middle
        let (left, right) = strike(&settings, 60, 0.8, 1.2);
        let window = |samples: &[f32], from: f32, to: f32| {
            rms(&samples[(from * SAMPLE_RATE) as usize..(to * SAMPLE_RATE) as usize])
        };

        // Nothing before the first echo, which is on the left; the second is on the right
        assert!(window(&left, 0.0, 0.35) < 1e-4 && window(&right, 0.0, 0.75) < 1e-4);
        assert!(window(&left, 0.4, 0.7) > 0.005);
        assert!(window(&right, 0.8, 1.1) > 0.002);
        assert!(window(&right, 0.8, 1.1) < window(&left, 0.4, 0.7));
    }

    #[test]
    fn test_switches_take_the_effects_away() {
        let tail = |settings: &BellSettings| {
            let (left, _) = strike(settings, 69, 0.8, 2.0);
            rms(&left[72000..])
        };
        let short = BellSettings { decay_s: 0.3, ..BellSettings::default() };
        let both_off = BellSettings { delay_on: false, reverb_on: false, ..short };
        assert!(tail(&short) > 0.001);
        assert!(tail(&both_off) < 1e-5, "{}", tail(&both_off));
    }

    #[test]
    fn test_reverb_decay_follows_the_knob() {
        let tail = |reverb_decay_s: f32| {
            let settings = BellSettings {
                delay_on: false,
                decay_s: 0.3,
                reverb_decay_s,
                ..BellSettings::default()
            };
            let (left, _) = strike(&settings, 69, 0.8, 4.0);
            rms(&left[144000..])
        };
        assert!(tail(8.0) > tail(1.0) * 20.0);
    }

    #[test]
    fn test_output_is_bounded_with_everything_up() {
        for sample_rate in [44100.0, 192000.0] {
            let settings = BellSettings {
                brightness: 1.0,
                decay_s: DECAY_MAX_S,
                attack_ms: ATTACK_MIN_MS,
                dry: 1.0,
                delay_on: true,
                delay_ms: DELAY_MIN_MS,
                delay_feedback: FEEDBACK_MAX,
                delay_mix: 1.0,
                reverb_on: true,
                reverb_decay_s: REVERB_DECAY_MAX_S,
                reverb_mix: 1.0,
                bend: BEND_DEFAULT,
            };
            let mut bells = bells(&settings, sample_rate);
            let mut output = Vec::new();
            for round in 0..4 {
                for note in 0..12 {
                    bells.note_on(48 + note * 3 + round, 1.0);
                }
                let (left, right) = render(&mut bells, sample_rate, 0.5);
                output.extend(left);
                output.extend(right);
            }
            assert!(output.iter().all(|sample| sample.is_finite()));
            assert!(peak(&output) < 12.0, "Peak {} at {} Hz", peak(&output), sample_rate);
        }
    }

    /// A bell struck once the wheel, set first, has settled
    fn struck_at_wheel(settings: &BellSettings, wheel: f32) -> Vec<f32> {
        let mut bells = bells(settings, SAMPLE_RATE);
        bells.set_wheel(wheel);
        render(&mut bells, SAMPLE_RATE, 0.5);
        bells.note_on(60, 0.8);
        render(&mut bells, SAMPLE_RATE, 0.2).0
    }

    #[test]
    fn test_wheel_at_zero_is_what_it_was_without_a_wheel() {
        let settings = BellSettings::default();
        let without = strike(&settings, 60, 0.8, 3.0);
        let mut touched = bells(&settings, SAMPLE_RATE);
        touched.set_wheel(0.0);
        touched.note_on(60, 0.8);
        assert!(without == render(&mut touched, SAMPLE_RATE, 3.0));
    }

    #[test]
    fn test_wheel_adds_glass_up_to_the_top() {
        let settings = BellSettings { brightness: 0.2, ..plain() };
        let glass = |wheel: f32| brightness(&struck_at_wheel(&settings, wheel));
        let levels: Vec<f32> = [0.0, 0.25, 0.5, 0.75, 1.0].into_iter().map(glass).collect();
        assert!(levels.windows(2).all(|pair| pair[1] > pair[0]), "{levels:?}");
        // A full wheel is the knob at the top, whatever the knob says
        let top = brightness(&strike(&BellSettings { brightness: 1.0, ..plain() }, 60, 0.8, 0.2).0);
        for knob in [0.0, 0.2, 0.9] {
            let at =
                brightness(&struck_at_wheel(&BellSettings { brightness: knob, ..plain() }, 1.0));
            assert!((at / top - 1.0).abs() < 0.01, "knob {knob}: {at} against {top}");
        }
    }

    #[test]
    fn test_a_bell_ringing_keeps_the_glass_it_was_struck_with() {
        let settings = plain();
        let mut still = bells(&settings, SAMPLE_RATE);
        let mut moved = bells(&settings, SAMPLE_RATE);
        for bells in [&mut still, &mut moved] {
            bells.note_on(60, 0.8);
            render(bells, SAMPLE_RATE, 0.05);
        }
        moved.set_wheel(1.0);
        assert!(render(&mut still, SAMPLE_RATE, 1.0) == render(&mut moved, SAMPLE_RATE, 1.0));
    }

    #[test]
    fn test_a_fast_move_of_the_wheel_is_followed_not_jumped_to() {
        let settings = BellSettings { brightness: 0.2, ..plain() };
        let soon = |samples: usize| {
            let mut bells = bells(&settings, SAMPLE_RATE);
            bells.set_wheel(1.0);
            for _ in 0..samples {
                bells.process();
            }
            bells.note_on(60, 0.8);
            brightness(&render(&mut bells, SAMPLE_RATE, 0.2).0)
        };
        assert!(soon(48) < soon(24000));
    }

    /// A bell of `note` for 3 s, with the bend wheel at `wheel` before the strike (`early`) or
    /// 0.2 s after it, read once the glass has gone: the carrier is what is left
    fn bent_pitch(bend: f32, sample_rate: f32, note: u8, wheel: f32, early: bool) -> f32 {
        let settings = BellSettings { decay_s: 8.0, bend, ..plain() };
        let mut bells = bells(&settings, sample_rate);
        if early {
            bells.set_bend_wheel(wheel);
        }
        bells.note_on(note, 0.8);
        if !early {
            render(&mut bells, sample_rate, 0.2);
            bells.set_bend_wheel(wheel);
        }
        let (left, _) = render(&mut bells, sample_rate, if early { 3.0 } else { 2.8 });
        zero_crossing_freq(&left[(2.5 * sample_rate) as usize - 1..], sample_rate)
    }

    #[test]
    fn test_the_bend_wheel_at_centre_is_what_it_was_without_one() {
        let settings = BellSettings::default();
        let without = strike(&settings, 60, 0.8, 3.0);
        let mut touched = bells(&settings, SAMPLE_RATE);
        touched.set_bend_wheel(0.0);
        touched.note_on(60, 0.8);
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
    fn test_a_ringing_bell_bends_by_the_bend_range_at_every_rate() {
        for sample_rate in [44100.0, 48000.0, 96000.0] {
            for (bend, wheel) in [(2.0, 1.0), (2.0, -1.0), (12.0, 1.0), (12.0, -1.0), (5.0, 0.5)] {
                let want = note_hz(69.0 + wheel * bend);
                // Struck at the bent place, and struck before the bend
                for early in [true, false] {
                    let found = bent_pitch(bend, sample_rate, 69, wheel, early);
                    assert!(
                        (found / want - 1.0).abs() < 0.003,
                        "Bend {bend}, wheel {wheel}, early {early} at {sample_rate} Hz: {found} not {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn test_a_bent_bell_keeps_the_shape_of_its_glass() {
        // The modulator is at 3.5 times the carrier and the octave at 2, bent or not: one step
        // of each, as the bell advances, is in that ratio
        for wheel in [-1.0, 0.0, 1.0] {
            let settings = BellSettings { bend: 12.0, ..plain() };
            let mut bells = bells(&settings, SAMPLE_RATE);
            bells.set_bend_wheel(wheel);
            render(&mut bells, SAMPLE_RATE, 0.5);
            bells.note_on(60, 0.8);
            render(&mut bells, SAMPLE_RATE, 0.01);
            let phases = |bells: &GlassBells| {
                let bell = bells.bells.iter().find(|bell| bell.env > ENV_FLOOR).unwrap();
                (bell.carrier, bell.modulator, bell.octave)
            };
            let (c0, m0, o0) = phases(&bells);
            bells.process();
            let (c1, m1, o1) = phases(&bells);
            let step = |a: f32, b: f32| (b - a).rem_euclid(1.0);
            let carrier = step(c0, c1);
            assert!((carrier - note_hz(60.0) * 2.0f32.powf(wheel) / SAMPLE_RATE).abs() < 1e-5);
            assert!((step(m0, m1) / carrier - 3.5).abs() < 1e-3, "wheel {wheel}");
            assert!((step(o0, o1) / carrier - 2.0).abs() < 1e-3, "wheel {wheel}");
        }
    }

    #[test]
    fn test_a_bell_struck_before_the_bend_bends_and_one_after_comes_back() {
        let settings = BellSettings { bend: 12.0, decay_s: 8.0, ..plain() };
        let mut bells = bells(&settings, SAMPLE_RATE);
        bells.note_on(60, 0.8);
        render(&mut bells, SAMPLE_RATE, 0.2);
        bells.set_bend_wheel(1.0);
        render(&mut bells, SAMPLE_RATE, 0.2);
        assert_eq!(bells.bend_ratio, 2.0);
        bells.set_bend_wheel(0.0);
        render(&mut bells, SAMPLE_RATE, 0.5);
        assert_eq!(bells.bend_ratio, 1.0);
    }

    #[test]
    fn test_the_highest_bell_bent_all_the_way_up_stays_under_nyquist() {
        // Note 96 (2093 Hz), the top of the range, at +12 st: its modulator is at 3.5 times
        let sample_rate = 44100.0;
        let settings = BellSettings { bend: BEND_MAX as f32, ..plain() };
        let mut bells = bells(&settings, sample_rate);
        bells.set_bend_wheel(1.0);
        render(&mut bells, sample_rate, 0.1);
        let modulator_hz = note_hz(96.0) * bells.bend_ratio * 3.5;
        assert!(modulator_hz < sample_rate / 2.0, "{modulator_hz} Hz");
    }

    /// The click and step test of the bend, written before its smoothing: a wheel that jumps from
    /// 0 to 1 in one sample must not make a step in the signal bigger than the bent signal's own
    /// at rest, and its pitch must not jump from one period to the next by the whole bend
    #[test]
    fn test_the_bend_moves_the_pitch_smoothly() {
        for sample_rate in [44100.0, 192000.0] {
            for bend in [BEND_MIN as f32, BEND_MAX as f32] {
                let settings = BellSettings { bend, decay_s: DECAY_MAX_S, ..plain() };
                let jump = |samples: &[f32]| {
                    samples.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
                };
                // Past the glass, so that what moves is the carrier
                let mut moving = bells(&settings, sample_rate);
                moving.note_on(57, 0.8);
                render(&mut moving, sample_rate, 2.5);
                moving.set_bend_wheel(1.0);
                let during = render(&mut moving, sample_rate, 0.1).0;
                let mut steady = bells(&settings, sample_rate);
                steady.set_bend_wheel(1.0);
                steady.note_on(57, 0.8);
                render(&mut steady, sample_rate, 2.5);
                let steady = render(&mut steady, sample_rate, 0.1).0;
                assert!(
                    jump(&during) < jump(&steady) * 1.05,
                    "Step {} against {} at {sample_rate} Hz, bend {bend}",
                    jump(&during),
                    jump(&steady)
                );

                let crossings: Vec<f32> = during
                    .windows(2)
                    .enumerate()
                    .filter(|(_, w)| w[0] <= 0.0 && w[1] > 0.0)
                    .map(|(i, w)| i as f32 + w[0] / (w[0] - w[1]))
                    .collect();
                let periods: Vec<f32> = crossings.windows(2).map(|c| c[1] - c[0]).collect();
                assert!(periods.len() > 10);
                let all = (bend / 12.0).exp2();
                let biggest = periods.windows(2).map(|p| p[0] / p[1]).fold(1.0f32, f32::max);
                assert!(
                    biggest - 1.0 < (all - 1.0) * 0.8,
                    "Periods change by {biggest} against the whole bend {all} at {sample_rate} Hz, bend {bend}"
                );
            }
        }
    }

    #[test]
    fn test_reset_leaves_the_bend_wheel_where_it_is() {
        let mut bells = bells(&plain(), SAMPLE_RATE);
        bells.set_bend_wheel(0.7);
        bells.reset();
        assert_eq!(bells.bend_wheel, 0.7);
        bells.set_bend_wheel(3.0);
        assert_eq!(bells.bend_wheel, 1.0);
    }

    #[test]
    fn test_output_is_bounded_with_the_wheel_at_both_ends() {
        for wheel in [0.0, 1.0] {
            let settings = BellSettings {
                brightness: 1.0,
                decay_s: DECAY_MAX_S,
                attack_ms: ATTACK_MIN_MS,
                dry: 1.0,
                delay_on: true,
                delay_ms: DELAY_MIN_MS,
                delay_feedback: FEEDBACK_MAX,
                delay_mix: 1.0,
                reverb_on: true,
                reverb_decay_s: REVERB_DECAY_MAX_S,
                reverb_mix: 1.0,
                bend: BEND_DEFAULT,
            };
            let mut bells = bells(&settings, 44100.0);
            bells.set_wheel(wheel);
            let mut output = Vec::new();
            for round in 0..4 {
                for note in 0..12 {
                    bells.note_on(48 + note * 3 + round, 1.0);
                }
                let (left, right) = render(&mut bells, 44100.0, 0.5);
                output.extend(left);
                output.extend(right);
            }
            assert!(output.iter().all(|sample| sample.is_finite()));
            assert!(peak(&output) < 12.0, "Peak {} at wheel {wheel}", peak(&output));
        }
    }

    #[test]
    fn test_reset_leaves_the_wheel_where_it_is() {
        let mut bells = bells(&plain(), SAMPLE_RATE);
        bells.set_wheel(0.7);
        bells.reset();
        assert_eq!(bells.wheel_target, 0.7);
        bells.set_wheel(-1.0);
        assert_eq!(bells.wheel_target, 0.0);
    }

    /// Level per note and the cost of twelve bells:
    ///   cargo test -p bells --release bells_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bells_report() {
        println!("{:<8}{:>8}{:>8}{:>12}{:>12}", "note", "peak", "rms", "decay (s)", "brightness");
        for note in [48u8, 60, 72, 84, 96] {
            let (left, right) = strike(&BellSettings::default(), note, 0.8, 12.0);
            let mono: Vec<f32> = left.iter().zip(&right).map(|(l, r)| (l + r) * 0.5).collect();
            println!(
                "{:<8}{:>8.3}{:>8.3}{:>12.2}{:>12.4}",
                note,
                peak(&mono),
                rms(&mono[..48000]),
                decay_time_s(&mono, SAMPLE_RATE, -40.0),
                brightness(&mono[..9600]),
            );
        }

        let mut bells = bells(&BellSettings::default(), SAMPLE_RATE);
        for note in 60..72 {
            bells.note_on(note, 0.8);
        }
        let frames = 96_000;
        let started = std::time::Instant::now();
        let mut sum = 0.0;
        for _ in 0..frames {
            sum += bells.process().0;
        }
        let per_frame_ns = started.elapsed().as_nanos() as f64 / frames as f64;
        println!(
            "\nTwelve bells at 48 kHz: {:.0} ns per frame ({:.2} % of a core) ({})",
            per_frame_ns,
            per_frame_ns * 48000.0 / 1e7,
            sum.is_finite()
        );
    }

    /// Writes target/renders/bells-wheel-0.wav, -50 and -100 for listening: the sparse line of
    /// `render_wavs` with the mod wheel at rest, half way and at the top, and with it moved up
    /// and down through it:
    ///   cargo test -p bells --release render_wheel_wavs -- --ignored
    #[test]
    #[ignore]
    fn render_wheel_wavs() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
        std::fs::create_dir_all(&dir).unwrap();
        let line: [(f32, u8, f32); 14] = [
            (0.0, 76, 0.7),
            (1.5, 83, 0.5),
            (3.0, 79, 0.6),
            (4.0, 88, 0.45),
            (6.0, 81, 0.6),
            (7.5, 76, 0.5),
            (8.0, 74, 0.7),
            (9.5, 81, 0.5),
            (11.0, 78, 0.6),
            (12.0, 86, 0.45),
            (14.0, 81, 0.55),
            (15.0, 69, 0.6),
            (16.0, 76, 0.7),
            (16.0, 64, 0.5),
        ];
        let samples_per_beat = SAMPLE_RATE * 60.0 / 72.0;
        let length = (16.0 * samples_per_beat) as usize + SAMPLE_RATE as usize * 10;
        let volume = suite_common::dsp::db_to_gain(VOLUME_DEFAULT_DB);
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        for (name, wheel, sweep) in [
            ("bells-wheel-0", 0.0, false),
            ("bells-wheel-50", 0.5, false),
            ("bells-wheel-100", 1.0, false),
            ("bells-wheel-sweep", 0.0, true),
        ] {
            let mut bells = bells(&BellSettings::default(), SAMPLE_RATE);
            bells.set_wheel(wheel);
            let mut writer =
                hound::WavWriter::create(dir.join(format!("{name}.wav")), spec).unwrap();
            let mut next = 0;
            for sample in 0..length {
                if sweep {
                    // Up over the first 8 beats and back down over the next 8
                    let at = (sample as f32 / samples_per_beat / 8.0).min(2.0);
                    bells.set_wheel(if at < 1.0 { at } else { (2.0 - at).max(0.0) });
                }
                while next < line.len() && (line[next].0 * samples_per_beat) as usize <= sample {
                    bells.note_on(line[next].1, line[next].2);
                    next += 1;
                }
                let (left, right) = bells.process();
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

    /// Writes target/renders/bells.wav for listening:
    ///   cargo test -p bells --release render_wavs -- --ignored
    #[test]
    #[ignore]
    fn render_wavs() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
        std::fs::create_dir_all(&dir).unwrap();

        // A sparse line over two chords: (beat, note, velocity)
        let line: [(f32, u8, f32); 14] = [
            (0.0, 76, 0.7),
            (1.5, 83, 0.5),
            (3.0, 79, 0.6),
            (4.0, 88, 0.45),
            (6.0, 81, 0.6),
            (7.5, 76, 0.5),
            (8.0, 74, 0.7),
            (9.5, 81, 0.5),
            (11.0, 78, 0.6),
            (12.0, 86, 0.45),
            (14.0, 81, 0.55),
            (15.0, 69, 0.6),
            (16.0, 76, 0.7),
            (16.0, 64, 0.5),
        ];
        let samples_per_beat = SAMPLE_RATE * 60.0 / 72.0;
        let length = (16.0 * samples_per_beat) as usize + SAMPLE_RATE as usize * 10;
        let volume = suite_common::dsp::db_to_gain(VOLUME_DEFAULT_DB);

        let mut bells = bells(&BellSettings::default(), SAMPLE_RATE);
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: SAMPLE_RATE as u32,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(dir.join("bells.wav"), spec).unwrap();
        let mut next = 0;
        for sample in 0..length {
            while next < line.len() && (line[next].0 * samples_per_beat) as usize <= sample {
                bells.note_on(line[next].1, line[next].2);
                next += 1;
            }
            let (left, right) = bells.process();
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
