//! Folk, the small acoustic guitar: what holds it to its body, and the report it was tuned with

use super::acoustic::pair_blur_db;
use super::*;

/// The notes of the neck this is about, as MIDI notes: the open low E to the high E at fret 12
const E2: i32 = 40;
const E5: i32 = 76;

/// Where the body rings (`FOLK_CAB`), and the valley between those two notes, in Hz
const AIR_HZ: f32 = 101.0;
const TOP_HZ: f32 = 190.5;
const VALLEY_HZ: f32 = 140.0;

fn hz(note: i32) -> f32 {
    440.0 * 2f32.powf((note - 69) as f32 / 12.0)
}

fn plain(amp: Amp, gain: f32) -> AmpSettings {
    AmpSettings { gate_on: false, ..with_amp(amp, gain) }
}

/// What the whole amp does to a quiet sine, in dB
fn response_db(amp: Amp, gain: f32, freq_hz: f32) -> f32 {
    let input = sine(freq_hz, 0.005, SAMPLE_RATE, 19_200);
    to_db(rms(&run(&plain(amp, gain), &input, SAMPLE_RATE)[9600..]) / rms(&input[9600..]))
}

/// What is left of a pick 30 to 60 ms after it, against the pick itself, in dB: a click through
/// the whole amp
fn after_a_knock_db(amp: Amp) -> f32 {
    let mut knock = vec![0.0; 9600];
    knock[4800] = 0.01;
    let heard = run(&plain(amp, 0.5), &knock, SAMPLE_RATE);
    // The pick is at its loudest here, whatever the latency of the amp
    let loudest = (0..heard.len()).max_by(|&a, &b| heard[a].abs().total_cmp(&heard[b].abs()));
    let at = loudest.unwrap();
    let ms = |ms: f32| at + (ms * 0.001 * SAMPLE_RATE) as usize;
    to_db(rms(&heard[ms(30.0)..ms(60.0)]) / rms(&heard[at..ms(30.0)]))
}

#[test]
fn test_folk_has_the_body_of_a_small_guitar() {
    // At every Gain the amp is clean at: its two notes stand up out of the valley between them,
    // the middle under 1 kHz is taken out, and the strings' top is over it
    for gain in [0.0, 0.25, 0.5, 0.75] {
        let level = |freq_hz: f32| response_db(Amp::Folk, gain, freq_hz);
        let valley = level(VALLEY_HZ);
        let (air, top) = (level(AIR_HZ) - valley, level(TOP_HZ) - valley);
        assert!(air > 1.5, "Gain {gain}: the air is {air:.1} dB over the valley");
        assert!(top > 5.0, "Gain {gain}: the top is {top:.1} dB over the valley");
        let middle = level(600.0) - valley;
        assert!(middle < -3.0, "Gain {gain}: 600 Hz is {middle:.1} dB over the valley");
        for freq_hz in [1600.0, 2500.0, 4000.0, 6000.0] {
            let over = level(freq_hz) - level(600.0);
            assert!(over > 8.0, "Gain {gain}: {freq_hz} Hz is {over:.1} dB over 600 Hz");
        }
    }
}

#[test]
fn test_folk_rings_on_after_the_pick_as_no_other_clean_amp_does() {
    let folk = after_a_knock_db(Amp::Folk);
    for amp in [Amp::Clear, Amp::Wood, Amp::Snap, Amp::Flat, Amp::Velvet] {
        let other = after_a_knock_db(amp);
        assert!(folk > other + 20.0, "Folk {folk:.1} dB, {amp:?} {other:.1} dB");
    }
}

#[test]
fn test_the_body_lifts_its_own_notes_and_none_of_them_howls() {
    // The level of each note of the neck's fundamental against its neighbours an octave round it:
    // those at the body's two notes stand out, as they do on the guitar it is, and the loudest
    // is never further over the next semitone than this
    let levels: Vec<f32> =
        on_all_cores(E2..=E5, |note| response_db(Amp::Folk, 0.5, hz(note))).into_iter().collect();
    for (step, pair) in levels.windows(2).enumerate() {
        let apart = (pair[1] - pair[0]).abs();
        assert!(apart < 3.0, "MIDI notes {} and the next: {apart:.1} dB", E2 + step as i32);
    }
}

#[test]
fn test_folk_keeps_a_chord_clear() {
    // As `test_wood_keeps_a_chord_clear`, and 6 dB over the reference level, where Wood's power
    // stage rounds off, Folk blurs two notes less than Wood does
    for gain in [0.0, 0.25, 0.5, 0.75] {
        for interval in [3, 4, 5, 7] {
            let pair = [hz(55), hz(55 + interval)];
            let blur = |amp: Amp, level_db: f32| pair_blur_db(&plain(amp, gain), pair, level_db);
            let ours = blur(Amp::Folk, REFERENCE_DI_DB);
            assert!(ours < -60.0, "Gain {gain}, {interval} semitones: {ours:.1} dB");
            let hard = REFERENCE_DI_DB + 6.0;
            let (ours, woods) = (blur(Amp::Folk, hard), blur(Amp::Wood, hard));
            assert!(
                ours < woods - 3.0,
                "Gain {gain}, {interval} semitones, 6 dB up: Folk {ours:.1} dB, Wood {woods:.1} dB"
            );
        }
    }
}

/// What Folk was tuned with, beside Wood:
///   cargo test -p amp --release folk_report -- --ignored --nocapture
#[test]
#[ignore]
fn folk_report() {
    let amps = [Amp::Wood, Amp::Folk];
    println!("\nLevel of each note's fundamental at Gain 5, dB over that of the valley at 140 Hz");
    println!("note   Hz      Wood   Folk");
    for note in E2..=E5 {
        print!("{note:>4} {:>6.1}", hz(note));
        for amp in amps {
            let over = response_db(amp, 0.5, hz(note)) - response_db(amp, 0.5, VALLEY_HZ);
            print!("{over:>7.1}");
        }
        println!();
    }
    println!("\nResponse at Gain 5, dB over 1 kHz");
    for freq_hz in [
        60.0, 80.0, 101.0, 140.0, 190.5, 250.0, 320.0, 400.0, 500.0, 600.0, 800.0, 1080.0, 1600.0,
        2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10000.0, 12500.0, 16000.0,
    ] {
        print!("{freq_hz:>7.0} Hz");
        for amp in amps {
            let over = response_db(amp, 0.5, freq_hz) - response_db(amp, 0.5, 1000.0);
            print!("{over:>7.1}");
        }
        println!();
    }
    println!("\nLeft of a pick 30 to 60 ms after it, dB");
    for amp in Amp::ALL {
        println!("{:<8}{:>7.1}", format!("{amp:?}"), after_a_knock_db(amp));
    }
    println!("\nBetween two notes from G3 at a level in dBFS RMS, dB below the whole");
    for gain in [0.0, 0.25, 0.5, 0.75, 1.0] {
        for interval in [3, 4, 5, 7] {
            print!("Gain {:>4.1}, {interval} semitones", gain * 10.0);
            for level_db in [REFERENCE_DI_DB, REFERENCE_DI_DB + 6.0] {
                for amp in amps {
                    let pair = [hz(55), hz(55 + interval)];
                    print!("{:>9.1}", pair_blur_db(&plain(amp, gain), pair, level_db));
                }
            }
            println!();
        }
    }
}
