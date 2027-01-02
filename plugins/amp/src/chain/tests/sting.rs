//! Sting, the high gain lead for a bright bridge pickup: what holds it to its voice, and the
//! report it was tuned with

use super::bloom::{bent_db, fallen_db, hz};
use super::flat_and_velvet::{apart_db, chord_bands, response_db, whole, THIRDS_HZ};
use super::*;
use crate::dsp::db_to_gain;
use crate::dsp::filters::{Biquad, BiquadCoeffs};

/// How many amps there were before Sting
const OLDER: usize = 18;

/// The older leads Sting has to be told from
const LEADS: [Amp; 3] = [Amp::Song, Amp::Edge, Amp::Bloom];

// As MIDI notes, the bounds of what is claimed below
const E2: i32 = 40;
const E3: i32 = 52;
const A3: i32 = 57;
const A5: i32 = 81;
const C6: i32 = 84;

/// Where the bridge pickup's poles are, and where the pick lands, in metres from the bridge
const POLES_M: f32 = 0.04;
const PICK_M: f32 = 0.09;
const SCALE_M: f32 = 0.648;
/// The open strings, as MIDI notes
const OPEN: [i32; 6] = [40, 45, 50, 55, 59, 64];
/// Where a single coil peaks with its cable on it, and how much
const COIL_HZ: f32 = 3300.0;
const COIL_Q: f32 = 1.8;

/// A note picked on the bridge pickup: a string's partials, each as loud as the place of the pick
/// and the place of the pickup let it be and dying as fast as its pitch has it, through the coil.
/// That is a thin fundamental and a strong top, which no note of `test_util` has. As loud as a
/// guitar is recorded. It starts at `PICKED_AT`
fn bridge_note(note: i32, seconds: f32) -> Vec<f32> {
    let pitch = hz(note);
    // On the thinnest string where the note is at the fifth fret or over
    let open = OPEN.iter().rev().find(|&&open| note - open >= 5).unwrap_or(&OPEN[0]);
    let string_m = SCALE_M * 2f32.powf((open - note) as f32 / 12.0);
    let len = (seconds * SAMPLE_RATE) as usize;
    let mut played = vec![0.0f32; len];
    let partials = (1..).map(|n| n as f32).take_while(|n| n * pitch < 12_000.0);
    for (n, hum) in partials.map(|n| (n, n * pitch)) {
        let along = std::f32::consts::PI * n / string_m;
        let picked = (along * PICK_M).sin() / n * (-(hum / 6500.0).powf(1.3)).exp();
        let level = picked * (along * POLES_M).sin();
        let t60 = 12.0 * (pitch / 220.0).powf(-0.35) / (1.0 + (hum / 900.0).powf(1.15));
        let turn = std::f32::consts::TAU * hum / SAMPLE_RATE;
        let fades = 10f32.powf(-3.0 / (t60 * SAMPLE_RATE));
        let mut loud = level;
        for (i, sample) in played.iter_mut().enumerate() {
            *sample += loud * (turn * i as f32).sin();
            loud *= fades;
        }
    }
    let mut coil = Biquad::new();
    coil.set(BiquadCoeffs::lowpass(COIL_HZ, COIL_Q, SAMPLE_RATE));
    for sample in played.iter_mut() {
        *sample = coil.process(*sample as f64) as f32;
    }
    // Every note as loud as the others over its first second
    let second = (SAMPLE_RATE as usize).min(len);
    let trim = db_to_gain(REFERENCE_DI_DB) / rms(&played[..second]);
    let mut recording = vec![0.0; PICKED_AT];
    recording.extend(played.iter().map(|x| x * trim));
    recording
}

/// The sample `bridge_note` is picked at
const PICKED_AT: usize = 4800;

/// How far the pick stands over the note: the loudest 5 ms of the first 40 against the note from
/// 150 to 400 ms, in dB
fn pick_db(amp: Amp, gain: f32, note: i32) -> f32 {
    let heard = run(&whole(amp, gain), &bridge_note(note, 0.4), SAMPLE_RATE).split_off(PICKED_AT);
    let pick = (0..1680).step_by(60).map(|i| rms(&heard[i..i + 240])).fold(0.0, f32::max);
    to_db(pick / rms(&heard[7200..19_200]))
}

/// How much of a note from the bridge pickup is between 4 and 9 kHz, against all of it, in dB
fn top_db(amp: Amp, gain: f32, note: i32) -> f32 {
    let heard = run(&whole(amp, gain), &bridge_note(note, 0.5), SAMPLE_RATE).split_off(PICKED_AT);
    band_level_db(&heard, SAMPLE_RATE, Some(4000.0), Some(9000.0))
}

/// What is measured per Gain and note is held to over every third note; `sting_report` prints it
/// for every semitone
fn every_third(from: i32, to: i32) -> impl Iterator<Item = i32> {
    (from..=to).step_by(3)
}

#[test]
fn test_sting_puts_the_pick_in_front_of_a_note_on_the_bridge_pickup() {
    // What is left of a pick when a lot of gain has flattened the note behind it. Each limit is
    // the least of every semitone from E3 to C6, which `sting_report` prints: 0.60 and 0.45 dB
    for (gain, at_least) in [(0.5, 0.5), (0.7, 0.4)] {
        let sting: Vec<f32> =
            every_third(E3, C6).map(|note| pick_db(Amp::Sting, gain, note)).collect();
        for other in LEADS {
            let mut ahead = Vec::new();
            for (note, sting) in every_third(E3, C6).zip(&sting) {
                let theirs = pick_db(other, gain, note);
                assert!(
                    *sting > theirs + at_least,
                    "Gain {gain}, note {note}: {sting:.1} dB, {other:?} {theirs:.1} dB"
                );
                ahead.push(sting - theirs);
            }
            let mean = ahead.iter().sum::<f32>() / ahead.len() as f32;
            assert!(mean > 1.2, "Gain {gain}: {mean:.2} dB over {other:?} on average");
        }
    }
}

#[test]
fn test_sting_holds_a_note_longer_than_song() {
    // From A3 up. Under it the lead shrinks and then turns over, as Bloom's does: at Gain 5 it is
    // 10.4 dB at A3, 1.6 at A2, and from G2 down Sting lets go up to 1.2 dB sooner
    for (gain, longer) in [(0.5, 8.0), (0.7, 5.0)] {
        for note in every_third(A3, A5) {
            let fallen = |amp: Amp| fallen_db(amp, gain, hz(note), 2.5);
            let (sting, song) = (fallen(Amp::Sting), fallen(Amp::Song));
            assert!(
                sting < song - longer,
                "Gain {gain}, note {note}: Sting {sting:.1} dB, Song {song:.1} dB"
            );
        }
    }
}

#[test]
fn test_sting_cleans_up_when_played_softer() {
    // By 12 dB, at Gain 5. The least any semitone gives is 5.2 dB, at the top of the neck
    for note in every_third(E3, A5) {
        let bent = |peak_level: f32| bent_db(Amp::Sting, 0.5, hz(note), peak_level);
        let (firm, soft) = (bent(HELD_NOTE), bent(HELD_NOTE / 4.0));
        assert!(soft < firm - 5.0, "note {note}: firm {firm:.1} dB, soft {soft:.1} dB");
    }
}

#[test]
fn test_sting_takes_the_ice_off_a_bright_pickup() {
    // Sharp is the older high gain amp with a top. At every semitone Sting has 5.4 dB less of it
    for gain in [0.5, 0.7] {
        for note in every_third(E3, C6) {
            let top = |amp: Amp| top_db(amp, gain, note);
            let (sting, sharp) = (top(Amp::Sting), top(Amp::Sharp));
            assert!(
                sting < sharp - 5.0,
                "Gain {gain}, note {note}: Sting {sting:.1} dB, Sharp {sharp:.1} dB"
            );
        }
    }
}

#[test]
fn test_stings_voice_is_at_two_kilohertz_and_gone_by_five() {
    let level = |amp: Amp, freq_hz: f32| {
        let settings = whole(amp, 0.5);
        response_db(&settings, freq_hz) - response_db(&settings, 1000.0)
    };
    for (freq_hz, at_least, further) in [(2000.0, 3.5, 2.5), (2500.0, 2.5, 1.0)] {
        let sting = level(Amp::Sting, freq_hz);
        assert!(sting > at_least, "{freq_hz} Hz: {sting:.1} dB");
        for other in LEADS {
            let theirs = level(other, freq_hz);
            assert!(
                sting > theirs + further,
                "{freq_hz} Hz: {sting:.1} dB, {other:?} {theirs:.1} dB"
            );
        }
    }
    let sting = level(Amp::Sting, 5000.0);
    for other in LEADS {
        let theirs = level(other, 5000.0);
        assert!(sting < theirs - 1.5, "5 kHz: {sting:.1} dB, {other:?} {theirs:.1} dB");
    }
}

#[test]
fn test_sting_sits_apart_from_every_older_amp() {
    // Further from any older amp than the two closest of those are from each other
    let older: Vec<(Amp, Vec<f32>)> =
        Amp::ALL[..OLDER].iter().map(|&amp| (amp, chord_bands(amp))).collect();
    let pairs =
        older.iter().enumerate().flat_map(|(i, a)| older[i + 1..].iter().map(move |b| (a, b)));
    let closest = pairs.map(|(a, b)| apart_db(&a.1, &b.1)).fold(f32::MAX, f32::min);
    let sting = chord_bands(Amp::Sting);
    for (amp, bands) in &older {
        let apart = apart_db(&sting, bands);
        assert!(
            apart > closest,
            "Sting and {amp:?} are {apart:.1} dB apart, the closest old pair {closest:.1} dB"
        );
    }
}

/// Prints what `line` says of each Gain, a thread for each
fn per_gain(gains: &[f32], line: impl Fn(f32) -> String + Sync) {
    std::thread::scope(|threads| {
        let line = &line;
        let each: Vec<_> = gains.iter().map(|&gain| threads.spawn(move || line(gain))).collect();
        each.into_iter().for_each(|lines| print!("{}", lines.join().unwrap()));
    });
}

/// What Sting was tuned with, beside the older leads:
///   cargo test -p amp --release sting_report -- --ignored --nocapture
#[test]
#[ignore]
fn sting_report() {
    let riffs = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let amps = [Amp::Song, Amp::Edge, Amp::Bloom, Amp::Sting];

    println!("\nPer Gain: loudness of riffs at the reference level (LUFS) and their peak (dBFS);");
    println!(
        "a held A3 and E5 at the reference level and 12 dB under it: THD (dB) out of the head;"
    );
    println!("a ringing A4: how far it has fallen after 2.5 s, when the string has fallen 20 dB");
    println!(
        "{:<7}{:>5}{:>7}{:>7}{:>8}{:>8}{:>8}{:>8}{:>7}",
        "amp", "gain", "LUFS", "peak", "A3", "-12", "E5", "-12", "fall"
    );
    for amp in amps {
        for gain in [0.0, 0.25, 0.5, 0.7, 1.0] {
            let output = run(&with_amp(amp, gain), &riffs, SAMPLE_RATE);
            print!(
                "{:<7}{:>5.1}{:>7.1}{:>7.1}",
                format!("{amp:?}"),
                gain * 10.0,
                loudness_lufs(&[&output], SAMPLE_RATE),
                to_db(peak(&output))
            );
            for note_hz in [220.0, 660.0] {
                for level in [HELD_NOTE, HELD_NOTE / 4.0] {
                    print!("{:>8.1}", bent_db(amp, gain, note_hz, level));
                }
            }
            println!("{:>7.1}", fallen_db(amp, gain, 440.0, 2.5));
        }
    }

    println!("\nA note on the bridge pickup at every semitone from E3 to C6, mean, dB. pick: how far the");
    println!(
        "pick stands over the note; top: its share from 4 to 9 kHz; and by how much Sting's pick"
    );
    println!("is ahead and its top under, on average and at the least");
    let others = [LEADS.as_slice(), &[Amp::Sharp, Amp::Thunder, Amp::Rumble]].concat();
    let ahead = |gain: f32| {
        let notes = |amp: Amp, heard: fn(Amp, f32, i32) -> f32| -> Vec<f32> {
            (E3..=C6).map(|note| heard(amp, gain, note)).collect()
        };
        let mean = |of: &[f32]| of.iter().sum::<f32>() / of.len() as f32;
        let (pick, top) = (notes(Amp::Sting, pick_db), notes(Amp::Sting, top_db));
        let mut lines = String::new();
        for &amp in &others {
            lines += &format!("{:>5.1} {:<8}", gain * 10.0, format!("{amp:?}"));
            let theirs = (notes(amp, pick_db), notes(amp, top_db));
            for (name, sting, theirs, sign) in
                [("pick", &pick, &theirs.0, 1.0), ("top", &top, &theirs.1, -1.0)]
            {
                let by: Vec<f32> = sting.iter().zip(theirs).map(|(s, o)| (s - o) * sign).collect();
                let least = by.iter().copied().fold(f32::MAX, f32::min);
                let (sting, theirs, by) = (mean(sting), mean(theirs), mean(&by));
                lines += &format!(
                    "  {name} {sting:>5.1} against {theirs:>5.1}, by {by:>5.2}, least {least:>5.2}"
                );
            }
            lines += "\n";
        }
        lines
    };
    per_gain(&[0.25, 0.5, 0.7, 1.0], ahead);

    println!(
        "\nEvery semitone, at the least and at the most, dB. fall: how much further than Song's a"
    );
    println!(
        "ringing note falls in 2.5 s, from E2 to G#3 and from A3 to A5; softer: how much cleaner"
    );
    println!("12 dB softer is, E3 to A5, out of the head");
    per_gain(&[0.0, 0.25, 0.5, 0.7, 1.0], |gain| {
        let span = |notes: std::ops::RangeInclusive<i32>, of: &dyn Fn(i32) -> f32| {
            notes.map(of).fold([f32::MAX, f32::MIN], |[lo, hi], x| [lo.min(x), hi.max(x)])
        };
        let further = |note: i32| {
            let fallen = |amp: Amp| fallen_db(amp, gain, hz(note), 2.5);
            fallen(Amp::Sting) - fallen(Amp::Song)
        };
        let bent = |note: i32, level: f32| bent_db(Amp::Sting, gain, hz(note), level);
        let softer = |note: i32| bent(note, HELD_NOTE) - bent(note, HELD_NOTE / 4.0);
        format!(
            "{:>5.1}  fall {:>6.2?} {:>6.2?}  softer {:>6.2?}\n",
            gain * 10.0,
            span(E2..=A3 - 1, &further),
            span(A3..=A5, &further),
            span(E3..=A5, &softer)
        )
    });

    println!("\nThe whole amp (own cabinet) at Gain 5: response to a quiet sine, dB against 1 kHz");
    print!("{:>7}", "Hz");
    for amp in amps {
        print!("{:>8}", format!("{amp:?}"));
    }
    println!();
    for freq_hz in THIRDS_HZ {
        print!("{freq_hz:>7}");
        for amp in amps {
            let settings = whole(amp, 0.5);
            print!("{:>8.1}", response_db(&settings, freq_hz) - response_db(&settings, 1000.0));
        }
        println!();
    }

    println!("\nChords at the reference level, Gain 5: the largest octave band difference, dB");
    let sting = chord_bands(Amp::Sting);
    for &amp in &Amp::ALL[..OLDER] {
        println!("{:<8}{:>6.1}", format!("{amp:?}"), apart_db(&sting, &chord_bands(amp)));
    }

    println!("\nAliasing at Gain 10, 44.1 kHz, dB below the whole");
    for freq_hz in ALIAS_TONES_HZ {
        let settings = with_amp(Amp::Sting, 1.0);
        println!("{freq_hz:>6} Hz {:>7.1}", aliasing_db_at(&settings, freq_hz, 44100.0));
    }
}
