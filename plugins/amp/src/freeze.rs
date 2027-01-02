//! Freeze pedal: holds a chord or a note for as long as it is switched on, to play over.
//!
//! What is held is what rings when the pedal is switched on. Where nothing rings, or a new chord is
//! struck in that moment, it is the chord that comes, read from just after the strike. Switched off
//! the chord fades, and switched on again the next one comes up while it does.
//!
//! - `strike.rs` finds the strikes, in the guitar as it arrives and not in what reaches the pedal,
//!   which behind a high-gain amp has none
//! - `freeze/chord.rs` reads the tones of the chord out of the last third of a second
//! - `freeze/pad.rs` plays them on, a sine each
//!
//! What goes through the pedal is left alone to the bit: the chord is added to it. In front of the
//! amp the pedal runs on one channel at the amp's oversampled rate, and the amp plays the held
//! chord and the solo together; behind the cabinet on two at the host's, where they stay apart.

mod chord;
mod pad;

use crate::delay::soft_limit;
use crate::dsp::filters::{Biquad, BiquadCoeffs};
use crate::dsp::{curve, db_to_gain, smoothing_coeff, Ramp};
use crate::effect::{Effect, EffectSettings, Rates};
use crate::order::Zone;
use crate::strike::Strikes;
use chord::{Chord, Reader, FULL};
use pad::{Pad, Shape, MOST};

/// The pedal listens at 44.1 to 48 kHz, whatever it is called at, and counts time there: a step of
/// the reading is done every `TICK` samples, and `HOP` is how often it decides
const TICK: usize = 64;
const TICKS: usize = 4;
const HOP: usize = TICK * TICKS;
/// The looks for strikes in a hop, and their length
const LOOKS: u64 = 8;
const LOOK: usize = HOP / LOOKS as usize;
/// What a look says at least where the strings are struck
const STRIKE: f32 = 7.0;
/// After a strike none is looked for in so many looks (60 to 65 ms): the strings of a chord are
/// struck one after the other, and are one strike
const STRUM_LOOKS: u64 = 90;

/// What is kept of what was played: the longest piece that is read, and what comes while it is
const KEPT: usize = FULL + 4096;

/// Chords that can be heard at once: the one that is held and those that still fade
const PADS: usize = 3;

/// In hops of 5.3 to 5.8 ms. What is left out after a strike, for the noise of the pick:
const SKIP: u64 = 10;
/// The piece a chord is read from
const WHOLE: u64 = (FULL / HOP) as u64;
/// What is enough of one where the next strike comes sooner
const SHORT: u64 = 34;
/// And where the strings are stopped
const SHORTEST: u64 = 18;
/// A strike is found a little late, so a piece that ends with the next one ends this much before
const FOUND_LATE: u64 = 3;
/// A strike this soon after the pedal was switched on (80 ms) is the chord that was meant: the foot
/// was early
const EARLY: u64 = 15;

/// Something rings while it is over this, in dBFS, and no further than `RINGS_UNDER_DB` under how
/// loud it was played lately
const RINGS_DB: f32 = -55.0;
const RINGS_UNDER_DB: f32 = 30.0;
/// The level is taken over this many hops (43 ms)
const LEVEL_HOPS: usize = 8;
/// How fast it is forgotten how loud it was played, in dB a second
const FORGET_DB_S: f32 = 2.0;

/// The held chord is as loud as it was played lately, however long it had rung when it was caught,
/// but made louder or quieter than it rang by no more than this
const GAIN_DB: [f32; 2] = [-3.0, 12.0];

/// Seconds the chord takes to come and to go with Fade at evenly spaced places from 0 to 10, as
/// the natural logarithm: 0.02, 0.2, 0.7, 2 and 6 s
const FADE_LN_S: [f32; 5] = [-3.912, -1.609, -0.357, 0.693, 1.792];

/// The gain with Level at 10. Level goes by the square, so 5 is a quarter of it: 6 dB under what
/// was played
const MOST_LEVEL: f32 = 2.0;

/// How fast the pedal follows its dials
const DIAL_SMOOTH_MS: f32 = 60.0;
/// A dial this close to where it is going has arrived
const DIAL_SETTLED: f32 = 1e-4;

/// What is over this is not listened to, in Hz, where the pedal is called at a higher rate than it
/// listens at
const LISTEN_HZ: f32 = 13_000.0;

/// What the pedal is told: its switch and its dials, 0.0 to 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreezeSettings {
    /// While on a chord is held, or waited for
    pub on: bool,
    /// How long the chord takes to come and to go
    pub fade: f32,
    /// Dark to bright, as it was caught at 0.5
    pub tone: f32,
    /// How much the held chord moves
    pub motion: f32,
    pub level: f32,
}

impl Default for FreezeSettings {
    fn default() -> Self {
        Self { on: false, fade: 0.5, tone: 0.5, motion: 0.5, level: 0.5 }
    }
}

impl EffectSettings for FreezeSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

/// What the pedal waits for while it is on and holds nothing yet
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wait {
    /// Nothing: it holds a chord, or is off
    Nothing,
    /// Something to ring
    ASound,
    /// Enough of the chord that was struck in this hop
    Chord(u64),
}

/// When the strings were last struck, in looks since it was reset
struct Struck {
    strikes: Strikes,
    looks: u64,
    last: Option<u64>,
}

impl Struck {
    fn new() -> Self {
        Self { strikes: Strikes::new(), looks: 0, last: None }
    }

    /// For a guitar at `sample_rate` that is looked at every `look_len` samples
    fn reset(&mut self, sample_rate: f32, look_len: usize) {
        self.strikes.reset(sample_rate, look_len);
        self.looks = 0;
        self.last = None;
    }

    fn hear(&mut self, guitar: &[f32]) {
        for &sample in guitar {
            let Some(strength) = self.strikes.listen(sample) else { continue };
            self.looks += 1;
            let strums = self.last.is_some_and(|last| self.looks - last < STRUM_LOOKS);
            if strength > STRIKE && !strums {
                self.last = Some(self.looks);
            }
        }
    }
}

/// Where the strings are struck in a whole recording, in seconds
#[cfg(test)]
pub fn strikes_s(guitar: &[f32], sample_rate: f32) -> Vec<f32> {
    let look_len = LOOK * (sample_rate / 48_000.0).round() as usize;
    let mut strikes = Struck::new();
    strikes.reset(sample_rate, look_len);
    let mut found = Vec::new();
    for look in guitar.chunks(look_len) {
        let before = strikes.last;
        strikes.hear(look);
        let new = strikes.last.filter(|_| strikes.last != before);
        found.extend(new.map(|look| (look as usize * look_len) as f32 / sample_rate));
    }
    found
}

pub struct Freeze {
    strikes: Struck,
    // How much later than the guitar arrives the pedal hears it, and the last strike it has heard,
    // in hops
    lag: u64,
    struck: Option<u64>,
    // What was played on each channel, at the rate it is listened to: a ring, the oldest at `at`
    kept: [Vec<f32>; 2],
    at: usize,
    // Both large, and so on the heap: every effect has the size of the largest one
    reader: Box<Reader>,
    pads: Vec<Pad>,
    // The reader has a chord and no pad is free for it yet
    ready: bool,

    channels: usize,
    // Samples the pedal is called with for one it listens to, and where it is among them
    every: usize,
    until_kept: usize,
    filters: [[Biquad; 2]; 2],
    // Samples the pedal is called with until the next tick, and ticks until the next hop
    until_tick: usize,
    until_hop: usize,
    hops: u64,

    // The power of the hop that is being played, of the last ones, and how loud it was lately
    power: f32,
    powers: [f32; LEVEL_HOPS],
    lately: f32,
    forget: f32,
    // The last hop in which nothing rang
    quiet: u64,

    on: bool,
    wait: Wait,
    // The hop the pedal was switched on in, until a strike soon after it was taken for the chord
    pressed: Option<u64>,
    // The hop in which something was read that was no chord: it is not read again before a strike
    unread: Option<u64>,

    shape: Shape,
    level: Ramp,
    level_dial: f32,
    dial_coeff: f32,
    sample_rate: f32,
    // The host's rate, and how many of its samples are one the pedal listens to
    host_rate: f32,
    of_host: usize,
}

impl Freeze {
    fn is_sounding(&self) -> bool {
        self.pads.iter().any(|pad| !pad.is_silent())
    }

    /// How much later than the guitar the pedal was told it hears it, in hops
    #[cfg(test)]
    pub fn lag_hops(&self) -> u64 {
        self.lag
    }

    /// As after a long time switched off. A pedal that is on waits for a chord again
    fn rest(&mut self) {
        for pad in &mut self.pads {
            pad.set_sample_rate(self.sample_rate);
        }
        self.reader.stop();
        self.ready = false;
        // The strikes and the hops are counted from the same moment
        self.strikes.reset(self.host_rate, LOOK * self.of_host);
        self.struck = None;
        for filter in self.filters.iter_mut().flatten() {
            filter.reset();
        }
        self.at = 0;
        self.until_kept = self.every;
        self.until_tick = TICK * self.every;
        self.until_hop = TICKS;
        self.hops = 0;
        self.power = 0.0;
        self.powers = [0.0; LEVEL_HOPS];
        self.lately = 0.0;
        self.quiet = 0;
        self.on = false;
        self.wait = Wait::Nothing;
        self.pressed = None;
        self.unread = None;
    }

    /// The switch and the dials, as they are read. A switch is followed at once
    fn follow(&mut self, settings: &FreezeSettings) {
        if settings.on == self.on {
            return;
        }
        self.on = settings.on;
        if self.on {
            self.wait = Wait::ASound;
            self.pressed = Some(self.hops);
            self.unread = None;
        } else {
            self.wait = Wait::Nothing;
            self.pressed = None;
            self.reader.stop();
            self.ready = false;
            self.pads.iter_mut().for_each(Pad::let_go);
        }
    }

    fn process(
        &mut self,
        settings: &FreezeSettings,
        left: &mut [f32],
        mut right: Option<&mut [f32]>,
    ) {
        self.follow(settings);
        let mut done = 0;
        while done < left.len() {
            let len = self.until_tick.min(left.len() - done).min(MOST);
            let left = &mut left[done..done + len];
            let right = right.as_deref_mut().map(|right| &mut right[done..done + len]);
            self.listen(left, right.as_deref());
            if self.is_sounding() {
                self.play(settings, left, right);
            }
            self.until_tick -= len;
            if self.until_tick == 0 {
                self.until_tick = TICK * self.every;
                self.tick(settings);
            }
            done += len;
        }
    }

    /// Keeps what is played
    fn listen(&mut self, left: &[f32], right: Option<&[f32]>) {
        for index in 0..left.len() {
            let mut heard = [left[index], right.map_or(0.0, |right| right[index])];
            if self.every > 1 {
                for (sample, filters) in heard.iter_mut().zip(&mut self.filters).take(self.channels)
                {
                    let [first, second] = filters;
                    *sample = second.process(first.process(*sample as f64)) as f32;
                }
            }
            self.until_kept -= 1;
            if self.until_kept > 0 {
                continue;
            }
            self.until_kept = self.every;
            for (kept, sample) in self.kept.iter_mut().zip(heard).take(self.channels) {
                kept[self.at] = sample;
                self.power += sample * sample;
            }
            self.at = (self.at + 1) % KEPT;
        }
    }

    /// Adds the held chords
    fn play(&mut self, settings: &FreezeSettings, left: &mut [f32], right: Option<&mut [f32]>) {
        let len = left.len();
        let seconds = curve(&FADE_LN_S, settings.fade).exp();
        let fade_step = 1.0 / (seconds * self.sample_rate);
        let mut held = [[0.0f32; MOST]; 2];
        let [held_left, held_right] = &mut held;
        for pad in &mut self.pads {
            let held_right = (self.channels == 2).then_some(&mut held_right[..len]);
            pad.add_to(fade_step, &mut held_left[..len], held_right);
        }
        let mut levels = [0.0f32; MOST];
        levels[..len].fill_with(|| self.level.next());
        for (block, held) in [Some(left), right].into_iter().flatten().zip(&held) {
            for ((sample, held), level) in block.iter_mut().zip(held).zip(&levels) {
                *sample += soft_limit(held * level);
            }
        }
    }

    /// What is done once in a while, between two samples
    fn tick(&mut self, settings: &FreezeSettings) {
        self.until_hop -= 1;
        let hop = self.until_hop == 0;
        if hop {
            self.until_hop = TICKS;
            self.hops += 1;
            self.measure();
            self.decide();
            self.follow_dials(settings);
        }
        match self.reader.step(&self.kept, self.at, TICK) {
            Some(true) => self.ready = true,
            Some(false) => {
                self.unread = Some(self.hops);
                self.wait = Wait::ASound;
            }
            None => {}
        }
        // A pad that starts now is told the way to the end of the hop, the others know it
        let started = if self.ready { self.start_a_pad() } else { None };
        let steps = self.until_hop * TICK * self.every;
        for (index, pad) in self.pads.iter_mut().enumerate() {
            if !pad.is_silent() && (hop || started == Some(index)) {
                pad.steer(self.shape, self.channels, steps);
            }
        }
    }

    /// How loud it is, and whether anything rings
    fn measure(&mut self) {
        let power = self.power / (HOP * self.channels) as f32;
        self.power = 0.0;
        self.powers[self.hops as usize % LEVEL_HOPS] = power;
        let level = (self.powers.iter().sum::<f32>() / LEVEL_HOPS as f32).sqrt();
        self.lately = (self.lately * self.forget).max(level);
        if level < db_to_gain(RINGS_DB).max(self.lately * db_to_gain(-RINGS_UNDER_DB)) {
            self.quiet = self.hops;
        }
    }

    /// Whether there is a chord to be read now, and if so from where to where
    fn decide(&mut self) {
        let now = self.hops;
        let heard = self.strikes.last.map(|look| look / LOOKS + self.lag);
        self.struck = heard.filter(|&struck| struck <= now).or(self.struck);
        let struck = self.struck;
        if let (Some(pressed), Some(struck)) = (self.pressed, struck) {
            if now > pressed + EARLY + 1 {
                self.pressed = None;
            } else if struck > pressed {
                // The chord that is being struck was meant, and not the one before it
                self.pressed = None;
                self.reader.stop();
                self.ready = false;
                for pad in self.pads.iter_mut().filter(|pad| !pad.is_falling()) {
                    pad.cut();
                }
                self.wait = Wait::Chord(struck);
            }
        }
        let rings = self.quiet != now;
        if self.wait == Wait::ASound && rings {
            let from = self.quiet.max(struck.unwrap_or(0));
            if self.unread.is_none_or(|unread| from > unread) {
                self.wait = Wait::Chord(from);
            }
        }
        let Wait::Chord(from) = self.wait else {
            return;
        };
        let begins = from + SKIP;
        let has = now.saturating_sub(begins);
        let next = struck.filter(|&struck| struck >= begins + SHORT);
        let (hops, ago) = if has >= WHOLE {
            (WHOLE, 0)
        } else if let Some(next) = next {
            (next - FOUND_LATE - begins, now - next + FOUND_LATE)
        } else if !rings {
            // The level says so this much later
            let ago = LEVEL_HOPS as u64;
            if has < SHORTEST + ago {
                self.wait = Wait::ASound;
                return;
            }
            (has - ago, ago)
        } else {
            return;
        };
        self.wait = Wait::Nothing;
        self.reader.start(hops as usize * HOP, ago as usize * HOP);
    }

    /// Gives the chord that was read to a pad. Where all still sound, the quietest makes room
    fn start_a_pad(&mut self) -> Option<usize> {
        let Some(free) = self.pads.iter().position(Pad::is_silent) else {
            let quietest = self.pads.iter_mut().min_by(|a, b| a.share().total_cmp(&b.share()));
            quietest.into_iter().for_each(Pad::cut);
            return None;
        };
        self.ready = false;
        let chord: &Chord = self.reader.chord();
        let gain = (self.lately / chord.rms().max(1e-9))
            .clamp(db_to_gain(GAIN_DB[0]), db_to_gain(GAIN_DB[1]));
        self.pads[free].start(chord, gain);
        Some(free)
    }

    /// Moves the dials a hop towards the settings, at once where nothing is heard
    fn follow_dials(&mut self, settings: &FreezeSettings) {
        let sounding = self.is_sounding();
        let coeff = if sounding { self.dial_coeff } else { 1.0 };
        let wanted = [settings.tone, settings.motion, settings.level];
        let dials = [&mut self.shape.tone, &mut self.shape.motion, &mut self.level_dial];
        for (dial, wanted) in dials.into_iter().zip(wanted) {
            let next = *dial + coeff * (wanted - *dial);
            *dial = if (wanted - next).abs() < DIAL_SETTLED { wanted } else { next };
        }
        let level = MOST_LEVEL * self.level_dial * self.level_dial;
        self.level.set_target(level, if sounding { (HOP * self.every) as u32 } else { 0 });
    }
}

impl Effect for Freeze {
    type Settings = FreezeSettings;

    fn new() -> Self {
        let mut pedal = Self {
            strikes: Struck::new(),
            lag: 0,
            struck: None,
            kept: [vec![0.0; KEPT], vec![0.0; KEPT]],
            at: 0,
            reader: Box::new(Reader::new()),
            pads: (0..PADS).map(|_| Pad::new()).collect(),
            ready: false,
            channels: 1,
            every: 1,
            until_kept: 1,
            filters: [[Biquad::new(), Biquad::new()], [Biquad::new(), Biquad::new()]],
            until_tick: TICK,
            until_hop: TICKS,
            hops: 0,
            power: 0.0,
            powers: [0.0; LEVEL_HOPS],
            lately: 0.0,
            forget: 1.0,
            quiet: 0,
            on: false,
            wait: Wait::Nothing,
            pressed: None,
            unread: None,
            shape: Shape { tone: 0.5, motion: 0.5 },
            level: Ramp::new(0.0),
            level_dial: 0.5,
            dial_coeff: 1.0,
            sample_rate: 48_000.0,
            host_rate: 48_000.0,
            of_host: 1,
        };
        pedal.set_up(Zone::Front, Rates { host: 48_000.0, oversampled: 192_000.0 });
        pedal
    }

    fn set_up(&mut self, zone: Zone, rates: Rates) {
        // Of the host's samples one in so many is listened to
        self.of_host = 1 << (rates.host / 48_000.0).log2().round().max(0.0) as u32;
        self.host_rate = rates.host;
        self.sample_rate = rates.in_zone(zone);
        self.every = self.of_host * (self.sample_rate / rates.host).round() as usize;
        self.channels = match zone {
            Zone::Front => 1,
            Zone::Back => 2,
        };
        let heard_rate = self.sample_rate / self.every as f32;
        // Two filters of two poles which together are one of four, flat up to its corner
        for filters in &mut self.filters {
            for (filter, q) in filters.iter_mut().zip([0.541, 1.307]) {
                filter.set(BiquadCoeffs::lowpass(LISTEN_HZ, q, self.sample_rate));
            }
        }
        self.reader.set_up(heard_rate, self.channels);
        let hop_rate = heard_rate / HOP as f32;
        self.forget = db_to_gain(-FORGET_DB_S / hop_rate);
        self.dial_coeff = smoothing_coeff(DIAL_SMOOTH_MS, hop_rate);
        self.rest();
    }

    fn put_away(&mut self) {
        self.rest();
    }

    fn is_idle(&self) -> bool {
        !self.is_sounding() && !self.reader.is_reading() && !self.ready
    }

    fn has_tail(&self) -> bool {
        true
    }

    fn hear(&mut self, guitar: &[f32], lag: usize) {
        self.lag = lag.div_ceil(HOP * self.of_host) as u64;
        self.strikes.hear(guitar);
    }

    fn process_front(&mut self, settings: &FreezeSettings, block: &mut [f32]) {
        self.process(settings, block, None);
    }

    fn process_back(&mut self, settings: &FreezeSettings, left: &mut [f32], right: &mut [f32]) {
        self.process(settings, left, Some(right));
    }
}

#[cfg(test)]
mod tests;
