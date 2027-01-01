//! Bloom, the modern singing lead: what holds it to its voice, and the report it was tuned with

use super::acoustic::blur_db;
use super::flat_and_velvet::{apart_db, chord_bands, head, response_db, whole, THIRDS_HZ};
use super::*;

/// How many amps there were before Bloom
const OLDER: usize = 16;

/// The older leads Bloom has to be told from
const LEADS: [Amp; 2] = [Amp::Song, Amp::Edge];

/// The notes a lead is played on, A2 to A5, in Hz
const NOTES_HZ: [f32; 6] = [110.0, 220.0, 330.0, 440.0, 660.0, 880.0];

/// What the settings make of a held note of the given peak level, once it has settled
fn held(settings: &AmpSettings, note_hz: f32, peak_level: f32) -> Vec<f32> {
    let note = sine(note_hz, peak_level, SAMPLE_RATE, 19_200);
    run(settings, &note, SAMPLE_RATE).split_off(9600)
}

/// The level of a held note's `n`th harmonic against its fundamental, in dB
fn harmonic_db(settings: &AmpSettings, note_hz: f32, n: usize) -> f32 {
    let heard = held(settings, note_hz, HELD_NOTE);
    let level = |n: usize| level_at(&heard, SAMPLE_RATE, note_hz * n as f32);
    to_db(level(n) / level(1))
}

/// How far a held note's second harmonic, its octave, is over the third, in dB
fn octave_lead_db(settings: &AmpSettings, note_hz: f32) -> f32 {
    harmonic_db(settings, note_hz, 2) - harmonic_db(settings, note_hz, 3)
}

/// What a held note of the given peak level has in it that the guitar did not play, after the head
fn bent_db(amp: Amp, gain: f32, note_hz: f32, peak_level: f32) -> f32 {
    thd_db(&held(&head(amp, gain), note_hz, peak_level), SAMPLE_RATE, note_hz)
}

/// A note that is picked and left to ring, falling 8 dB a second as a string on the neck does:
/// how far it has fallen after `seconds`, in dB, as it is heard through the whole amp
fn fallen_db(amp: Amp, gain: f32, note_hz: f32, seconds: f32) -> f32 {
    let length = (SAMPLE_RATE * (seconds + 0.2)) as usize;
    let note: Vec<f32> = sine(note_hz, 0.1, SAMPLE_RATE, length)
        .iter()
        .enumerate()
        .map(|(i, x)| x * 10f32.powf(-8.0 * i as f32 / SAMPLE_RATE / 20.0))
        .collect();
    let output = run(&whole(amp, gain), &note, SAMPLE_RATE);
    let heard = |from: f32| {
        let start = (SAMPLE_RATE * from) as usize;
        rms(&output[start..start + 4800])
    };
    to_db(heard(0.1) / heard(seconds))
}

#[test]
fn test_bloom_is_round_the_octave_stands_up_to_the_third_harmonic() {
    // Up to A3 and the middle of the Gain dial the octave is the louder of the two
    for gain in [0.0, 0.25, 0.5] {
        for note_hz in [110.0, 220.0] {
            let bloom = octave_lead_db(&head(Amp::Bloom, gain), note_hz);
            assert!(bloom > 3.0, "Gain {gain}, {note_hz} Hz: {bloom:.1} dB");
        }
    }
    // At Gain 5 it is never far under, whatever the note, where the older leads have the third on
    // top, and it is at least 5 dB better off than theirs. So in the head and with the cabinet
    for of in [head, whole] {
        for note_hz in NOTES_HZ {
            let bloom = octave_lead_db(&of(Amp::Bloom, 0.5), note_hz);
            assert!(bloom > -3.0, "{note_hz} Hz: {bloom:.1} dB");
            for other in LEADS {
                let theirs = octave_lead_db(&of(other, 0.5), note_hz);
                assert!(theirs < 0.0, "{note_hz} Hz: {other:?} {theirs:.1} dB");
                assert!(
                    bloom > theirs + 5.0,
                    "{note_hz} Hz: Bloom {bloom:.1} dB, {other:?} {theirs:.1} dB"
                );
            }
        }
    }
}

#[test]
fn test_bloom_sings_where_song_has_let_go() {
    // The input falls 20 dB in two and a half seconds. From A3 up: a lower note is not held much
    // longer than Song holds it (1 dB at Gain 5)
    for gain in [0.5, 0.7] {
        for note_hz in &NOTES_HZ[1..] {
            let fallen = |amp: Amp| fallen_db(amp, gain, *note_hz, 2.5);
            let (bloom, song) = (fallen(Amp::Bloom), fallen(Amp::Song));
            assert!(
                bloom < song - 4.0,
                "Gain {gain}, {note_hz} Hz: Bloom {bloom:.1} dB, Song {song:.1} dB"
            );
        }
    }
}

#[test]
fn test_bloom_cleans_up_when_picked_softer() {
    // By 12 dB, at Gain 5
    for note_hz in NOTES_HZ {
        let bent = |peak_level: f32| bent_db(Amp::Bloom, 0.5, note_hz, peak_level);
        let (firm, soft) = (bent(HELD_NOTE), bent(HELD_NOTE / 4.0));
        assert!(soft < firm - 4.5, "{note_hz} Hz: firm {firm:.1} dB, soft {soft:.1} dB");
    }
}

#[test]
fn test_bloom_keeps_two_notes_clearer_than_edge() {
    // Edge is the older lead that sustains, and this holds at any Gain
    for gain in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let blur = |amp: Amp| blur_db(&whole(amp, gain), REFERENCE_DI_DB);
        assert!(
            blur(Amp::Bloom) < blur(Amp::Edge) - 1.5,
            "Gain {gain}: Bloom {:.1} dB, Edge {:.1} dB",
            blur(Amp::Bloom),
            blur(Amp::Edge)
        );
    }
}

#[test]
fn test_bloom_is_forward_in_the_mids_and_smooth_on_top() {
    let settings = whole(Amp::Bloom, 0.5);
    let level = |freq_hz: f32| response_db(&settings, freq_hz) - response_db(&settings, 1000.0);
    // The voice is at 1 to 2.5 kHz, over the low mids
    for freq_hz in [1250.0, 1600.0, 2500.0] {
        assert!(level(freq_hz) > -2.0, "{freq_hz} Hz: {:.1} dB", level(freq_hz));
    }
    assert!(level(250.0) < -2.0, "250 Hz: {:.1} dB", level(250.0));
    // The top is gone by 6.3 kHz, where the older leads still have some
    for other in LEADS {
        let (other_settings, top) = (whole(other, 0.5), level(6300.0));
        let other_top = response_db(&other_settings, 6300.0) - response_db(&other_settings, 1000.0);
        assert!(top < other_top - 3.0, "{other:?} {other_top:.1} dB, Bloom {top:.1} dB");
    }
}

#[test]
fn test_bloom_sits_apart_from_every_older_amp() {
    // Further from any older amp than the two closest of those are from each other
    let older: Vec<(Amp, Vec<f32>)> =
        Amp::ALL[..OLDER].iter().map(|&amp| (amp, chord_bands(amp))).collect();
    let mut closest = f32::MAX;
    for (i, (_, a)) in older.iter().enumerate() {
        for (_, b) in &older[i + 1..] {
            closest = closest.min(apart_db(a, b));
        }
    }
    let bloom = chord_bands(Amp::Bloom);
    for (amp, bands) in &older {
        let apart = apart_db(&bloom, bands);
        assert!(
            apart > closest,
            "Bloom and {amp:?} are {apart:.1} dB apart, the closest old pair {closest:.1} dB"
        );
    }
}

/// What Bloom was tuned with, beside the older leads:
///   cargo test -p amp --release bloom_report -- --ignored --nocapture
#[test]
#[ignore]
fn bloom_report() {
    let riffs = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let amps = [Amp::Song, Amp::Edge, Amp::Bloom];

    println!("\nPer Gain: loudness of riffs at the reference level (LUFS) and their peak (dBFS);");
    println!(
        "a held A3 at the reference level and 12 dB under it: THD, 2nd and 3rd harmonic (dB);"
    );
    println!("two notes at once: what is between them (dB); a ringing E4: how far it has fallen");
    println!("after 2.5 s, when the string has fallen 20 dB");
    println!(
        "{:<7}{:>5}{:>7}{:>7}{:>8}{:>8}{:>7}{:>7}{:>7}{:>7}",
        "amp", "gain", "LUFS", "peak", "THD", "-12", "2nd", "3rd", "blur", "fall"
    );
    for amp in amps {
        for gain in [0.0, 0.25, 0.5, 0.7, 1.0] {
            let output = run(&with_amp(amp, gain), &riffs, SAMPLE_RATE);
            println!(
                "{:<7}{:>5.1}{:>7.1}{:>7.1}{:>8.1}{:>8.1}{:>7.1}{:>7.1}{:>7.1}{:>7.1}",
                format!("{amp:?}"),
                gain * 10.0,
                loudness_lufs(&[&output], SAMPLE_RATE),
                to_db(peak(&output)),
                bent_db(amp, gain, 220.0, HELD_NOTE),
                bent_db(amp, gain, 220.0, HELD_NOTE / 4.0),
                harmonic_db(&head(amp, gain), 220.0, 2),
                harmonic_db(&head(amp, gain), 220.0, 3),
                blur_db(&whole(amp, gain), REFERENCE_DI_DB),
                fallen_db(amp, gain, 330.0, 2.5)
            );
        }
    }

    println!(
        "\nAlong the neck, {NOTES_HZ:?} Hz, dB. octave: 2nd over 3rd harmonic, the whole amp;"
    );
    println!("softer: how much cleaner 12 dB softer is, the head; fall: as above");
    for amp in amps {
        for gain in [0.25, 0.5, 0.7] {
            print!("{:<7}{:>5.1}  octave", format!("{amp:?}"), gain * 10.0);
            for note_hz in NOTES_HZ {
                print!("{:>6.1}", octave_lead_db(&whole(amp, gain), note_hz));
            }
            print!("  softer");
            for note_hz in NOTES_HZ {
                let bent = |peak_level: f32| bent_db(amp, gain, note_hz, peak_level);
                print!("{:>6.1}", bent(HELD_NOTE) - bent(HELD_NOTE / 4.0));
            }
            print!("  fall");
            for note_hz in NOTES_HZ {
                print!("{:>6.1}", fallen_db(amp, gain, note_hz, 2.5));
            }
            println!();
        }
    }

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
    let bloom = chord_bands(Amp::Bloom);
    for &amp in &Amp::ALL[..OLDER] {
        println!("{:<8}{:>6.1}", format!("{amp:?}"), apart_db(&bloom, &chord_bands(amp)));
    }

    println!("\nAliasing at Gain 10, 44.1 kHz, dB below the whole");
    for freq_hz in ALIAS_TONES_HZ {
        let settings = with_amp(Amp::Bloom, 1.0);
        println!("{freq_hz:>6} Hz {:>7.1}", aliasing_db_at(&settings, freq_hz, 44100.0));
    }
}
