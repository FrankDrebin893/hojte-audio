//! The Swell in the chain: in front of an amp and behind it, where it goes by the guitar itself

use super::*;

const SWELL: SwellSettings = SwellSettings { on: true, rise: 0.5, sens: 0.5, level: 0.5 };
const OFF: SwellSettings = SwellSettings { on: false, ..SWELL };

/// The Swell on the spare slot of `zone`, through `amp`
fn swelling(block: SwellSettings, zone: Zone, amp: Amp, gain: f32) -> AmpSettings {
    let line = line_of(EffectKind::Swell, zone, false);
    let chain = on_the_spare_slot(line, BlockSettings::Swell(block));
    AmpSettings { amp, gain, out_level: 0.5, gate_on: false, ..chain }
}

/// Three notes, each ringing until the next one: when they are picked, and the guitar
fn lead(rate: f32) -> ([f32; 3], Vec<f32>) {
    let times = [0.3, 0.9, 1.5];
    let mut guitar = vec![0.0; (2.1 * rate) as usize];
    for (at, freq) in times.into_iter().zip([196.0, 246.9, 220.0]) {
        let from = (at * rate) as usize;
        let note = pluck(freq, Pluck::OPEN, 3, rate, guitar.len() - from);
        let scale = 0.25 / peak(&note);
        for (sample, note) in guitar[from..].iter_mut().zip(note) {
            *sample += scale * note;
        }
    }
    (times, guitar)
}

/// How much quieter `output` is than `plain` from `from_ms` until `to_ms` after a note, in dB
fn held_down(output: &[f32], plain: &[f32], at: f32, [from_ms, to_ms]: [f32; 2]) -> f32 {
    let place = |ms: f32| ((at + 0.001 * ms) * SAMPLE_RATE) as usize;
    let span = place(from_ms)..place(to_ms);
    to_db(rms(&plain[span.clone()])) - to_db(rms(&output[span]))
}

/// Behind a high gain amp, where every note is as loud as the last, the pedal shuts for each new
/// one and brings it up over Rise, as it does in front of a clean amp. In front of the high gain
/// amp the notes are up much sooner: the amp makes a quiet guitar loud
#[test]
fn test_it_fades_notes_in_behind_a_high_gain_amp() {
    let (times, guitar) = lead(SAMPLE_RATE);
    let jobs = [
        (OFF, Zone::Back, Amp::Thunder),
        (SWELL, Zone::Back, Amp::Thunder),
        (SWELL, Zone::Front, Amp::Thunder),
        (OFF, Zone::Front, Amp::Clear),
        (SWELL, Zone::Front, Amp::Clear),
    ];
    let played = on_all_cores(jobs.to_vec(), |(block, zone, amp)| {
        run(&swelling(block, zone, amp, 0.6), &guitar, SAMPLE_RATE)
    });
    let [thunder, behind, before, clear, clean] = &played[..] else { panic!() };
    for at in times {
        let high_gain = held_down(behind, thunder, at, [10.0, 60.0]);
        let low_gain = held_down(clean, clear, at, [10.0, 60.0]);
        let too_soon = held_down(before, thunder, at, [60.0, 120.0]);
        assert!(high_gain > 30.0, "{at} s, behind Thunder: {high_gain} dB");
        assert!(low_gain > 30.0, "{at} s, in front of Clear: {low_gain} dB");
        assert!(too_soon < 12.0, "{at} s, in front of Thunder: {too_soon} dB");
        // Up at last, and as loud as without the pedal
        let up = held_down(behind, thunder, at, [400.0, 550.0]);
        assert!(up.abs() < 0.5, "{at} s: {up} dB");
    }
}

/// Behind the pitch pedal, which answers late, the pick is gone too: the gain waits
/// for the signal
#[test]
fn test_it_waits_for_the_pitch_pedal() {
    let (times, guitar) = lead(SAMPLE_RATE);
    let played = on_all_cores(vec![OFF, SwellSettings { rise: 0.0, ..SWELL }], |block| {
        let [pitch, swell] = [EffectKind::Pitch.home().unwrap() as u8, SPARE_SLOT].map(|at| at + 1);
        let ids =
            ["amps=1".into(), format!("pitch@{pitch}"), format!("swell@{swell}"), "amp".into()];
        let settings = AmpSettings {
            layout: Layout::of(&Chain::from_ids(ids.iter().map(String::as_str))),
            pitch: PitchSettings { on: true, semitones: -5, ..Default::default() },
            ..swelling(block, Zone::Front, Amp::Clear, 0.2)
        };
        run(&settings, &guitar, SAMPLE_RATE)
    });
    for at in times {
        // The pick is out of the pitch pedal by now. A gain that did not wait would have come up
        // for these 20 ms, half of Rise at 0
        let down = held_down(&played[1], &played[0], at, [20.0, 25.0]);
        assert!(down > 27.0, "{at} s: {down} dB");
    }
}

/// Writes the Swell in front of a clean, a singing and a high gain amp and behind them, beside
/// the amp without it, as WAV files in `target/renders` (`amp_swell_*.wav`).
/// `AMP_INPUT_WAV=<recording>` plays a recording through them
///   cargo test -p amp --profile optimised render_swell -- --ignored
#[test]
#[ignore]
fn render_swell() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => (guitar_di(SAMPLE_RATE), SAMPLE_RATE as u32),
    };
    let rows =
        [("off", OFF, Zone::Front), ("front", SWELL, Zone::Front), ("behind", SWELL, Zone::Back)];
    let jobs: Vec<_> = [(Amp::Clear, 0.3f32), (Amp::Bloom, 0.5), (Amp::Thunder, 0.7)]
        .iter()
        .flat_map(|&place| rows.iter().map(move |&row| (place, row)))
        .collect();
    let played = on_all_cores(jobs.clone(), |((amp, gain), (_, block, zone))| {
        run(&swelling(block, zone, amp, gain), &input, sample_rate as f32)
    });
    for (((amp, _), (name, ..)), output) in jobs.iter().zip(&played) {
        let name = format!("amp_swell_{amp:?}_{name}.wav").to_lowercase();
        write_wav(&dir.join(name), &[output, output], sample_rate);
    }
}
