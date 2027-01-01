//! Bloom, the modern singing lead: what holds it to its voice, and the report it was tuned with

use super::acoustic::blur_db;
use super::flat_and_velvet::{apart_db, chord_bands, head, response_db, whole, THIRDS_HZ};
use super::*;

/// How many amps there were before Bloom
const OLDER: usize = 16;

/// The older leads Bloom has to be told from
const LEADS: [Amp; 2] = [Amp::Song, Amp::Edge];

/// A held 220 Hz note of the given peak level through the amp's head at `gain`: the level of its
/// `n`th harmonic against the fundamental, in dB
fn harmonic_db(amp: Amp, gain: f32, peak_level: f32, n: usize) -> f32 {
    let held = sine(220.0, peak_level, SAMPLE_RATE, 19_200);
    let output = run(&head(amp, gain), &held, SAMPLE_RATE);
    let heard = &output[9600..];
    to_db(level_at(heard, SAMPLE_RATE, 220.0 * n as f32) / level_at(heard, SAMPLE_RATE, 220.0))
}

/// What a held 220 Hz note of the given peak level has in it that the guitar did not play
fn bent_db(amp: Amp, gain: f32, peak_level: f32) -> f32 {
    let held = sine(220.0, peak_level, SAMPLE_RATE, 19_200);
    thd_db(&run(&head(amp, gain), &held, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0)
}

/// A note that is picked and left to ring, falling 8 dB a second as a string on the neck does:
/// how far it has fallen after `seconds`, in dB, as it is heard through the whole amp
fn fallen_db(amp: Amp, gain: f32, seconds: f32) -> f32 {
    let length = (SAMPLE_RATE * (seconds + 0.2)) as usize;
    let note: Vec<f32> = sine(330.0, 0.1, SAMPLE_RATE, length)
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
fn test_bloom_is_round_the_octave_leads_the_third_harmonic() {
    // At the level a note is held at, how far the second harmonic is over the third
    let lead = |amp: Amp, gain: f32| {
        harmonic_db(amp, gain, HELD_NOTE, 2) - harmonic_db(amp, gain, HELD_NOTE, 3)
    };
    for gain in [0.0, 0.25, 0.5] {
        let bloom = lead(Amp::Bloom, gain);
        assert!(bloom > 3.0, "Gain {gain}: {bloom:.1} dB");
    }
    // In the older leads the third is on top as soon as they bend
    for gain in [0.25, 0.5] {
        for other in LEADS {
            let theirs = lead(other, gain);
            assert!(theirs < 0.0, "Gain {gain}: {other:?} {theirs:.1} dB");
        }
    }
}

#[test]
fn test_bloom_sings_where_song_has_let_go() {
    // The input falls 20 dB in two and a half seconds
    for gain in [0.5, 0.7] {
        let (bloom, song) = (fallen_db(Amp::Bloom, gain, 2.5), fallen_db(Amp::Song, gain, 2.5));
        assert!(bloom < song - 3.0, "Gain {gain}: Bloom {bloom:.1} dB, Song {song:.1} dB");
    }
}

#[test]
fn test_bloom_follows_the_hand() {
    // Played 12 dB softer the note is much cleaner, so the pick and the volume knob decide
    let (firm, soft) =
        (bent_db(Amp::Bloom, 0.5, HELD_NOTE), bent_db(Amp::Bloom, 0.5, HELD_NOTE / 4.0));
    assert!(soft < firm - 5.0, "firm {firm:.1} dB, soft {soft:.1} dB");
    // And two notes at once stay clearer than through Edge, the older lead that sustains, at any
    // Gain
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
        "a held note at the reference level and 12 dB under it: THD, 2nd and 3rd harmonic (dB);"
    );
    println!("two notes at once: what is between them (dB); a ringing note: how far it has fallen");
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
                bent_db(amp, gain, HELD_NOTE),
                bent_db(amp, gain, HELD_NOTE / 4.0),
                harmonic_db(amp, gain, HELD_NOTE, 2),
                harmonic_db(amp, gain, HELD_NOTE, 3),
                blur_db(&whole(amp, gain), REFERENCE_DI_DB),
                fallen_db(amp, gain, 2.5)
            );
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
