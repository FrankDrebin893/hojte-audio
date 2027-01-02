//! The Distortion and the Buzzsaw in front of the amps and behind the cabinet, beside the Drive
//! and the Fuzz: what the report shows, and the tests that hold it

use super::drive_reach::{riff, Heard};
use super::*;
use crate::drive::DriveVoicing;

/// What stands in front of the amp, or behind its cabinet
#[derive(Clone, Copy, Debug, PartialEq)]
enum Played {
    Nothing,
    Drive { drive: f32, voicing: DriveVoicing },
    Fuzz { fuzz: f32 },
    Distortion(DistortionSettings),
    Buzzsaw(BuzzsawSettings),
}

/// The Distortion at `dist`, its other dials as it comes
fn distortion(dist: f32) -> DistortionSettings {
    DistortionSettings { on: true, dist, ..Default::default() }
}

/// The Buzzsaw at `dist`, its other dials as it comes
fn buzzsaw(dist: f32) -> BuzzsawSettings {
    BuzzsawSettings { on: true, dist, ..Default::default() }
}

fn settings(played: Played, zone: Zone, amp: Amp, gain: f32) -> AmpSettings {
    let (kind, block) = match played {
        Played::Nothing => (EffectKind::Drive, BlockSettings::None),
        Played::Drive { drive, voicing } => (
            EffectKind::Drive,
            BlockSettings::Drive(DriveSettings { on: true, drive, tone: 0.5, level: 0.5, voicing }),
        ),
        Played::Fuzz { fuzz } => (
            EffectKind::Fuzz,
            BlockSettings::Fuzz(FuzzSettings { on: true, fuzz, tone: 0.5, ..Default::default() }),
        ),
        Played::Distortion(s) => (EffectKind::Distortion, BlockSettings::Distortion(s)),
        Played::Buzzsaw(s) => (EffectKind::Buzzsaw, BlockSettings::Buzzsaw(s)),
    };
    let layout = match played {
        Played::Nothing => Layout::of(&Chain::from_ids(["amps=1", "amp"])),
        _ => line_of(kind, zone, false),
    };
    AmpSettings {
        out_level: 0.5,
        gate_on: false,
        ..AmpSettings { amp, gain, ..on_the_spare_slot(layout, block) }
    }
}

fn hear(settings: &AmpSettings, riff: &[f32]) -> Heard {
    let note = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    let output = run(settings, riff, SAMPLE_RATE);
    let held = run(settings, &note, SAMPLE_RATE);
    let whole = to_db(rms(&output));
    Heard {
        loudness: loudness_lufs(&[&output], SAMPLE_RATE),
        bands_db: band_levels_db(&output, SAMPLE_RATE).iter().map(|b| b + whole).collect(),
        crest_db: to_db(peak(&output) / rms(&output)),
        thd_db: thd_db(&held[9600..], SAMPLE_RATE, 220.0),
    }
}

/// How far apart two sounds are: the root mean square of the octave bands' differences in dB,
/// with the difference in loudness taken out
fn apart_db(a: &Heard, b: &Heard) -> f32 {
    let level = a.loudness - b.loudness;
    let square: f32 =
        a.bands_db.iter().zip(&b.bands_db).map(|(a, b)| (a - b - level).powi(2)).sum();
    (square / a.bands_db.len() as f32).sqrt()
}

/// Flat out in front of every amp, at Gain 3 and 10 and at the lowest rate, where it is worst: what
/// folds back is under -70 dB or no more than what the Drive flat out folds back there, which is
/// more with Flat, Velvet, Wood and Folk at Gain 10 and with Glow and Solid at Gain 3
#[test]
fn test_aliasing_stays_low_with_them_flat_out_in_front_of_every_amp() {
    let distortion = DistortionSettings { tone: 1.0, level: 1.0, ..distortion(1.0) };
    let buzzsaw = BuzzsawSettings { high: 1.0, level: 1.0, ..buzzsaw(1.0) };
    let mut places = Vec::new();
    for amp in Amp::ALL {
        for (gain, freq_hz) in [(0.3, 1245.0), (0.3, 4186.0), (1.0, 1245.0), (1.0, 4186.0)] {
            places.push((amp, gain, freq_hz));
        }
    }
    let heard = on_all_cores(places, |(amp, gain, freq_hz)| {
        let flat_out = |settings: AmpSettings| aliasing_db_at(&settings, freq_hz, 44_100.0);
        let drive = AmpSettings { gain, ..with_drive(amp, 1.0, 1.0, 1.0, 1.0) };
        let of = |played| flat_out(settings(played, Zone::Front, amp, gain));
        let both = [of(Played::Distortion(distortion)), of(Played::Buzzsaw(buzzsaw))];
        ((amp, gain, freq_hz), flat_out(drive), both)
    });
    for (place, drive, both) in heard {
        assert!(both.iter().all(|&it| it < drive.max(-70.0)), "{place:?}: {both:.1?} dB");
    }
}

/// Through a clean amp each of the two is a sound of its own: with its dials as it comes, the
/// octave bands are 2 dB or more (RMS, levelled) from the heaviest Drive and the heaviest Fuzz,
/// and the Buzzsaw with Low and High up as far from the Distortion
#[test]
fn test_each_is_a_sound_of_its_own_through_a_clean_amp() {
    let recording = riff(6);
    let high = BuzzsawSettings { low: 0.8, high: 0.8, ..buzzsaw(0.5) };
    let played = vec![
        Played::Distortion(distortion(0.5)),
        Played::Buzzsaw(buzzsaw(0.5)),
        Played::Buzzsaw(high),
        Played::Drive { drive: 1.0, voicing: DriveVoicing::Soft },
        Played::Drive { drive: 1.0, voicing: DriveVoicing::Hard },
        Played::Fuzz { fuzz: 1.0 },
    ];
    let heard = on_all_cores(played.clone(), |played| {
        hear(&settings(played, Zone::Front, Amp::Clear, 0.3), &recording)
    });
    let pairs = [(0, 3), (0, 4), (0, 5), (1, 3), (1, 4), (1, 5), (2, 0)];
    for (one, other) in pairs {
        let apart = apart_db(&heard[one], &heard[other]);
        assert!(apart > 2.0, "{:?} and {:?}: {apart:.1} dB apart", played[one], played[other]);
    }
}

/// On in front of the amp they push it, like the Drive there; switched off or behind the cabinet
/// they do not
#[test]
fn test_they_push_the_amp_from_in_front_of_it_only() {
    let input = power_chords(SAMPLE_RATE, 0.1);
    let (d, b) = (distortion(0.5), buzzsaw(0.5));
    let on = [Played::Distortion(d), Played::Buzzsaw(b)];
    let off = [
        Played::Distortion(DistortionSettings { on: false, ..d }),
        Played::Buzzsaw(BuzzsawSettings { on: false, ..b }),
    ];
    let in_front = on.map(|played| (played, Zone::Front, true));
    let off = off.map(|played| (played, Zone::Front, false));
    let behind = on.map(|played| (played, Zone::Back, false));
    for (played, zone, driven) in in_front.into_iter().chain(off).chain(behind) {
        let mut chain = new_chain(SAMPLE_RATE);
        let settings = settings(played, zone, Amp::Clear, 0.3);
        run_stereo_blocks(&mut chain, &settings, &input, BLOCK);
        assert_eq!(chain.preamp.is_driven(), driven, "{played:?}, {zone:?}");
    }
}

/// Both pedals at Dist 0, 5 and 10 and at the ends of their other dials, beside the Drive and
/// the Fuzz, in front of a clean, a crunchy and a high gain amp and behind the clean one's
/// cabinet:
///   cargo test -p amp --profile optimised distortions_report -- --ignored --nocapture
#[test]
#[ignore]
fn distortions_report() {
    let recording = riff(6);
    let d = distortion(0.5);
    let b = buzzsaw(0.5);
    let rows: Vec<(&str, Played)> = vec![
        ("nothing", Played::Nothing),
        ("Drive 5 Soft", Played::Drive { drive: 0.5, voicing: DriveVoicing::Soft }),
        ("Drive 10 Soft", Played::Drive { drive: 1.0, voicing: DriveVoicing::Soft }),
        ("Drive 10 Hard", Played::Drive { drive: 1.0, voicing: DriveVoicing::Hard }),
        ("Fuzz 5", Played::Fuzz { fuzz: 0.5 }),
        ("Fuzz 10", Played::Fuzz { fuzz: 1.0 }),
        ("Distortion 0", Played::Distortion(distortion(0.0))),
        ("Distortion 5", Played::Distortion(d)),
        ("Distortion 10", Played::Distortion(distortion(1.0))),
        ("Distortion Tone 0", Played::Distortion(DistortionSettings { tone: 0.0, ..d })),
        ("Distortion Tone 10", Played::Distortion(DistortionSettings { tone: 1.0, ..d })),
        ("Distortion Tight 10", Played::Distortion(DistortionSettings { tight: 1.0, ..d })),
        ("Distortion Level 10", Played::Distortion(DistortionSettings { level: 1.0, ..d })),
        ("Buzzsaw 0", Played::Buzzsaw(buzzsaw(0.0))),
        ("Buzzsaw 5", Played::Buzzsaw(b)),
        ("Buzzsaw 10", Played::Buzzsaw(buzzsaw(1.0))),
        ("Buzzsaw Low 0", Played::Buzzsaw(BuzzsawSettings { low: 0.0, ..b })),
        ("Buzzsaw Low 10", Played::Buzzsaw(BuzzsawSettings { low: 1.0, ..b })),
        ("Buzzsaw High 0", Played::Buzzsaw(BuzzsawSettings { high: 0.0, ..b })),
        ("Buzzsaw High 10", Played::Buzzsaw(BuzzsawSettings { high: 1.0, ..b })),
        (
            "Buzzsaw all 10",
            Played::Buzzsaw(BuzzsawSettings { dist: 1.0, low: 1.0, high: 1.0, ..b }),
        ),
        ("Buzzsaw Tight 10", Played::Buzzsaw(BuzzsawSettings { tight: 1.0, ..b })),
        ("Buzzsaw Level 10", Played::Buzzsaw(BuzzsawSettings { level: 1.0, ..b })),
    ];
    let places = [
        (Amp::Clear, 0.3f32, Zone::Front),
        (Amp::Roar, 0.5, Zone::Front),
        (Amp::Thunder, 0.7, Zone::Front),
        (Amp::Clear, 0.3, Zone::Back),
    ];
    let jobs: Vec<_> =
        places.iter().flat_map(|&place| rows.iter().map(move |&row| (place, row))).collect();
    let heard = on_all_cores(jobs, |((amp, gain, zone), (_, played))| {
        hear(&settings(played, zone, amp, gain), &recording)
    });
    println!("lu: loudness against no pedal; thd: a held 220 Hz; octave bands 62 Hz to 8 kHz against no pedal, level out; apart: from Drive 10 Hard / Fuzz 10");
    for (place, heard) in places.iter().zip(heard.chunks(rows.len())) {
        println!("\n{} at Gain {:.0}, {:?}", place.0.model().name, place.1 * 10.0, place.2);
        let (off, drive, fuzz) = (&heard[0], &heard[3], &heard[5]);
        for ((name, _), h) in rows.iter().zip(heard) {
            let lu = h.loudness - off.loudness;
            let bands: Vec<String> = h
                .bands_db
                .iter()
                .zip(&off.bands_db)
                .map(|(a, b)| format!("{:6.1}", a - b - lu))
                .collect();
            println!(
                "{name:<20}{lu:>6.1} lu  crest {:>5.1}  thd {:>6.1} |{} | {:>5.1} {:>5.1}",
                h.crest_db,
                h.thd_db,
                bands.join(""),
                apart_db(h, drive),
                apart_db(h, fuzz)
            );
        }
    }
}

/// Writes both pedals in front of a clean, a crunchy and a high gain amp, beside no pedal, the
/// Drive and the Fuzz, as WAV files in `target/renders` (`amp_dist_*.wav`), each at the loudness
/// of the same amp without a pedal: to hear them side by side. `AMP_INPUT_WAV=<recording>` plays
/// a recording through them
///   cargo test -p amp --profile optimised render_distortions -- --ignored
#[test]
#[ignore]
fn render_distortions() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => (guitar_di(SAMPLE_RATE), SAMPLE_RATE as u32),
    };
    let rate = sample_rate as f32;
    let drive = |drive| Played::Drive { drive, voicing: DriveVoicing::Hard };
    let rows = [
        ("none", Played::Nothing),
        ("drive_10_hard", drive(1.0)),
        ("fuzz_10", Played::Fuzz { fuzz: 1.0 }),
        ("distortion_2", Played::Distortion(distortion(0.2))),
        ("distortion_5", Played::Distortion(distortion(0.5))),
        ("distortion_10", Played::Distortion(distortion(1.0))),
        ("buzzsaw_5", Played::Buzzsaw(buzzsaw(0.5))),
        (
            "buzzsaw_10_all",
            Played::Buzzsaw(BuzzsawSettings { dist: 1.0, low: 1.0, high: 1.0, ..buzzsaw(1.0) }),
        ),
    ];
    let jobs: Vec<_> = [(Amp::Clear, 0.3f32), (Amp::Roar, 0.5), (Amp::Thunder, 0.7)]
        .iter()
        .flat_map(|&place| rows.iter().map(move |&row| (place, row)))
        .collect();
    let played = on_all_cores(jobs.clone(), |((amp, gain), (_, played))| {
        run(&settings(played, Zone::Front, amp, gain), &input, rate)
    });
    for (jobs, played) in jobs.chunks(rows.len()).zip(played.chunks(rows.len())) {
        let off = loudness_lufs(&[&played[0]], rate);
        for (((amp, _), (name, _)), output) in jobs.iter().zip(played) {
            let gain = 10f32.powf((off - loudness_lufs(&[output], rate)) / 20.0);
            let output: Vec<f32> = output.iter().map(|x| x * gain).collect();
            let name = format!("amp_dist_{amp:?}_{name}.wav").to_lowercase();
            write_wav(&dir.join(name), &[&output, &output], sample_rate);
        }
    }
}
