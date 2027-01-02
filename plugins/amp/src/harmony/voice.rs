//! The second guitar: reads the first one back faster or slower, which moves its pitch, and
//! jumps whole periods of the note so that it neither catches up with it nor falls behind.
//!
//! A jump of whole periods is not heard, as long as it is a note that is played and the period is
//! its own. So the voice only ever reads what the `Listener` has heard to be a note, and when that
//! note ends it goes round in its last period until the next one is known. That one it then
//! plays from its start, pick and all, at its own interval: a few ms late and never at the
//! interval of the note before. What is no note (a chord, a scrape, a rest) it does not play.

use super::listen::{Heard, Listener, HOP_MS, LEAST_JUMP_MS};
use crate::dsp::db_to_gain;
use crate::dsp::filters::{Biquad, BiquadCoeffs, GlidingBiquad};
use crate::order::Zone;
use std::f64::consts::TAU;

/// What is kept of the input: the longest way back there is, and room
const KEPT_MS: f32 = 90.0;
/// What goes round faster than this would fold back when it is read at twice the speed
const LOWPASS_HZ: f32 = 10_000.0;

/// The sinc that reads between the samples: its taps, and how many places between two samples
const TAPS: usize = 16;
const PLACES: usize = 512;

/// What was heard to be a note may already have the start of the next one in its last
const GUARD_MS: f32 = 1.0;
/// From the one place to the other, at most
const JUMP_FADE_MS: f32 = 3.0;
/// From one note to the next
const NOTE_FADE_MS: f32 = 2.0;
/// How long before its first two periods a note starts: the pick on the string
const PICK_MS: f32 = 3.0;
/// The voice goes round in the last note for this long at most, and is then gone in `REST_MS`
const ROUND_MS: f32 = 40.0;
const REST_MS: f32 = 10.0;
/// How many answers in a row have to agree on a new note
const AGREED: u32 = 2;
/// What has sounded for this long and was no note is a chord, and now and then a chord passes for
/// a note for a moment: it then takes so many answers, or a new pick, which is this much louder
const CHORD_MS: f32 = 60.0;
const SURE: u32 = 16;
const PICKED: f32 = 4.0;
/// Two answers this far apart, in semitones, are two notes. No finger bends a string that fast
const NEW_NOTE: f32 = 0.6;
/// How fast the interval moves while a note is bent
const BEND_MS: f32 = 12.0;

/// What makes a note that is read faster or slower sound like one that is played there, for each
/// semitone it is moved. Its top is too much, or too little, as the pickup and the cabinet hold it
/// where it is on a guitar that plays the note itself: two shelves on top of each other take it
/// back. Fitted to 690 notes of a guitar, each beside the note it is moved to, as they left the
/// guitar and through three of the amps. And it is as loud as the note it goes with: fitted to
/// a lead line over two octaves, as it left the guitar and through the same amps
struct Tone {
    /// The corner of the shelves and the gain of each of them
    hz: f32,
    shelf_db: f32,
    loudness_db: f32,
}
/// For a harmony below the melody and for one above it
struct Tones {
    below: Tone,
    above: Tone,
}
const BEFORE_THE_AMP: Tones = Tones {
    below: Tone { hz: 1100.0, shelf_db: 1.05, loudness_db: -1.1 },
    above: Tone { hz: 3100.0, shelf_db: -0.57, loudness_db: 0.27 },
};
const AFTER_THE_CABINET: Tones = Tones {
    below: Tone { hz: 2650.0, shelf_db: 1.25, loudness_db: -0.45 },
    above: Tone { hz: 3400.0, shelf_db: -1.0, loudness_db: 0.6 },
};
/// From here on, in semitones, the shelves of a harmony above go no further, nor does the loudness
/// of one below
const FAR: f32 = 8.0;
const SHELF_Q: f32 = 0.6;

/// Where the voice reads, how fast, and its share of what is heard
#[derive(Clone, Copy, Debug, Default)]
struct Head {
    // In samples since the start
    at: f64,
    speed: f64,
}

/// What the voice asks about: how many semitones the harmony of this is away
#[derive(Clone, Copy, Debug)]
pub struct Played {
    /// A MIDI number, and what is between them
    pub pitch: f32,
    /// A new note, and not the one before that goes on
    pub struck: bool,
    /// Since it was last asked about a note that goes on
    pub ms: f32,
}

pub struct Voice {
    rate: f32,
    listener: Listener,
    lowpass: [[Biquad; 2]; 2],
    // One a channel, with room for the highest rate. What is used at this one is a power of two,
    // less one: `mask`
    kept: [Vec<f32>; 2],
    mask: usize,
    written: usize,
    sinc: Vec<[f32; TAPS]>,
    head: Head,
    // Where the voice is fading from, and how far that is (1.0: done)
    left: Head,
    faded: f32,
    fade_step: f32,
    // The note that is played: its period, and up to where the input is known to be it
    period: Option<f32>,
    known_to: usize,
    lost_for: usize,
    // A note that has been heard, but not often enough yet
    next: Option<f32>,
    agreed: u32,
    // For how long there has been no note, and the least power in that time
    unclear_for: usize,
    unclear_power: f32,
    // Its speed on its way to the interval
    wanted: f64,
    glide: f64,
    tones: &'static Tones,
    // The interval the tone is set for
    toned: f32,
    tone: [[GlidingBiquad; 2]; 2],
    gain: f32,
    gain_step: f32,
    // The energy of the last period, now and when it was last heard to be the note's
    power: f32,
    power_known: f32,
}

fn samples(ms: f32, rate: f32) -> f32 {
    ms * 0.001 * rate
}

/// Samples to keep at `rate`
fn room(rate: f32) -> usize {
    (samples(KEPT_MS, rate) as usize).next_power_of_two()
}

fn pitch_of(period: f32, rate: f32) -> f32 {
    69.0 + 12.0 * (rate / period / 440.0).log2()
}

/// A windowed sinc for each of the `PLACES` between two samples
fn sinc_table() -> Vec<[f32; TAPS]> {
    (0..PLACES)
        .map(|place| {
            let between = place as f64 / PLACES as f64;
            let mut taps = [0.0f64; TAPS];
            for (index, tap) in taps.iter_mut().enumerate() {
                let x = index as f64 - (TAPS / 2 - 1) as f64 - between;
                let sinc = if x == 0.0 { 1.0 } else { (0.5 * TAU * x).sin() / (0.5 * TAU * x) };
                let turn = TAU * x / TAPS as f64;
                *tap = sinc * (0.42 + 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos());
            }
            let sum: f64 = taps.iter().sum();
            taps.map(|tap| (tap / sum) as f32)
        })
        .collect()
}

impl Voice {
    /// Allocates: not for the audio thread
    pub fn new() -> Self {
        Self {
            rate: 48_000.0,
            listener: Listener::new(),
            lowpass: [[Biquad::new(); 2]; 2],
            kept: [vec![0.0; 1], vec![0.0; 1]],
            mask: 0,
            written: 0,
            sinc: sinc_table(),
            head: Head::default(),
            left: Head::default(),
            faded: 1.0,
            fade_step: 1.0,
            period: None,
            known_to: 0,
            lost_for: 0,
            next: None,
            agreed: 0,
            unclear_for: 0,
            unclear_power: f32::MAX,
            wanted: 1.0,
            glide: 1.0,
            tones: &AFTER_THE_CABINET,
            toned: 0.0,
            tone: [[GlidingBiquad::new(); 2]; 2],
            gain: 0.0,
            gain_step: 1.0,
            power: 0.0,
            power_known: 0.0,
        }
    }

    /// Makes room for every rate up to `rate`. Allocates: not for the audio thread
    pub fn make_room(&mut self, rate: f32) {
        self.kept.iter_mut().for_each(|kept| *kept = vec![0.0; room(rate)]);
    }

    /// The side of the amp it stands on and the rate it is called at from here, which there has to
    /// be room for. Does not allocate
    pub fn set_up(&mut self, zone: Zone, rate: f32) {
        self.rate = rate;
        self.mask = room(rate).min(self.kept[0].len()) - 1;
        self.tones = match zone {
            Zone::Front => &BEFORE_THE_AMP,
            Zone::Back => &AFTER_THE_CABINET,
        };
        self.listener.set_sample_rate(rate);
        for channel in &mut self.lowpass {
            for (filter, q) in channel.iter_mut().zip([0.5412, 1.3066]) {
                filter.set(BiquadCoeffs::lowpass(LOWPASS_HZ, q, rate));
            }
        }
        self.glide = 1.0 - (-1.0 / samples(BEND_MS, rate) as f64).exp();
        self.gain_step = 1.0 / samples(REST_MS, rate);
        self.reset();
    }

    /// Forgets what it heard. Does not allocate
    pub fn reset(&mut self) {
        self.listener.reset();
        self.lowpass.iter_mut().flatten().for_each(Biquad::reset);
        for filter in self.tone.iter_mut().flatten() {
            filter.reset();
            filter.set(BiquadCoeffs::IDENTITY, 0);
        }
        let used = self.mask + 1;
        self.kept.iter_mut().for_each(|kept| kept[..used].fill(0.0));
        // Far enough from 0 that there is always something behind it
        self.written = used;
        self.period = None;
        self.next = None;
        self.clear();
        self.faded = 1.0;
        self.gain = 0.0;
        self.toned = 0.0;
    }

    /// Whether there is a note it plays the harmony of
    pub fn plays(&self) -> bool {
        self.period.is_some()
    }

    /// Plays the harmony of `input`, one sample of each channel. `CHANNELS` is 1 or 2
    #[inline]
    pub fn process<const CHANNELS: usize>(
        &mut self,
        input: [f32; CHANNELS],
        interval: &mut impl FnMut(Played) -> f32,
    ) -> [f32; CHANNELS] {
        let mask = self.mask;
        for (channel, &sample) in input.iter().enumerate() {
            let low = self.lowpass[channel].iter_mut().fold(sample as f64, |x, f| f.process(x));
            self.kept[channel][self.written & mask] = low as f32;
        }
        self.written += 1;
        let mono = input.iter().sum::<f32>() / CHANNELS as f32;
        if let Some(heard) = self.listener.hear(mono) {
            self.follow(heard, interval);
        }

        let Some(period) = self.period else {
            return [0.0; CHANNELS];
        };
        self.head.speed += self.glide * (self.wanted - self.head.speed);
        if self.faded >= 1.0 {
            self.keep_in_reach(period);
        }
        let mut output = [0.0; CHANNELS];
        for (channel, output) in output.iter_mut().enumerate() {
            *output = self.read(channel, self.head.at);
            if self.faded < 1.0 {
                let share = 0.5 - 0.5 * (0.5 * TAU as f32 * self.faded).cos();
                let left = self.read(channel, self.left.at);
                *output = left + share * (*output - left);
            }
        }
        self.head.at += self.head.speed;
        self.left.at += self.left.speed;
        self.faded += self.fade_step;

        let wanted = self.wanted_gain();
        self.gain += (wanted - self.gain).clamp(-self.gain_step, self.gain_step);
        if self.gain == 0.0 && wanted == 0.0 {
            self.period = None;
        }
        for (sample, tone) in output.iter_mut().zip(&mut self.tone) {
            let toned = tone.iter_mut().fold(*sample as f64, |x, shelf| shelf.process(x));
            *sample = toned as f32 * self.gain;
        }
        output
    }

    /// Goes to an interval: at once for a new note, over a hop for one that is bent
    fn turn_to(&mut self, semitones: f32, steps: u32) {
        self.wanted = 2.0f64.powf(semitones as f64 / 12.0);
        if semitones == self.toned {
            return;
        }
        self.toned = semitones;
        let far = semitones.abs();
        let (tone, shelved, louder) = if semitones > 0.0 {
            (&self.tones.above, far.min(FAR), far)
        } else {
            (&self.tones.below, far, far.min(FAR))
        };
        let shelf = BiquadCoeffs::high_shelf(tone.hz, SHELF_Q, tone.shelf_db * shelved, self.rate);
        let loudness = db_to_gain(tone.loudness_db * louder);
        for [first, second] in &mut self.tone {
            first.set(shelf, steps);
            second.set(shelf.scaled(loudness), steps);
        }
    }

    /// As loud as the guitar: a string that is stopped stops the voice that goes round in it
    fn wanted_gain(&self) -> f32 {
        if self.lost_for == 0 {
            1.0
        } else if self.lost_for as f32 > samples(ROUND_MS, self.rate) {
            0.0
        } else {
            (2.0 * self.power / self.power_known.max(1e-12)).sqrt().min(1.0)
        }
    }

    /// The voice's sample at `at` of `channel`
    #[inline]
    fn read(&self, channel: usize, at: f64) -> f32 {
        let kept = &self.kept[channel];
        let whole = at.floor();
        let taps = &self.sinc[((at - whole) * PLACES as f64) as usize];
        let first = whole as usize - (TAPS / 2 - 1);
        taps.iter().enumerate().map(|(index, tap)| tap * kept[(first + index) & self.mask]).sum()
    }

    /// Jumps when the head comes to the end of what is known, or falls too far behind it
    #[inline]
    fn keep_in_reach(&mut self, period: f32) {
        let speed = self.head.speed;
        let jump = ((samples(LEAST_JUMP_MS, self.rate) / period).ceil() * period) as f64;
        // No longer than half the way to the next jump
        let most = samples(JUMP_FADE_MS, self.rate) as f64;
        let fade = most.min(0.5 * jump / (speed - 1.0).abs().max(0.01));
        // The head that is left reads on while it fades, and may not come to what is not there yet
        let there = self.written as f64 - TAPS as f64 - (speed - 1.0).max(0.0) * fade;
        let end = there.min(self.known_to as f64);
        let to = if self.head.at > end {
            self.head.at - ((self.head.at - end) / jump).ceil() * jump
        } else if self.head.at + jump < end - self.slack(jump) {
            self.head.at + jump
        } else {
            return;
        };
        self.go_to(to, speed, fade as f32);
    }

    /// How far behind the end the head has to be to be let jump towards it: a head that is faster
    /// than the guitar catches up by itself
    fn slack(&self, jump: f64) -> f64 {
        if self.head.speed > 1.0 {
            jump
        } else {
            samples(0.3, self.rate) as f64
        }
    }

    fn go_to(&mut self, at: f64, speed: f64, fade: f32) {
        self.left = self.head;
        self.head = Head { at, speed };
        self.faded = 0.0;
        self.fade_step = 1.0 / fade;
    }

    fn clear(&mut self) {
        self.unclear_for = 0;
        self.unclear_power = f32::MAX;
    }

    /// How many answers it takes to believe in a new note
    fn enough(&mut self, power: f32, hop: usize) -> u32 {
        self.unclear_for += hop;
        self.unclear_power = self.unclear_power.min(power);
        if power > PICKED * self.unclear_power {
            self.clear();
        }
        if self.unclear_for as f32 > samples(CHORD_MS, self.rate) {
            SURE
        } else {
            AGREED
        }
    }

    /// Takes up what was heard at the end of the last hop
    fn follow(&mut self, heard: Heard, interval: &mut impl FnMut(Played) -> f32) {
        let hop = samples(HOP_MS, self.rate) as usize;
        self.power = heard.power;
        let near = |a: f32, b: f32| {
            // An octave is the same note to the scale, and a period of it one of the note's too
            let apart = 12.0 * (a / b).log2();
            (apart - 12.0 * (apart / 12.0).round()).abs() < NEW_NOTE
        };
        let Some(period) = heard.period else {
            self.enough(heard.power, hop);
            self.next = None;
            self.lost_for += hop;
            return;
        };
        if self.period.is_some_and(|now| near(now, period)) {
            self.period = Some(period);
            self.next = None;
            self.clear();
            self.lost_for = 0;
            self.known_to = self.written - samples(GUARD_MS, self.rate) as usize;
            self.power_known = heard.power;
            let pitch = pitch_of(period, self.rate);
            self.turn_to(interval(Played { pitch, struck: false, ms: HOP_MS }), hop as u32);
            return;
        }
        self.lost_for += hop;
        self.agreed =
            if self.next.is_some_and(|next| near(next, period)) { self.agreed + 1 } else { 1 };
        self.next = Some(period);
        if self.agreed < self.enough(heard.power, hop) {
            return;
        }
        self.clear();
        // A new note. It starts two periods and a pick ago, but not before the last one's end
        let pitch = pitch_of(period, self.rate);
        let steps = if self.period.is_some() { samples(NOTE_FADE_MS, self.rate) as u32 } else { 0 };
        self.turn_to(interval(Played { pitch, struck: true, ms: HOP_MS }), steps);
        let back = 2.0 * period + samples(PICK_MS + (AGREED - 1) as f32 * HOP_MS, self.rate);
        let mut start = self.written as f64 - back as f64;
        if self.period.is_some() {
            start = start.max(self.known_to as f64);
        } else {
            // Out of silence
            self.head = Head { at: start, speed: self.wanted };
            self.gain = 1.0;
        }
        self.go_to(start, self.wanted, samples(NOTE_FADE_MS, self.rate));
        self.period = Some(period);
        self.next = None;
        self.lost_for = 0;
        self.known_to = self.written - samples(GUARD_MS, self.rate) as usize;
        self.power_known = heard.power;
    }
}
