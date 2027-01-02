//! What the Harmony holds: the right note in the key, in time, as loud as the guitar, and nothing
//! at all where there is no one note to play along with

use super::listen::{Listener, HOP_MS};
use super::scale::{Follower, Harmonies, Interval, Key, Scale};
use super::*;
use crate::test_util::*;
use nih_plug::prelude::{Enum, Param};

const HOST_RATE: f32 = 48_000.0;

/// As it comes: A minor, a third up, as loud as the guitar
fn third_up() -> HarmonySettings {
    HarmonySettings { on: true, ..HarmonySettings::default() }
}

fn every<T: Enum>() -> impl Iterator<Item = T> {
    (0..T::variants().len()).map(T::from_index)
}

fn hz(note: f32) -> f32 {
    440.0 * 2.0f32.powf((note - 69.0) / 12.0)
}

/// A string picked at `note`, its peak at 0.15: the level a guitar comes in at
fn string(note: f32, rate: f32, seconds: f32) -> Vec<f32> {
    let played = stiff_string(hz(note), 0.0, Pluck::OPEN, rate, (seconds * rate) as usize);
    played.iter().map(|sample| 0.3 * sample).collect()
}

/// Notes one after the other, each `seconds` long and stopped by the next one
fn line(notes: &[i32], rate: f32, seconds: f32) -> Vec<f32> {
    let fade = (0.003 * rate) as usize;
    let mut played = Vec::new();
    for &note in notes {
        let mut one = string(note as f32, rate, seconds);
        let len = one.len();
        for (index, sample) in one[len - fade..].iter_mut().enumerate() {
            *sample *= 1.0 - index as f32 / fade as f32;
        }
        played.extend(one);
    }
    played
}

fn chord(notes: &[i32], rate: f32, seconds: f32) -> Vec<f32> {
    let mut played = vec![0.0; (seconds * rate) as usize];
    for &note in notes {
        for (sum, sample) in played.iter_mut().zip(string(note as f32, rate, seconds)) {
            *sum += sample;
        }
    }
    played
}

fn pedal_at(zone: Zone, rate: f32) -> Harmony {
    let mut pedal = <Harmony as Effect>::new();
    let rates = match zone {
        Zone::Front => Rates { host: 48_000.0, oversampled: rate },
        Zone::Back => Rates { host: rate, oversampled: 4.0 * rate },
    };
    Effect::set_sample_rate(&mut pedal, rates);
    Effect::set_up(&mut pedal, zone, rates);
    pedal
}

fn front(settings: &HarmonySettings, input: &[f32], rate: f32, block: usize) -> Vec<f32> {
    let mut pedal = pedal_at(Zone::Front, rate);
    let mut output = input.to_vec();
    output.chunks_mut(block).for_each(|block| pedal.process_front(settings, block));
    output
}

fn back(settings: &HarmonySettings, input: &[f32], rate: f32, block: usize) -> [Vec<f32>; 2] {
    let mut pedal = pedal_at(Zone::Back, rate);
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (left, right) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        pedal.process_back(settings, left, right);
    }
    [left, right]
}

/// What the pedal adds to `input`: the second guitar alone
fn added(output: &[f32], input: &[f32]) -> Vec<f32> {
    output.iter().zip(input).map(|(output, input)| output - input).collect()
}

fn harmony_of(settings: &HarmonySettings, input: &[f32], rate: f32) -> Vec<f32> {
    added(&back(settings, input, rate, 64)[0], input)
}

/// How much of `signal` is not the note and its overtones, in dB
fn beside_the_note(signal: &[f32], note: f32, rate: f32) -> f32 {
    let top = harmonics_of(hz(note), rate).into_iter().take_while(|&hz| hz < 9000.0);
    fit_partials(signal, rate, &top.collect::<Vec<_>>()).1 as f32
}

// ---- the key ----

#[test]
fn test_a_harmony_is_a_note_of_the_key_so_many_steps_away() {
    for key in every::<Key>() {
        for scale in every::<Scale>() {
            let notes: Vec<i32> =
                (-2..12).flat_map(|o| scale.notes().map(|n| key.semitone() + 12 * o + n)).collect();
            for interval in every::<Interval>() {
                let harmonies = Harmonies::new(key, scale, interval);
                let steps = [-7, -5, -4, -3, -2, 2, 3, 4, 5, 7][interval as usize];
                for note in 40..=88 {
                    let harmony = note + harmonies.away(note);
                    let name = format!("{key:?} {scale:?} {interval:?}, note {note}");
                    if let Some(place) = notes.iter().position(|&own| own == note) {
                        assert_eq!(harmony, notes[(place as i32 + steps) as usize], "{name}");
                    } else if steps.abs() == 7 {
                        assert_eq!((harmony - note).abs(), 12, "{name}");
                    } else {
                        // A note that is not in the key has a harmony that is, and never the one
                        // interval that grinds
                        assert!(notes.contains(&harmony), "{name}: {harmony}");
                        assert_ne!((harmony - note).abs(), 6, "{name}");
                        assert_eq!((harmony - note).signum(), steps.signum(), "{name}");
                    }
                }
            }
        }
    }
}

/// The thirds over A minor, as anybody would write them down
#[test]
fn test_thirds_over_a_minor() {
    let harmonies = Harmonies::new(Key::A, Scale::Minor, Interval::ThirdUp);
    // A B C D E F G: C D E F G A B
    let thirds = [57, 59, 60, 62, 64, 65, 67].map(|note| note + harmonies.away(note));
    assert_eq!(thirds, [60, 62, 64, 65, 67, 69, 71]);
}

/// A saved slot holds the place of a step on its dial, so neither the steps nor their order may
/// change. Every dial in the middle, as a slot starts, is a third over A minor
#[test]
fn test_the_steps_of_the_dials_are_frozen() {
    let middle = HarmonySettings::default();
    assert_eq!((middle.key, middle.scale), (Key::A, Scale::Minor));
    assert_eq!(middle.interval, Interval::ThirdUp);
    let keys = ["D#", "E", "F", "F#", "G", "G#", "A", "A#", "B", "C", "C#", "D"];
    assert_eq!(Key::variants(), keys);
    assert_eq!(Scale::variants(), ["Major", "Mixo", "Dorian", "Minor", "Harm min", "Phryg"]);
    assert_eq!(
        Interval::variants()[..5],
        ["Oct down", "6th down", "5th down", "4th down", "3rd down"]
    );
    assert_eq!(Interval::variants()[5..], ["3rd up", "4th up", "5th up", "6th up", "Oct up"]);
    for (index, key) in every::<Key>().enumerate() {
        assert_eq!(key.semitone(), (index as i32 + 3) % 12);
        // The dial says what the pedal plays, all the way along it
        let (from, to) = ((index as f32 - 0.49) / 11.0, (index as f32 + 0.49) / 11.0);
        for position in [from, to].map(|position| position.clamp(0.0, 1.0)) {
            assert_eq!(at::<Key>(position), key);
            let shown = steps().key.normalized_value_to_string(position, true);
            assert_eq!(shown, keys[index]);
        }
    }
}

/// A bend from one note of the key to the next takes the harmony from its note to its next one,
/// evenly and without going back, and a vibrato on any note is as wide on the harmony
#[test]
fn test_a_bend_takes_the_harmony_along_and_a_vibrato_does_not_turn_it() {
    let harmonies = Harmonies::new(Key::A, Scale::Minor, Interval::ThirdUp);
    for (from, to) in [(60_i32, 62_i32), (62, 64), (64, 65), (67, 69), (71, 72), (69, 67), (72, 71)]
    {
        let mut follower = Follower::new();
        let first = from as f32 + follower.strike(&harmonies, from as f32);
        let (mut last, mut largest) = (first, 0.0f32);
        for step in 0..=100 {
            let pitch = from as f32 + (to - from) as f32 * step as f32 / 100.0;
            let harmony = pitch + follower.follow(&harmonies, pitch, 2.0);
            let moved = (harmony - last) * (to - from).signum() as f32;
            assert!(moved > -0.02, "{from} to {to}: back by {moved}");
            (last, largest) = (harmony, largest.max(moved));
        }
        assert_eq!(last, (to + harmonies.away(to)) as f32, "{from} to {to}");
        assert!(largest < 0.2, "{from} to {to}: {largest} at once");
    }
    for note in [57, 59, 60, 62, 64, 65, 67] {
        let mut follower = Follower::new();
        let away = follower.strike(&harmonies, note as f32);
        for step in 0..500 {
            let pitch = note as f32 + 0.5 * (step as f32 * 0.07).sin();
            assert_eq!(follower.follow(&harmonies, pitch, 2.0), away, "{note} at {pitch}");
        }
    }
}

/// A bend that stops at a note outside the key gets that note's harmony, once it has stayed there
#[test]
fn test_a_bend_may_stop_outside_the_key() {
    let harmonies = Harmonies::new(Key::A, Scale::Minor, Interval::ThirdUp);
    let mut follower = Follower::new();
    follower.strike(&harmonies, 60.0);
    for _ in 0..50 {
        follower.follow(&harmonies, 61.0, 2.0);
    }
    assert_eq!(follower.follow(&harmonies, 61.0, 2.0), harmonies.away(61) as f32);
}

// ---- the ear ----

/// What the ear says of `input` at the end of every hop: a MIDI number, or nothing
fn heard(input: &[f32], rate: f32) -> Vec<Option<f32>> {
    let mut listener = Listener::new();
    listener.set_sample_rate(rate);
    let note = |period: f32| 69.0 + 12.0 * (rate / period / 440.0).log2();
    let hops = input.iter().filter_map(|&sample| listener.hear(sample));
    hops.map(|heard| heard.period.map(note)).collect()
}

/// Every note of the neck, at the rates it is called at, from two of its periods and a few ms on
#[test]
fn test_every_note_is_heard_at_every_rate() {
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0, 384_000.0] {
        on_all_cores(40..=88, |note: i32| {
            let note = note as f32;
            let heard = heard(&string(note, rate, 0.4), rate);
            let known = ((2000.0 / hz(note) + 8.0) / HOP_MS).ceil() as usize;
            for (hop, said) in heard.iter().enumerate().skip(known) {
                let off = said.map(|said| (said - note).abs());
                let ms = hop as f32 * HOP_MS;
                assert!(off.is_some_and(|off| off < 0.1), "{note} at {rate}, {ms} ms: {said:?}");
            }
        });
    }
}

#[test]
fn test_noise_and_silence_are_no_note() {
    let share = |input: &[f32]| {
        let heard = heard(input, HOST_RATE);
        heard.iter().flatten().count() as f32 / heard.len() as f32
    };
    let mut noise = Noise::new(3);
    let hiss: Vec<f32> = (0..48_000).map(|_| 0.1 * noise.next()).collect();
    assert!(share(&hiss) < 0.01, "{}", share(&hiss));
    assert_eq!(share(&[0.0; 48_000]), 0.0);
}

// ---- the pedal ----

const MELODY: [i32; 14] = [69, 72, 76, 74, 71, 67, 64, 65, 60, 57, 81, 84, 79, 77];

/// Each note of a line gets its harmony in the key, in tune and nothing else beside it, in front of
/// the amp and behind the cabinet
#[test]
fn test_every_note_of_a_line_gets_its_harmony() {
    let places = [
        (Zone::Back, 44_100.0),
        (Zone::Back, 48_000.0),
        (Zone::Back, 192_000.0),
        (Zone::Front, 176_400.0),
        (Zone::Front, 384_000.0),
    ];
    on_all_cores(places.to_vec(), |(zone, rate)| {
        for interval in [Interval::ThirdUp, Interval::SixthDown, Interval::OctaveUp] {
            let settings = HarmonySettings { interval, ..third_up() };
            let harmonies = Harmonies::new(settings.key, settings.scale, interval);
            let played = line(&MELODY, rate, 0.25);
            let output = match zone {
                Zone::Front => front(&settings, &played, rate, 128),
                Zone::Back => back(&settings, &played, rate, 64)[0].clone(),
            };
            let second = added(&output, &played);
            let len = (0.25 * rate) as usize;
            for (place, note) in MELODY.into_iter().enumerate() {
                let sounds = place * len + (0.05 * rate) as usize..(place + 1) * len;
                let wanted = (note + harmonies.away(note)) as f32;
                // A string dies away, which is no steady tone either
                let own = beside_the_note(&played[sounds.clone()], note as f32, rate);
                let beside = beside_the_note(&second[sounds], wanted, rate);
                let name = format!("{zone:?} {rate} {interval:?}, {note}: {wanted}");
                assert!(
                    beside < own + 5.0,
                    "{name}: {beside:.1} dB beside it, {own:.1} the guitar"
                );
            }
        }
    });
}

/// A run of 12 notes a second: before each note ends, its harmony is there and in tune
#[test]
fn test_a_fast_run_gets_its_harmony() {
    let run = [69, 72, 76, 74, 72, 71, 69, 67, 69, 64, 62, 60, 57, 59, 60, 64, 69, 81, 79, 77, 76];
    let seconds = 1.0 / 12.0;
    let played = line(&run, HOST_RATE, seconds);
    let settings = third_up();
    let harmonies = Harmonies::new(settings.key, settings.scale, settings.interval);
    let said = heard(&harmony_of(&settings, &played, HOST_RATE), HOST_RATE);
    for (place, note) in run.into_iter().enumerate() {
        // The last answer but one or two, in front of the next note's start
        let at = ((place + 1) as f32 * seconds * 1000.0 / HOP_MS) as usize - 2;
        let wanted = (note + harmonies.away(note)) as f32;
        let off = said[at].map(|said| (said - wanted).abs());
        assert!(off.is_some_and(|off| off < 0.25), "note {place}, {note}: {:?}", said[at]);
    }
}

/// The second guitar starts soon after the first, on every string, and the sooner the higher the
/// note: two periods of it and a few ms
#[test]
fn test_the_harmony_starts_soon_after_the_guitar() {
    for (note, latest_ms) in [
        (40, 30.0),
        (45, 24.0),
        (52, 18.0),
        (57, 15.0),
        (64, 12.0),
        (69, 10.5),
        (76, 9.0),
        (84, 9.0),
    ] {
        let mut played = vec![0.0; 4800];
        played.extend(string(note as f32, HOST_RATE, 0.5));
        let second = harmony_of(&third_up(), &played, HOST_RATE);
        let loud = 0.2 * peak(&second);
        let starts = second.iter().position(|sample| sample.abs() > loud).unwrap();
        let late_ms = (starts as f32 - 4800.0) / 48.0;
        assert!((0.0..latest_ms).contains(&late_ms), "note {note}: {late_ms:.1} ms");
    }
}

/// At Level 5 the harmony is about as loud as the guitar: in front of the amp within 2 LU, and
/// behind the cabinet, where its tone is set for what comes out of one, a third within 1.5 LU and
/// every other interval within 4.5. At 0 it is gone and at 10 twice as large as at 5
#[test]
fn test_level() {
    let places = every::<Interval>().flat_map(|interval| {
        let third = matches!(interval, Interval::ThirdUp | Interval::ThirdDown);
        let behind = if third { 1.5 } else { 4.5 };
        let front = if third { 1.5 } else { 2.0 };
        [(interval, Zone::Front, 192_000.0, front), (interval, Zone::Back, HOST_RATE, behind)]
    });
    on_all_cores(places.collect::<Vec<_>>(), |(interval, zone, rate, most)| {
        let settings = HarmonySettings { interval, ..third_up() };
        let played = line(&MELODY, rate, 0.25);
        let output = match zone {
            Zone::Front => front(&settings, &played, rate, 128),
            Zone::Back => back(&settings, &played, rate, 64)[0].clone(),
        };
        let apart =
            loudness_lufs(&[&added(&output, &played)], rate) - loudness_lufs(&[&played], rate);
        assert!(apart.abs() < most, "{zone:?} {interval:?}: {apart:+.1} LU");
    });
    let quiet = line(&[69], HOST_RATE, 0.3);
    let at = |level| harmony_of(&HarmonySettings { level, ..third_up() }, &quiet, HOST_RATE);
    assert_eq!(peak(&at(0.0)), 0.0);
    let apart = to_db(rms(&at(1.0)) / rms(&at(0.5)));
    assert!((apart - 6.02).abs() < 0.05, "{apart}");
}

/// Off, and on with nothing but a chord to hear, the signal is the one that came in, to the bit
#[test]
fn test_without_a_note_the_signal_is_left_alone() {
    let note = string(64.0, HOST_RATE, 0.5);
    let off = HarmonySettings::default();
    assert_eq!(front(&off, &note, HOST_RATE, 64), note);
    assert_eq!(back(&off, &note, HOST_RATE, 64), [note.clone(), note.clone()]);
    let on = HarmonySettings { spread: 1.0, loose: 1.0, ..third_up() };
    let chords: [&[i32]; 7] = [
        &[60, 64],
        &[64, 67],
        &[57, 66],
        &[57, 60, 64],
        &[60, 64, 67],
        &[40, 47, 52],
        &[43, 50, 55, 59, 62, 67],
    ];
    for notes in chords {
        let chord = chord(notes, HOST_RATE, 1.0);
        assert!(front(&on, &chord, HOST_RATE, 64) == chord, "{notes:?} in front");
        assert!(back(&on, &chord, HOST_RATE, 64) == [chord.clone(), chord], "{notes:?} behind");
    }
}

/// A note that is stopped takes its harmony with it, and a harmony that rests leaves nothing
#[test]
fn test_the_harmony_stops_with_the_note() {
    let mut played = line(&[69], HOST_RATE, 0.4);
    let end = played.len();
    played.extend([0.0; 9600]);
    let second = harmony_of(&third_up(), &played, HOST_RATE);
    let sounding = rms(&second[end - 4800..end]);
    assert!(rms(&second[end + 1440..end + 2400]) < 0.03 * sounding);
    assert_eq!(peak(&second[end + 3600..]), 0.0);
}

/// On a note that is held steady, its overtones as strong as a bright guitar's up to 5 kHz, what is
/// not the harmony is far under it: the jumps of the voice are not heard, and nothing folds back
#[test]
fn test_a_held_note_has_a_clean_harmony() {
    let cases = [
        (Interval::ThirdUp, [-44.0, -50.0, -44.0, -32.0]),
        (Interval::SixthUp, [-42.0, -43.0, -40.0, -25.0]),
        (Interval::OctaveUp, [-37.0, -42.0, -37.0, -21.0]),
        (Interval::SixthDown, [-27.0, -35.0, -33.0, -22.0]),
    ];
    let rates = [44_100.0, 48_000.0, 192_000.0];
    on_all_cores(rates.iter().flat_map(|&rate| cases.map(|case| (rate, case))), |(rate, case)| {
        let ((interval, most), len) = (case, (0.5 * rate) as usize);
        for (note, most) in [52, 64, 76, 88].into_iter().zip(most) {
            let mut played = vec![0.0; len];
            let overtones = harmonics_of(hz(note as f32), rate);
            for (number, hz) in (1..).zip(overtones.into_iter().take_while(|&hz| hz < 5000.0)) {
                let level = 0.1 / number as f32;
                for (sum, sample) in played.iter_mut().zip(sine(hz as f32, level, rate, len)) {
                    *sum += sample;
                }
            }
            let settings = HarmonySettings { interval, ..third_up() };
            let second = harmony_of(&settings, &played, rate);
            let away = Harmonies::new(Key::A, Scale::Minor, interval).away(note);
            let partials = harmonics_of(hz((note + away) as f32), rate);
            let (_, rest) = fit_partials(&second[len / 3..], rate, &partials);
            assert!(rest < most, "{interval:?} of {note} at {rate}: {rest:.1} dB");
        }
    });
}

/// The steps of the output where it is switched, or its dials jump, are no larger than those of a
/// harmony that is left alone
#[test]
fn test_switching_and_turning_the_dials_does_not_click() {
    let played = string(57.0, HOST_RATE, 1.5);
    let spread = HarmonySettings { spread: 1.0, loose: 1.0, level: 1.0, ..third_up() };
    let other = HarmonySettings { interval: Interval::FifthUp, key: Key::E, ..third_up() };
    for (from, to) in [
        (HarmonySettings::default(), third_up()),
        (third_up(), HarmonySettings { on: false, ..third_up() }),
        (third_up(), spread),
        (spread, third_up()),
        (third_up(), other),
    ] {
        let mut pedal = pedal_at(Zone::Back, HOST_RATE);
        let (mut left, mut right) = (played.clone(), played.clone());
        let at = 400 * 64;
        for (index, (left, right)) in left.chunks_mut(64).zip(right.chunks_mut(64)).enumerate() {
            pedal.process_back(if index < 400 { &from } else { &to }, left, right);
        }
        for side in [&left, &right] {
            let own = [&from, &to].map(|settings| {
                let sides = back(settings, &played, HOST_RATE, 64);
                sides
                    .iter()
                    .map(|side| largest_step(&side[at - 4800..at + 9600]))
                    .fold(0.0, f32::max)
            });
            let step = largest_step(&side[at - 1..at + 9600]);
            let own = own[0].max(own[1]);
            assert!(step < 1.15 * own, "{from:?} to {to:?}: {step} against {own}");
        }
    }
}

#[test]
fn test_output_does_not_depend_on_block_size() {
    let settings = HarmonySettings { spread: 0.7, loose: 0.6, ..third_up() };
    let mut played = line(&[69, 72, 76], HOST_RATE, 0.15);
    played.extend(chord(&[57, 60, 64], HOST_RATE, 0.1));
    let whole = back(&settings, &played, HOST_RATE, played.len());
    for block in [32, 7, 1] {
        assert!(back(&settings, &played, HOST_RATE, block) == whole, "{block}");
    }
}

/// Put away in the middle of a note and used again it plays as a new one, also on the other side
#[test]
fn test_it_starts_over_clean() {
    let played = line(&[69, 72], HOST_RATE, 0.2);
    let settings = HarmonySettings { spread: 0.7, loose: 0.6, ..third_up() };
    let new = back(&settings, &played, HOST_RATE, 64);
    let rates = Rates { host: HOST_RATE, oversampled: 192_000.0 };
    let mut pedal = <Harmony as Effect>::new();
    Effect::set_sample_rate(&mut pedal, rates);
    for turn in 0..3 {
        if turn == 1 {
            pedal.process_front(&settings, &mut line(&[64], 192_000.0, 0.1));
        }
        Effect::set_up(&mut pedal, Zone::Back, rates);
        assert!(pedal.is_idle());
        let (mut left, mut right) = (played.clone(), played.clone());
        for (left, right) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
            pedal.process_back(&settings, left, right);
        }
        assert!([left, right] == new, "turn {turn}");
        pedal.put_away();
    }
}

/// Spread takes the guitar to the left and the harmony to the right without making either louder,
/// and a mono track, which has the left side alone, still has both
#[test]
fn test_spread_sets_the_two_guitars_apart() {
    let played = string(69.0, HOST_RATE, 1.0);
    let [left, right] =
        back(&HarmonySettings { spread: 1.0, ..third_up() }, &played, HOST_RATE, 64);
    let level = |side: &[f32], note: f32| level_at(&side[24_000..], HOST_RATE, hz(note));
    let apart = |note: f32| to_db(level(&left, note) / level(&right, note));
    assert!((apart(69.0) - 12.0).abs() < 0.3, "the guitar: {:+.1} dB", apart(69.0));
    assert!((apart(72.0) + 12.0).abs() < 0.3, "the harmony: {:+.1} dB", apart(72.0));
    let power =
        |sides: [&[f32]; 2], note| sides.map(|side| level(side, note).powi(2)).iter().sum::<f32>();
    let middle = back(&third_up(), &played, HOST_RATE, 64);
    for note in [69.0, 72.0] {
        let off =
            to_db((power([&left, &right], note) / power([&middle[0], &middle[1]], note)).sqrt());
        assert!(off.abs() < 0.2, "{note}: {off:+.2} dB");
    }
}

/// Loose at 10 brings the harmony in up to 21 ms later, and it wanders out of tune and back by
/// about 9 cents
#[test]
fn test_loose_is_late_and_wanders_a_little() {
    let mut played = vec![0.0; 4800];
    played.extend(string(69.0, HOST_RATE, 4.0));
    let start = |loose| {
        let second = harmony_of(&HarmonySettings { loose, ..third_up() }, &played, HOST_RATE);
        let loud = 0.2 * peak(&second);
        (second.iter().position(|sample| sample.abs() > loud).unwrap() as f32 / 48.0, second)
    };
    let ((tight, _), (loose, second)) = (start(0.0), start(1.0));
    assert!((15.0..22.0).contains(&(loose - tight)), "{} ms later", loose - tight);
    let cents: Vec<f32> = heard(&second[9600..], HOST_RATE)
        .into_iter()
        .flatten()
        .skip(20)
        .map(|note| 100.0 * (note - 72.0))
        .collect();
    let (low, high) = cents.iter().fold((0.0f32, 0.0f32), |(l, h), &c| (l.min(c), h.max(c)));
    assert!(low < -5.0 && high > 5.0 && low > -14.0 && high < 14.0, "{low:.1} to {high:.1} cents");
}

/// Whatever goes in, what comes out is finite, and what is added never over full scale a side
#[test]
fn test_output_is_bounded_and_finite() {
    let mut noise = Noise::new(5);
    for rate in [44_100.0, 192_000.0] {
        let mut input = line(&[40, 88, 64, 52], rate, 0.1);
        input.iter_mut().for_each(|sample| *sample *= 20.0);
        input.extend((0..9600).map(|_| 4.0 * noise.next()));
        input.extend(sine(700.0, 8.0, rate, 9600));
        let settings = HarmonySettings { level: 1.0, loose: 0.5, ..third_up() };
        for side in back(&settings, &input, rate, 64) {
            assert!(side.iter().all(|sample| sample.is_finite()));
            let most = peak(&added(&side, &input));
            assert!(most <= 1.0 + 1e-3, "{most} at {rate}");
        }
    }
}

/// How late, how loud and how dear it is:
///
///     cargo test --profile optimised -p amp --lib harmony_report -- --ignored --nocapture
#[test]
#[ignore]
fn harmony_report() {
    println!("a string picked, 3rd up: when the harmony starts, ms after the guitar");
    for note in [40, 45, 50, 55, 59, 64, 69, 76, 84] {
        let mut played = vec![0.0; 4800];
        played.extend(string(note as f32, HOST_RATE, 0.5));
        let second = harmony_of(&third_up(), &played, HOST_RATE);
        let loud = 0.2 * peak(&second);
        let starts = second.iter().position(|sample| sample.abs() > loud).unwrap();
        println!("  {note}: {:.1}", (starts as f32 - 4800.0) / 48.0);
    }
    println!("loudness of the harmony against the guitar at Level 5, LU");
    let played = line(&MELODY, HOST_RATE, 0.3);
    let own = loudness_lufs(&[&played], HOST_RATE);
    for interval in every::<Interval>() {
        let settings = HarmonySettings { interval, ..third_up() };
        let second = harmony_of(&settings, &played, HOST_RATE);
        let both = back(&settings, &played, HOST_RATE, 64);
        println!(
            "  {:9} {:+.1}, both together {:+.1}",
            Interval::variants()[interval as usize],
            loudness_lufs(&[&second], HOST_RATE) - own,
            loudness_lufs(&[&both[0]], HOST_RATE) - own
        );
    }
    println!("cost, % of a core");
    pin_thread();
    for (zone, rate) in [(Zone::Front, 192_000.0), (Zone::Front, 384_000.0), (Zone::Back, 48_000.0)]
    {
        let played = line(&MELODY, rate, 0.3);
        let seconds = played.len() as f32 / rate;
        let cost = |settings: &HarmonySettings| {
            let started = std::time::Instant::now();
            match zone {
                Zone::Front => drop(front(settings, &played, rate, 128)),
                Zone::Back => drop(back(settings, &played, rate, 32)),
            }
            100.0 * started.elapsed().as_secs_f32() / seconds
        };
        let (off, on) = (cost(&HarmonySettings::default()), cost(&third_up()));
        println!(
            "  {zone:?} at {rate}: {on:.2} (off {off:.2}, the pedal being made counted in both)"
        );
    }
}
