//! Flat, the neutral amp, and Velvet, the dark warm one (#563): what holds them to their
//! voices, and the report they were tuned with

use super::acoustic::blur_db;
use super::*;

/// The amp's own head, cabinet off, a gate that stays out of the way, the dials at their centres
pub(super) fn head(amp: Amp, gain: f32) -> AmpSettings {
    AmpSettings { gate_on: false, cab_on: false, ..with_amp(amp, gain) }
}

/// The whole amp with its own cabinet
pub(super) fn whole(amp: Amp, gain: f32) -> AmpSettings {
    AmpSettings { gate_on: false, ..with_amp(amp, gain) }
}

/// What `settings` do to a quiet sine, in dB
pub(super) fn response_db(settings: &AmpSettings, freq_hz: f32) -> f32 {
    let input = sine(freq_hz, 0.005, SAMPLE_RATE, 9600);
    to_db(rms(&run(settings, &input, SAMPLE_RATE)[4800..]) / rms(&input[4800..]))
}

/// Third-octave centres from 80 Hz to 8 kHz
pub(super) const THIRDS_HZ: [f32; 21] = [
    80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0,
    1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0,
];

/// Chords at the reference level through an amp at Gain 5, in octave bands (dB against the whole)
pub(super) fn chord_bands(amp: Amp) -> Vec<f32> {
    let chords = at_rms_db(&power_chords(SAMPLE_RATE, 1.0), REFERENCE_DI_DB);
    band_levels_db(&run(&with_amp(amp, 0.5), &chords, SAMPLE_RATE), SAMPLE_RATE)
}

/// How far apart two amps are: the largest difference of an octave band, in dB
pub(super) fn apart_db(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
}

/// Each of the twelve amps from before, with its octave bands, and the distance between the
/// closest two of them
fn old_amps_and_their_closest_pair() -> (Vec<(Amp, Vec<f32>)>, f32) {
    let old: Vec<(Amp, Vec<f32>)> =
        Amp::ALL[..12].iter().map(|&amp| (amp, chord_bands(amp))).collect();
    let mut closest = f32::MAX;
    for (i, (_, a)) in old.iter().enumerate() {
        for (_, b) in &old[i + 1..] {
            closest = closest.min(apart_db(a, b));
        }
    }
    (old, closest)
}

#[test]
fn test_flat_is_within_one_and_a_half_db_of_flat_with_the_dials_at_five() {
    // The head alone, from 80 Hz to 8 kHz, against its own 1 kHz
    let settings = head(Amp::Flat, 0.5);
    let reference = response_db(&settings, 1000.0);
    for freq_hz in THIRDS_HZ {
        let off = response_db(&settings, freq_hz) - reference;
        assert!(off.abs() <= 1.5, "{freq_hz} Hz: {off:.2} dB off 1 kHz");
    }
}

#[test]
fn test_flat_has_no_bright_boost_and_no_sag() {
    // A bright lift is strongest at low Gain: the top against the mids does not move with the
    // dial (the head alone, a quiet sine)
    let top_over_mids = |gain: f32| {
        response_db(&head(Amp::Flat, gain), 4000.0) - response_db(&head(Amp::Flat, gain), 500.0)
    };
    assert!(
        (top_over_mids(0.0) - top_over_mids(1.0)).abs() < 0.5,
        "{:.2} dB at Gain 0, {:.2} dB at Gain 10",
        top_over_mids(0.0),
        top_over_mids(1.0)
    );
    // And a power stage that does not sag: the last of a long loud note is as high as the first
    let model = Amp::Flat.model();
    assert_eq!(model.power.sag, 0.0);
    let burst = sine(220.0, 0.3, SAMPLE_RATE, SAMPLE_RATE as usize * 2);
    let output = run(&whole(Amp::Flat, 1.0), &burst, SAMPLE_RATE);
    let (early, late) = (peak(&output[4800..9600]), peak(&output[output.len() - 4800..]));
    assert!((late / early - 1.0).abs() < 0.02, "{early} then {late}");
}

#[test]
fn test_flat_does_not_clip_at_the_reference_level_up_to_gain_7_5() {
    let held = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    for gain in [0.0, 0.25, 0.5, 0.75] {
        let settings = whole(Amp::Flat, gain);
        let thd = thd_db(&run(&settings, &held, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0);
        assert!(thd < -70.0, "Gain {gain}: {thd:.1} dB");
        let blur = blur_db(&settings, REFERENCE_DI_DB);
        assert!(blur < -70.0, "Gain {gain}, two notes: {blur:.1} dB");
    }
}

#[test]
fn test_velvet_is_warm_dark_and_round() {
    // The head alone against its own 1 kHz: a bump near 200 Hz, a top that is rolled off from
    // about 4.5 kHz, and the top of a guitar all but gone at 9 kHz
    let settings = head(Amp::Velvet, 0.5);
    let level = |freq_hz: f32| response_db(&settings, freq_hz) - response_db(&settings, 1000.0);
    assert!(level(200.0) > 2.0, "200 Hz: {:.1} dB over 1 kHz", level(200.0));
    assert!(level(2000.0) > -2.5, "2 kHz: {:.1} dB under 1 kHz", level(2000.0));
    assert!(level(4500.0) < -3.0, "4.5 kHz: {:.1} dB", level(4500.0));
    assert!(level(9000.0) < -12.0, "9 kHz: {:.1} dB", level(9000.0));
    // With its cabinet it is darker than any other amp's whole sound at 5 kHz, against 1 kHz
    let dark =
        |amp: Amp| response_db(&whole(amp, 0.5), 5000.0) - response_db(&whole(amp, 0.5), 1000.0);
    for other in Amp::ALL {
        assert!(other == Amp::Velvet || dark(Amp::Velvet) < dark(other) - 1.0, "{other:?}");
    }
    // The Bass dial reaches further than the others': at its ends it moves 80 Hz more than any
    // other amp's does
    let bass_range = |amp: Amp| {
        let at = |bass: f32| response_db(&AmpSettings { bass, ..head(amp, 0.5) }, 80.0);
        at(1.0) - at(0.0)
    };
    for other in Amp::ALL {
        assert!(
            other == Amp::Velvet || bass_range(Amp::Velvet) > bass_range(other),
            "{other:?}: {:.1} dB, Velvet {:.1} dB",
            bass_range(other),
            bass_range(Amp::Velvet)
        );
    }
}

#[test]
fn test_velvet_breaks_up_very_late_and_softly() {
    let held = |level: f32| sine(220.0, level, SAMPLE_RATE, 19_200);
    let thd = |gain: f32, level: f32| {
        thd_db(
            &run(&whole(Amp::Velvet, gain), &held(level), SAMPLE_RATE)[9600..],
            SAMPLE_RATE,
            220.0,
        )
    };
    // Nothing bends at the reference level, a held note or two notes together, up to Gain 7.5
    for gain in [0.0, 0.25, 0.5, 0.75] {
        assert!(thd(gain, HELD_NOTE) < -60.0, "Gain {gain}: {:.1} dB", thd(gain, HELD_NOTE));
        let blur = blur_db(&whole(Amp::Velvet, gain), REFERENCE_DI_DB);
        assert!(blur < -60.0, "Gain {gain}, two notes: {blur:.1} dB");
    }
    // From Gain 8 it does break up (its Gain lift, #613), a little at first and not before:
    // a clip that rounds the note off makes 3rd and 5th at about -35 dB, a hard one -15 dB
    let eight = thd(0.8, HELD_NOTE);
    assert!((-60.0..-30.0).contains(&eight), "Gain 8: {eight:.1} dB");
    let full = thd(1.0, HELD_NOTE);
    assert!((-25.0..-5.0).contains(&full), "Gain 10: {full:.1} dB");
}

#[test]
fn test_flat_and_velvet_sit_apart_from_every_older_amp() {
    // Further from any older amp than the two closest of the older amps are from each other
    let (old, closest) = old_amps_and_their_closest_pair();
    for new in [Amp::Flat, Amp::Velvet] {
        let bands = chord_bands(new);
        for (amp, other) in &old {
            let apart = apart_db(&bands, other);
            assert!(
                apart > closest,
                "{new:?} and {amp:?} are {apart:.1} dB apart, the closest old pair {closest:.1} dB"
            );
        }
    }
}

#[test]
fn test_switching_into_flat_and_velvet_has_no_click_at_the_switch() {
    // With the pedals on, the step into Flat reads 5.6 times its own over the 200 ms after the
    // switch: that is the zero-sag stage settling while the drive and compressor push it, 20 ms
    // or more later. A click would be in the first 10 ms, where the output fades out and in
    // (4.5 ms): there the step is held to what any other amp is allowed
    let at = 300 * BLOCK;
    let early = 480;
    let input = power_chords(SAMPLE_RATE, 2.0);
    for to in [Amp::Flat, Amp::Velvet] {
        for from in Amp::ALL {
            if from == to {
                continue;
            }
            let pedals =
                |amp: Amp| AmpSettings { cab_mic: 1.0, cab_res: 1.0, ..everything_on(amp, 0.5) };
            let output = run_change(&pedals(from), &pedals(to), &input, at);
            let own = largest_step(&output[4800..at]).max(largest_step(&output[at + 9600..]));
            let ratio = largest_step(&output[at - 1..at + early]) / own;
            assert!(ratio < 1.2 * 1.4, "{from:?} to {to:?}: {ratio:.2} times its own in 10 ms");
        }
    }
}

/// What Flat and Velvet were tuned with:
///   cargo test -p amp --release flat_and_velvet_report -- --ignored --nocapture
#[test]
#[ignore]
fn flat_and_velvet_report() {
    let riffs = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let clean = at_rms_db(&clean_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let held = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    let warm_held = sine(220.0, HELD_NOTE * 2.0, SAMPLE_RATE, 19_200);
    let hot_held = sine(220.0, HELD_NOTE * 4.0, SAMPLE_RATE, 19_200);
    let amps = [Amp::Clear, Amp::Wood, Amp::Snap, Amp::Flat, Amp::Velvet];

    println!("\nLoudness (LUFS) of riffs and clean playing at the reference level, peak (dBFS), per Gain");
    println!("amp      gain  riffs LUFS   peak   clean LUFS   peak");
    for amp in amps {
        for gain in [0.0, 0.25, 0.5, 0.75, 1.0] {
            print!("{:<8} {:>4.1}", format!("{amp:?}"), gain * 10.0);
            for recording in [&riffs, &clean] {
                let output = run(&with_amp(amp, gain), recording, SAMPLE_RATE);
                print!(
                    "  {:>10.1} {:>6.1}",
                    loudness_lufs(&[&output], SAMPLE_RATE),
                    to_db(peak(&output))
                );
            }
            println!();
        }
    }

    println!("\nTHD of a held note at the reference level, 6 dB and 12 dB over it, and what two held notes");
    println!("make between them at the reference level and 6 dB over, per Gain (dB)");
    println!("amp      gain   THD ref   THD +6  THD +12   blur ref  blur +6");
    for amp in amps {
        for gain in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let settings = whole(amp, gain);
            let thd = |input: &[f32]| {
                thd_db(&run(&settings, input, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0)
            };
            println!(
                "{:<8} {:>4.1} {:>9.1} {:>8.1} {:>8.1} {:>10.1} {:>8.1}",
                format!("{amp:?}"),
                gain * 10.0,
                thd(&held),
                thd(&warm_held),
                thd(&hot_held),
                blur_db(&settings, REFERENCE_DI_DB),
                blur_db(&settings, REFERENCE_DI_DB + 6.0)
            );
        }
    }

    println!("\nThe head alone at Gain 5, dials at 5: response to a quiet sine, dB against 1 kHz");
    print!("{:>7}", "Hz");
    for amp in amps {
        print!("{:>9}", format!("{amp:?}"));
    }
    println!();
    for freq_hz in THIRDS_HZ.iter().copied().chain([10000.0, 12500.0]) {
        print!("{freq_hz:>7}");
        for amp in amps {
            let settings = head(amp, 0.5);
            print!("{:>9.1}", response_db(&settings, freq_hz) - response_db(&settings, 1000.0));
        }
        println!();
    }

    println!("\nThe whole amp (own cabinet) at Gain 5: the same, dB against 1 kHz");
    print!("{:>7}", "Hz");
    for amp in amps {
        print!("{:>9}", format!("{amp:?}"));
    }
    println!();
    for freq_hz in THIRDS_HZ.iter().copied().chain([10000.0, 12500.0]) {
        print!("{freq_hz:>7}");
        for amp in amps {
            let settings = whole(amp, 0.5);
            print!("{:>9.1}", response_db(&settings, freq_hz) - response_db(&settings, 1000.0));
        }
        println!();
    }

    println!("\nBass dial at 0 and 10, head alone, at 80 Hz: dB over the dial's centre");
    for amp in Amp::ALL {
        let at = |bass: f32| response_db(&AmpSettings { bass, ..head(amp, 0.5) }, 80.0);
        println!("{:<8} {:>6.1} {:>6.1}", format!("{amp:?}"), at(0.0) - at(0.5), at(1.0) - at(0.5));
    }

    println!("\nChords at the reference level, Gain 5: octave bands in dB against the whole");
    println!(
        "{:<8}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}",
        "Hz from", 62, 125, 250, 500, 1000, 2000, 4000
    );
    for amp in Amp::ALL {
        print!("{:<8}", format!("{amp:?}"));
        for level in chord_bands(amp) {
            print!("{level:>7.1}");
        }
        println!();
    }

    println!("\nHow far apart: the largest octave band difference and the mean one, dB");
    let (old, closest) = old_amps_and_their_closest_pair();
    let mean_apart = |a: &[f32], b: &[f32]| {
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len() as f32
    };
    let mut closest_mean = f32::MAX;
    for (i, (_, a)) in old.iter().enumerate() {
        for (_, b) in &old[i + 1..] {
            closest_mean = closest_mean.min(mean_apart(a, b));
        }
    }
    println!(
        "The closest two of the twelve older amps: {closest:.1} largest, {closest_mean:.1} mean"
    );
    for new in [Amp::Flat, Amp::Velvet] {
        let bands = chord_bands(new);
        let mut by_distance: Vec<(f32, f32, Amp)> =
            old.iter().map(|(amp, b)| (apart_db(&bands, b), mean_apart(&bands, b), *amp)).collect();
        by_distance.sort_by(|a, b| a.0.total_cmp(&b.0));
        print!("{new:?}: nearest");
        for (largest, mean, amp) in by_distance.iter().take(3) {
            print!("  {amp:?} {largest:.1} largest {mean:.1} mean;");
        }
        println!();
    }
    println!(
        "\nAliasing at Gain 10, 44.1 kHz, dB below the whole: Flat then Velvet, at {:?} Hz",
        ALIAS_TONES_HZ
    );
    for amp in [Amp::Flat, Amp::Velvet] {
        for freq_hz in ALIAS_TONES_HZ {
            println!(
                "{:<7} {:>5} Hz {:>7.1}",
                format!("{amp:?}"),
                freq_hz,
                aliasing_db_at(&with_amp(amp, 1.0), freq_hz, 44100.0)
            );
        }
    }
}
