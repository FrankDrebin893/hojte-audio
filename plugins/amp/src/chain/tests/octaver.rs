//! The Octaver through the amps, for somebody to listen to. What it holds is in `octaver/tests.rs`

use super::*;

/// Writes the Octaver in front of a clean, a crunchy and a high gain amp, and behind the clean
/// one's cabinet, beside no pedal and the Pitch pedal an octave down at half Blend, as WAV files in
/// `target/renders` (`amp_oct_*.wav`), each at the loudness of the same amp without a pedal: to
/// hear them side by side. `AMP_INPUT_WAV=<recording>` plays a recording through them
///   cargo test -p amp --profile optimised render_octaver -- --ignored
#[test]
#[ignore]
fn render_octaver() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => (guitar_di(SAMPLE_RATE), SAMPLE_RATE as u32),
    };
    let rate = sample_rate as f32;
    let octaver = |down, up, tone| {
        let settings = OctaverSettings { on: true, down, up, dry: 0.5, tone };
        (EffectKind::Octaver, BlockSettings::Octaver(settings))
    };
    let pitch = PitchSettings { on: true, semitones: -12, blend: 0.5, latency_ms: 15.0 };
    let pedals = [
        ("none", None),
        ("both", Some(octaver(0.5, 0.5, 0.5))),
        ("down", Some(octaver(0.5, 0.0, 0.5))),
        ("down_8", Some(octaver(0.8, 0.0, 0.5))),
        ("up", Some(octaver(0.0, 0.6, 0.7))),
        ("pitch_down", Some((EffectKind::Pitch, BlockSettings::Pitch(pitch)))),
    ];
    let places = [
        ("clear", Amp::Clear, 0.3, Zone::Front),
        ("clear_behind", Amp::Clear, 0.3, Zone::Back),
        ("roar", Amp::Roar, 0.5, Zone::Front),
        ("thunder", Amp::Thunder, 0.6, Zone::Front),
    ];
    let jobs: Vec<_> =
        places.iter().flat_map(|&place| pedals.iter().map(move |&pedal| (place, pedal))).collect();
    let played = on_all_cores(jobs.clone(), |((_, amp, gain, zone), (_, pedal))| {
        let (layout, block) = match pedal {
            Some((kind, block)) => (line_of(kind, zone, false), block),
            None => (Layout::of(&Chain::from_ids(["amps=1", "amp"])), BlockSettings::None),
        };
        let amp = AmpSettings { amp, gain, ..on_the_spare_slot(layout, block) };
        run(&AmpSettings { out_level: 0.5, gate_on: false, ..amp }, &input, rate)
    });
    for (jobs, played) in jobs.chunks(pedals.len()).zip(played.chunks(pedals.len())) {
        let off = loudness_lufs(&[&played[0]], rate);
        for (((place, ..), (name, _)), output) in jobs.iter().zip(played) {
            let apart = loudness_lufs(&[output], rate) - off;
            println!("{place:<13} {name:<11} {apart:>+5.1} LU against no pedal");
            let gain = 10f32.powf(-apart / 20.0);
            let output: Vec<f32> = output.iter().map(|x| x * gain).collect();
            write_wav(
                &dir.join(format!("amp_oct_{place}_{name}.wav")),
                &[&output, &output],
                sample_rate,
            );
        }
    }
}
