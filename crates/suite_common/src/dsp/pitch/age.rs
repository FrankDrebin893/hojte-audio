//! How long ago what is heard was picked, and what that does to the tone of a shifted note.
//!
//! A string that is fretted higher up is shorter. It is picked at the same place, so its start is
//! brighter, and its overtones are gone sooner while it rings. A note shifted down was played on
//! the shorter string: its start is too bright for where it lands, and what rings on is too dark
//! there. Shifted up it is the other way round. `tone` does not see this, because it reads how the
//! guitar sounds at one moment off the partials of that moment.
//!
//! So every bin has an age, and two gains for the shift: one for what was picked just now, which
//! wears off, and one for what rings, which grows. Both are read off a guitar with every fret of
//! every string recorded, in single notes, power chords and barre chords, against the same strings
//! really played where the shift lands. Over all of those the tone is off in the same direction by
//! 1.2 dB without this and 0.7 with it in the first 30 ms of a note shifted down by four semitones,
//! and by 2.6 and 1.7 dB after half a second of one shifted up by four.
//!
//! What is new is told by its growth, not by `pick`: a chord that is strummed over one that still
//! rings has no edge to speak of, but its overtones grow all at once. A string that only rings, or
//! is bent, or beats with another, does not start over. (At the shortest latency some low strings
//! do in part, seconds after the pick: see `tracks/pitch/README.md`, "The age of a note".)
//!
//! Nothing here allocates after `Age::new`.

use super::spectral::{semitones_that_count, FRAME, LEAST_HOP};

const RATE: f32 = 48000.0;

/// The gains are given at these frequencies, an octave apart, for where the shift lands: in dB per
/// semitone, of which each further one counts less (`semitones_that_count`)
const LOWEST: f32 = 100.0;
const POINTS: usize = 7;
// In the tables that follow:  100   200   400   800  1600  3200  6400 Hz
/// What the start of a note gets too much of, per semitone down, and too little of per semitone up.
/// That is at a shift of four; a smaller one has less of it for each, by the root (`START_AT`)
const START_DOWN: [f32; POINTS] = [0.0, 0.0, 0.2, 0.95, 1.25, 1.25, 1.4];
const START_UP: [f32; POINTS] = [0.0, 0.0, 0.0, 0.15, 0.5, 0.3, 0.0];
/// What a note has lost after it has rung for a second, per semitone down, and has too much of per
/// semitone up
const RING_DOWN: [f32; POINTS] = [-0.45, -0.2, 0.1, 0.4, 0.6, 0.6, 0.5];
const RING_UP: [f32; POINTS] = [-0.5, -0.2, 0.4, 0.85, 1.2, 1.2, 1.2];

/// About four semitones, as they count
const START_AT: f32 = 3.0;

/// The start wears off to about 1/e in this many seconds, the treble first: it is the click of the
/// pick, and what follows is right without
const START_LASTS: [f32; POINTS] = [0.15, 0.15, 0.15, 0.15, 0.08, 0.04, 0.04];
/// The ring is not made up for any further after this many seconds: later than that the notes
/// differ more among themselves
const RING_GROWS: f32 = 1.0;

/// What is new is what there is more of than at any time in this many samples before (19 ms): a
/// whole wave of 53 Hz. The pulses of a string come into a short chunk one by one, and against the
/// frame just before every one of them would be new
const BEFORE: usize = 900;
/// Most frames in that, at the shortest hop
const FRAMES: usize = BEFORE.div_ceil(LEAST_HOP);

/// The bins of the overtones by which it is told that something is played (600 Hz to 5 kHz)
const OVERTONES: std::ops::Range<usize> = 51..427;
/// A sound without overtones has this share of its power there (-30 dB), so that nothing is read
/// from the little that is
const OVERTONES_LEAST: f32 = 0.001;
/// How fast their power has to grow, as the logarithm of it per second: up to the first of these
/// nothing is played, from the second on all that grows is. Strings that beat grow more slowly, and
/// not all at once
const GROWTH_LEAST: f32 = 12.0;
const GROWTH_MOST: f32 = 40.0;

pub struct Age {
    /// For every bin how much of it was picked just now (1 at the pick), and for how long it has
    /// rung, as a share of `RING_GROWS`
    new: Vec<f32>,
    rung: Vec<f32>,
    /// What the gains of the start and of the ring add to 1, at their most
    start: Vec<f32>,
    ring: Vec<f32>,
    /// How fast the start wears off, per second
    wear: Vec<f32>,
    /// The power in the last frames, `FRAMES` of them one after the other, and which of them is the
    /// oldest. Each bin has the most of itself and its two neighbours: a partial that moves, as in
    /// a bend or vibrato, is not new in the next bin
    before: Vec<f32>,
    oldest: usize,
    /// Whether there was a frame before
    primed: bool,
    /// The power in this frame, and the most there was before
    now: Vec<f32>,
    most: Vec<f32>,
}

impl Age {
    pub fn new(bins: usize) -> Self {
        let mut age = Self {
            new: vec![0.0; bins],
            rung: vec![0.0; bins],
            start: vec![0.0; bins],
            ring: vec![0.0; bins],
            wear: vec![0.0; bins],
            before: vec![0.0; FRAMES * bins],
            oldest: 0,
            primed: false,
            now: vec![0.0; bins],
            most: vec![0.0; bins],
        };
        age.set_ratio(1.0);
        age
    }

    pub fn buffers(&self) -> [(usize, usize); 8] {
        let Self { new, rung, start, ring, wear, before, now, most, .. } = self;
        [new, rung, start, ring, wear, before, now, most]
            .map(|buffer| (buffer.as_ptr() as usize, buffer.capacity()))
    }

    /// Starts over. What is in the first frame after it is taken to have rung for long: it may be a
    /// chord that was there before the shift. So is a note picked just before, which then gets the
    /// tone of a ring from its start
    pub fn reset(&mut self) {
        self.new.fill(0.0);
        self.rung.fill(1.0);
        self.oldest = 0;
        self.primed = false;
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        let semitones = semitones_that_count(ratio);
        let down = semitones < 0.0;
        let start = if down { &START_DOWN } else { &START_UP };
        let ring = if down { &RING_DOWN } else { &RING_UP };
        let at_start = semitones * (semitones.abs() / START_AT).sqrt();
        let gain = |db: f32| (db * std::f32::consts::LOG2_10 / 20.0).exp2() - 1.0;
        for bin in 0..self.start.len() {
            let lands = ratio * bin as f32 * RATE / FRAME as f32;
            // The point to read the curves at
            let place = (lands.max(LOWEST) / LOWEST).log2();
            self.start[bin] = gain(at_start * at(start, place));
            self.ring[bin] = gain(-semitones * at(ring, place));
            self.wear[bin] = 1.0 / at(&START_LASTS, place);
            if place >= (POINTS - 1) as f32 {
                // The curves are level from here on
                for curve in [&mut self.start, &mut self.ring, &mut self.wear] {
                    let level = curve[bin];
                    curve[bin..].fill(level);
                }
                break;
            }
        }
    }

    /// Takes a frame, `hop` samples after the one before it
    pub fn hear(&mut self, hop: usize, magnitude: &[f32]) {
        let bins = self.new.len();
        for (now, magnitude) in self.now.iter_mut().zip(magnitude) {
            *now = magnitude * magnitude;
        }
        let frames = BEFORE.div_ceil(hop);
        if !self.primed {
            self.keep(frames);
            return;
        }
        self.most.fill(0.0);
        for before in self.before.chunks_exact(bins).take(frames) {
            for (most, before) in self.most.iter_mut().zip(before) {
                *most = larger(*most, *before);
            }
        }

        let sum: f32 = self.now.iter().sum();
        let (mut grown, mut all) = (0.0_f32, OVERTONES_LEAST * sum + f32::MIN_POSITIVE);
        for (now, most) in self.now[OVERTONES].iter().zip(&self.most[OVERTONES]) {
            grown += (now - most).max(0.0);
            all += now;
        }
        let seconds = hop as f32 / RATE;
        let growth = -(1.0 - grown / all).max(1.0e-6).ln() / seconds;
        let played = ((growth - GROWTH_LEAST) / (GROWTH_MOST - GROWTH_LEAST)).clamp(0.0, 1.0);

        for bin in 0..bins {
            // The share of what is in the bin that was not there before
            let share = 1.0 - self.most[bin] / larger(self.now[bin], f32::MIN_POSITIVE);
            let fresh = played * larger(share, 0.0);
            let new = self.new[bin] / (1.0 + seconds * self.wear[bin]);
            self.new[bin] = new + fresh * (1.0 - new);
            self.rung[bin] = (self.rung[bin] + seconds / RING_GROWS).min(1.0) * (1.0 - fresh);
        }

        self.keep(frames);
    }

    /// Puts this frame among those before, in place of the oldest, or the first one in place of all
    fn keep(&mut self, frames: usize) {
        let bins = self.now.len();
        // `most` has been read, and is the room for it
        self.most.copy_from_slice(&self.now);
        for (near, most) in self.now.windows(3).zip(&mut self.most[1..]) {
            *most = larger(larger(near[0], near[1]), near[2]);
        }
        let all = if self.primed { self.oldest..self.oldest + 1 } else { 0..frames };
        for before in self.before.chunks_exact_mut(bins).take(all.end).skip(all.start) {
            before.copy_from_slice(&self.most);
        }
        self.primed = true;
        self.oldest = (self.oldest + 1) % frames;
    }

    /// How much of what is in a bin is new, and for how long it has rung
    #[cfg(test)]
    pub fn of(&self, bin: usize) -> (f32, f32) {
        (self.new[bin], self.rung[bin])
    }

    /// The gain for what is moved from a bin
    pub fn gain(&self, bin: usize) -> f32 {
        (1.0 + self.new[bin] * self.start[bin]) * (1.0 + self.rung[bin] * self.ring[bin])
    }
}

/// `f32::max` for numbers, which the compiler can do several of at a time
#[inline]
fn larger(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// A curve at a place between its points, straight from one to the next, and level after the last
fn at(curve: &[f32; POINTS], place: f32) -> f32 {
    let place = place.min((POINTS - 1) as f32);
    let point = (place as usize).min(POINTS - 2);
    curve[point] + (place - point as f32) * (curve[point + 1] - curve[point])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const BINS: usize = FRAME / 2 + 1;
    const HOP: usize = 256;
    /// Overtones of two chords, in bins
    const ONE: [usize; 4] = [60, 90, 120, 180];
    const OTHER: [usize; 4] = [70, 105, 140, 210];

    fn ratio(semitones: f32) -> f32 {
        (semitones / 12.0).exp2()
    }

    /// Hears `seconds` of a sound, whose level at a bin and a time `level` says
    fn hear(age: &mut Age, seconds: f32, level: impl Fn(usize, f32) -> f32) {
        for i in 0..(seconds * RATE) as usize / HOP {
            let t = (i * HOP) as f32 / RATE;
            let frame: Vec<f32> = (0..BINS).map(|bin| level(bin, t)).collect();
            age.hear(HOP, &frame);
        }
    }

    /// A chord that comes into the frame over 60 ms after `start` and fades from there
    fn chord(bins: &[usize], start: f32, bin: usize, t: f32) -> f32 {
        let since = t - start;
        if since <= 0.0 || !bins.contains(&bin) {
            return 0.0;
        }
        (since / 0.06).min(1.0) * (-1.5 * since).exp()
    }

    #[test]
    fn test_the_start_and_the_ring_are_scaled_the_other_way_round() {
        for semitones in [-5.0, -2.0, 2.0, 5.0] {
            let mut age = Age::new(BINS);
            age.set_ratio(ratio(semitones));
            // Where the note lands at 1.6 kHz
            let bin = (1600.0 / ratio(semitones) * FRAME as f32 / RATE).round() as usize;
            let sound = |at: usize, t: f32| chord(&[bin, 2 * bin], 0.0, at, t);
            let counted = semitones_that_count(ratio(semitones));
            let db = |age: &Age| 20.0 * age.gain(bin).log10() / counted;
            let (start, ring) = if semitones < 0.0 { (1.25, -0.6) } else { (0.5, -1.2) };
            let start = start * (counted.abs() / START_AT).sqrt();
            hear(&mut age, 0.02, sound);
            assert!((db(&age) - start).abs() < 0.15, "{semitones}: {} at the start", db(&age));
            hear(&mut age, 2.0, sound);
            assert!((db(&age) - ring).abs() < 0.15, "{semitones}: {} as it rings", db(&age));
        }
    }

    #[test]
    fn test_no_shift_leaves_everything_as_it_is() {
        let mut age = Age::new(BINS);
        age.set_ratio(1.0);
        hear(&mut age, 0.5, |bin, t| chord(&ONE, 0.1, bin, t));
        assert!((0..BINS).all(|bin| age.gain(bin) == 1.0));
    }

    #[test]
    fn test_a_strum_over_a_ringing_chord_is_new() {
        let mut age = Age::new(BINS);
        let both = |bin: usize, t: f32| chord(&ONE, 0.0, bin, t) + chord(&OTHER, 1.0, bin, t);
        hear(&mut age, 1.05, both);
        for bin in OTHER {
            assert!(age.new[bin] > 0.6, "bin {bin} is new by {}", age.new[bin]);
        }
        // What rang before it goes on
        for bin in ONE {
            assert!(age.rung[bin] > 0.99 && age.new[bin] < 0.01, "bin {bin} started over");
        }
        // The same chord again is new where it is louder than what was left of it
        let mut age = Age::new(BINS);
        hear(&mut age, 1.05, |bin, t| chord(&ONE, 0.0, bin, t) + chord(&ONE, 1.0, bin, t));
        for bin in ONE {
            assert!(age.new[bin] > 0.5 && age.rung[bin] < 0.3, "bin {bin} is not new");
        }
    }

    #[test]
    fn test_strings_that_beat_are_not_played_again() {
        // All of a chord's overtones beat, each at a rate of its own and down to a tenth
        let mut age = Age::new(BINS);
        hear(&mut age, 2.0, |bin, t| {
            let Some(i) = ONE.iter().chain(&OTHER).position(|&at| at == bin) else {
                return 0.0;
            };
            let beat = 0.55 + 0.45 * (TAU * (1.5 + 0.7 * i as f32) * t + i as f32).cos();
            (t / 0.06).min(1.0) * beat
        });
        for bin in ONE.into_iter().chain(OTHER) {
            let (rung, new) = (age.rung[bin], age.new[bin]);
            assert!(rung > 0.45 && new < 0.25, "bin {bin} has rung {rung} and is new by {new}");
        }
    }

    #[test]
    fn test_a_sound_without_overtones_is_not_played_by_its_noise() {
        let mut age = Age::new(BINS);
        let mut seed = 1_u32;
        let noise: Vec<f32> = (0..200)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed as f32 / u32::MAX as f32
            })
            .collect();
        hear(&mut age, 1.5, |bin, t| match bin {
            10 => (t / 0.06).min(1.0),
            // All of it up and down at once, 50 dB under the note
            _ => 0.003 / 28.0 * noise[(t * 100.0) as usize],
        });
        assert!(age.rung[10] > 0.9, "the note has rung {}", age.rung[10]);
        assert!(age.new[100] < 0.1, "the noise is new by {}", age.new[100]);
    }
}
