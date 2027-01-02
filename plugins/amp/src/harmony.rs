//! Harmony pedal: a second guitar beside yours that plays the same line a third higher, or
//! another interval, in the key of the song. Four dials, Key, Scale, Interval and Level, and Spread
//! and Loose on its More side.
//!
//! Your own guitar goes through untouched and on time. What is added is the harmony of the one
//! note you play: `listen.rs` hears which note that is, `scale.rs` says how far its harmony is from
//! it in the key, and `voice.rs` plays it. A chord has no one note, so the harmony rests

mod listen;
mod scale;
#[cfg(test)]
mod tests;
mod voice;

pub use scale::{Interval, Key, Scale};

use crate::delay::soft_limit;
use crate::effect::{Effect, EffectSettings, Rates};
use crate::mods::lfo::Lfo;
use crate::mods::line::ModLine;
use crate::mods::{Dial, Fade};
use crate::order::Zone;
use nih_plug::prelude::{Enum, EnumParam};
use scale::{Follower, Harmonies};
use std::sync::OnceLock;
use voice::{Played, Voice};

/// The harmony against the guitar with Level at 10. Halfway up, where the dial stands at first,
/// it is as loud as the guitar
const LOUDEST: f32 = 2.0;

/// With Spread at 10 the guitar is this much louder in the left speaker than in the right one, and
/// the harmony the other way round. Not all the way: a mono track only has the left one
const SPREAD_DB: f32 = 12.0;
/// The guitar moves out of the middle when a harmony joins it, and back when it rests
const SPREAD_MS: f32 = 120.0;

/// Loose at 10: the second player comes in this much later than the harmony does by itself,
const LATE_MS: f32 = 18.0;
/// and wanders this far to either side of that, this often: up to 9 cents out of tune
const WANDER_MS: f32 = 1.5;
const WANDER_HZ: f32 = 0.55;
/// How fast the line behind Loose follows its dial: slowly, since the pitch bends while it does
const LOOSE_MS: f32 = 200.0;
/// The line reads between its samples, which it can from this many back
const LEAST_DELAY: f64 = 2.0;

/// What the pedal is told: its switch and its dials
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HarmonySettings {
    pub on: bool,
    pub key: Key,
    pub scale: Scale,
    pub interval: Interval,
    /// 0.0 to 1.0
    pub level: f32,
    /// The More side's, 0.0 for off: how far apart the two guitars stand behind the cabinet
    pub spread: f32,
    /// and how much the second one plays like another person
    pub loose: f32,
}

impl Default for HarmonySettings {
    fn default() -> Self {
        Self {
            on: false,
            key: at(0.5),
            scale: at(0.5),
            interval: at(0.5),
            level: 0.5,
            spread: 0.0,
            loose: 0.0,
        }
    }
}

impl EffectSettings for HarmonySettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

/// What a dial with steps says at `position` (0.0 to 1.0)
pub fn at<T: Enum>(position: f32) -> T {
    let last = T::variants().len() - 1;
    T::from_index((position.clamp(0.0, 1.0) * last as f32).round() as usize)
}

/// The dials with steps, for what the editor writes under them. They are no parameters of the
/// plugin: a slot's knobs are
pub struct Steps {
    pub key: EnumParam<Key>,
    pub scale: EnumParam<Scale>,
    pub interval: EnumParam<Interval>,
}

/// Made at the first call. Not for the audio thread
pub fn steps() -> &'static Steps {
    static STEPS: OnceLock<Steps> = OnceLock::new();
    STEPS.get_or_init(|| Steps {
        key: EnumParam::new("Key", at(0.5)),
        scale: EnumParam::new("Scale", at(0.5)),
        interval: EnumParam::new("Interval", at(0.5)),
    })
}

/// The pedal as the chain plays it, on whichever side it stands
pub struct Harmony {
    voice: Voice,
    // What the table was made from, and the table
    dials: (Key, Scale, Interval),
    harmonies: Harmonies,
    follower: Follower,
    // Loose: what the harmony is late by. One line a channel
    lines: [ModLine; 2],
    loose: Dial,
    wander: Lfo,
    late: f64,
    wide: f64,
    level: Dial,
    spread: Dial,
    fade: Fade,
    // Off and faded out: the signal is left alone
    idle: bool,
}

/// Gains for the near and the far speaker, `spread` (0.0 to 1.0) of the way out of the middle. The
/// power of both together stays
fn sides(spread: f32) -> (f32, f32) {
    if spread == 0.0 {
        return (1.0, 1.0);
    }
    let apart = 10.0f32.powf(0.05 * SPREAD_DB * spread);
    let far = (2.0 / (1.0 + apart * apart)).sqrt();
    (apart * far, far)
}

impl Harmony {
    /// The side it stands on and the rate it is called at. Does not allocate
    fn set_rate(&mut self, zone: Zone, rate: f32) {
        self.voice.set_up(zone, rate);
        self.wander.set_sample_rate(rate);
        self.late = LATE_MS as f64 * 0.001 * rate as f64;
        self.wide = WANDER_MS as f64 * 0.001 * rate as f64;
        self.loose.set_time(LOOSE_MS, rate);
        self.level.set_sample_rate(rate);
        self.spread.set_time(SPREAD_MS, rate);
        self.fade.set_sample_rate(rate);
        self.fall_idle();
    }

    fn fall_idle(&mut self) {
        self.fade.snap(false);
        self.idle = true;
    }

    /// Starts to listen. Nothing is heard yet, so there is nothing to glide from
    fn wake(&mut self, settings: &HarmonySettings) {
        self.voice.reset();
        self.lines.iter_mut().for_each(|line| line.keep_newest(0));
        self.wander.reset();
        self.wander.snap(WANDER_HZ);
        self.level.snap(settings.level);
        self.loose.snap(settings.loose);
        self.spread.snap(0.0);
        self.idle = false;
    }

    /// Adds the harmony to a block in place
    fn process<const CHANNELS: usize>(
        &mut self,
        settings: &HarmonySettings,
        mut channels: [&mut [f32]; CHANNELS],
    ) {
        if self.idle {
            if !settings.on {
                return;
            }
            self.wake(settings);
        }
        let dials = (settings.key, settings.scale, settings.interval);
        if dials != self.dials {
            self.dials = dials;
            self.harmonies = Harmonies::new(dials.0, dials.1, dials.2);
        }
        for index in 0..channels[0].len() {
            let mut input = [0.0; CHANNELS];
            for (input, channel) in input.iter_mut().zip(&channels) {
                *input = channel[index];
            }
            let (follower, harmonies) = (&mut self.follower, &self.harmonies);
            let harmony = self.voice.process(input, &mut |Played { pitch, struck, ms }| {
                if struck {
                    follower.strike(harmonies, pitch)
                } else {
                    follower.follow(harmonies, pitch, ms)
                }
            });

            let fade = self.fade.next(settings.on);
            let level = LOUDEST * self.level.next(settings.level) * fade;
            let loose = self.loose.next(settings.loose) as f64;
            self.wander.step(WANDER_HZ);
            let wander = self.wide * (1.0 + self.wander.sine(0.0) as f64);
            let delay = LEAST_DELAY + loose * (self.late + wander);
            let apart = if CHANNELS == 2 && self.voice.plays() { settings.spread } else { 0.0 };
            let (near, far) = sides(self.spread.next(apart) * fade);

            for (number, channel) in channels.iter_mut().enumerate() {
                let line = &mut self.lines[number];
                let late = line.read(delay);
                line.push(harmony[number]);
                let (own, others) = if number == 0 { (near, far) } else { (far, near) };
                channel[index] = own * input[number] + soft_limit(others * level * late);
            }
        }
        if !settings.on && self.fade.is_out() {
            self.fall_idle();
        }
    }
}

impl Effect for Harmony {
    type Settings = HarmonySettings;

    fn new() -> Self {
        let HarmonySettings { key, scale, interval, .. } = HarmonySettings::default();
        Self {
            voice: Voice::new(),
            dials: (key, scale, interval),
            harmonies: Harmonies::new(key, scale, interval),
            follower: Follower::new(),
            lines: [(); 2].map(|_| ModLine::new(LATE_MS + 2.0 * WANDER_MS)),
            loose: Dial::new(),
            wander: Lfo::new(),
            late: 0.0,
            wide: 0.0,
            level: Dial::new(),
            spread: Dial::new(),
            fade: Fade::new(),
            idle: true,
        }
    }

    fn set_sample_rate(&mut self, rates: Rates) {
        self.voice.make_room(rates.host.max(rates.oversampled));
        self.set_up(Zone::Front, rates);
    }

    fn set_up(&mut self, zone: Zone, rates: Rates) {
        self.set_rate(zone, rates.in_zone(zone));
    }

    fn put_away(&mut self) {
        self.fall_idle();
    }

    fn is_idle(&self) -> bool {
        self.idle
    }

    fn process_front(&mut self, settings: &HarmonySettings, block: &mut [f32]) {
        self.process(settings, [block]);
    }

    fn process_back(&mut self, settings: &HarmonySettings, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        self.process(settings, [&mut left[..len], &mut right[..len]]);
    }
}
