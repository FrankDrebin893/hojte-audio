use super::*;
use crate::test_util::to_db;

const RATE: f32 = 48_000.0;
const BPM: f64 = 120.0;
// A sixteenth at 120 bpm
const STEP: usize = 6000;

fn place(into_bar: f64, bar: f64, number: i64) -> Option<Place> {
    Some(Place { into_bar, bar, number })
}

/// The start of a song in 4/4 at 120
fn from_the_top() -> Song {
    Song { bpm: BPM, place: place(0.0, 4.0, 0) }
}

fn on() -> SlicerSettings {
    SlicerSettings { on: true, ..SlicerSettings::default() }
}

/// The dial's position for the pattern of a name, and for a speed
fn pattern(name: &str) -> f32 {
    let at = PATTERN_NAMES.iter().position(|&known| known == name).unwrap();
    at as f32 / (PATTERNS - 1) as f32
}

fn speed(speed: Speed) -> f32 {
    speed as usize as f32 / (Speed::ALL.len() - 1) as f32
}

fn at_rate(rate: f32) -> Slicer {
    let mut slicer = Slicer::new();
    slicer.set_sample_rate(rate);
    slicer
}

/// Plays `input` behind the cabinet, told where `song` is before each piece of `piece` samples,
/// and gives both channels
fn play(
    slicer: &mut Slicer,
    settings: &SlicerSettings,
    song: Song,
    input: &[f32],
    piece: usize,
    stereo: bool,
) -> [Vec<f32>; 2] {
    let mut out = [input.to_vec(), input.to_vec()];
    let rate = slicer.sample_rate;
    for start in (0..input.len()).step_by(piece) {
        let end = (start + piece).min(input.len());
        let [left, right] = &mut out;
        slicer.follow_song(&song.after(start, rate), stereo);
        slicer.process_back(settings, &mut left[start..end], &mut right[start..end]);
    }
    out
}

/// What the pedal multiplies a signal by from `song`, a place in one, on: what it makes of a
/// steady 1.0. Switched on a tenth of a second before
fn gains(settings: &SlicerSettings, song: Song, samples: usize) -> Vec<f32> {
    let mut slicer = at_rate(RATE);
    let earlier = 4800.0 * song.quarters_per_sample(RATE);
    let before = Song {
        place: song
            .place
            .map(|place| Place::new(place.into_bar - earlier, place.bar, place.number)),
        ..song
    };
    play(&mut slicer, settings, before, &[1.0; 4800], 32, false);
    let [left, _] = play(&mut slicer, settings, song, &vec![1.0; samples], 32, false);
    left
}

fn steepest(signal: &[f32]) -> f32 {
    signal.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
}

/// Which steps of a row are heard, as the row is written but for its held steps
fn written(row: &Row) -> String {
    (0..row.steps)
        .map(|step| {
            let note = row.notes[step as usize];
            match note.level {
                _ if note.start != step => '-',
                1.0 => 'X',
                0.0 => '.',
                _ => 'o',
            }
        })
        .collect()
}

/// A slot keeps the position of the dials, so what they pick is never moved once released: a new
/// pattern or speed would move all the others
#[test]
fn test_the_patterns_and_the_speeds_are_the_ones_that_were_frozen() {
    let frozen = [
        ("Halves", "X-------........", "X-----......"),
        ("Clave", "X--X--X---X-X---", "X-X-XX-X-X-X"),
        ("Push", "X--X--X-X--X--X-", "X--X--X-X-X-"),
        ("Offbeat", "..X-..X-..X-..X-", "..X..X..X..X"),
        ("Cross", "X--X--X--X--X-X-", "X-X-X-X-X-X-"),
        ("Even", "XXXXXXXXXXXXXXXX", "XXXXXXXXXXXX"),
        ("Pulse", "XoooXoooXoooXooo", "XooXooXooXoo"),
        ("Gallop", "X-XXX-XXX-XXX-XX", "X-XX-XX-XX-X"),
        ("Skip", "X.XX.XX.X.XX.XX.", "XX.XX.XX.XX."),
        ("Stutter", "XXX.X...XXX.X...", "XX.X..XX.X.."),
        ("Build", "X---X---X-X-XXXX", "X--X--X-X-XX"),
    ];
    for (row, (name, straight, triplet)) in ROWS.iter().zip(frozen) {
        assert_eq!(row.name, name);
        assert_eq!(written(&row.straight), straight, "{name}");
        assert_eq!(written(&row.triplet), triplet, "{name}");
        for row in [&row.straight, &row.triplet] {
            let sounding = written(row).chars().filter(|&step| step == 'X' || step == 'o').count();
            assert_eq!(usize::from(row.sounding), sounding, "{name}");
        }
    }
    assert_eq!(Speed::NAMES, ["1/8", "1/8 T", "1/16", "1/16 T", "1/32"]);
    assert_eq!(Speed::ALL.map(Speed::quarters), [0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125]);
    // As it comes: every sixteenth
    let middle = SlicerSettings::default();
    assert_eq!(PATTERN_NAMES[stop(middle.pattern, PATTERNS)], "Even");
    assert_eq!(Speed::at(middle.speed), Speed::Sixteenth);
    // Every stop is where the tape says it is, and the ends of the dials are the last ones
    for (at, &name) in PATTERN_NAMES.iter().enumerate() {
        assert_eq!(stop(pattern(name), PATTERNS), at);
    }
    for (at, step) in Speed::ALL.into_iter().enumerate() {
        assert_eq!((Speed::at(speed(step)), step as usize), (step, at));
    }
    assert_eq!(stop(1.3, PATTERNS), PATTERNS - 1);
}

/// Every step of every pattern at every speed, over two bars: a note is open right after it
/// begins and shut before the next one, a rest is shut, and a soft note is softer
#[test]
fn test_every_pattern_plays_its_notes_on_the_steps_of_the_bar() {
    for (index, row) in ROWS.iter().enumerate() {
        for step in Speed::ALL {
            let settings = SlicerSettings {
                pattern: index as f32 / (PATTERNS - 1) as f32,
                speed: speed(step),
                depth: 1.0,
                ..on()
            };
            let heard = gains(&settings, from_the_top(), 2 * 96_000);
            let row = if step.is_triplet() { &row.triplet } else { &row.straight };
            // Two quarter notes a second
            let len = step.quarters() * f64::from(RATE) / 2.0;
            for (nth, text) in written(row).chars().cycle().enumerate() {
                let at = (nth as f64 * len) as usize;
                if at + len as usize > heard.len() {
                    break;
                }
                // A quarter and nine tenths of the way through the step: a note of one step is
                // open half of it
                let (early, late) =
                    (heard[at + (0.25 * len) as usize], heard[at + (0.9 * len) as usize]);
                let name = PATTERN_NAMES[index];
                let message = format!("{name} {step:?} step {nth} ({text}): {early} {late}");
                match text {
                    'X' => assert!(early > 0.999, "{message}"),
                    'o' => assert!((early - SOFT_NOTE).abs() < 0.001 && late < 0.001, "{message}"),
                    '.' => assert!(early < 0.001 && late < 0.001, "{message}"),
                    _ => {}
                }
            }
        }
    }
}

/// Length is the share of a note that is heard, however long the note, and Depth what is left in
/// the gap: 12 dB a number down to nothing at 10. An open note is as loud as without the pedal
#[test]
fn test_length_and_depth_are_what_the_dials_say() {
    for length in [0.0, 0.25, 0.5, 0.75, 1.0] {
        for (name, note, round) in [("Even", STEP, STEP), ("Halves", 8 * STEP, 16 * STEP)] {
            let settings = SlicerSettings { length, depth: 1.0, pattern: pattern(name), ..on() };
            let heard = gains(&settings, from_the_top(), round);
            // Half-way up an edge of 3 ms at each end
            let open = heard.iter().filter(|&&gain| gain > 0.5).count() as f32 + 0.003 * RATE;
            let share = open / note as f32;
            assert!((share - (0.1 + 0.8 * length)).abs() < 0.002, "{name} {length}: {share}");
            let loudest = heard.iter().copied().fold(0.0, f32::max);
            assert!((loudest - 1.0).abs() < 1e-6, "{name} {length}: {loudest}");
        }
    }
    for tenth in 0..=10 {
        let settings = SlicerSettings { depth: tenth as f32 / 10.0, ..on() };
        let heard = gains(&settings, from_the_top(), STEP);
        let gap = heard[STEP * 9 / 10];
        if tenth == 10 {
            assert_eq!(gap, 0.0);
        } else {
            assert!((to_db(gap) + 12.0 * tenth as f32).abs() < 0.05, "Depth {tenth}: {gap}");
        }
    }
}

/// Soft takes the edges from the hardest chop to a note that only swells up and down
#[test]
fn test_soft_makes_the_notes_swell() {
    let rise = |soft: f32| {
        let heard = gains(&SlicerSettings { soft, depth: 1.0, ..on() }, from_the_top(), STEP);
        heard.iter().position(|&gain| gain > 0.999).unwrap() as f32 / RATE * 1000.0
    };
    let (hard, half, soft) = (rise(0.0), rise(0.5), rise(1.0));
    assert!(hard > 2.0 && hard < 3.1, "{hard} ms");
    // Half a step of 125 ms is open: it is up in the middle of that
    assert!((half - 15.0).abs() < 1.5, "{half} ms");
    assert!((soft - 30.0).abs() < 2.0, "{soft} ms");
}

/// Where a round of the pattern stands in the song: on the bar line, in every time. And how many
/// notes the song had before it, where every step is one
#[test]
fn test_a_round_starts_on_a_bar_line() {
    use Speed::{Eighth, Sixteenth, ThirtySecond};
    let at = |into: f64, bar: f64, number: i64, step: Speed| {
        let shape = Shape::new(&SlicerSettings { speed: speed(step), ..on() }, BPM);
        locate(&Place { into_bar: into, bar, number }, &shape)
    };
    // 4/4: sixteenths take a bar, eighths two, and there are two rounds of thirty-seconds in one
    assert_eq!(at(1.5, 4.0, 7, Sixteenth), (1.5, 7 * 16));
    assert_eq!(at(1.5, 4.0, 6, Eighth), (1.5, 3 * 16));
    assert_eq!(at(1.5, 4.0, 7, Eighth), (5.5, 3 * 16));
    assert_eq!(at(3.0, 4.0, 7, ThirtySecond), (1.0, 15 * 16));
    // In a count-in the bars are under 0, and the rounds go on through the first
    assert_eq!(at(1.0, 4.0, -1, Eighth), (5.0, -16));
    assert_eq!(at(1.0, 4.0, -1, ThirtySecond), (1.0, -2 * 16));
    // 3/4 and 6/8 are three quarter notes: a round of sixteenths is cut short by the next bar, one
    // of thirty-seconds starts a second time and is, and one of eighths never gets past the first
    // three. Only the notes there is room for count
    for number in 0..4 {
        assert_eq!(at(0.0, 3.0, number, Sixteenth), (0.0, 12 * number));
        assert_eq!(at(2.5, 3.0, number, ThirtySecond), (0.5, 24 * number + 16));
        assert_eq!(at(2.5, 3.0, number, Eighth), (2.5, 6 * number));
    }
    // 2/4: a round of sixteenths takes two bars
    assert_eq!(at(1.0, 2.0, 3, Sixteenth), (3.0, 16));
    // 5/4 and 7/8
    assert_eq!(at(4.5, 5.0, 2, Sixteenth), (0.5, 2 * 20 + 16));
    assert_eq!(at(3.0, 3.5, 2, Sixteenth), (3.0, 2 * 14));
}

/// The same played: in 3/4 the first step falls on every bar line, and what the song has played
/// before makes no difference
#[test]
fn test_a_bar_of_three_starts_the_pattern_over() {
    let settings = SlicerSettings { pattern: pattern("Halves"), depth: 1.0, ..on() };
    let waltz = Song { bpm: BPM, place: place(0.0, 3.0, 0) };
    // Three quarter notes are 72000 samples, and the note of Halves is open for four steps
    let heard = gains(&settings, waltz, 3 * 72_000);
    for bar in 0..3 {
        let from = bar * 72_000;
        assert!(heard[from + 2 * STEP] > 0.999, "bar {bar}");
        assert!(heard[from + 11 * STEP] < 0.001, "bar {bar}");
        assert!(heard[from] < 0.001, "bar {bar}");
    }
    // Started in the middle of the song it is the same from there on
    for start in [1000, 50_000, 100_001] {
        let part = gains(&settings, waltz.after(start, RATE), 72_000);
        for (index, (&a, &b)) in heard[start..].iter().zip(&part).enumerate().skip(300) {
            assert!((a - b).abs() < 1e-3, "from {start}, sample {index}: {a} and {b}");
        }
    }
}

/// How the host cuts the song into blocks is not heard: bars that are crossed in the middle of a
/// piece, and a tempo whose steps are no whole number of samples
#[test]
fn test_the_size_of_the_pieces_is_not_heard() {
    let input: Vec<f32> = (0..60_000).map(|i| (i as f32 * 0.03).sin()).collect();
    for (song, settings) in [
        (Song { bpm: 133.7, place: place(2.9, 3.0, 4) }, on()),
        (Song { bpm: 250.0, place: place(3.9, 4.0, 1) }, SlicerSettings { speed: 1.0, ..on() }),
        (Song { bpm: 97.3, place: None }, SlicerSettings { pattern: 0.1, ..on() }),
    ] {
        let settings = SlicerSettings { sides: 0.7, soft: 0.2, ..settings };
        let whole = play(&mut at_rate(RATE), &settings, song, &input, 32, true);
        for piece in [1, 7, 31] {
            let cut = play(&mut at_rate(RATE), &settings, song, &input, piece, true);
            for side in 0..2 {
                for (index, (a, b)) in whole[side].iter().zip(&cut[side]).enumerate() {
                    assert!((a - b).abs() < 2e-4, "{song:?} by {piece}, sample {index}: {a} {b}");
                }
            }
        }
    }
}

/// Nothing the pedal does is a click: no note, no jump of the song and no dial moves the level
/// faster than the hardest edge. The switch is a fade of its own over that, 10 ms long
/// (`test_off_is_the_input_itself`)
#[test]
fn test_nothing_moves_faster_than_the_hardest_edge() {
    // The middle of an eased edge is half as steep again as its mean. The rest is rounding
    let limit = 1.5 / (EDGE_S * RATE) + 1e-6;
    let mut slicer = at_rate(RATE);
    let mut heard = Vec::new();
    let mut settings = SlicerSettings { depth: 1.0, sides: 1.0, ..on() };
    let mut last =
        play(&mut slicer, &settings, from_the_top(), &[1.0; 4800], 32, true).map(|side| side[4799]);
    for turn in 0..400_usize {
        // A song that jumps about, speeds up, stops and goes on, and dials that do the same
        let to = (turn * 7919 % 1000) as f64 / 250.0;
        let stopped = turn % 7 == 3;
        let song = Song {
            bpm: 40.0 + (turn * 37 % 600) as f64,
            place: if stopped { None } else { place(to, 4.0, turn as i64) },
        };
        match turn % 5 {
            0 => settings.pattern = (turn / 5 % 11) as f32 / 10.0,
            1 => settings.speed = (turn / 5 % 5) as f32 / 4.0,
            2 => settings.length = (turn / 5 % 3) as f32 / 2.0,
            3 => settings.soft = (turn / 5 % 2) as f32,
            _ => settings.sides = (turn / 5 % 2) as f32,
        }
        let out = play(&mut slicer, &settings, song, &[1.0; 977], 32, true);
        for side in 0..2 {
            assert!(out[side].iter().all(|gain| (0.0..=1.0).contains(gain)), "turn {turn}");
            let joined: Vec<f32> = [last[side]].into_iter().chain(out[side].clone()).collect();
            let step = steepest(&joined);
            assert!(step <= limit, "turn {turn} side {side}: {step} over {limit}");
            last[side] = out[side][976];
        }
        heard.extend_from_slice(&out[0]);
    }
    // And it did something meanwhile
    assert!(heard.iter().any(|&gain| gain < 0.01) && heard.iter().any(|&gain| gain > 0.99));
}

/// At the fastest step of the fastest song a note still opens all the way, without a click
#[test]
fn test_the_fastest_song_still_has_whole_notes() {
    for bpm in [300.0, 600.0, crate::song::BPM[1]] {
        for length in [0.0, 1.0] {
            let settings = SlicerSettings { speed: 1.0, length, depth: 1.0, ..on() };
            let heard = gains(&settings, Song { bpm, ..from_the_top() }, 48_000);
            let loudest = heard.iter().copied().fold(0.0, f32::max);
            let softest = heard.iter().copied().fold(1.0, f32::min);
            assert!(loudest > 0.97, "{bpm} bpm, Length {length}: {loudest}");
            assert!(softest < 0.1, "{bpm} bpm, Length {length}: {softest}");
        }
    }
}

/// Off it is the input to the bit, whatever the song does, and it goes on and off in a fade
#[test]
fn test_off_is_the_input_itself() {
    let input: Vec<f32> = (0..9600).map(|i| 0.7 * (i as f32 * 0.05).sin()).collect();
    for song in [from_the_top(), Song::default()] {
        let mut slicer = at_rate(RATE);
        let off = SlicerSettings { on: false, ..on() };
        assert_eq!(play(&mut slicer, &off, song, &input, 32, true)[0], input);
        // On in the middle of a gap, and off again
        let hard = SlicerSettings { depth: 1.0, ..on() };
        let gap = Song { place: place(0.2, 4.0, 0), ..song };
        let ones = [1.0; 960];
        let [going_on, _] = play(&mut slicer, &hard, gap, &ones, 32, true);
        assert!(steepest(&going_on) < 0.003 && going_on[0] > 0.99 && going_on[700] < 0.01);
        let [going_off, _] = play(&mut slicer, &off, gap, &ones, 32, true);
        assert!(steepest(&going_off) < 0.003);
        assert!(going_off[500..].iter().all(|&gain| gain == 1.0));
        assert_eq!(slicer.lit_step(), None);
        assert_eq!(play(&mut slicer, &off, song, &input, 32, true)[1], input);
    }
}

/// With no song it waits, and the chord that is struck is heard from its first sample and starts
/// the pattern, at the tempo it is given. When the strings have been quiet it waits again
#[test]
fn test_by_itself_it_starts_with_the_chord() {
    let free = Song { bpm: 90.0, place: None };
    let step = 8000;
    let quiet = vec![0.0005; 30_000];
    for (name, first) in [("Even", 1.0), ("Offbeat", 0.0)] {
        let settings = SlicerSettings { depth: 1.0, pattern: pattern(name), ..on() };
        let mut slicer = at_rate(RATE);
        for phrase in 0..3 {
            // However long it has waited, and wherever it was when the last phrase ended
            play(&mut slicer, &settings, free, &quiet[..25_000 + 1111 * phrase], 32, false);
            assert_eq!(slicer.lit_step(), None);
            let [heard, _] =
                play(&mut slicer, &settings, free, &vec![1.0; 4 * step - 900 * phrase], 32, false);
            assert!((heard[0] - first).abs() < 0.01, "{name}: {}", heard[0]);
            let expected = if name == "Even" { [1.0, 1.0, 1.0] } else { [0.0, 0.0, 1.0] };
            for (nth, gain) in expected.into_iter().enumerate() {
                let at = nth * step;
                assert!((heard[at + step / 4] - gain).abs() < 0.01, "{name} step {nth}");
                assert!(nth == 2 && name == "Offbeat" || heard[at + step * 3 / 4] < 0.01);
            }
        }
    }
    // A note that is only ringing out softly does not start it over
    let mut slicer = at_rate(RATE);
    let settings = SlicerSettings { depth: 1.0, ..on() };
    play(&mut slicer, &settings, free, &vec![0.5; 3 * step], 32, false);
    play(&mut slicer, &settings, free, &quiet[..4000], 32, false);
    let [heard, _] = play(&mut slicer, &settings, free, &vec![0.5; step], 32, false);
    // Half a step on: in the gap of the fourth note, and then in the fifth
    assert!(heard[1000] < 0.01 && heard[4000 + step / 4] > 0.49);
}

/// A song that stops leaves the pattern where it is, and one that starts takes it along
#[test]
fn test_a_song_that_stops_and_starts_is_followed() {
    let settings = SlicerSettings { depth: 1.0, ..on() };
    let mut slicer = at_rate(RATE);
    play(&mut slicer, &settings, from_the_top(), &vec![1.0; 2 * STEP], 32, false);
    let stopped = Song { bpm: BPM, place: None };
    let [heard, _] = play(&mut slicer, &settings, stopped, &vec![1.0; STEP], 32, false);
    assert!(heard[STEP / 4] > 0.999 && heard[STEP * 3 / 4] < 0.001);
    let [heard, _] =
        play(&mut slicer, &settings, from_the_top().after(1500, RATE), &vec![1.0; STEP], 32, false);
    assert!(heard[500] > 0.999 && heard[3000] < 0.001 && heard[STEP - 1500 + 500] > 0.999);
}

/// The side each note is on, in turn, `true` for the left: every one is on one of them only
fn sides_of(left: &[f32], right: &[f32]) -> Vec<bool> {
    let (mut turns, mut open) = (Vec::new(), false);
    for (&l, &r) in left.iter().zip(right).skip(1000) {
        let loud = l.max(r) > 0.9;
        if loud && !open {
            turns.push(l > r);
            assert!(l.min(r) < 0.01, "{l} and {r}");
        }
        open = loud;
    }
    turns
}

/// Also where it runs by itself, round after round, with an odd number of notes in each
#[test]
fn test_sides_goes_on_in_turn_with_no_song() {
    for (name, notes) in [("Halves", 1), ("Clave", 5)] {
        let settings = SlicerSettings { pattern: pattern(name), depth: 1.0, sides: 1.0, ..on() };
        let free = Song { bpm: 240.0, place: None };
        // Six rounds of a second each
        let input = vec![1.0; 6 * 48_000];
        let [left, right] = play(&mut at_rate(RATE), &settings, free, &input, 32, true);
        let turns = sides_of(&left, &right);
        assert!(turns.len() >= 6 * notes - 1, "{name}: {} notes", turns.len());
        assert!(turns.windows(2).all(|pair| pair[0] != pair[1]), "{name}: {turns:?}");
    }
}

/// Also over the bar line of a bar that cuts the round short, at every speed: 3/4, 5/4 and 7/8.
/// Not asked of Pulse, whose soft notes `sides_of` does not hear
#[test]
fn test_sides_goes_on_in_turn_where_the_bar_cuts_the_pattern_short() {
    for bar in [3.0, 3.5, 5.0] {
        for name in PATTERN_NAMES.into_iter().filter(|&name| name != "Pulse") {
            for step in Speed::ALL {
                let settings = SlicerSettings {
                    pattern: pattern(name),
                    speed: speed(step),
                    depth: 1.0,
                    sides: 1.0,
                    ..on()
                };
                let song = Song { bpm: 240.0, place: place(0.0, bar, 5) };
                // Six bars of it
                let input = vec![1.0; (6.0 * bar * 12_000.0) as usize];
                let [left, right] = play(&mut at_rate(RATE), &settings, song, &input, 32, true);
                let turns = sides_of(&left, &right);
                assert!(turns.len() >= 5, "{name} {step:?} in {bar}: {} notes", turns.len());
                let in_turn = turns.windows(2).all(|pair| pair[0] != pair[1]);
                assert!(in_turn, "{name} {step:?} in {bar}: {turns:?}");
            }
        }
    }
}

/// Sides sends the notes to the left and the right in turn, also where a round has an odd number
/// of them, and is left out where only one channel is heard. Gaps are the same on both sides
#[test]
fn test_sides_sends_every_other_note_to_each_side() {
    for (name, notes) in [("Even", 16), ("Halves", 1), ("Clave", 5)] {
        let settings = SlicerSettings {
            pattern: pattern(name),
            speed: 1.0,
            length: 1.0,
            depth: 0.9,
            sides: 1.0,
            ..on()
        };
        let mut slicer = at_rate(RATE);
        let input = vec![1.0; 2 * 96_000];
        let [left, right] = play(&mut slicer, &settings, from_the_top(), &input, 32, true);
        let turns = sides_of(&left, &right);
        // Two bars are four rounds
        assert!(turns.len() >= 4 * notes - 1, "{name}: {} notes", turns.len());
        assert!(turns.windows(2).all(|pair| pair[0] != pair[1]), "{name}: {turns:?}");

        let plain = SlicerSettings { sides: 0.0, ..settings };
        let [left, right] =
            play(&mut at_rate(RATE), &settings, from_the_top(), &input[..48_000], 32, false);
        let [without, _] =
            play(&mut at_rate(RATE), &plain, from_the_top(), &input[..48_000], 32, true);
        assert!(left == without && right == without, "{name} where one channel is heard");
    }
}

/// In front of the amp, at four times the rate, it is the same rhythm
#[test]
fn test_both_sides_of_the_amp_are_the_same_rhythm() {
    let settings = SlicerSettings { soft: 0.3, pattern: pattern("Gallop"), ..on() };
    let behind = play(&mut at_rate(RATE), &settings, from_the_top(), &vec![1.0; 48_000], 32, true);
    let mut slicer = at_rate(4.0 * RATE);
    let mut front = vec![1.0; 4 * 48_000];
    for (nth, block) in front.chunks_mut(128).enumerate() {
        slicer.follow_song(&from_the_top().after(32 * nth, RATE), false);
        slicer.process_front(&settings, block);
    }
    for index in 1000..48_000 {
        let (a, b) = (behind[0][index], front[4 * index]);
        assert!((a - b).abs() < 2e-3, "sample {index}: {a} and {b}");
    }
}

/// The step that is lit is the one the note that plays began on, and none is in a rest
#[test]
fn test_the_note_that_plays_is_lit() {
    let settings = SlicerSettings { pattern: pattern("Skip"), ..on() };
    let text = written(&ROWS[stop(settings.pattern, PATTERNS)].straight);
    let mut slicer = at_rate(RATE);
    for (step, text) in text.chars().enumerate() {
        let song = from_the_top().after(step * STEP, RATE);
        play(&mut slicer, &settings, song, &[1.0; 3200], 32, true);
        assert_eq!(slicer.lit_step(), (text == 'X').then_some(step as u8), "step {step}");
    }
    let held = SlicerSettings { pattern: pattern("Halves"), ..on() };
    play(&mut slicer, &held, from_the_top().after(5 * STEP, RATE), &[1.0; 64], 32, true);
    assert_eq!(slicer.lit_step(), Some(0));
    let shape = Shape::new(&held, BPM);
    assert_eq!((shape.note_from(0), shape.note_from(9)), (0..8, 9..10));
}
