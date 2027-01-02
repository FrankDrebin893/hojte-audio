//! Swell pedal: fades every note in, so the pick is not heard and the guitar sings like a bow on
//! a string. Three dials: Rise is how long a note takes to come up, Sens how softly it can be
//! picked and still be taken for a new one, and Level.
//!
//! The pedal follows the guitar as it arrives at the plugin (`Effect::hear`) and not what reaches
//! it, so it tells one note from the next just as well behind a fuzz or a high gain amp, where
//! the level stays the same from note to note. What it does to the sound is one gain: on a pick
//! (`strike.rs`) it shuts, which takes `SHUT_MS`, and opens again over Rise. The pick is over
//! before anybody can know that it has begun, so the signal is held back `HOLD_BACK_MS` and the
//! gain is shut when it comes. When the guitar has gone quiet the pedal shuts too, and whatever
//! is played next comes up from silence, whether it sounds like a pick or not

use crate::dsp::filters::OnePoleHp;
use crate::dsp::{db_to_gain, lerp, smoothing_coeff};
use crate::effect::{Effect, EffectSettings, Rates, CHUNK};
use crate::order::Zone;
use crate::pitch::LATENCY_MS;
use crate::slots::MAX_PER_KIND;
use crate::strike::Strikes;

/// How long a note takes to come up with Rise at 0 and at 10, in ms
pub const RISE_MS: [f32; 2] = [40.0, 2000.0];

/// The gain on the way up is the share of Rise that has passed to this power: to the ear, and to
/// an amp that flattens what is loud, a straight line would be up almost at once
const RISE_POWER: f32 = 2.5;

/// How much a look at the guitar must be like a pick (`Strikes::listen`) with Sens at 0 and at 10
const PICK_STRENGTH: [f32; 2] = [14.0, 3.5];

/// The guitar has gone quiet under this level with Sens at 0 and at 10, in dBFS
const QUIET_DB: [f32; 2] = [-44.0, -72.0];

/// A guitar that has gone quiet is heard again this much over that level
const BACK_DB: f32 = 4.0;

/// How long the guitar has to be quiet before the pedal shuts
const QUIET_MS: f32 = 80.0;

/// How long the pedal takes to shut for a quiet guitar
const FALL_MS: f32 = 150.0;

/// How long the guitar's level is averaged, for whether it is quiet
const QUIET_LEVEL_MS: f32 = 5.0;

/// What is under this is not a string and does not count for that level
const RUMBLE_HZ: f32 = 70.0;

/// How long the gain takes to shut on a pick
const SHUT_MS: f32 = 2.5;

/// How much later than the guitar the signal leaves the pedal. Not given to the pedals behind it
/// (`Effect::front_lag`, `Effect::back_lag`), on purpose: a second Swell there is that much early,
/// but the chain would play the gate again over the fade
const HOLD_BACK_MS: f32 = 3.0;

/// The guitar is looked at this often, in ms
const LOOK_MS: f32 = 0.5;

/// The longest the pedal's input may come after the guitar, in ms: as many pitch pedals in front
/// of it as the chain can hold, each as late as its Tracking goes
const MOST_LAG_MS: f32 = MAX_PER_KIND as f32 * (LATENCY_MS[1] + 5.0);

/// The Level dial turns the output down and up by this much around its middle, in dB
pub const LEVEL_DB: f32 = 12.0;

/// Crossfade to and from the untouched signal when the pedal is switched
const FADE_MS: f32 = 10.0;

/// How fast the level follows its dial
const LEVEL_SMOOTH_MS: f32 = 20.0;

/// The level has reached its dial when it is this close to it
const LEVEL_SETTLED: f32 = 1e-5;

/// What the pedal is told: its switch and its dials, 0.0 to 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwellSettings {
    pub on: bool,
    pub rise: f32,
    pub sens: f32,
    pub level: f32,
}

impl Default for SwellSettings {
    fn default() -> Self {
        Self { on: false, rise: 0.5, sens: 0.5, level: 0.5 }
    }
}

impl EffectSettings for SwellSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

/// Rise in ms at a position of its dial
pub fn rise_ms(rise: f32) -> f32 {
    RISE_MS[0] * (RISE_MS[1] / RISE_MS[0]).powf(rise)
}

/// Where the gain is, and where it is going
#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    /// Shut, until something is heard
    Shut,
    /// On the way down to nothing for a new note: the samples left, and the gain it began from
    Closing { left: u32, from: f32 },
    /// Coming up, or up: the share of Rise that has passed
    Up { share: f32 },
    /// The guitar has gone quiet: the share of `FALL_MS` left, and the gain it began from
    Falling { left: f32, from: f32 },
}

/// The gain of the pedal: what the guitar says it is to be
struct Follower {
    sample_rate: f32,
    strikes: Strikes,
    rumble: OnePoleHp,
    // The guitar's power, and how long it has been quiet, in samples
    power: f32,
    power_coeff: f32,
    quiet_for: u32,
    quiet_len: u32,
    shut_len: u32,
    fall_step: f32,
    moving: Move,
    gain: f32,
}

impl Follower {
    fn new() -> Self {
        Self {
            sample_rate: 44_100.0,
            strikes: Strikes::new(),
            rumble: OnePoleHp::new(),
            power: 0.0,
            power_coeff: 1.0,
            quiet_for: 0,
            quiet_len: 1,
            shut_len: 1,
            fall_step: 1.0,
            moving: Move::Up { share: 1.0 },
            gain: 1.0,
        }
    }

    fn set_sample_rate(&mut self, sample_rate: f32) {
        let samples = |ms: f32| ((ms * 0.001 * sample_rate).round() as u32).max(1);
        self.sample_rate = sample_rate;
        self.rumble.set(RUMBLE_HZ, sample_rate);
        self.power_coeff = smoothing_coeff(QUIET_LEVEL_MS, sample_rate);
        self.quiet_len = samples(QUIET_MS);
        self.shut_len = samples(SHUT_MS);
        self.fall_step = 1.0 / samples(FALL_MS) as f32;
        self.reset();
    }

    /// Up, as a pedal that is switched on finds it: a note that rings rings on, and the next one
    /// fades in
    fn reset(&mut self) {
        let look_len = (LOOK_MS * 0.001 * self.sample_rate).round().max(1.0) as usize;
        self.strikes.reset(self.sample_rate, look_len);
        self.rumble.reset();
        self.power = 0.0;
        self.quiet_for = 0;
        self.moving = Move::Up { share: 1.0 };
        self.gain = 1.0;
    }

    /// The gain for each sample of `guitar`
    fn follow(&mut self, settings: &SwellSettings, guitar: &[f32], gains: &mut [f32]) {
        let sens = settings.sens.clamp(0.0, 1.0);
        let pick = PICK_STRENGTH[0] * (PICK_STRENGTH[1] / PICK_STRENGTH[0]).powf(sens);
        let quiet_db = lerp(QUIET_DB[0], QUIET_DB[1], sens);
        let quiet = 10.0f32.powf(quiet_db / 10.0);
        let back = 10.0f32.powf((quiet_db + BACK_DB) / 10.0);
        let rise = rise_ms(settings.rise.clamp(0.0, 1.0));
        let rise_step = 1.0 / (rise * 0.001 * self.sample_rate);

        for (&sample, gain) in guitar.iter().zip(gains) {
            let heard = self.rumble.process(sample);
            self.power += self.power_coeff * (heard * heard - self.power);
            self.quiet_for = if self.power < quiet { self.quiet_for.saturating_add(1) } else { 0 };
            let picked = self.strikes.listen(sample).is_some_and(|strength| strength > pick);
            self.step(picked, self.power > back, rise_step);
            *gain = self.gain;
        }
    }

    fn step(&mut self, picked: bool, heard: bool, rise_step: f32) {
        self.moving = match self.moving {
            // On the way down already: the pick is the same one
            Move::Closing { left, from } => Move::Closing { left: left - 1, from },
            Move::Shut if heard => Move::Up { share: 0.0 },
            Move::Shut => Move::Shut,
            Move::Up { .. } | Move::Falling { .. } if picked => {
                Move::Closing { left: self.shut_len, from: self.gain }
            }
            // Louder again without a pick, as on a slide: on from where the gain is
            Move::Falling { .. } if heard => Move::Up { share: self.gain.powf(1.0 / RISE_POWER) },
            Move::Falling { left, from } => Move::Falling { left: left - self.fall_step, from },
            Move::Up { .. } if self.quiet_for >= self.quiet_len => {
                Move::Falling { left: 1.0, from: self.gain }
            }
            Move::Up { share } => Move::Up { share: (share + rise_step).min(1.0) },
        };
        let eased = |share: f32| share * share * (3.0 - 2.0 * share);
        self.gain = match self.moving {
            Move::Shut => 0.0,
            Move::Closing { left: 0, .. } => {
                self.moving = Move::Up { share: 0.0 };
                0.0
            }
            Move::Closing { left, from } => from * eased(left as f32 / self.shut_len as f32),
            Move::Falling { left, .. } if left <= 0.0 => {
                self.moving = Move::Shut;
                0.0
            }
            Move::Falling { left, from } => from * eased(left),
            Move::Up { share } if share >= 1.0 => 1.0,
            Move::Up { share } => share.powf(RISE_POWER),
        };
    }
}

pub struct Swell {
    // What the pedal was told last, which the guitar is followed with
    told: SwellSettings,
    follower: Follower,
    // The follower's gains, the newest just before `at`: read behind by what the pedal's input
    // comes later than the guitar. At the host's rate
    gains: Vec<f32>,
    at: usize,
    lag: usize,
    // The gain the signal was last given, which moves by no more than `most_step` a sample,
    // whatever happens to the lag
    gain: f32,
    most_step: f32,
    // The signal, held back: a line a channel, as long as the hold at the highest rate
    lines: [Vec<f32>; 2],
    line_at: usize,
    hold_back: usize,
    // What is still to be filled of the lines after the pedal has woken up
    to_fill: usize,
    // Samples the pedal is called with per sample of the host's rate
    factor: usize,
    level: f32,
    level_coeff: f32,
    // Share of the pedal in its output: 0.0 switched off, 1.0 on
    mix: f32,
    fade_step: f32,
    // Off and faded out: the signal is left alone, and the guitar not listened to
    idle: bool,
}

impl Swell {
    /// As after a long time switched off
    fn rest(&mut self) {
        self.mix = 0.0;
        self.idle = true;
    }

    /// False if the block is to be left alone. Wakes a pedal that was idle and is switched on
    fn awake(&mut self, settings: &SwellSettings) -> bool {
        if self.idle && settings.on {
            self.follower.reset();
            self.gains.fill(1.0);
            self.gain = 1.0;
            for line in &mut self.lines {
                line.fill(0.0);
            }
            self.to_fill = self.hold_back;
            self.level = level_gain(settings);
            self.idle = false;
        }
        !self.idle
    }

    fn play<const N: usize>(&mut self, settings: &SwellSettings, mut channels: [&mut [f32]; N]) {
        if !self.awake(settings) {
            return;
        }
        let level = level_gain(settings);
        let len = channels[0].len();
        let heard = len / self.factor;
        let room = self.gains.len();
        let lag = self.lag.min(room - CHUNK - 1);
        // The gain at the host's sample number `index` of the block, 0 for the one before it
        let follower =
            |gains: &[f32], index: usize| gains[(self.at + room - heard - 1 - lag + index) % room];
        let (mut from, mut to) = (0.0, 0.0);
        for index in 0..len {
            let part = index % self.factor;
            if part == 0 {
                from = follower(&self.gains, index / self.factor);
                to = follower(&self.gains, index / self.factor + 1);
            }
            let wanted = lerp(from, to, (part + 1) as f32 / self.factor as f32);
            self.gain += (wanted - self.gain).clamp(-self.most_step, self.most_step);
            self.level += self.level_coeff * (level - self.level);
            if (level - self.level).abs() < LEVEL_SETTLED {
                self.level = level;
            }
            self.mix = if !settings.on {
                (self.mix - self.fade_step).max(0.0)
            } else if self.to_fill == 0 {
                (self.mix + self.fade_step).min(1.0)
            } else {
                // The lines do not hold the signal yet
                self.to_fill -= 1;
                self.mix
            };
            let gain = self.gain * self.level;
            for (channel, line) in channels.iter_mut().zip(&mut self.lines) {
                let sample = channel[index];
                let held = std::mem::replace(&mut line[self.line_at], sample);
                let wet = held * gain;
                channel[index] =
                    if self.mix >= 1.0 { wet } else { sample + self.mix * (wet - sample) };
            }
            self.line_at = if self.line_at + 1 >= self.hold_back { 0 } else { self.line_at + 1 };
            if self.mix == 0.0 && !settings.on {
                self.idle = true;
                break;
            }
        }
    }
}

fn level_gain(settings: &SwellSettings) -> f32 {
    db_to_gain(lerp(-LEVEL_DB, LEVEL_DB, settings.level.clamp(0.0, 1.0)))
}

impl Effect for Swell {
    type Settings = SwellSettings;

    fn new() -> Self {
        Self {
            told: SwellSettings::default(),
            follower: Follower::new(),
            gains: vec![1.0; 2 * CHUNK],
            at: 0,
            lag: 0,
            gain: 1.0,
            most_step: 1.0,
            lines: [vec![0.0], vec![0.0]],
            line_at: 0,
            hold_back: 1,
            to_fill: 0,
            factor: 1,
            level: 1.0,
            level_coeff: 1.0,
            mix: 0.0,
            fade_step: 1.0,
            idle: true,
        }
    }

    fn set_sample_rate(&mut self, rates: Rates) {
        let hold = |rate: f32| (HOLD_BACK_MS * 0.001 * rate).round() as usize;
        self.follower.set_sample_rate(rates.host);
        self.gains = vec![1.0; (MOST_LAG_MS * 0.001 * rates.host).ceil() as usize + 2 * CHUNK];
        self.at = 0;
        self.lines = std::array::from_fn(|_| vec![0.0; hold(rates.oversampled)]);
        self.set_up(Zone::Front, rates);
    }

    fn set_up(&mut self, zone: Zone, rates: Rates) {
        let rate = rates.in_zone(zone);
        self.factor = (rate / rates.host).round() as usize;
        self.hold_back = (HOLD_BACK_MS * 0.001 * rate).round() as usize;
        self.line_at = 0;
        // The steepest the eased way down is
        self.most_step = 1.5 / (SHUT_MS * 0.001 * rate);
        self.level_coeff = smoothing_coeff(LEVEL_SMOOTH_MS, rate);
        self.fade_step = 1.0 / (FADE_MS * 0.001 * rate);
        self.rest();
    }

    fn put_away(&mut self) {
        self.rest();
    }

    /// No tail: always idle
    fn is_idle(&self) -> bool {
        true
    }

    fn tell(&mut self, settings: Option<&SwellSettings>, _zone: Zone, _steps: u32, _snap: bool) {
        self.told = settings.copied().unwrap_or_default();
    }

    fn hear(&mut self, guitar: &[f32], lag: usize) {
        let settings = self.told;
        if !self.awake(&settings) {
            return;
        }
        let mut gains = [0.0f32; CHUNK];
        let gains = &mut gains[..guitar.len()];
        self.follower.follow(&settings, guitar, gains);
        for &mut gain in gains {
            self.gains[self.at] = gain;
            self.at = if self.at + 1 == self.gains.len() { 0 } else { self.at + 1 };
        }
        self.lag = lag;
    }

    fn process_front(&mut self, settings: &SwellSettings, block: &mut [f32]) {
        self.play(settings, [block]);
    }

    fn process_back(&mut self, settings: &SwellSettings, left: &mut [f32], right: &mut [f32]) {
        self.play(settings, [left, right]);
    }
}

#[cfg(test)]
mod tests;
