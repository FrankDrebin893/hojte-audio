//! Which note the harmony plays: the dials (`Key`, `Scale`, `Interval`), the table that says how
//! far the harmony stands from each note of the key (`Harmonies`), and the one who reads it while
//! a note is played, bent and shaken (`Follower`).

use nih_plug::prelude::Enum;

/// The note the key is named after. In the order of the dial, which has the A at its top, where
/// a slot's knob stands before anybody has turned it. Frozen: a saved dial is a place in this list
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    #[name = "D#"]
    DSharp,
    E,
    F,
    #[name = "F#"]
    FSharp,
    G,
    #[name = "G#"]
    GSharp,
    A,
    #[name = "A#"]
    ASharp,
    B,
    C,
    #[name = "C#"]
    CSharp,
    D,
}

impl Key {
    /// Semitones over a C
    pub fn semitone(self) -> i32 {
        (self as i32 + 3) % 12
    }
}

/// The scale the melody and the harmony are in. In the order of the dial, with the minor at its
/// top. Frozen as the keys are
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Major,
    #[name = "Mixo"]
    Mixolydian,
    Dorian,
    Minor,
    #[name = "Harm min"]
    HarmonicMinor,
    #[name = "Phryg"]
    Phrygian,
}

impl Scale {
    /// Its seven notes, in semitones over the key
    pub fn notes(self) -> [i32; 7] {
        match self {
            Scale::Major => [0, 2, 4, 5, 7, 9, 11],
            Scale::Mixolydian => [0, 2, 4, 5, 7, 9, 10],
            Scale::Dorian => [0, 2, 3, 5, 7, 9, 10],
            Scale::Minor => [0, 2, 3, 5, 7, 8, 10],
            Scale::HarmonicMinor => [0, 2, 3, 5, 7, 8, 11],
            Scale::Phrygian => [0, 1, 3, 5, 7, 8, 10],
        }
    }
}

/// How far from the melody the harmony plays, in steps of the scale. In the order of the dial,
/// with the third up at its top. Frozen as the keys are
#[derive(Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interval {
    #[name = "Oct down"]
    OctaveDown,
    #[name = "6th down"]
    SixthDown,
    #[name = "5th down"]
    FifthDown,
    #[name = "4th down"]
    FourthDown,
    #[name = "3rd down"]
    ThirdDown,
    #[name = "3rd up"]
    ThirdUp,
    #[name = "4th up"]
    FourthUp,
    #[name = "5th up"]
    FifthUp,
    #[name = "6th up"]
    SixthUp,
    #[name = "Oct up"]
    OctaveUp,
}

impl Interval {
    /// Notes of the scale from the melody to the harmony
    fn steps(self) -> i32 {
        match self {
            Interval::OctaveDown => -7,
            Interval::SixthDown => -5,
            Interval::FifthDown => -4,
            Interval::FourthDown => -3,
            Interval::ThirdDown => -2,
            Interval::ThirdUp => 2,
            Interval::FourthUp => 3,
            Interval::FifthUp => 4,
            Interval::SixthUp => 5,
            Interval::OctaveUp => 7,
        }
    }
}

/// For each of the twelve notes, how many semitones away its harmony is and whether the note is
/// in the scale
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Harmonies {
    // Both counted from a C
    away: [i32; 12],
    in_scale: [bool; 12],
}

impl Harmonies {
    pub fn new(key: Key, scale: Scale, interval: Interval) -> Self {
        let notes = scale.notes();
        // Note `degree` of the scale over as many octaves as it takes, in semitones over the key
        let note = |degree: i32| notes[degree.rem_euclid(7) as usize] + 12 * degree.div_euclid(7);
        let steps = interval.steps();
        // What an interval is worth beside a note that is not in the scale: how far it is from
        // its usual size, and three whole tones, the one interval that grinds, are worth nothing
        let miss = |away: i32, size: f32| {
            (away as f32 - size).abs() + if away.abs() == 6 { 2.0 } else { 0.0 }
        };
        let size =
            (0..7).map(|degree| note(degree + steps) - note(degree)).sum::<i32>() as f32 / 7.0;
        let (mut away, mut in_scale) = ([0; 12], [false; 12]);
        for semitone in 0..12 {
            let at = ((key.semitone() + semitone) % 12) as usize;
            let under = (0..7).rev().find(|&degree| note(degree) <= semitone).unwrap_or(0);
            in_scale[at] = note(under) == semitone;
            away[at] = if in_scale[at] {
                note(under + steps) - semitone
            } else if steps % 7 == 0 {
                12 * steps / 7
            } else {
                // A note between two of the scale: its harmony is that of one of the two, so it
                // is in the key and never passes the next one's
                let [low, high] = [under, under + 1].map(|degree| note(degree + steps) - semitone);
                if miss(high, size) < miss(low, size) {
                    high
                } else {
                    low
                }
            };
        }
        Self { away, in_scale }
    }

    /// Semitones from `note` (a MIDI number) to its harmony
    pub fn away(&self, note: i32) -> i32 {
        self.away[note.rem_euclid(12) as usize]
    }

    fn in_scale(&self, note: i32) -> bool {
        self.in_scale[note.rem_euclid(12) as usize]
    }

    /// The next note of the scale over (`up`) or under `note`
    fn next(&self, note: i32, up: bool) -> i32 {
        let step = if up { 1 } else { -1 };
        let mut next = note + step;
        while !self.in_scale(next) {
            next += step;
        }
        next
    }
}

/// On the way to the next note of the scale, so many semitones (`reach`) off, the harmony keeps
/// the interval of the note it comes from up to the first of these and has that of the other from
/// the second on. Up to the first a vibrato is as wide on the harmony as on the melody
fn on_the_way(reach: f32) -> (f32, f32) {
    if reach <= 1.0 {
        (0.65, 0.8)
    } else {
        (0.5, reach - 0.25)
    }
}
/// A bend that stays this close to a note outside the scale for this long is meant to be there
const DWELL: f32 = 0.2;
const DWELL_MS: f32 = 70.0;

/// Reads the table while a note is played. A new note takes its own interval at once. A note that
/// is bent takes the harmony along from one note of the scale to the next, as a second player
/// would bend to theirs, and does not stop at what lies between them
#[derive(Clone, Copy, Debug)]
pub struct Follower {
    // The note the pitch is at or comes from, a MIDI number
    note: i32,
    dwelt_ms: f32,
}

impl Follower {
    pub fn new() -> Self {
        Self { note: 69, dwelt_ms: 0.0 }
    }

    /// A note has been struck at `pitch` (MIDI numbers and what is between them). Semitones to
    /// its harmony
    pub fn strike(&mut self, harmonies: &Harmonies, pitch: f32) -> f32 {
        self.note = pitch.round() as i32;
        self.dwelt_ms = 0.0;
        harmonies.away(self.note) as f32
    }

    /// The same note goes on and is at `pitch` now, `ms` after the last time. Semitones to its
    /// harmony
    pub fn follow(&mut self, harmonies: &Harmonies, pitch: f32, ms: f32) -> f32 {
        loop {
            let strayed = pitch - self.note as f32;
            let next = harmonies.next(self.note, strayed > 0.0);
            let (leaves, arrives) = on_the_way((next - self.note).abs() as f32);
            let strayed = strayed.abs();
            if strayed >= arrives {
                self.note = next;
                self.dwelt_ms = 0.0;
                continue;
            }
            let nearest = pitch.round();
            if nearest as i32 != self.note && (pitch - nearest).abs() < DWELL {
                self.dwelt_ms += ms;
                if self.dwelt_ms >= DWELL_MS {
                    self.note = nearest as i32;
                    self.dwelt_ms = 0.0;
                    continue;
                }
            } else {
                self.dwelt_ms = 0.0;
            }
            let share = ((strayed - leaves) / (arrives - leaves)).max(0.0);
            let [from, to] = [self.note, next].map(|note| harmonies.away(note) as f32);
            return from + share * (to - from);
        }
    }
}
