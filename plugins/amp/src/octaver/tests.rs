//! What the octaver holds: both octaves of notes and of chords, how clean, how even, how soon and
//! how loud they are

use super::*;
use crate::dsp::lerp;
use crate::mods::FADE_MS;
use crate::test_util::*;
use suite_common::measure::{alias_level_db, tone_level};

const HOST_RATE: f32 = 48_000.0;
/// What the amp makes of it, which the pedal in front of it is called at
const FRONT_RATE: f32 = 192_000.0;

/// Nothing is heard of this (-240 dBFS), and all that keeps the filters out of denormals is under it
const SILENCE: f32 = 1.0e-12;

/// The pedal as it comes, every dial at 5
const ON: OctaverSettings = OctaverSettings { on: true, down: 0.5, up: 0.5, dry: 0.5, tone: 0.5 };
/// One octave alone, as bright as it gets
const DOWN: OctaverSettings = OctaverSettings { up: 0.0, dry: 0.0, tone: 1.0, ..ON };
const UP: OctaverSettings = OctaverSettings { down: 0.0, dry: 0.0, tone: 1.0, ..ON };
const EACH: [(&str, OctaverSettings, f64); 2] = [("down", DOWN, 0.5), ("up", UP, 2.0)];

const E2: f32 = 82.41;
const G2: f32 = 98.0;
const A2: f32 = 110.0;
const B2: f32 = 123.47;
const D3: f32 = 146.83;
const E3: f32 = 164.81;
const G3: f32 = 196.0;
const GS3: f32 = 207.65;
const A3: f32 = 220.0;
const B3: f32 = 246.94;
const E4: f32 = 329.63;
const G4: f32 = 392.0;
const E5: f32 = 659.26;

/// A string that is held and does not die away: its partials can be told from everything else
const HELD: Pluck = Pluck { decay_s: 1000.0, damping: 0.0, pick_position: 0.13 };
/// Highest partial of a made-up string
const STRING_TOP_HZ: f64 = 6000.0;

/// Strings held together for `seconds`
fn held(notes: &[f32], rate: f32, seconds: f32) -> Vec<f32> {
    strummed(notes, rate, seconds, 0)
}

/// Strings held for `seconds`, each picked `way` ms or a little more after the one below it. Another
/// way is another chord to the octaver: how the strings stand in their waves to each other decides
/// what two that are close together do to one another
fn strummed(notes: &[f32], rate: f32, seconds: f32, way: usize) -> Vec<f32> {
    let mut chord = vec![0.0; (seconds * rate) as usize];
    for (number, &note) in notes.iter().enumerate() {
        let late_ms = (way * number) as f32 + 0.13 * (way * number * number % 29) as f32;
        let late = (late_ms * 0.001 * rate) as usize;
        let string = stiff_string(note, 0.0, HELD, rate, chord.len() - late);
        chord[late..].iter_mut().zip(string).for_each(|(sum, string)| *sum += 0.3 * string);
    }
    chord
}

/// The strings of a chord written as its frets, from the low E string up, `x` for one not played
fn fretted(frets: &str) -> Vec<f32> {
    const OPEN: [f32; 6] = [E2, A2, D3, G3, B3, E4];
    let strings = frets.chars().zip(OPEN);
    let played = strings.filter_map(|(fret, open)| Some((fret.to_digit(10)?, open)));
    played.map(|(fret, open)| open * 2.0f32.powf(fret as f32 / 12.0)).collect()
}

/// Where the partials of these strings would be if the strings were `times` as high
fn partials(notes: &[f32], times: f64) -> Vec<f64> {
    let of_one = |&note: &f32| {
        let count = (STRING_TOP_HZ / note as f64) as usize;
        (1..=count).map(move |number| note as f64 * times * number as f64)
    };
    notes.iter().flat_map(of_one).collect()
}

/// `input` through the pedal in front of the amp, at `rate`, in blocks of `block`
fn front_in(settings: OctaverSettings, input: &[f32], rate: f32, block: usize) -> Vec<f32> {
    let mut pedal = Octaver::new();
    pedal.set_sample_rate(rate);
    let mut output = input.to_vec();
    for block in output.chunks_mut(block) {
        pedal.process_mono(&settings, block);
    }
    output
}

/// Both channels through the pedal behind the cabinet, at the host's rate, in blocks of `block`
fn back_in(
    settings: OctaverSettings,
    channels: [&[f32]; 2],
    rate: f32,
    block: usize,
) -> [Vec<f32>; 2] {
    let mut pedal = Octaver::new();
    pedal.set_sample_rate(rate);
    let [mut left, mut right] = channels.map(<[f32]>::to_vec);
    for (left, right) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        pedal.process_stereo(&settings, left, right);
    }
    [left, right]
}

/// The same on both channels through the pedal behind the cabinet: the left one
fn back(settings: OctaverSettings, input: &[f32]) -> Vec<f32> {
    let [left, right] = back_in(settings, [input, input], HOST_RATE, 64);
    assert!(left == right, "the same on both channels came out different");
    left
}

/// What an octave of held strings has in it besides that octave, in dB against all of it
fn besides_db(settings: OctaverSettings, notes: &[f32], times: f64) -> f32 {
    let octave = back(settings, &held(notes, HOST_RATE, 1.5));
    alias_level_db(&octave[24_000..], HOST_RATE, &partials(notes, times)) as f32
}

/// Notes and chords, and the most that may be in the octave down and up of each besides the
/// octave. Two partials closer together than a filter is wide beat there, so there is more in a
/// chord than in a note, and more in the octave up, whose filters have more partials each
const CHORDS: [(&str, &[f32], f32, f32); 12] = [
    ("E2", &[E2], -34.0, -15.5),
    ("A2", &[A2], -30.0, -18.0),
    ("E3", &[E3], -35.0, -21.0),
    ("B3", &[B3], -45.0, -24.0),
    ("E4", &[E4], -45.0, -28.0),
    ("E5", &[E5], -45.0, -32.0),
    ("E power chord", &[E2, B2, E3], -13.5, -10.5),
    ("A power chord", &[A2, E3, A3], -13.5, -12.5),
    ("minor third", &[GS3, B3], -13.0, -10.0),
    ("E major", &[E2, B2, E3, GS3, B3, E4], -8.0, -7.0),
    ("E major, high", &[E3, GS3, B3, E4], -9.0, -7.0),
    ("G major", &[G2, B2, D3, G3, B3, G4], -9.0, -7.0),
];

/// How long after the string itself an octave is at half its level, and how long after the string
/// it is down to a tenth, in ms. Levels are over two waves of the string
fn rise_and_fall_ms(settings: OctaverSettings, note: f32) -> (f32, f32) {
    let (start, stop) = (4800, 28_800);
    let mut string = vec![0.0; start];
    string.extend(held(&[note], HOST_RATE, 0.5));
    string.extend([0.0; 9600]);
    let waves = (2.0 * HOST_RATE / note) as usize;
    let times = |samples: &[f32]| {
        let levels: Vec<f32> = samples.windows(waves).map(rms).collect();
        let top = rms(&samples[16_000..stop]);
        let risen = levels.iter().position(|&level| level > 0.5 * top).unwrap();
        let fallen = levels.iter().rposition(|&level| level > 0.1 * top).unwrap();
        [risen, fallen].map(|at| at as f32 * 1000.0 / HOST_RATE)
    };
    let [string, octave] = [times(&string), times(&back(settings, &string))];
    (octave[0] - string[0], octave[1] - string[1])
}

/// The level of an octave against the string it is made of, in dB
fn octave_level_db(settings: OctaverSettings, note: f32) -> f32 {
    let string = held(&[note], HOST_RATE, 1.0);
    to_db(rms(&back(settings, &string)[24_000..]) / rms(&string[24_000..]))
}

/// Every fret from the low E to the high one an octave up
fn frets() -> impl Iterator<Item = f32> {
    (0..=36).map(|fret| E2 * 2.0f32.powf(fret as f32 / 12.0))
}

fn least_and_most(levels: &[f32]) -> (f32, f32) {
    levels.iter().fold((f32::MAX, f32::MIN), |(least, most), &x| (least.min(x), most.max(x)))
}

#[test]
fn test_switched_off_it_leaves_the_signal_alone() {
    let guitar = held(&[E2, B2, E3], HOST_RATE, 0.1);
    let off = OctaverSettings { on: false, ..ON };
    assert_eq!(OctaverSettings::default(), off);
    assert!(back(off, &guitar) == guitar);
    assert!(front_in(off, &guitar, FRONT_RATE, 128) == guitar);
}

/// With both octaves at 0 and Dry at 5 it is the guitar to the bit, and with all three at 0
/// nothing at all, once it has faded in
#[test]
fn test_a_level_at_0_is_silence_and_dry_at_5_is_the_guitar() {
    let guitar = held(&[E2, B2, E3], HOST_RATE, 0.1);
    let dry = OctaverSettings { down: 0.0, up: 0.0, ..ON };
    assert!(back(dry, &guitar) == guitar);
    let fade = (FADE_MS * 0.001 * HOST_RATE) as usize + 1;
    let silent = back(OctaverSettings { dry: 0.0, ..dry }, &guitar);
    assert!(silent[fade..].iter().all(|&sample| sample == 0.0));
}

#[test]
fn test_the_level_dials_go_from_silence_through_one_to_three() {
    assert_eq!([level(0.0), level(0.5)], [0.0, 1.0]);
    assert!((level(1.0) - LEVEL_MOST).abs() < 1.0e-5);
    let steps: Vec<f32> = (0..=100).map(|dial| level(dial as f32 / 100.0)).collect();
    assert!(steps.windows(2).all(|pair| pair[1] > pair[0]), "{steps:?}");
}

/// Each octave is that octave and little else, of a note and of a chord
#[test]
fn test_the_octaves_are_clean() {
    on_all_cores(CHORDS, |(name, notes, most_down, most_up)| {
        for ((octave, settings, times), most) in EACH.into_iter().zip([most_down, most_up]) {
            let besides = besides_db(settings, notes, times);
            assert!(besides < most, "{name}, {octave}: {besides:.1} dB, at most {most}");
        }
    });
}

/// The level of a sine at `hz` in the sound, over a quarter of a second at a time: a partial of an
/// octave may turn half a wave over while a chord rings, which is not heard but takes the two
/// parts of it out of each other over a longer time
fn level_of(samples: &[f32], hz: f32) -> f32 {
    let levels: Vec<f32> =
        samples.chunks(12_000).map(|quarter| tone_level(quarter, HOST_RATE, hz)).collect();
    rms(&levels)
}

/// The chords of a beginner's book, barred ones, power chords and low thirds
const SHAPES: [(&str, &str); 40] = [
    ("E", "022100"),
    ("Em", "022000"),
    ("E7", "020100"),
    ("Em7", "020000"),
    ("A", "x02220"),
    ("Am", "x02210"),
    ("A7", "x02020"),
    ("Am7", "x02010"),
    ("B7", "x21202"),
    ("C", "x32010"),
    ("C7", "x32310"),
    ("Cmaj7", "x32000"),
    ("Cadd9", "x32030"),
    ("D", "xx0232"),
    ("Dm", "xx0231"),
    ("D7", "xx0212"),
    ("G", "320003"),
    ("G with a D", "320033"),
    ("G7", "320001"),
    ("F", "133211"),
    ("Fm", "133111"),
    ("G barred", "355433"),
    ("Gm", "355333"),
    ("B", "x24442"),
    ("Bm", "x24432"),
    ("D barred", "x57775"),
    ("E5", "022xxx"),
    ("F5", "133xxx"),
    ("G5", "355xxx"),
    ("A5", "577xxx"),
    ("B5", "799xxx"),
    ("C5", "x355xx"),
    ("D5", "x577xx"),
    ("E5 higher", "x799xx"),
    ("G and B", "32xxxx"),
    ("C and E", "x32xxx"),
    ("C# and E", "x42xxx"),
    ("E and G", "xx20xx"),
    ("A and C#", "xxx22x"),
    ("A and C", "xxx21x"),
];

/// How much louder (dB) each string of a chord is an octave away than the dial asks for, by the
/// lowest partial of each
fn strings_db(
    frets: &str,
    way: usize,
    (_, settings, times): (&str, OctaverSettings, f64),
) -> Vec<f32> {
    let notes = fretted(frets);
    let chord = strummed(&notes, HOST_RATE, 2.5, way);
    let output = back(settings, &chord);
    let trim = if times < 1.0 { DOWN_TRIM } else { UP_TRIM };
    let of_one = |&note: &f32| {
        let played = level_of(&chord[24_000..], note);
        to_db(level_of(&output[24_000..], note * times as f32) / played / trim)
    };
    notes.iter().map(of_one).collect()
}

/// Every string of a chord comes out an octave away, about as loud against the others as it went
/// in. The D string of an open E7 and Em7 is 18 Hz from the octave that rings in the low E, which
/// no filter as quick as these tells apart: an octave down it is a little quieter than the others
#[test]
fn test_every_string_of_a_chord_gets_its_octave() {
    on_all_cores(SHAPES, |(name, frets)| {
        for octave in EACH {
            for (string, apart) in strings_db(frets, 0, octave).into_iter().enumerate() {
                let close = octave.0 == "down" && string == 2 && ["E7", "Em7"].contains(&name);
                let least = if close { -7.5 } else { -6.0 };
                assert!(apart > least && apart < 4.0, "{name}, {}, {string}: {apart:.1}", octave.0);
            }
        }
    });
}

/// No fret is much louder than another
#[test]
fn test_the_octaves_are_even_from_fret_to_fret() {
    let levels =
        on_all_cores(frets(), |note| EACH.map(|(_, settings, _)| octave_level_db(settings, note)));
    for (index, (octave, ..)) in EACH.into_iter().enumerate() {
        let levels: Vec<f32> = levels.iter().map(|levels| levels[index]).collect();
        let (least, most) = least_and_most(&levels);
        assert!(most - least < 1.2, "{octave}: {least:.2} to {most:.2} dB");
    }
}

/// The octaves are there soon after the pick and gone soon after the string
#[test]
fn test_the_octaves_come_and_go_with_the_string() {
    for (note, latest) in [(E2, 27.0), (A2, 26.0), (E3, 22.0), (E4, 15.0), (E5, 10.0)] {
        for (octave, settings, _) in EACH {
            let (rise, fall) = rise_and_fall_ms(settings, note);
            assert!(rise < latest, "{octave} of {note} Hz: {rise:.1} ms to come");
            assert!(fall < 28.0, "{octave} of {note} Hz: {fall:.1} ms to go");
        }
    }
}

/// As it comes, the lower octave is about 4 LU under the guitar and the upper about 7, and the
/// whole is 1.5 to 3 LU over the guitar alone
#[test]
fn test_as_it_comes_the_octaves_stand_under_the_guitar() {
    for recording in [guitar_di(HOST_RATE), clean_di(HOST_RATE)] {
        let guitar = at_rms_db(&recording, PEDAL_DI_DB);
        let off = loudness_lufs(&[&guitar], HOST_RATE);
        let against = |settings| loudness_lufs(&[&back(settings, &guitar)], HOST_RATE) - off;
        let down = against(OctaverSettings { tone: 0.5, ..DOWN });
        let up = against(OctaverSettings { tone: 0.5, ..UP });
        let all = against(ON);
        assert!((-5.0..-3.5).contains(&down), "down: {down:.1} LU");
        assert!((-7.5..-6.5).contains(&up), "up: {up:.1} LU");
        assert!((1.5..3.0).contains(&all), "all: {all:.1} LU");
    }
}

/// Tone darkens the octaves and leaves the guitar alone
#[test]
fn test_tone_is_the_octaves_alone() {
    let guitar = at_rms_db(&guitar_di(HOST_RATE)[..96_000], PEDAL_DI_DB);
    for (octave, settings, _) in EACH {
        let highs = [0.0, 0.5, 1.0].map(|tone| {
            let output = back(OctaverSettings { tone, ..settings }, &guitar);
            spectrum_level_db(&output, HOST_RATE, 1000.0, 4000.0)
        });
        assert!(highs[1] > highs[0] + 4.0 && highs[2] > highs[1] + 1.0, "{octave}: {highs:?}");
    }
    let dry = OctaverSettings { down: 0.0, up: 0.0, tone: 0.0, ..ON };
    assert!(back(dry, &guitar) == guitar);
}

/// What goes in over the highest filter, and what the steps between the two rates leave, stays
/// far under what went in, on either side of the amp
#[test]
fn test_it_does_not_alias() {
    let pitches =
        vec![1000.0, 3000.0, 4000.0, 5000.0, 6000.0, 8000.0, 11_000.0, 15_000.0, 20_000.0];
    on_all_cores(pitches, |hz| {
        for (octave, settings, times) in EACH {
            for rate in [HOST_RATE, FRONT_RATE] {
                let input = sine(hz, 0.5, rate, rate as usize / 2);
                let output = front_in(settings, &input, rate, 128);
                let settled = &output[output.len() / 2..];
                let level = to_db(rms(settled) / rms(&input));
                let besides = level + alias_level_db(settled, rate, &[hz as f64 * times]) as f32;
                assert!(besides < -45.0, "{octave} of {hz} Hz at {rate}: {besides:.1} dB");
            }
        }
    });
}

/// The same pedal at every rate a host and the amp's oversampling make, and on either side
#[test]
fn test_it_is_the_same_at_every_rate() {
    let heard = |rate: f32| {
        let chord = held(&[A2, E3, A3], rate, 1.0);
        EACH.map(|(_, settings, times)| {
            let octave = front_in(settings, &chord, rate, 128);
            [A2, E3, 5.0 * A2, 9.0 * A2]
                .map(|hz| to_db(level_at(&octave[octave.len() / 2..], rate, hz * times as f32)))
        })
    };
    let here = heard(HOST_RATE);
    on_all_cores([44_100.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0, 384_000.0], |rate| {
        for (here, there) in here.iter().flatten().zip(heard(rate).iter().flatten()) {
            assert!((here - there).abs() < 0.7, "{rate}: {there:.2} dB, {here:.2} at 48 kHz");
        }
    });
}

/// Both channels get the same octaves, made of the middle of the two, beside their own guitar
#[test]
fn test_both_channels_get_the_octaves_of_the_middle() {
    let (one, other) = (held(&[A2], HOST_RATE, 0.2), held(&[E3], HOST_RATE, 0.2));
    let [left, right] = back_in(ON, [&one, &other], HOST_RATE, 64);
    let middle: Vec<f32> = one.iter().zip(&other).map(|(one, other)| 0.5 * (one + other)).collect();
    let octaves = back(OctaverSettings { dry: 0.0, ..ON }, &middle);
    let fade = (FADE_MS * 0.001 * HOST_RATE) as usize + 1;
    for index in fade..one.len() {
        for (output, guitar) in [(&left, &one), (&right, &other)] {
            let apart = output[index] - guitar[index] - octaves[index];
            assert!(apart.abs() < 1.0e-6, "{apart} at {index}");
        }
    }
    // What is the opposite on the two has no middle
    let turned: Vec<f32> = one.iter().map(|sample| -sample).collect();
    let [left, right] = back_in(ON, [&one, &turned], HOST_RATE, 64);
    for (output, guitar) in [(&left, &one), (&right, &turned)] {
        let apart = output.iter().zip(guitar).map(|(output, guitar)| (output - guitar).abs());
        assert!(apart.fold(0.0, f32::max) < SILENCE);
    }
}

#[test]
fn test_output_does_not_depend_on_block_size() {
    let input = power_chords(HOST_RATE, 0.25);
    let whole = back_in(ON, [&input, &input], HOST_RATE, input.len());
    let front = front_in(ON, &input, FRONT_RATE, input.len());
    for block in [64, 7, 1] {
        assert!(back_in(ON, [&input, &input], HOST_RATE, block) == whole, "{block}");
        assert!(front_in(ON, &input, FRONT_RATE, block) == front, "{block} in front");
    }
}

/// A chord that is held while the pedal is switched or a dial jumps: the largest step is no
/// larger than the steps before, after and, for a dial, on the way
#[test]
fn test_switching_and_turning_do_not_click() {
    let chord = held(&[E2, B2, E3], HOST_RATE, 1.0);
    let off = OctaverSettings { on: false, ..ON };
    let low = OctaverSettings { down: 0.0, up: 1.0, dry: 0.0, tone: 0.0, ..ON };
    let high = OctaverSettings { down: 1.0, up: 0.0, dry: 1.0, tone: 1.0, ..ON };
    for (from, to) in [(ON, off), (off, ON), (low, high), (high, low), (UP, DOWN), (DOWN, UP)] {
        let mut pedal = Octaver::new();
        pedal.set_sample_rate(HOST_RATE);
        let mut output = chord.clone();
        let at = 375 * 64;
        for (index, block) in output.chunks_mut(64).enumerate() {
            pedal.process_mono(if index * 64 < at { &from } else { &to }, block);
        }
        let between = [0.0, 0.25, 0.5, 0.75, 1.0].map(|share| {
            let mix = |from, to| lerp(from, to, share);
            let on_the_way = OctaverSettings {
                on: from.on && to.on,
                down: mix(from.down, to.down),
                up: mix(from.up, to.up),
                dry: mix(from.dry, to.dry),
                tone: mix(from.tone, to.tone),
            };
            largest_step(&back(on_the_way, &chord)[9600..])
        });
        let on = largest_step(&back(ON, &chord)[9600..]);
        let own_step = between.into_iter().fold(on, f32::max);
        let step = largest_step(&output[at - 1..at + 9600]);
        assert!(step < own_step * 1.05, "{from:?} to {to:?}: {step} against {own_step}");
    }
}

/// Switched off it is the guitar again once it has faded, and on again it starts from silence: it
/// does not play what it heard before
#[test]
fn test_it_forgets_while_it_is_off() {
    let mut pedal = Octaver::new();
    pedal.set_sample_rate(HOST_RATE);
    let mut chord = held(&[E2, B2, E3], HOST_RATE, 0.2);
    pedal.process_mono(&ON, &mut chord);
    let off = OctaverSettings { on: false, ..ON };
    let mut next = held(&[A2], HOST_RATE, 0.1);
    let guitar = next.clone();
    pedal.process_mono(&off, &mut next);
    let fade = (FADE_MS * 0.001 * HOST_RATE) as usize + 1;
    assert!(next[fade..] == guitar[fade..]);
    let mut silence = vec![0.0; 4800];
    pedal.process_mono(&ON, &mut silence);
    assert!(peak(&silence) < SILENCE, "{}", peak(&silence));
}

/// Silence stays silence, and nothing that goes in blows it up
#[test]
fn test_output_is_bounded_and_finite() {
    let silence = peak(&back(ON, &[0.0; 4800]));
    assert!(silence < SILENCE, "{silence}");
    let all_up = OctaverSettings { down: 1.0, up: 1.0, dry: 1.0, tone: 1.0, ..ON };
    for level in [1.0e-30, 1.0e-12, 1.0, 100.0] {
        let mut noise = Noise::new(7);
        let mut input: Vec<f32> = (0..24_000).map(|_| level * noise.next()).collect();
        input.extend([0.0; 24_000]);
        let output = back(all_up, &input);
        let top = peak(&output);
        assert!(top.is_finite() && top < 12.0 * level + SILENCE, "{top} of {level}");
        let after = peak(&output[38_400..]);
        assert!(after < 1.0e-4 * level + SILENCE, "{after} long after {level}");
    }
}

/// A pedal that is left on in silence costs what it costs while playing: nothing it holds decays
/// into denormal numbers, nor does the square of it
#[test]
fn test_silence_leaves_no_denormals() {
    let mut pedal = Octaver::new();
    pedal.set_sample_rate(HOST_RATE);
    pedal.process_mono(&ON, &mut held(&[E2, B2, E3], HOST_RATE, 0.1));
    pedal.process_mono(&ON, &mut vec![0.0; 3 * HOST_RATE as usize]);
    for held in pedal.bank.poles().into_iter().flatten() {
        assert!((held * held).is_normal(), "{held:e}");
    }
}

/// What the pedal does, in numbers: how clean each octave is, how even from fret to fret, how soon
/// it comes, how loud it is and what it costs
///   cargo test -p amp --profile optimised octaver_report -- --ignored --nocapture
#[test]
#[ignore]
fn octaver_report() {
    println!("besides: what is in an octave that is not the octave, in dB against all of it");
    for (name, notes, ..) in CHORDS {
        let [down, up] = EACH.map(|(_, settings, times)| besides_db(settings, notes, times));
        println!("{name:<16} down {down:>6.1}  up {up:>6.1}");
    }
    println!("\nstrings of a chord against what the dial asks for, struck together");
    for (name, frets) in SHAPES {
        let [down, up] = EACH.map(|octave| {
            let strings = strings_db(frets, 0, octave);
            strings.iter().map(|apart| format!("{apart:>6.1}")).collect::<String>()
        });
        println!("{name:<12} down {down:<36}  up {up}");
    }
    println!("\nshare of them more than 5 dB under it, each chord strummed 11 ways");
    for octave in EACH {
        let strummed = SHAPES.into_iter().flat_map(|shape| (1..12).map(move |way| (shape, way)));
        let strings = on_all_cores(strummed, |((name, frets), way)| {
            let strings = strings_db(frets, way, octave);
            strings.into_iter().map(|apart| (name, apart)).collect::<Vec<_>>()
        });
        let (sevenths, others): (Vec<_>, Vec<_>) =
            strings.into_iter().flatten().partition(|(name, _)| ["E7", "Em7"].contains(name));
        for (which, mut strings) in [("E7 and Em7", sevenths), ("the others", others)] {
            strings.sort_by(|one, other| one.1.total_cmp(&other.1));
            let under = strings.iter().filter(|(_, apart)| *apart < -5.0).count();
            let share = 100.0 * under as f32 / strings.len() as f32;
            println!(
                "{:<5} {which}: {share:.1} % of {}, {:.1?}",
                octave.0,
                strings.len(),
                &strings[..4]
            );
        }
    }
    println!("\nlevel against the string, each fret from E2 to E5");
    for (name, settings, _) in EACH {
        let levels: Vec<_> = frets().map(|note| octave_level_db(settings, note)).collect();
        let (least, most) = least_and_most(&levels);
        println!("{name:<5} {least:.2} to {most:.2} dB");
    }
    println!("\nms to half its level, and to a tenth after the string stops");
    for (name, settings, _) in EACH {
        for note in [E2, A2, E3, E4, E5] {
            let (rise, fall) = rise_and_fall_ms(settings, note);
            println!("{name:<5} {note:>6.1} Hz  {rise:>5.1}  {fall:>5.1}");
        }
    }
    println!("\nLU against the pedal off");
    for (name, guitar) in [("riff", guitar_di(HOST_RATE)), ("clean", clean_di(HOST_RATE))] {
        let guitar = at_rms_db(&guitar, PEDAL_DI_DB);
        let off = loudness_lufs(&[&guitar], HOST_RATE);
        for (down, up, dry, tone) in [
            (0.5, 0.5, 0.5, 0.5),
            (0.5, 0.0, 0.5, 0.5),
            (0.0, 0.5, 0.5, 0.5),
            (1.0, 1.0, 0.5, 0.5),
            (0.5, 0.0, 0.0, 0.0),
            (0.5, 0.0, 0.0, 0.5),
            (0.5, 0.0, 0.0, 1.0),
            (0.0, 0.5, 0.0, 0.0),
            (0.0, 0.5, 0.0, 0.5),
            (0.0, 0.5, 0.0, 1.0),
        ] {
            let settings = OctaverSettings { on: true, down, up, dry, tone };
            let apart = loudness_lufs(&[&back(settings, &guitar)], HOST_RATE) - off;
            println!("{name:<6} Down {down} Up {up} Dry {dry} Tone {tone}: {apart:>+5.1}");
        }
    }
    println!("\nshare of a core");
    pin_thread();
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0, 384_000.0] {
        let input = held(&[E2, B2, E3], rate, 1.0);
        let cost = |run: &dyn Fn()| {
            let times = (0..7).map(|_| {
                let start = std::time::Instant::now();
                run();
                start.elapsed().as_secs_f64() * 100.0
            });
            times.fold(f64::MAX, f64::min)
        };
        let mono = cost(&|| drop(front_in(ON, &input, rate, 64)));
        let stereo = cost(&|| drop(back_in(ON, [&input, &input], rate, 64)));
        println!("{rate:>7.0} Hz  one channel {mono:.2} %  two {stereo:.2} %");
    }
}
