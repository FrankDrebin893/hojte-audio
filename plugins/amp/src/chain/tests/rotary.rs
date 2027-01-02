//! The Rotary in the chain: in front of the amps, where it is a cabinet the amp is miked
//! through, and behind their cabinet, where it is wide

use super::drive_reach::riff;
use super::*;

const SLOW: RotarySettings = RotarySettings {
    on: true,
    fast: false,
    speed: 0.5,
    ramp: 0.5,
    depth: 0.5,
    horn: 0.5,
    drive: 0.0,
};
const FAST: RotarySettings = RotarySettings { fast: true, ..SLOW };
const OFF: RotarySettings = RotarySettings { on: false, ..SLOW };

fn settings(rotary: RotarySettings, zone: Zone, amp: Amp, gain: f32) -> AmpSettings {
    let layout = line_of(EffectKind::Rotary, zone, false);
    AmpSettings {
        out_level: 0.5,
        gate_on: false,
        ..AmpSettings { amp, gain, ..on_the_spare_slot(layout, BlockSettings::Rotary(rotary)) }
    }
}

fn hear(settings: &AmpSettings, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
    run_stereo_blocks(&mut new_chain(SAMPLE_RATE), settings, input, BLOCK)
}

/// On either side of a clean amp, and in front of one that distorts, switching it on changes the
/// loudness by 1.5 LU at the most
#[test]
fn test_it_is_about_as_loud_as_without_it_through_an_amp() {
    let riff = riff(4);
    let places = [
        (Amp::Clear, 0.3, Zone::Front),
        (Amp::Clear, 0.3, Zone::Back),
        (Amp::Roar, 0.5, Zone::Front),
        (Amp::Thunder, 0.7, Zone::Back),
    ];
    on_all_cores(places, |(amp, gain, zone)| {
        let loudness = |rotary| {
            let (left, right) = hear(&settings(rotary, zone, amp, gain), &riff);
            loudness_lufs(&[&left, &right], SAMPLE_RATE)
        };
        let off = loudness(OFF);
        for (name, rotary) in [("slow", SLOW), ("fast", FAST)] {
            let louder = loudness(rotary) - off;
            assert!(louder.abs() < 1.5, "{amp:?}, {zone:?}, {name}: {louder:+.2} LU");
        }
    });
}

/// In front of the amp there is one microphone and the amp gives the same on both sides; behind the
/// cabinet there are two, and what they hear differs
#[test]
fn test_it_is_wide_behind_the_cabinet_only() {
    let riff = riff(2);
    for (zone, wide) in [(Zone::Front, false), (Zone::Back, true)] {
        let (left, right) = hear(&settings(FAST, zone, Amp::Clear, 0.3), &riff);
        let alike = correlation(&left, &right);
        assert_eq!(alike < 0.9, wide, "{zone:?}: left and right are {alike:.2} alike");
    }
}

/// Writes clean playing through a clean amp as WAV files in `target/renders` (`amp_rotary_*.wav`):
/// without the Rotary, and with it behind the cabinet going from slow to fast and back every four
/// seconds, as it comes, with its Drive at 5 and with Depth at 10. `AMP_INPUT_WAV=<recording>`
/// plays a recording through them
///   cargo test -p amp --profile optimised render_rotary -- --ignored
#[test]
#[ignore]
fn render_rotary() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => (clean_di(SAMPLE_RATE), SAMPLE_RATE as u32),
    };
    let rate = sample_rate as f32;
    let rows = [
        ("none", OFF),
        ("slow_fast", SLOW),
        ("slow_fast_drive_5", RotarySettings { drive: 0.5, ..SLOW }),
        ("slow_fast_depth_10", RotarySettings { depth: 1.0, ..SLOW }),
    ];
    on_all_cores(rows, |(name, rotary)| {
        let mut chain = new_chain(rate);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for (number, piece) in input.chunks((4.0 * rate) as usize).enumerate() {
            let rotary = RotarySettings { fast: number % 2 == 1, ..rotary };
            let settings = settings(rotary, Zone::Back, Amp::Clear, 0.3);
            let (l, r) = run_stereo_blocks(&mut chain, &settings, piece, BLOCK);
            left.extend(l);
            right.extend(r);
        }
        write_wav(&dir.join(format!("amp_rotary_{name}.wav")), &[&left, &right], sample_rate);
    });
}
