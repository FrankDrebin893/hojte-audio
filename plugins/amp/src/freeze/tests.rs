//! Tests of the Freeze on its own, behind the cabinet and in front of the amp. In the chain with
//! the amps it is tested in `chain/tests/freeze.rs`

use super::*;
use crate::effect::CHUNK;
use crate::test_util::{largest_step, level_at, peak, rms, strum, tight_levels_db, to_db, Noise};
use suite_common::measure::{click_db, loudness_k};

const RATE: f32 = 48_000.0;
const E_CHORD: [f32; 6] = [82.41, 123.47, 164.81, 207.65, 246.94, 329.63];
const A_MINOR: [f32; 5] = [110.0, 164.81, 220.0, 261.63, 329.63];

/// Dials at which the chord is there at once and stands still
const PLAIN: FreezeSettings =
    FreezeSettings { on: true, fade: 0.0, tone: 0.5, motion: 0.0, level: 0.5 };
const OFF: FreezeSettings = FreezeSettings { on: false, ..PLAIN };

/// Stops everything that rings at a time, within 20 ms
fn stop(guitar: &mut [f32], sample_rate: f32, at_s: f32) {
    let (start, fade) = ((at_s * sample_rate) as usize, 0.02 * sample_rate);
    for (index, sample) in guitar[start..].iter_mut().enumerate() {
        *sample *= (1.0 - index as f32 / fade).max(0.0);
    }
}

fn seconds(len: f32) -> Vec<f32> {
    vec![0.0; (len * RATE) as usize]
}

/// An E chord struck at 0.1 s which rings until `stop_s`
fn e_chord(len_s: f32, stop_s: f32) -> Vec<f32> {
    let mut guitar = seconds(len_s);
    strum(&mut guitar, RATE, 0.1, &E_CHORD);
    stop(&mut guitar, RATE, stop_s);
    guitar
}

/// Plays `guitar` through a pedal behind the cabinet, in pieces of `piece` samples, told `dials` of
/// the time in seconds. What comes back is what the pedal added on each side
fn added_at(
    guitar: &[f32],
    host: f32,
    piece: usize,
    dials: impl Fn(f32) -> FreezeSettings,
) -> [Vec<f32>; 2] {
    let mut pedal = Freeze::new();
    pedal.set_up(Zone::Back, Rates { host, oversampled: host * 4.0 });
    let (mut left, mut right) = (guitar.to_vec(), guitar.to_vec());
    for (index, dry) in guitar.chunks(piece).enumerate() {
        let at = index * piece;
        let settings = dials(at as f32 / host);
        pedal.hear(dry, 0);
        let (left, right) = (&mut left[at..at + dry.len()], &mut right[at..at + dry.len()]);
        pedal.process_back(&settings, left, right);
    }
    for side in [&mut left, &mut right] {
        for (sample, dry) in side.iter_mut().zip(guitar) {
            *sample -= dry;
        }
    }
    [left, right]
}

fn added(guitar: &[f32], dials: impl Fn(f32) -> FreezeSettings) -> [Vec<f32>; 2] {
    added_at(guitar, RATE, CHUNK, dials)
}

/// On from `from_s` to `to_s`
fn held(dials: FreezeSettings, from_s: f32, to_s: f32) -> impl Fn(f32) -> FreezeSettings {
    move |at| FreezeSettings { on: at >= from_s && at < to_s, ..dials }
}

fn piece(signal: &[f32], from_s: f32, to_s: f32) -> &[f32] {
    &signal[(from_s * RATE) as usize..(to_s * RATE) as usize]
}

/// The first moment something was added, in seconds
fn begins_s(added: &[f32]) -> Option<f32> {
    added.iter().position(|sample| sample.abs() > 1e-4).map(|at| at as f32 / RATE)
}

#[test]
fn test_every_chord_struck_over_the_last_one_is_found_at_once() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let mut guitar = vec![0.0; (4.0 * sample_rate) as usize];
        for index in 0..8 {
            // Each over the ones that still ring
            let chord = [[82.41, 123.47, 164.81], [98.0, 146.83, 196.0]][index % 2];
            strum(&mut guitar, sample_rate, 0.5 * index as f32 + 0.1, &chord);
        }
        let found = strikes_s(&guitar, sample_rate);
        assert_eq!(found.len(), 8, "{sample_rate}: {found:?}");
        for (index, at) in found.iter().enumerate() {
            let late = at - 0.5 * index as f32 - 0.1;
            assert!((0.0..0.016).contains(&late), "{sample_rate}, chord {index}: {late} s late");
        }
    }
}

#[test]
fn test_a_note_that_swells_is_no_strike() {
    let swell: Vec<f32> = (0..96_000)
        .map(|index| {
            let time = index as f32 / RATE;
            let gain = 0.3 * time.min(1.0).powi(2);
            let turns = |hz: f32| (std::f32::consts::TAU * hz * time).sin();
            gain * (turns(220.0) + 0.5 * turns(880.0) + 0.3 * turns(3080.0))
        })
        .collect();
    assert_eq!(strikes_s(&swell, RATE), [] as [f32; 0]);
}

#[test]
fn test_switched_off_it_leaves_the_sound_alone_to_the_bit() {
    let guitar = e_chord(1.5, 1.2);
    for zone in [Zone::Front, Zone::Back] {
        let mut pedal = Freeze::new();
        pedal.set_up(zone, Rates { host: RATE, oversampled: RATE });
        let (mut left, mut right) = (guitar.clone(), guitar.clone());
        for (left, right) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            pedal.hear(left, 0);
            match zone {
                Zone::Front => pedal.process_front(&OFF, left),
                Zone::Back => pedal.process_back(&OFF, left, right),
            }
        }
        assert_eq!(left, guitar);
        assert_eq!(right, guitar);
        assert!(pedal.is_idle());
    }
}

/// Stepped on while a chord rings it holds that chord, there and then, and goes on holding it when
/// the strings are stopped: as loud after eight seconds as after one, and as even in between
#[test]
fn test_it_holds_the_chord_that_rings_when_it_is_switched_on_and_never_lets_it_fade() {
    let guitar = e_chord(10.0, 1.5);
    let [left, right] = added(&guitar, held(PLAIN, 1.0, 99.0));
    assert_eq!(left, right, "With Motion down it stands in the middle");
    let begins = begins_s(&left).unwrap();
    assert!((1.0..1.05).contains(&begins), "{begins}");
    let levels: Vec<f32> = piece(&left, 2.0, 10.0)
        .chunks((0.25 * RATE) as usize)
        .map(|part| to_db(rms(part)))
        .collect();
    let most = levels.iter().fold(f32::MIN, |a, &b| a.max(b));
    let least = levels.iter().fold(f32::MAX, |a, &b| a.min(b));
    assert!(most - least < 1.0, "{levels:?}");

    // The tones are the ones that were played, each as loud beside the others as it was
    let rang = piece(&guitar, 0.66, 1.0);
    let holds = piece(&left, 6.0, 9.0);
    let louder = to_db(rms(holds)) - to_db(rms(rang));
    for hz in E_CHORD {
        let (rang, holds) = (level_at(rang, RATE, hz), level_at(holds, RATE, hz));
        assert!((to_db(holds) - to_db(rang) - louder).abs() < 2.5, "{hz}: {rang} {holds}");
    }
}

/// How far the thirds of an octave of what it holds are from those of what rang, in dB, the level
/// of the whole apart. Only the bands that are within 40 dB of the loudest count
fn colour_error_db(rang: &[f32], holds: &[f32]) -> f32 {
    let (rang, holds) = (tight_levels_db(rang, RATE), tight_levels_db(holds, RATE));
    let loudest = rang.iter().fold(f32::MIN, |a, &b| a.max(b));
    let apart: Vec<f32> = rang
        .iter()
        .zip(&holds)
        .filter(|(rang, _)| **rang > loudest - 40.0)
        .map(|(rang, holds)| holds - rang)
        .collect();
    let mean = apart.iter().sum::<f32>() / apart.len() as f32;
    (apart.iter().map(|apart| (apart - mean).powi(2)).sum::<f32>() / apart.len() as f32).sqrt()
}

#[test]
fn test_what_it_holds_has_the_colour_of_what_rang() {
    let guitar = e_chord(5.0, 1.5);
    let [left, _] = added(&guitar, held(PLAIN, 1.0, 99.0));
    let error = colour_error_db(piece(&guitar, 0.66, 1.0), piece(&left, 2.0, 5.0));
    assert!(error < 1.5, "{error}");
}

/// Stepped on in silence it waits, and holds the next chord that is struck
#[test]
fn test_switched_on_in_silence_it_waits_for_the_next_chord() {
    let mut guitar = seconds(4.0);
    strum(&mut guitar, RATE, 1.0, &A_MINOR);
    let [left, _] = added(&guitar, held(PLAIN, 0.2, 99.0));
    let begins = begins_s(&left).unwrap();
    assert!((1.35..1.55).contains(&begins), "{begins}");
    assert!(level_at(piece(&left, 2.0, 4.0), RATE, 220.0) > 0.005);
}

/// The chord that is caught in silence may be a short one: the strings stopped, or the next chord
/// struck, before a whole piece has rung
#[test]
fn test_a_short_chord_is_caught_too() {
    for next in [None, Some(0.28)] {
        let mut guitar = seconds(3.0);
        strum(&mut guitar, RATE, 0.5, &A_MINOR);
        match next {
            None => stop(&mut guitar, RATE, 0.68),
            Some(after) => {
                stop(&mut guitar, RATE, 0.5 + after - 0.02);
                strum(&mut guitar, RATE, 0.5 + after, &[185.0, 277.18, 369.99]);
            }
        }
        let [left, _] = added(&guitar, held(PLAIN, 0.2, 99.0));
        let holds = piece(&left, 1.5, 3.0);
        let meant = level_at(holds, RATE, 220.0);
        assert!(meant > 0.005, "{next:?}: {meant}");
        let other = level_at(holds, RATE, 277.18);
        assert!(other < 0.1 * meant, "{next:?}: {other} beside {meant}");
    }
}

/// A foot that comes down just before the hand means the chord that is being struck, and not the
/// one that still rings
#[test]
fn test_a_foot_that_is_early_gets_the_chord_that_is_struck() {
    for early in [0.005, 0.02, 0.05, 0.08] {
        let mut guitar = seconds(3.0);
        strum(&mut guitar, RATE, 0.1, &A_MINOR);
        stop(&mut guitar, RATE, 0.99 + early);
        strum(&mut guitar, RATE, 1.0 + early, &[185.0, 277.18, 369.99]);
        let [left, _] = added(&guitar, held(PLAIN, 1.0, 99.0));
        let holds = piece(&left, 2.0, 3.0);
        let (old, new) = (level_at(holds, RATE, 220.0), level_at(holds, RATE, 277.18));
        assert!(new > 0.005 && old < 0.03 * new, "{early}: {old} {new}");
    }
}

/// What is played over it is not held, however long and loud
#[test]
fn test_what_is_played_over_the_chord_changes_nothing_of_it() {
    let mut guitar = e_chord(6.0, 1.4);
    let alone = added(&guitar, held(PLAIN, 1.0, 99.0));
    for (note, hz) in [440.0, 493.88, 554.37, 659.26, 739.99].into_iter().enumerate() {
        strum(&mut guitar, RATE, 1.5 + 0.4 * note as f32, &[hz]);
    }
    let under = added(&guitar, held(PLAIN, 1.0, 99.0));
    for (alone, under) in alone[0].iter().zip(&under[0]) {
        assert!((alone - under).abs() < 1e-5);
    }
}

/// Fade is how long the chord takes to come and to go, and then nothing is left of it
#[test]
fn test_switched_off_the_chord_fades_as_slowly_as_it_is_told_and_is_gone() {
    for (fade, seconds) in [(0.0, 0.02), (0.25, 0.2), (0.5, 0.7), (0.75, 2.0), (1.0, 6.0)] {
        let (let_go, len) = (1.5 + seconds, 2.0 + 2.0 * seconds);
        let guitar = e_chord(len, 1.4);
        let dials = FreezeSettings { fade, ..PLAIN };
        let [left, _] = added(&guitar, held(dials, 1.0, let_go));
        let level = |at: f32| rms(piece(&left, at, at + 0.05));
        let full = level(let_go - 0.1);
        // Halfway up it is 3 dB under, halfway down 12
        if fade > 0.0 {
            let up = to_db(level(1.02 + 0.5 * seconds) / full);
            assert!((-5.0..-1.0).contains(&up), "{fade}: {up}");
            let down = to_db(level(let_go + 0.5 * seconds) / full);
            assert!((-15.0..-9.0).contains(&down), "{fade}: {down}");
        }
        assert_eq!(peak(piece(&left, let_go + 0.02 + seconds, len)), 0.0, "{fade}");
    }
}

/// Stepped on twice it takes the chord that rings then, and the old one goes as the new one comes:
/// the two together are never much louder than one
#[test]
fn test_switched_off_and_on_it_goes_over_to_the_next_chord() {
    let mut guitar = e_chord(7.0, 2.0);
    strum(&mut guitar, RATE, 2.0, &A_MINOR);
    let dials = FreezeSettings { fade: 0.5, ..PLAIN };
    let [left, _] =
        added(&guitar, |at| FreezeSettings { on: at >= 1.0 && !(2.9..3.0).contains(&at), ..dials });
    let before = rms(piece(&left, 2.0, 2.9));
    let after = rms(piece(&left, 4.5, 7.0));
    let most = left.chunks(2400).map(rms).fold(0.0, f32::max);
    assert!(to_db(most / before.max(after)) < 2.5, "{before} {most} {after}");
    let holds = piece(&left, 4.5, 7.0);
    let (new, old) = (level_at(holds, RATE, 261.63), level_at(holds, RATE, 246.94));
    assert!(new > 0.005 && old < 0.03 * new, "{old} {new}");
}

/// However fast it is stepped on, no switch of it clicks
#[test]
fn test_no_switch_clicks() {
    let guitar = e_chord(4.0, 3.9);
    // The chord is brightest when it is caught first
    let steady = click_db(piece(&added(&guitar, held(PLAIN, 0.6, 99.0))[0], 1.5, 3.0), RATE);
    for fade in [0.0, 0.25, 0.5] {
        let dials = FreezeSettings { fade, motion: 0.5, ..PLAIN };
        for every in [0.03, 0.11, 0.37] {
            let [left, _] = added(&guitar, |at| FreezeSettings {
                on: at > 0.6 && (((at - 0.6) / every) as usize).is_multiple_of(2),
                ..dials
            });
            let most = click_db(&left, RATE);
            assert!(most < steady + 3.0, "{fade} {every}: {most} over {steady}");
        }
    }
}

/// Turned while a chord is held, no dial clicks or zips
#[test]
fn test_no_dial_clicks() {
    let guitar = e_chord(4.0, 1.5);
    let steady = largest_step(piece(&added(&guitar, held(PLAIN, 0.8, 99.0))[0], 1.5, 3.9));
    for turned in 0..4 {
        let [left, _] = added(&guitar, |at| {
            let high = if at < 2.0 || ((at - 2.0) * 3.0) as usize % 2 == 1 { 0.5 } else { 0.0 };
            let mut dials = FreezeSettings { on: at >= 0.8, motion: 0.5, ..PLAIN };
            let dial = [&mut dials.fade, &mut dials.tone, &mut dials.motion, &mut dials.level];
            *dial.into_iter().nth(turned).unwrap() = high;
            dials
        });
        let most = largest_step(piece(&left, 1.5, 3.9));
        assert!(most < 1.5 * steady, "{turned}: {most} over {steady}");
    }
}

/// Hiss is no chord. What is struck after it is
#[test]
fn test_hiss_is_not_held() {
    let mut guitar = seconds(4.0);
    let mut noise = Noise::new(5);
    guitar[..(1.5 * RATE) as usize].fill_with(|| 0.05 * noise.next());
    let [left, _] = added(&guitar, held(PLAIN, 0.2, 99.0));
    assert_eq!(peak(&left), 0.0);
    strum(&mut guitar, RATE, 2.0, &A_MINOR);
    let [left, _] = added(&guitar, held(PLAIN, 0.2, 99.0));
    assert!(begins_s(&left).is_some_and(|begins| begins > 2.2));
}

/// A chord that is caught late has rung down, and is held nearly as loud as one caught early
#[test]
fn test_it_holds_a_chord_that_is_caught_late_nearly_as_loud() {
    for chord in [&E_CHORD[..], &A_MINOR[..]] {
        let mut guitar = seconds(4.0);
        strum(&mut guitar, RATE, 0.1, chord);
        stop(&mut guitar, RATE, 2.5);
        let [early, late] = [0.5, 2.1].map(|at| {
            let [left, _] = added(&guitar, held(PLAIN, at, 99.0));
            rms(piece(&left, 3.0, 4.0))
        });
        let rang = to_db(rms(piece(&guitar, 1.9, 2.1)) / rms(piece(&guitar, 0.3, 0.5)));
        let apart = to_db(late / early);
        assert!(rang < -10.0 && apart > -4.0, "{apart} where it rang {rang}");
    }
}

/// Level at 5 is 6 dB under what was played, at 10 as much over, and at 0 silence
#[test]
fn test_level() {
    let guitar = e_chord(4.0, 1.5);
    let holds = |level: f32| {
        let dials = FreezeSettings { level, ..PLAIN };
        rms(piece(&added(&guitar, held(dials, 1.0, 99.0))[0], 2.0, 4.0))
    };
    let [none, half, full] = [0.0, 0.5, 1.0].map(holds);
    assert_eq!(none, 0.0);
    let loudest = guitar.chunks((0.043 * RATE) as usize).map(rms).fold(0.0, f32::max);
    let under = to_db(half / loudest);
    assert!((-9.0..-5.0).contains(&under), "{under}");
    assert!((to_db(full / half) - 12.0).abs() < 1.5, "{}", to_db(full / half));
}

/// Tone goes from dark to bright and leaves the chord about as loud
#[test]
fn test_tone() {
    let guitar = e_chord(4.0, 1.5);
    let [dark, as_it_was, bright] = [0.0, 0.5, 1.0].map(|tone| {
        let dials = FreezeSettings { tone, ..PLAIN };
        let [left, _] = added(&guitar, held(dials, 1.0, 99.0));
        let left = piece(&left, 2.0, 4.0);
        let tilt = to_db(level_at(left, RATE, 987.8) / level_at(left, RATE, 82.41));
        (tilt, loudness_k(left, RATE))
    });
    assert!(
        dark.0 < as_it_was.0 - 8.0 && bright.0 > as_it_was.0 + 8.0,
        "{dark:?} {as_it_was:?} {bright:?}"
    );
    for end in [dark, bright] {
        assert!((end.1 - as_it_was.1).abs() < 3.0, "{end:?} {as_it_was:?}");
    }
}

/// Motion moves the chord and sets its sides apart, yet it stays as loud, and one speaker that
/// plays both sides loses little of it
#[test]
fn test_motion() {
    let guitar = e_chord(12.0, 1.5);
    let mut before = 0.0;
    for motion in [0.0, 0.5, 1.0] {
        let dials = FreezeSettings { motion, ..PLAIN };
        let [left, right] = added(&guitar, held(dials, 1.0, 99.0));
        let (left, right) = (piece(&left, 2.0, 12.0), piece(&right, 2.0, 12.0));
        let side: Vec<f32> = left.iter().zip(right).map(|(l, r)| 0.5 * (l - r)).collect();
        let mid: Vec<f32> = left.iter().zip(right).map(|(l, r)| 0.5 * (l + r)).collect();
        let width = to_db(rms(&side) / rms(&mid));
        if motion == 0.0 {
            assert!(width < -100.0);
        } else {
            assert!(width > before + 3.0 && width < 0.0, "{motion}: {width}");
        }
        before = width.max(-60.0);
        // Over half a second, in which the beating of the strings themselves is over
        let levels: Vec<f32> = mid.chunks((0.5 * RATE) as usize).map(|m| to_db(rms(m))).collect();
        let spread = levels.iter().fold(f32::MIN, |a, &b| a.max(b))
            - levels.iter().fold(f32::MAX, |a, &b| a.min(b));
        assert!(spread < 6.0, "{motion}: {levels:?}");
        let folded = to_db(rms(&mid) / rms(left));
        assert!(folded > -4.0, "{motion}: {folded}");
    }
}

/// It sounds the same however long the pieces are it is played in
#[test]
fn test_the_length_of_the_blocks_changes_nothing() {
    let guitar = e_chord(3.0, 1.5);
    // The switch is on a sample every length of piece has
    let dials = held(FreezeSettings { motion: 0.5, ..PLAIN }, 46_080.0 / RATE, 99.0);
    let whole = added_at(&guitar, RATE, 32, &dials);
    for piece in [1, 5, 16] {
        let other = added_at(&guitar, RATE, piece, &dials);
        for (at, (a, b)) in whole[0].iter().zip(&other[0]).enumerate() {
            assert!((a - b).abs() < 1e-5, "{piece} at {at}: {a} {b}");
        }
    }
}

/// At every rate of the host, and on both sides, it holds the chord in tune and as loud
#[test]
fn test_it_is_the_same_at_every_sample_rate_and_on_both_sides() {
    let chord = [110.0, 329.63, 1318.51];
    let mut levels = Vec::new();
    for (host, factor) in [(44_100.0, 4), (48_000.0, 4), (96_000.0, 2), (192_000.0, 1)] {
        for zone in [Zone::Front, Zone::Back] {
            let rates = Rates { host, oversampled: host * factor as f32 };
            let rate = rates.in_zone(zone);
            let factor = if zone == Zone::Front { factor } else { 1 };
            let mut guitar = vec![0.0; (3.0 * rate) as usize];
            strum(&mut guitar, rate, 0.1, &chord);
            stop(&mut guitar, rate, 1.3);
            let mut pedal = Freeze::new();
            pedal.set_up(zone, rates);
            let mut out = guitar.clone();
            for (index, block) in out.chunks_mut(CHUNK * factor).enumerate() {
                let arrives: Vec<f32> = block.iter().step_by(factor).copied().collect();
                pedal.hear(&arrives, 0);
                let at = (index * CHUNK) as f32 / host;
                let settings = FreezeSettings { on: at > 1.0, ..PLAIN };
                match zone {
                    Zone::Front => pedal.process_front(&settings, block),
                    Zone::Back => pedal.process_back(&settings, block, &mut vec![0.0; block.len()]),
                }
            }
            let holds: Vec<f32> = out.iter().zip(&guitar).map(|(out, dry)| out - dry).collect();
            let holds = &holds[(2.0 * rate) as usize..];
            for (index, hz) in chord.into_iter().enumerate() {
                // In a second of it a tone that is 0.4 Hz off is 3 dB down
                let level = level_at(holds, rate, hz);
                levels.push((index, host, zone, to_db(level)));
            }
        }
    }
    for index in 0..chord.len() {
        let of: Vec<_> = levels.iter().filter(|level| level.0 == index).collect();
        let first = of[0].3;
        assert!(first > -60.0, "{of:?}");
        for level in &of {
            assert!((level.3 - first).abs() < 1.5, "{level:?} beside {first}");
        }
    }
}

/// Put away and taken out again nothing of the last chord is left, and one that is on waits for a
/// chord again
#[test]
fn test_at_rest_it_forgets_what_it_held() {
    let guitar = e_chord(2.0, 2.0);
    let mut pedal = Freeze::new();
    pedal.set_up(Zone::Back, Rates { host: RATE, oversampled: 4.0 * RATE });
    let play = |pedal: &mut Freeze, guitar: &[f32]| {
        let mut out = guitar.to_vec();
        for block in out.chunks_mut(CHUNK) {
            pedal.hear(block, 0);
            pedal.process_back(&PLAIN, block, &mut [0.0; CHUNK][..block.len()]);
        }
        out.iter().zip(guitar).map(|(out, dry)| out - dry).collect::<Vec<f32>>()
    };
    assert!(peak(&play(&mut pedal, &guitar)) > 0.01);
    assert!(!pedal.is_idle());
    pedal.put_away();
    assert!(pedal.is_idle());
    assert_eq!(peak(&play(&mut pedal, &seconds(1.0))), 0.0);
    assert!(peak(&play(&mut pedal, &guitar)) > 0.01);
}

/// What the pedal costs at each rate of the host and on each side, as the time of a block of 64
/// samples in per cent of what there is for it: switched off, holding a chord, going over from one
/// chord to the next (two sound), and the longest block while a chord is read
///   cargo test -p amp --profile optimised freeze_cost_report -- --ignored --nocapture
#[test]
#[ignore]
fn freeze_cost_report() {
    use std::time::Instant;
    const LEN: usize = 64;
    crate::test_util::pin_thread();
    println!("side   rate      off   holds     two  longest (% of a block of {LEN})");
    for host in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for zone in [Zone::Front, Zone::Back] {
            let factor =
                if zone == Zone::Back { 1 } else { (192_000.0f32 / host).round() as usize };
            let factor = factor.clamp(1, 4);
            let rates = Rates { host, oversampled: host * factor as f32 };
            let rate = rates.in_zone(zone);
            let mut guitar = vec![0.0; (4.0 * rate) as usize];
            // A chord with a thousand tones, as a distorted one is
            strum(&mut guitar, rate, 0.1, &E_CHORD);
            guitar.iter_mut().for_each(|sample| *sample = (20.0 * *sample).tanh() * 0.3);
            let arrives: Vec<f32> = guitar.iter().step_by(factor).copied().collect();
            // Steady, two at once (Fade at 10 takes six seconds), and the reading between them
            let is_on = |at: f32| at > 1.0 && !(2.5..2.6).contains(&at);
            let mut shares = vec![f64::MAX; arrives.len() / LEN];
            for _ in 0..5 {
                let mut pedal = Freeze::new();
                pedal.set_up(zone, rates);
                let mut left = guitar.clone();
                let mut right = guitar.clone();
                for (index, share) in shares.iter_mut().enumerate() {
                    let settings = FreezeSettings {
                        on: is_on((index * LEN) as f32 / host),
                        fade: 1.0,
                        motion: 0.5,
                        ..PLAIN
                    };
                    let from = index * LEN * factor;
                    let range = from..from + LEN * factor;
                    let (left, right) = (&mut left[range.clone()], &mut right[range]);
                    let start = Instant::now();
                    for piece in 0..LEN / CHUNK {
                        pedal.hear(&arrives[index * LEN + piece * CHUNK..][..CHUNK], 0);
                        let range = piece * CHUNK * factor..(piece + 1) * CHUNK * factor;
                        let left = &mut left[range.clone()];
                        match zone {
                            Zone::Front => pedal.process_front(&settings, left),
                            Zone::Back => pedal.process_back(&settings, left, &mut right[range]),
                        }
                    }
                    let took = start.elapsed().as_secs_f64();
                    *share = share.min(100.0 * took * host as f64 / LEN as f64);
                }
            }
            let between = |from: f32, to: f32| {
                let at = |seconds: f32| (seconds * host) as usize / LEN;
                let mut part = shares[at(from)..at(to)].to_vec();
                part.sort_by(f64::total_cmp);
                (part[part.len() / 2], part[part.len() - 1])
            };
            println!(
                "{:<5}{host:>7.0}{:>9.2}{:>8.2}{:>8.2}{:>9.2}",
                format!("{zone:?}"),
                between(0.5, 0.9).0,
                between(1.5, 2.4).0,
                between(3.2, 3.9).0,
                between(1.0, 1.1).1.max(between(2.6, 2.7).1),
            );
        }
    }
}
