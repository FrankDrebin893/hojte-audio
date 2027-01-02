//! The Slicer in the whole amp, in front of it and behind the cabinet: that it is on the song's
//! bar there, what is left of the gaps, and what the report shows

use super::*;
use crate::song::{Place, Song};

const BPM: f64 = 120.0;
/// A sixteenth at 120 bpm
const STEP: usize = 6000;

fn on() -> SlicerSettings {
    SlicerSettings { on: true, ..SlicerSettings::default() }
}

fn settings(amp: Amp, zone: Zone, slicer: SlicerSettings) -> AmpSettings {
    AmpSettings {
        amp,
        gate_on: false,
        ..on_the_spare_slot(line_of(EffectKind::Slicer, zone, false), BlockSettings::Slicer(slicer))
    }
}

/// Plays `input` as a host does whose song is at `song` with its first sample
fn in_song(
    chain: &mut AmpChain,
    settings: &AmpSettings,
    song: Song,
    input: &[f32],
    block: usize,
) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (nth, (l, r)) in left.chunks_mut(block).zip(right.chunks_mut(block)).enumerate() {
        let song = song.after(nth * block, SAMPLE_RATE);
        chain.process(&AmpSettings { song, ..*settings }, l, Some(r));
    }
    (left, right)
}

/// How loud each quarter of each step is
fn quarters_db(signal: &[f32]) -> Vec<[f32; 4]> {
    let quarter = STEP / 4;
    let level = |step: &[f32], nth: usize| to_db(rms(&step[nth * quarter..(nth + 1) * quarter]));
    signal
        .as_chunks::<STEP>()
        .0
        .iter()
        .map(|step| std::array::from_fn(|nth| level(step, nth)))
        .collect()
}

/// On either side of a clean amp a held note is chopped on the steps of the song, as loud in the
/// notes as without the pedal; and behind the cabinet a gap is as deep as Depth says
#[test]
fn test_a_held_note_is_chopped_in_time_on_both_sides_of_the_amp() {
    let input = sine(440.0, 0.05, SAMPLE_RATE, 20 * STEP);
    // Two steps before the bar line, so the third step heard is the first of the pattern
    let song = Song { bpm: BPM, place: Some(Place { into_bar: 3.5, bar: 4.0, number: 2 }) };
    for zone in [Zone::Front, Zone::Back] {
        let plain = settings(Amp::Clear, zone, SlicerSettings { on: false, ..on() });
        let (without, _) = in_song(&mut new_chain(SAMPLE_RATE), &plain, song, &input, BLOCK);
        // Halves: eight steps held, of which four are heard, and eight of rest
        let halves = SlicerSettings { pattern: 0.0, depth: 0.25, ..on() };
        let chopped = settings(Amp::Clear, zone, halves);
        let mut chain = new_chain(SAMPLE_RATE);
        let (heard, _) = in_song(&mut chain, &chopped, song, &input, BLOCK);
        let (heard, without) = (quarters_db(&heard), quarters_db(&without));
        for (step, (heard, without)) in heard.iter().zip(&without).enumerate().skip(1) {
            let in_pattern = (step + 14) % 16;
            let change = heard[2] - without[2];
            if in_pattern < 4 {
                assert!(change.abs() < 0.3, "{zone:?}, step {in_pattern}: {change} dB");
            } else {
                // The amp in front of which the note dips bends a little less: near enough
                let room = if zone == Zone::Back { 0.3 } else { 2.0 };
                assert!((change + 30.0).abs() < room, "{zone:?}, step {in_pattern}: {change} dB");
            }
        }
    }
}

/// The host's block size is not heard, in front of the amp and behind it
#[test]
fn test_the_chopped_amp_sounds_the_same_at_every_block_size() {
    let input = power_chords(SAMPLE_RATE, 0.8);
    let song = Song { bpm: 133.3, place: Some(Place { into_bar: 2.6, bar: 3.0, number: 7 }) };
    for zone in [Zone::Front, Zone::Back] {
        let chopped = SlicerSettings { speed: 0.75, sides: 1.0, soft: 0.2, depth: 0.9, ..on() };
        let settings = settings(Amp::Clear, zone, chopped);
        let (left, right) = in_song(&mut new_chain(SAMPLE_RATE), &settings, song, &input, 512);
        for block in [1, 61, 2048] {
            let other = in_song(&mut new_chain(SAMPLE_RATE), &settings, song, &input, block);
            let apart = left
                .iter()
                .chain(&right)
                .zip(other.0.iter().chain(&other.1))
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            assert!(apart < 1e-3, "{zone:?}, blocks of {block}: {apart} apart");
        }
    }
}

/// Sides sends every other note to the right, so where there is no right, in a mono layout, it
/// does nothing: every note is heard
#[test]
fn test_sides_loses_no_note_in_mono() {
    let input = sine(440.0, 0.05, SAMPLE_RATE, 16 * STEP);
    let song = Song { bpm: BPM, place: Some(Place { into_bar: 0.0, bar: 4.0, number: 0 }) };
    let wide = settings(Amp::Clear, Zone::Back, SlicerSettings { sides: 1.0, depth: 1.0, ..on() });
    let plain = settings(Amp::Clear, Zone::Back, SlicerSettings { depth: 1.0, ..on() });
    let mono = |settings: &AmpSettings| {
        let (mut chain, mut heard) = (new_chain(SAMPLE_RATE), input.clone());
        for (nth, block) in heard.chunks_mut(BLOCK).enumerate() {
            let song = song.after(nth * BLOCK, SAMPLE_RATE);
            chain.process(&AmpSettings { song, ..*settings }, block, None);
        }
        heard
    };
    assert!(mono(&wide) == mono(&plain));
    // In stereo the left channel has the first note of every two, and not the second
    let (left, _) = in_song(&mut new_chain(SAMPLE_RATE), &wide, song, &input, BLOCK);
    for (step, heard) in quarters_db(&left).iter().enumerate().skip(2) {
        assert_eq!(heard[1] > -60.0, step % 2 == 0, "step {step}: {heard:?}");
    }
}

/// The editor is told the step that plays on the slot it plays on, and none while the amp is
/// bypassed
#[test]
fn test_the_step_that_plays_is_told_to_the_editor() {
    let mut chain = new_chain(SAMPLE_RATE);
    let reading = chain.lamp_reading();
    let settings = settings(Amp::Clear, Zone::Back, on());
    let top = Song { bpm: BPM, place: Some(Place { into_bar: 0.0, bar: 4.0, number: 0 }) };
    let input = sine(440.0, 0.05, SAMPLE_RATE, 480);
    for step in 0..32 {
        let song = top.after(step * STEP + 1000, SAMPLE_RATE);
        in_song(&mut chain, &settings, song, &input, 480);
        let mut lit = [None; MAX_SLOTS];
        lit[SPARE_SLOT as usize] = Some((step % 16) as u8);
        assert_eq!(reading.steps(), lit, "step {step}");
    }
    let bypassed = AmpSettings { bypass: true, ..settings };
    for _ in 0..20 {
        in_song(&mut chain, &bypassed, top, &input, 480);
    }
    assert_eq!(reading.steps(), [None; MAX_SLOTS]);
}

/// How deep the gaps are in front of a clean, a crunchy and a high gain amp and behind its
/// cabinet, how loud the whole is beside the amp without the pedal, and what it costs:
///   cargo test -p amp --profile optimised slicer_report -- --ignored --nocapture
#[test]
#[ignore]
fn slicer_report() {
    let song = Song { bpm: BPM, place: Some(Place { into_bar: 0.0, bar: 4.0, number: 0 }) };
    let chords = power_chords(SAMPLE_RATE, 4.0);
    println!("Even at 1/16 and 120 bpm, Length 5: the gaps against the notes, and the loudness");
    println!("against the amp without the pedal. Chords held");
    for (amp, gain) in [
        (Amp::Clear, 0.3),
        (Amp::Roar, 0.3),
        (Amp::Roar, 0.8),
        (Amp::Thunder, 0.5),
        (Amp::Sharp, 0.8),
    ] {
        for zone in [Zone::Front, Zone::Back] {
            let with = |slicer| AmpSettings { gain, ..settings(amp, zone, slicer) };
            let play = |slicer| {
                in_song(&mut new_chain(SAMPLE_RATE), &with(slicer), song, &chords, BLOCK).0
            };
            let without = play(SlicerSettings::default());
            let loudness = |signal: &[f32]| loudness_lufs(&[signal], SAMPLE_RATE);
            let mut line = format!("{amp:?} gain {gain} {zone:?}:");
            for depth in [0.1, 0.25, 0.5, 0.75, 1.0] {
                let heard = play(SlicerSettings { depth, ..on() });
                let steps = quarters_db(&heard);
                let gap = steps[2..].iter().map(|step| step[3] - step[1]).sum::<f32>()
                    / (steps.len() - 2) as f32;
                let quieter = loudness(&heard) - loudness(&without);
                line += &format!("  Depth {}: {gap:.0} dB, {quieter:+.1} LU", depth * 10.0);
            }
            println!("{line}");
        }
    }
    let noise = sine(440.0, 0.1, SAMPLE_RATE, 48_000);
    for zone in [Zone::Front, Zone::Back] {
        let cost = |slicer| {
            let (mut chain, settings) =
                (new_chain(SAMPLE_RATE), settings(Amp::Clear, zone, slicer));
            in_song(&mut chain, &settings, song, &noise, BLOCK);
            (0..5)
                .map(|_| {
                    let start = Instant::now();
                    in_song(&mut chain, &settings, song, &noise, BLOCK);
                    start.elapsed().as_secs_f64() * 100.0
                })
                .fold(f64::MAX, f64::min)
        };
        let (off, on) = (cost(SlicerSettings::default()), cost(on()));
        println!("{zone:?}: {:.2} % of a core on top of {off:.2} %", on - off);
    }
}

/// Writes held chords through the Slicer as WAV files in `target/renders` (`amp_slicer_*.wav`),
/// for listening. The made-up ones are locked to a song at 100 bpm. `AMP_INPUT_WAV=<recording>`
/// plays a recording instead, which has no song: every chord struck after a rest starts the
/// rhythm
///   cargo test -p amp --profile optimised render_slicer -- --ignored
#[test]
#[ignore]
fn render_slicer() {
    const BPM: f32 = 100.0;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, rate, place) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => {
            let (input, rate) = read_wav_mono(&path);
            (input, rate, None)
        }
        Err(_) => {
            let place = Place { into_bar: 0.0, bar: 4.0, number: 0 };
            (held_chords(SAMPLE_RATE, 240.0 / BPM), SAMPLE_RATE as u32, Some(place))
        }
    };
    let song = Song { bpm: f64::from(BPM), place };
    let off = SlicerSettings::default();
    for (name, amp, gain, zone, slicer) in [
        ("clear_off", Amp::Clear, 0.4, Zone::Back, off),
        ("clear_even", Amp::Clear, 0.4, Zone::Back, on()),
        (
            "clear_clave",
            Amp::Clear,
            0.4,
            Zone::Back,
            SlicerSettings { pattern: 0.1, length: 0.8, ..on() },
        ),
        (
            "clear_wide",
            Amp::Clear,
            0.4,
            Zone::Back,
            SlicerSettings { speed: 0.75, soft: 0.5, sides: 1.0, length: 0.9, ..on() },
        ),
        ("roar_off", Amp::Roar, 0.6, Zone::Back, off),
        ("roar_gallop", Amp::Roar, 0.6, Zone::Back, SlicerSettings { pattern: 0.7, ..on() }),
        (
            "roar_build",
            Amp::Roar,
            0.6,
            Zone::Back,
            SlicerSettings { pattern: 1.0, length: 0.7, ..on() },
        ),
        (
            "roar_front_stutter",
            Amp::Roar,
            0.6,
            Zone::Front,
            SlicerSettings { pattern: 0.9, depth: 0.9, ..on() },
        ),
    ] {
        let mut chain = new_chain(rate as f32);
        let settings = AmpSettings { gain, ..settings(amp, zone, slicer) };
        let (mut left, mut right) = (input.clone(), input.clone());
        for (nth, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
            let song = song.after(nth * BLOCK, rate as f32);
            chain.process(&AmpSettings { song, ..settings }, l, Some(r));
        }
        write_wav(&dir.join(format!("amp_slicer_{name}.wav")), &[&left, &right], rate);
    }
}
