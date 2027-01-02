//! The Freeze in front of the amps and behind the cabinet: what the report shows, and the tests
//! that hold it

use super::*;
use crate::test_util::{strum, tight_levels_db};
use suite_common::measure::click_db;

const A_MINOR: [f32; 5] = [110.0, 164.81, 220.0, 261.63, 329.63];

/// The chord there at once and standing still
const PLAIN: FreezeSettings =
    FreezeSettings { on: true, fade: 0.0, tone: 0.5, motion: 0.0, level: 0.5 };

/// Plays `input` through an amp with a Freeze on `zone`, which is on while `is_on` says so of the
/// time in seconds
fn play(
    (amp, gain): (Amp, f32),
    zone: Zone,
    dials: FreezeSettings,
    input: &[f32],
    sample_rate: f32,
    is_on: impl Fn(f32) -> bool,
) -> (Vec<f32>, Vec<f32>) {
    let mut chain = new_chain(sample_rate);
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (index, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
        let on = is_on((index * BLOCK) as f32 / sample_rate);
        let layout = line_of(EffectKind::Freeze, zone, false);
        let block = BlockSettings::Freeze(FreezeSettings { on, ..dials });
        let base = on_the_spare_slot(layout, block);
        let settings = AmpSettings { amp, gain, out_level: 0.5, gate_on: false, ..base };
        chain.process(&settings, l, Some(r));
    }
    (left, right)
}

/// How a chord is held: see `freeze_report`
struct Held {
    colour_db: f32,
    even_db: f32,
    loud_db: f32,
    click_db: f32,
}

/// Plays one chord out of a recording, steps on the pedal `later` seconds after it is struck and
/// stops the strings 40 ms after that
fn hold(amp: (Amp, f32), zone: Zone, chord: &[f32], later: f32, sample_rate: f32) -> Held {
    let at = |seconds: f32| (seconds * sample_rate) as usize;
    let mut guitar = vec![0.0; at(6.0)];
    let end = at(later + 0.06).min(chord.len());
    for (index, (into, sample)) in guitar[at(0.1)..].iter_mut().zip(&chord[..end]).enumerate() {
        *into = sample * ((end - index) as f32 / at(0.02) as f32).min(1.0);
    }
    let pressed = 0.1 + later;
    let (with, _) = play(amp, zone, PLAIN, &guitar, sample_rate, |now| now >= pressed);
    let (without, _) = play(amp, zone, PLAIN, &guitar, sample_rate, |_| false);
    let rang = &without[at(pressed - 0.22)..at(pressed + 0.03)];
    let holds = &with[at(2.0)..];
    let (before, after) = (tight_levels_db(rang, sample_rate), tight_levels_db(holds, sample_rate));
    let loudest = before.iter().fold(f32::MIN, |a, &b| a.max(b));
    let apart: Vec<f32> = before
        .iter()
        .zip(&after)
        .filter(|(before, _)| **before > loudest - 40.0)
        .map(|(before, after)| after - before)
        .collect();
    let mean = apart.iter().sum::<f32>() / apart.len() as f32;
    let square = apart.iter().map(|apart| (apart - mean).powi(2)).sum::<f32>();
    let levels: Vec<f32> = holds.chunks(at(0.25)).map(|part| to_db(rms(part))).collect();
    let added = difference(&with, &without);
    Held {
        colour_db: (square / apart.len() as f32).sqrt(),
        even_db: levels.iter().fold(f32::MIN, |a, &b| a.max(b))
            - levels.iter().fold(f32::MAX, |a, &b| a.min(b)),
        loud_db: to_db(rms(holds) / rms(&without[at(0.1)..at(pressed)])),
        click_db: click_db(&added[at(pressed - 0.1)..at(pressed + 0.6)], sample_rate)
            - click_db(holds, sample_rate),
    }
}

fn strummed() -> Vec<f32> {
    let mut chord = vec![0.0; 48_000];
    strum(&mut chord, SAMPLE_RATE, 0.0, &A_MINOR);
    chord
}

/// Through a clean, a singing and two high gain amps, in front of them and behind their cabinets, a
/// chord is held as it rang: its colour within 2.5 dB (5 in front of the clean one, whose dark top
/// the first moments of a chord still change), as even as an organ, without a click as it comes,
/// and 6 dB or less under what was played
#[test]
fn test_a_chord_is_held_as_it_rang_through_every_kind_of_amp() {
    let chord = strummed();
    let mut jobs = Vec::new();
    for zone in [Zone::Front, Zone::Back] {
        for amp in [(Amp::Clear, 0.3), (Amp::Bloom, 0.5), (Amp::Roar, 0.5), (Amp::Thunder, 0.7)] {
            jobs.push((zone, amp));
        }
    }
    let held = on_all_cores(jobs.clone(), |(zone, amp)| hold(amp, zone, &chord, 0.27, SAMPLE_RATE));
    for ((zone, (amp, _)), held) in jobs.into_iter().zip(held) {
        let Held { colour_db, even_db, loud_db, click_db } = held;
        let name = format!("{amp:?} {zone:?}: {colour_db} {even_db} {loud_db} {click_db}");
        let most = if (amp, zone) == (Amp::Clear, Zone::Front) { 5.0 } else { 2.5 };
        assert!(colour_db < most && even_db < 1.5 && click_db < 3.0, "{name}");
        assert!((-8.0..2.0).contains(&loud_db), "{name}");
    }
}

/// The gate in front of everything shuts when the strings are stopped, and the chord goes on,
/// wherever the pedal stands
#[test]
fn test_the_gate_does_not_cut_off_what_is_held() {
    let mut guitar = vec![0.0; 4 * 48_000];
    strum(&mut guitar[..72_000], SAMPLE_RATE, 0.1, &A_MINOR);
    for zone in [Zone::Front, Zone::Back] {
        let layout = line_of(EffectKind::Freeze, zone, false);
        let block = BlockSettings::Freeze(PLAIN);
        let settings = AmpSettings {
            gate_on: true,
            gate_thresh_db: -45.0,
            ..on_the_spare_slot(layout, block)
        };
        let (left, _) = run_stereo(&settings, &guitar, SAMPLE_RATE);
        let (early, late) = (rms(&left[84_000..96_000]), rms(&left[180_000..]));
        assert!(early > 0.001 && to_db(late / early).abs() < 1.0, "{zone:?}: {early} {late}");
    }
}

/// Behind a pitch shifter, which holds the guitar up, the pedal is told by how much, whichever side
/// of the amp either stands on; without one in front of it, it is told nothing
#[test]
fn test_the_pedal_is_told_how_late_a_pitch_shifter_in_front_of_it_is() {
    let guitar = strummed();
    let freeze = format!("freeze@{}", SPARE_SLOT + 1);
    let pitch = format!("pitch@{}", EffectKind::Pitch.home().unwrap() + 1);
    let lag = |ids: &[&str]| {
        let layout = Layout::of(&Chain::from_ids(ids.iter().copied()));
        let mut settings = on_the_spare_slot(layout, BlockSettings::Freeze(PLAIN));
        settings.pitch = PitchSettings { on: true, semitones: -5, blend: 1.0, latency_ms: 40.0 };
        let mut chain = new_chain(SAMPLE_RATE);
        run_stereo_blocks(&mut chain, &settings, &guitar, BLOCK);
        let pedals = chain.pool.units_mut().filter_map(|unit| match unit.body_mut() {
            Body::Freeze(pedal) => Some(pedal.lag_hops()),
            _ => None,
        });
        pedals.max().unwrap()
    };
    assert_eq!(lag(&["amps=1", &freeze, &pitch, "amp"]), 0);
    let late = lag(&["amps=1", &pitch, &freeze, "amp"]);
    assert!(late > 0);
    assert_eq!(lag(&["amps=1", &pitch, "amp", &freeze]), late);
    assert!(lag(&["amps=1", "amp", &pitch, &freeze]) > 0);
    assert_eq!(lag(&["amps=1", "amp", &freeze, &pitch]), 0);
}

/// How well chords are held through clean and distorted amps, behind the cabinet and in front of
/// the amp: twelve chords struck one after the other, or those of a recording (`AMP_INPUT_WAV`),
/// each held alone. Colour is how far the thirds of an octave of what is held are from those of the
/// chord before it, in dB (RMS, the level out); even, how much the level of quarters of a second
/// differs over four seconds; loud, the level against the chord as it was played; click, the
/// largest step while it comes against the steady sound. The middle one of all chords / the worst,
/// and how many were not held at all
///   cargo test -p amp --profile optimised freeze_report -- --ignored --nocapture
#[test]
#[ignore]
fn freeze_report() {
    let (guitar, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => {
            let mut guitar = vec![0.0; 8 * 48_000];
            for index in 0..12 {
                let hz = A_MINOR.map(|hz| hz * 2.0f32.powf((index * 5 % 12) as f32 / 12.0));
                let bar = &mut guitar[index * 28_800..][..27_000];
                strum(bar, 48_000.0, 0.0, &hz);
            }
            (guitar, 48_000)
        }
    };
    let rate = sample_rate as f32;
    let struck = crate::freeze::strikes_s(&guitar, rate);
    // A chord the recording cuts off at either end is none
    let chords: Vec<&[f32]> = struck
        .iter()
        .map(|&at| (at * rate) as usize)
        .filter(|&at| {
            at > sample_rate as usize / 20 && guitar.len() - at > sample_rate as usize / 2
        })
        .map(|at| &guitar[at..])
        .collect();
    println!("{} chords", chords.len());
    for zone in [Zone::Back, Zone::Front] {
        for amp in [(Amp::Clear, 0.3), (Amp::Bloom, 0.5), (Amp::Roar, 0.5), (Amp::Thunder, 0.7)] {
            let held = on_all_cores(chords.clone(), |chord| hold(amp, zone, chord, 0.27, rate));
            let missed = held.iter().filter(|held| held.loud_db < -40.0).count();
            let held: Vec<_> = held.into_iter().filter(|held| held.loud_db >= -40.0).collect();
            let row = |read: fn(&Held) -> f32| {
                let mut all: Vec<f32> = held.iter().map(read).collect();
                all.sort_by(f32::total_cmp);
                format!("{:5.1} /{:5.1}", all[all.len() / 2], all[all.len() - 1])
            };
            println!(
                "{zone:?} {:<8} colour {}  even {}  loud {}  click {}  missed {missed}",
                format!("{:?}", amp.0),
                row(|held| held.colour_db),
                row(|held| held.even_db),
                row(|held| held.loud_db),
                row(|held| held.click_db),
            );
        }
    }
}

/// Writes the Freeze in front of a clean, a singing and a high gain amp and behind them, with all
/// dials in the middle, as WAV files in `target/renders` (`amp_freeze_*.wav`).
/// `AMP_INPUT_WAV=<recording>` plays a recording through them, and `AMP_STEPS=<seconds,seconds>` is
/// when the pedal is stepped on, a second in if left out
///   cargo test -p amp --profile optimised render_freeze -- --ignored
#[test]
#[ignore]
fn render_freeze() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => {
            let mut guitar = vec![0.0; 8 * 48_000];
            strum(&mut guitar[..2 * 48_000], SAMPLE_RATE, 0.1, &A_MINOR);
            (guitar, 48_000)
        }
    };
    let steps = std::env::var("AMP_STEPS").unwrap_or("1".into());
    let steps: Vec<f32> = steps.split(',').map(|step| step.parse().unwrap()).collect();
    let is_on = |now: f32| steps.iter().filter(|step| now >= **step).count() % 2 == 1;
    let mut jobs = Vec::new();
    for zone in [Zone::Front, Zone::Back] {
        for amp in [(Amp::Clear, 0.3), (Amp::Bloom, 0.5), (Amp::Thunder, 0.7)] {
            jobs.push((zone, amp));
        }
    }
    let rate = sample_rate as f32;
    let played = on_all_cores(jobs.clone(), |(zone, amp)| {
        play(amp, zone, FreezeSettings::default(), &input, rate, is_on)
    });
    for ((zone, (amp, _)), (left, right)) in jobs.into_iter().zip(played) {
        let name = format!("amp_freeze_{amp:?}_{zone:?}.wav").to_lowercase();
        write_wav(&dir.join(name), &[&left, &right], sample_rate);
    }
}
