//! Slicer pedal: chops what is held into a rhythm that follows the song. The signal is opened and
//! shut by a pattern of 16 steps (12 in a triplet speed), and nothing else is done to it: an
//! open note is as loud as the signal without the pedal, and it has no latency and no buffers.
//!
//! The pattern is a pure function of where the song is (`song.rs`), so it stands on the bar line
//! wherever the song starts, jumps or loops to. With no place to follow it runs by itself at the
//! song's tempo: it waits while nothing is played, and the chord that is struck starts it.
//!
//! What the editor draws on the pedal is the same `Shape` the signal is multiplied by.

use crate::effect::{Effect, EffectSettings, Rates};
use crate::mods::{Dial, Fade};
use crate::order::Zone;
use crate::song::{Place, Song};

/// The most steps a pattern has: a straight one. In a triplet speed it has 12
pub const MAX_STEPS: usize = 16;

/// How loud a soft note of a pattern is beside a full one
const SOFT_NOTE: f32 = 0.35;

/// Length: the share of a note that is heard with the dial at 0 and at 10
const LENGTH: [f32; 2] = [0.1, 0.9];

/// The fastest a note opens and shuts, eased at both ends. Nothing the pedal does is steeper than
/// the middle of that, whatever jumps: all the way open from shut is then 2 ms, in a straight line
const EDGE_S: f32 = 0.003;

/// Depth: how far down a gap goes for the whole dial, in dB. At 10 it is silence. This far because
/// an amp with its Gain up lifts a gap in front of it back up: with 60 dB, Depth 5 was 2 dB of gap
/// through Roar at Gain 8, and is 23 dB now (`slicer_report`)
const DEPTH_DB: f32 = 120.0;

/// Running by itself: what is under `QUIET` for `QUIET_S` is the end of a phrase, and what is
/// over `STRUCK` after it is the next chord (-54 and -48 dBFS)
const QUIET: f32 = 0.002;
const STRUCK: f32 = 0.004;
const QUIET_S: f32 = 0.2;

/// How long a step of the pattern is. Frozen: a slot keeps the dial's position, so the number of
/// them and their order never change once released
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Eighth,
    EighthTriplet,
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
}

impl Speed {
    pub const ALL: [Speed; 5] = [
        Speed::Eighth,
        Speed::EighthTriplet,
        Speed::Sixteenth,
        Speed::SixteenthTriplet,
        Speed::ThirtySecond,
    ];

    /// What the dial says at a position of 0.0 to 1.0
    pub fn at(position: f32) -> Speed {
        Speed::ALL[stop(position, Speed::ALL.len())]
    }

    /// What they are called, in the order of `ALL`
    pub const NAMES: [&'static str; 5] = ["1/8", "1/8 T", "1/16", "1/16 T", "1/32"];

    /// How long a step is, in quarter notes
    fn quarters(self) -> f64 {
        match self {
            Speed::Eighth => 0.5,
            Speed::EighthTriplet => 1.0 / 3.0,
            Speed::Sixteenth => 0.25,
            Speed::SixteenthTriplet => 1.0 / 6.0,
            Speed::ThirtySecond => 0.125,
        }
    }

    fn is_triplet(self) -> bool {
        matches!(self, Speed::EighthTriplet | Speed::SixteenthTriplet)
    }
}

/// Which of `count` stops a dial at `position` is on
fn stop(position: f32, count: usize) -> usize {
    ((position.clamp(0.0, 1.0) * (count - 1) as f32).round() as usize).min(count - 1)
}

/// The note a step belongs to
#[derive(Clone, Copy, Debug, PartialEq)]
struct Note {
    /// The step it starts on, and how many it is held for
    start: u8,
    steps: u8,
    /// 1.0 for a full note, `SOFT_NOTE` for a soft one and 0.0 for a rest
    level: f32,
    /// Which note of the pattern it is, counted from 0. Sides sends every other one left
    count: u8,
}

/// One round of a pattern: the note every step belongs to
#[derive(Debug, PartialEq)]
struct Row {
    notes: [Note; MAX_STEPS],
    steps: u8,
    /// How many notes there are in a round, rests not counted
    sounding: u8,
}

/// Reads a row: `X` is a note, `o` a soft one, `-` holds the note before it and `.` is a rest
const fn row(text: &str) -> Row {
    let text = text.as_bytes();
    assert!(text.len() == 16 || text.len() == 12);
    assert!(text[0] != b'-');
    let rest = Note { start: 0, steps: 1, level: 0.0, count: 0 };
    let mut row = Row { notes: [rest; MAX_STEPS], steps: text.len() as u8, sounding: 0 };
    let mut at = 0;
    while at < text.len() {
        let mut held = 1;
        while at + held < text.len() && text[at + held] == b'-' {
            held += 1;
        }
        let level = match text[at] {
            b'X' => 1.0,
            b'o' => SOFT_NOTE,
            b'.' => 0.0,
            _ => panic!("a row is made of X, o, - and ."),
        };
        let note = Note { start: at as u8, steps: held as u8, level, count: row.sounding };
        if level > 0.0 {
            row.sounding += 1;
        }
        let mut step = 0;
        while step < held {
            row.notes[at + step] = note;
            step += 1;
        }
        at += held;
    }
    row
}

/// A rhythm, in the 16 steps of a straight speed and the 12 of a triplet one
struct Pattern {
    name: &'static str,
    straight: Row,
    triplet: Row,
}

const fn pattern(name: &'static str, straight: &str, triplet: &str) -> Pattern {
    let pattern = Pattern { name, straight: row(straight), triplet: row(triplet) };
    assert!(pattern.straight.steps == 16 && pattern.triplet.steps == 12);
    pattern
}

/// How many patterns there are
pub const PATTERNS: usize = 11;

/// The patterns, in the order of the dial: long notes and rests under the middle, busy ones over
/// it. Frozen like the speeds, once released
static ROWS: [Pattern; PATTERNS] = [
    pattern("Halves", "X-------........", "X-----......"),
    pattern("Clave", "X--X--X---X-X---", "X-X-XX-X-X-X"),
    pattern("Push", "X--X--X-X--X--X-", "X--X--X-X-X-"),
    pattern("Offbeat", "..X-..X-..X-..X-", "..X..X..X..X"),
    pattern("Cross", "X--X--X--X--X-X-", "X-X-X-X-X-X-"),
    pattern("Even", "XXXXXXXXXXXXXXXX", "XXXXXXXXXXXX"),
    pattern("Pulse", "XoooXoooXoooXooo", "XooXooXooXoo"),
    pattern("Gallop", "X-XXX-XXX-XXX-XX", "X-XX-XX-XX-X"),
    pattern("Skip", "X.XX.XX.X.XX.XX.", "XX.XX.XX.XX."),
    pattern("Stutter", "XXX.X...XXX.X...", "XX.X..XX.X.."),
    pattern("Build", "X---X---X-X-XXXX", "X--X--X-X-XX"),
];

/// The names of the patterns, in the order of the dial
pub static PATTERN_NAMES: [&str; PATTERNS] = {
    let mut names = [""; PATTERNS];
    let mut at = 0;
    while at < PATTERNS {
        names[at] = ROWS[at].name;
        at += 1;
    }
    names
};

/// What the pedal is told: its switch and its dials, 0.0 to 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlicerSettings {
    pub on: bool,
    pub pattern: f32,
    pub speed: f32,
    pub length: f32,
    pub depth: f32,
    /// The More side's: from a hard chop to notes that swell, 0.0 for none
    pub soft: f32,
    /// The More side's: every other note to the left and the rest to the right, 0.0 for none
    pub sides: f32,
}

impl Default for SlicerSettings {
    fn default() -> Self {
        Self { on: false, pattern: 0.5, speed: 0.5, length: 0.5, depth: 0.5, soft: 0.0, sides: 0.0 }
    }
}

impl EffectSettings for SlicerSettings {
    fn is_on(&self) -> bool {
        self.on
    }
}

/// The pattern as the dials shape it: how far open the signal is at any place in the round.
/// Places and lengths are in steps
#[derive(Clone, Copy)]
pub struct Shape {
    row: &'static Row,
    /// How long a step is, in quarter notes
    step: f64,
    length: f32,
    soft: f32,
    /// The fastest edge, and the shortest a note is open, which has room for two of them
    edge: f32,
    shortest: f32,
}

impl Shape {
    /// For a song at `bpm`, which decides how much of a step the fastest edge is
    pub fn new(settings: &SlicerSettings, bpm: f64) -> Self {
        let speed = Speed::at(settings.speed);
        let pattern = &ROWS[stop(settings.pattern, PATTERNS)];
        let step_s = (60.0 / bpm * speed.quarters()) as f32;
        let edge = EDGE_S / step_s;
        Self {
            row: if speed.is_triplet() { &pattern.triplet } else { &pattern.straight },
            step: speed.quarters(),
            length: LENGTH[0] + (LENGTH[1] - LENGTH[0]) * settings.length.clamp(0.0, 1.0),
            soft: settings.soft.clamp(0.0, 1.0),
            edge,
            shortest: 2.0 * edge,
        }
    }

    /// The steps the note that starts on `step` is open for, from the first that is not: what
    /// lights up on the pedal
    pub fn note_from(&self, step: u8) -> std::ops::Range<usize> {
        let note = &self.row.notes[usize::from(step).min(MAX_STEPS - 1)];
        usize::from(note.start)..usize::from(note.start + note.steps)
    }

    /// Steps in a round
    pub fn steps(&self) -> usize {
        self.row.steps as usize
    }

    /// How long a round is, in quarter notes
    fn round(&self) -> f64 {
        self.step * f64::from(self.row.steps)
    }

    /// How many notes begin in the first `quarters` quarter notes of a round
    fn notes_within(&self, quarters: f64) -> i64 {
        let steps = ((quarters / self.step - 1e-6).ceil().max(0.0) as usize).min(self.steps());
        let begins = |step: usize| {
            let note = &self.row.notes[step];
            note.level > 0.0 && usize::from(note.start) == step
        };
        (0..steps).filter(|&step| begins(step)).count() as i64
    }

    fn note(&self, at: f32) -> &Note {
        &self.row.notes[(at as usize).min(self.steps() - 1)]
    }

    /// How far open the signal is `at` steps into the round, 0.0 to 1.0. `held` is a note that
    /// was open already when it began, and does not open again
    fn opening(&self, at: f32, held: bool) -> f32 {
        let note = self.note(at);
        if note.level == 0.0 {
            return 0.0;
        }
        let whole = f32::from(note.steps);
        let open = (self.length * whole).max(self.shortest).min(LENGTH[1] * whole);
        let edge = (0.5 * self.soft * open).max(self.edge).min(0.5 * open);
        let into = at - f32::from(note.start);
        let opened = if held { 1.0 } else { eased(into / edge) };
        note.level * opened.min(eased((open - into) / edge))
    }

    /// What the pedal multiplies the signal by `at` steps into the round, with the gaps at
    /// `floor`: what the editor draws
    pub fn gain(&self, at: f32, floor: f32) -> f32 {
        floor + (1.0 - floor) * self.opening(at, false)
    }
}

/// From 0.0 to 1.0 and level at both ends
fn eased(position: f32) -> f32 {
    let position = position.clamp(0.0, 1.0);
    position * position * (3.0 - 2.0 * position)
}

/// What is left of the signal in a gap with Depth at a position of 0.0 to 1.0
pub fn floor_gain(depth: f32) -> f32 {
    if depth >= 1.0 {
        0.0
    } else {
        10.0f32.powf(-DEPTH_DB * depth.max(0.0) / 20.0)
    }
}

/// How many quarter notes into a round the pattern is at `place`, and how many notes the song had
/// before that round. A round that is a whole number of bars takes that many; any other starts
/// again with every bar, so the first step is always on a bar line, and the notes the bar cuts off
/// are not counted
fn locate(place: &Place, shape: &Shape) -> (f64, i64) {
    let (round, sounding) = (shape.round(), i64::from(shape.row.sounding));
    let bars = (round / place.bar).round();
    if bars >= 2.0 && (round / place.bar - bars).abs() < 1e-6 {
        let (bars, number) = (bars as i64, place.number);
        let into = number.rem_euclid(bars) as f64 * place.bar + place.into_bar;
        (into, number.div_euclid(bars) * sounding)
    } else {
        let whole = (place.bar / round + 1e-6).floor();
        let in_a_bar = whole as i64 * sounding + shape.notes_within(place.bar - whole * round);
        let earlier = (place.into_bar / round).floor();
        (place.into_bar - earlier * round, place.number * in_a_bar + earlier as i64 * sounding)
    }
}

pub struct Slicer {
    sample_rate: f32,
    song: Song,
    /// Whether the two channels behind the cabinet are both heard
    stereo: bool,
    /// Share of the pedal in the output: 1.0 on, 0.0 off, which is the input itself
    mix: Fade,
    floor: Dial,
    sides: Dial,
    /// Where the pattern is, in quarter notes into the round, and how many notes there were before
    /// that round
    at: f64,
    before: i64,
    /// Running by itself: it stands on the first step until something is played
    waiting: bool,
    /// The chord that started it is held open from before the first note, and does not open again
    held: bool,
    /// For how many samples the input has been quiet, and after how many it is the end
    quiet: u32,
    quiet_len: u32,
    /// What each channel is multiplied by, and the most that may move in a sample
    gains: [f32; 2],
    slope: f32,
    /// The step the note that is heard starts on, for the editor
    lit: Option<u8>,
}

impl Slicer {
    /// Allocates nothing: the pedal has no buffers
    pub fn new() -> Self {
        let mut slicer = Self {
            sample_rate: 48_000.0,
            song: Song::default(),
            stereo: false,
            mix: Fade::new(),
            floor: Dial::new(),
            sides: Dial::new(),
            at: 0.0,
            before: 0,
            waiting: true,
            held: false,
            quiet: 0,
            quiet_len: 1,
            gains: [1.0; 2],
            slope: 1.0,
            lit: None,
        };
        slicer.set_sample_rate(48_000.0);
        slicer
    }

    /// The rate the pedal runs at, which starts it over. Does not allocate
    fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.mix.set_sample_rate(sample_rate);
        self.floor.set_sample_rate(sample_rate);
        self.sides.set_sample_rate(sample_rate);
        self.quiet_len = (QUIET_S * sample_rate) as u32;
        // The steepest an edge of `eased` is, is one and a half times its mean
        self.slope = 1.5 / (EDGE_S * sample_rate);
        self.reset();
    }

    fn reset(&mut self) {
        self.mix.snap(false);
        self.wait();
        self.lit = None;
    }

    /// Stands on the first step until something is played
    fn wait(&mut self) {
        self.waiting = true;
        self.held = false;
        self.at = 0.0;
        self.before = 0;
        self.quiet = 0;
    }

    /// Running by itself: whether a phrase has ended, or the next one begins, with this sample
    fn listen(&mut self, level: f32) {
        if self.waiting {
            if level > STRUCK {
                self.waiting = false;
                self.held = true;
            }
        } else if level > QUIET {
            self.quiet = 0;
        } else {
            self.quiet += 1;
            if self.quiet >= self.quiet_len {
                self.wait();
            }
        }
    }

    fn process<const N: usize>(
        &mut self,
        settings: &SlicerSettings,
        mut channels: [&mut [f32]; N],
    ) {
        let bpm = self.song.bpm;
        let shape = Shape::new(settings, bpm);
        let round = shape.round();
        let pace = self.song.quarters_per_sample(self.sample_rate);
        let floor = floor_gain(settings.depth);
        let sides = if N == 2 && self.stereo { settings.sides.clamp(0.0, 1.0) } else { 0.0 };
        let mut place = self.song.place;
        if let Some(place) = &place {
            (self.at, self.before) = locate(place, &shape);
            self.waiting = false;
            self.held = false;
        }

        for index in 0..channels[0].len() {
            let starting = self.mix.is_out();
            if starting {
                // The input is the output until the pedal is on
                if !settings.on {
                    self.lit = None;
                    return;
                }
                // Nothing is heard of it yet, so there is nothing to smooth. By itself it starts
                // with what is played
                self.floor.snap(floor);
                self.sides.snap(sides);
                if place.is_none() {
                    self.wait();
                }
            }
            if place.is_none() {
                let level = channels.iter().fold(0.0f32, |level, c| level.max(c[index].abs()));
                self.listen(level);
            }

            let mix = self.mix.next(settings.on);
            let floor = self.floor.next(floor);
            let sides = self.sides.next(sides);
            // A pattern or a speed of fewer steps may have been picked since
            if self.at >= round {
                self.at %= round;
                self.before += i64::from(shape.row.sounding);
                self.held = false;
            }
            let at = (self.at / shape.step) as f32;
            let note = shape.note(at);
            self.held &= at < f32::from(shape.row.notes[0].steps);
            let opening =
                if self.waiting { shape.row.notes[0].level } else { shape.opening(at, self.held) };
            // Every other note to the left, counted on through the rounds and the bars
            let nth = self.before + i64::from(note.count);
            let near = nth.rem_euclid(2) as usize;
            for (side, channel) in channels.iter_mut().enumerate() {
                let share = if side == near || N == 1 { 1.0 } else { 1.0 - sides };
                let target = floor + (1.0 - floor) * opening * share;
                let gain = &mut self.gains[side];
                *gain = if starting {
                    target
                } else {
                    *gain + (target - *gain).clamp(-self.slope, self.slope)
                };
                channel[index] *= 1.0 + mix * (*gain - 1.0);
            }

            if let Some(place) = &mut place {
                self.at += pace;
                place.into_bar += pace;
                if place.into_bar >= place.bar {
                    *place = Place::new(place.into_bar, place.bar, place.number);
                    (self.at, self.before) = locate(place, &shape);
                }
            } else if !self.waiting {
                self.at += pace;
            }
        }
        self.song.place = place;
        let note = shape.note((self.at / shape.step) as f32);
        self.lit = (!self.waiting && note.level > 0.0).then_some(note.start);
    }
}

impl Effect for Slicer {
    type Settings = SlicerSettings;

    fn new() -> Self {
        Slicer::new()
    }

    fn set_up(&mut self, zone: Zone, rates: Rates) {
        self.set_sample_rate(rates.in_zone(zone));
    }

    fn put_away(&mut self) {
        self.reset();
    }

    /// It keeps nothing of its input
    fn is_idle(&self) -> bool {
        true
    }

    fn follow_song(&mut self, song: &Song, stereo: bool) {
        self.song = *song;
        self.stereo = stereo;
    }

    fn lit_step(&self) -> Option<u8> {
        self.lit
    }

    fn process_front(&mut self, settings: &SlicerSettings, block: &mut [f32]) {
        self.process(settings, [block]);
    }

    fn process_back(&mut self, settings: &SlicerSettings, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        self.process(settings, [&mut left[..len], &mut right[..len]]);
    }
}

#[cfg(test)]
mod tests;
