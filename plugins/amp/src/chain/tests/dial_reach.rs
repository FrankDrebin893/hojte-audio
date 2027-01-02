//! How far the Presence, Gain, Bass and Treble dials reach (#613): a 2 to 8 sweep on every
//! amp with its own cabinet, and the report that shows it before and after

use super::*;

/// The four dials this file is about
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Dial {
    Presence,
    Gain,
    Bass,
    Treble,
}

impl Dial {
    pub(super) const ALL: [Dial; 4] = [Dial::Presence, Dial::Gain, Dial::Bass, Dial::Treble];

    /// The octave bands (of `BAND_EDGES_HZ`) the dial is about: its own, where it is meant to be heard
    pub(super) fn own_bands(self) -> std::ops::Range<usize> {
        match self {
            Dial::Presence => 5..7,
            Dial::Gain => 0..7,
            Dial::Bass => 0..3,
            Dial::Treble => 4..7,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Dial::Presence => "Presence",
            Dial::Gain => "Gain",
            Dial::Bass => "Bass",
            Dial::Treble => "Treble",
        }
    }
}

/// The whole amp with its own cabinet, every dial at 5 but the one that is named
pub(super) fn with_dial(amp: Amp, dial: Dial, value: f32) -> AmpSettings {
    let mut settings = AmpSettings { gate_on: false, ..with_amp(amp, 0.5) };
    match dial {
        Dial::Presence => settings.presence = value,
        Dial::Gain => settings.gain = value,
        Dial::Bass => settings.bass = value,
        Dial::Treble => settings.treble = value,
    }
    settings
}

/// What a sweep of one dial from 2 to 8 does to a riff (`guitar_di` at the reference level)
pub(super) struct Sweep {
    /// Change in loudness, in dB (what `loudness_lufs` hears)
    pub level_db: f32,
    /// The largest change of any octave band, with the change of the whole level taken out
    pub tone_db: f32,
    /// The largest change of the dial's own bands, with the level taken out (signed)
    pub own_db: f32,
    /// The centre of that band in Hz
    pub tone_band_hz: f32,
    /// Crest (peak over RMS) of the riff at 2 and at 8, in dB
    pub crest_db: [f32; 2],
    /// Distortion of a held 220 Hz note at the reference level at 2 and at 8, in dB
    pub thd_db: [f32; 2],
}

pub(super) fn sweep(amp: Amp, dial: Dial, recording: &[f32]) -> Sweep {
    let note = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    let heard = |value: f32| {
        let settings = with_dial(amp, dial, value);
        let output = run(&settings, recording, SAMPLE_RATE);
        let held = run(&settings, &note, SAMPLE_RATE);
        (
            loudness_lufs(&[&output], SAMPLE_RATE),
            band_levels_db(&output, SAMPLE_RATE),
            to_db(peak(&output) / rms(&output)),
            thd_db(&held[9600..], SAMPLE_RATE, 220.0),
        )
    };
    let (low, high) = (heard(0.2), heard(0.8));
    let (mut tone_db, mut band) = (0.0f32, 0);
    for (index, (a, b)) in low.1.iter().zip(&high.1).enumerate() {
        if (b - a).abs() > tone_db.abs() {
            (tone_db, band) = (b - a, index);
        }
    }
    let edges = BAND_EDGES_HZ;
    let mut own_db = 0.0f32;
    for index in dial.own_bands() {
        let change = high.1[index] - low.1[index];
        if change.abs() > own_db.abs() {
            own_db = change;
        }
    }
    Sweep {
        own_db,
        level_db: high.0 - low.0,
        tone_db,
        tone_band_hz: (edges[band] * edges[band + 1]).sqrt(),
        crest_db: [low.2, high.2],
        thd_db: [low.3, high.3],
    }
}

/// The 2 to 8 sweep of Presence, Gain, Bass and Treble on every amp, with its own cabinet,
/// one riff at the reference level, the other dials at 5:
///   cargo test -p amp --release dial_reach_report -- --ignored --nocapture
#[test]
#[ignore]
fn dial_reach_report() {
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    println!(
        "\nDial at 2 against 8, the other dials at 5, own cabinet, `guitar_di` at {REFERENCE_DI_DB} dBFS RMS.\n\
         level = change of loudness (LU); tone = the largest change of any octave band with\n\
         the level taken out (dB, and the band's centre); own = the same over the bands the dial is about; crest and THD (held 220 Hz) at 2 / 8"
    );
    for dial in Dial::ALL {
        println!("\n{}", dial.name());
        println!(
            "{:<8}{:>8}{:>10}{:>8}{:>8}{:>16}{:>18}",
            "amp", "level", "tone", "at Hz", "own", "crest 2 / 8", "THD 2 / 8"
        );
        for amp in Amp::ALL {
            let s = sweep(amp, dial, &recording);
            println!(
                "{:<8}{:>8.1}{:>10.1}{:>8.0}{:>8.1}{:>9.1} /{:>5.1}{:>11.1} /{:>6.1}",
                amp.model().name,
                s.level_db,
                s.tone_db,
                s.tone_band_hz,
                s.own_db,
                s.crest_db[0],
                s.crest_db[1],
                s.thd_db[0],
                s.thd_db[1]
            );
        }
    }
}

/// Distortion of a held 220 Hz note at the reference level along the Gain dial, every amp with its
/// own cabinet, and the change of the riff's loudness against Gain 5 (`level`), to see where each amp
/// starts to bend and that the loudness holds:
///   cargo test -p amp --release gain_reach_report -- --ignored --nocapture
#[test]
#[ignore]
fn gain_reach_report() {
    const DIALS: [f32; 9] = [0.0, 0.2, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let note = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    print!("\nTHD of a held 220 Hz note (dB) at Gain");
    for dial in DIALS {
        print!("{:>7.0}", dial * 10.0);
    }
    print!("\n{:<8}", "");
    for _ in DIALS {
        print!("{:>7}", "");
    }
    println!();
    let mut levels = Vec::new();
    for amp in Amp::ALL {
        print!("{:<8}", amp.model().name);
        let mut row = Vec::new();
        let mut centre = 0.0;
        for dial in DIALS {
            let settings = with_dial(amp, Dial::Gain, dial);
            let held = run(&settings, &note, SAMPLE_RATE);
            print!("{:>7.1}", thd_db(&held[9600..], SAMPLE_RATE, 220.0));
            let loudness = loudness_lufs(&[&run(&settings, &recording, SAMPLE_RATE)], SAMPLE_RATE);
            if dial == 0.5 {
                centre = loudness;
            }
            row.push(loudness);
        }
        println!();
        levels.push((amp, row.iter().map(|l| l - centre).collect::<Vec<f32>>()));
    }
    print!("\nLoudness of the riff (LU) against Gain 5, at Gain");
    for dial in DIALS {
        print!("{:>7.0}", dial * 10.0);
    }
    println!();
    for (amp, row) in levels {
        print!("{:<8}", amp.model().name);
        for level in row {
            print!("{:>7.1}", level);
        }
        println!();
    }
}

/// A shorter riff than the report's, for the tests: the first six seconds of `guitar_di`
fn short_riff() -> Vec<f32> {
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    recording[..6 * SAMPLE_RATE as usize].to_vec()
}

#[test]
fn test_a_sweep_of_presence_moves_the_tone_on_every_amp() {
    let riff = short_riff();
    for amp in Amp::ALL {
        let s = sweep(amp, Dial::Presence, &riff);
        // The largest octave band, as the issue measures it
        assert!(
            s.tone_db.abs() >= 3.0,
            "{amp:?}: Presence 2 to 8 moves the tone {:.1} dB",
            s.tone_db
        );
        // And the top end itself (2 to 8 kHz), which Solid's stage squeezes: it is named
        let floor = if amp == Amp::Solid { 1.5 } else { 3.0 };
        assert!(s.own_db >= floor, "{amp:?}: Presence 2 to 8 moves 2 to 8 kHz {:.1} dB", s.own_db);
    }
}

#[test]
fn test_a_sweep_of_bass_and_treble_reaches_five_db_on_every_amp() {
    let riff = short_riff();
    for dial in [Dial::Bass, Dial::Treble] {
        for amp in Amp::ALL {
            let s = sweep(amp, dial, &riff);
            // Solid clips in its power stage and keeps less of it: it is named, and its
            // floor is lower
            let floor = if amp == Amp::Solid { 3.0 } else { 4.5 };
            assert!(
                s.own_db >= floor,
                "{amp:?}: {} 2 to 8 moves its band {:.1} dB",
                dial.name(),
                s.own_db
            );
        }
    }
}

#[test]
fn test_the_middle_of_the_dials_sounds_as_it_did() {
    // Bass and Treble from 2.5 to 7.5 are the plain law, and 5 is the shelf as it was; Presence 5
    // is `presence_hz` and half of `presence_db` to the bit. (The sound of the whole amp at the
    // dials' centres is held to the bit by `fingerprint_report`, saved before and after: see the pull request)
    for amp in Amp::ALL {
        let model = amp.model();
        let (corner_hz, gain_db) = crate::amp::poweramp::presence_shelf(&model.power, 0.5);
        assert_eq!(corner_hz.to_bits(), model.power.presence_hz.to_bits(), "{amp:?}");
        assert_eq!(gain_db.to_bits(), (model.power.presence_db * 0.5).to_bits(), "{amp:?}");
        for dial in [0.25f32, 0.3, 0.5, 0.7, 0.75] {
            let plain = dial * 2.0 - 1.0;
            for reach in [model.tone.bass_reach, model.tone.treble_reach] {
                assert_eq!(
                    crate::amp::tonestack::lifted(plain, reach).to_bits(),
                    plain.to_bits(),
                    "{amp:?} at {dial}"
                );
            }
        }
    }
}

#[test]
fn test_a_sweep_of_gain_changes_the_clipping_on_every_amp_that_clips() {
    let riff = short_riff();
    // Clear and Snap are the amps that stay clean up the whole dial, by design: they are named
    for amp in Amp::ALL.into_iter().filter(|amp| !matches!(amp, Amp::Clear | Amp::Snap)) {
        let s = sweep(amp, Dial::Gain, &riff);
        assert!(
            s.thd_db[1] >= s.thd_db[0] + 4.0,
            "{amp:?}: THD of a held note {:.1} dB at Gain 2, {:.1} dB at Gain 8",
            s.thd_db[0],
            s.thd_db[1]
        );
    }
    // The amps that did not bend at all before now do at 8, audibly, and not before 7.5 (Gain 7 is still clean)
    let note = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    for amp in [Amp::Flat, Amp::Velvet, Amp::Wood, Amp::Folk] {
        let held = run(&with_dial(amp, Dial::Gain, 0.7), &note, SAMPLE_RATE);
        let thd = thd_db(&held[9600..], SAMPLE_RATE, 220.0);
        assert!(thd < -100.0, "{amp:?}: THD at Gain 7 is {thd:.1} dB");
    }
    for amp in [Amp::Flat, Amp::Velvet, Amp::Wood, Amp::Folk, Amp::Glow, Amp::Solid] {
        let s = sweep(amp, Dial::Gain, &riff);
        assert!(s.thd_db[1] > -50.0, "{amp:?}: THD at Gain 8 is {:.1} dB", s.thd_db[1]);
        assert!(s.thd_db[1] - s.thd_db[0] >= 15.0, "{amp:?}: {:?}", s.thd_db);
        // And what is heard stays as loud: the riff at 8 is within 3 LU of the riff at 2
        assert!(
            s.level_db.abs() <= 3.0,
            "{amp:?}: Gain 2 to 8 moves the level {:.1} LU",
            s.level_db
        );
    }
}

#[test]
fn test_gain_at_5_and_under_is_the_dial_without_the_lift() {
    // `gain_lift_db` brings in nothing up to 5, so the dial there is as the model's points
    // say, to the bit (the sound of the whole amp is held by `fingerprint_report`, saved before and after)
    for dial in [0.0f32, 0.1, 0.25, 0.4, 0.5] {
        assert_eq!(crate::amp::preamp::gain_lift_share(dial), 0.0, "at {dial}");
    }
    assert_eq!(crate::amp::preamp::gain_lift_share(0.9), 1.0);
    assert_eq!(crate::amp::preamp::gain_lift_share(1.0), 1.0);
    let mut last = 0.0;
    for step in 0..=100 {
        let share = crate::amp::preamp::gain_lift_share(step as f32 / 100.0);
        assert!(share >= last, "falls at {step}");
        last = share;
    }
    // Only the amps with a lift have one, and the ones that were clean up the whole dial
    // before are the ones that carry it
    for amp in Amp::ALL {
        let lifted = amp.model().gain_lift_db > 0.0;
        let clean = matches!(amp, Amp::Flat | Amp::Velvet | Amp::Wood | Amp::Folk);
        assert_eq!(lifted, clean, "{amp:?}");
    }
}
