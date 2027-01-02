//! The Swell in the chain: in front of an amp and behind it, where it goes by the guitar itself

use super::*;
use crate::pitch::Pitch;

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
        for (with, without) in [(behind, thunder), (clean, clear)] {
            let up = held_down(with, without, at, [400.0, 550.0]);
            assert!(up.abs() < 0.2, "{at} s: {up} dB");
        }
    }
}

/// Behind a pitch pedal, which answers late, the gain waits for the signal: on either side of the
/// amp, with the pitch pedal on the other side, and behind two of them at their latest
#[test]
fn test_it_waits_for_the_pitch_pedals() {
    let (times, guitar) = lead(SAMPLE_RATE);
    let home = EffectKind::Pitch.home().unwrap() as u8 + 1;
    let (second, swell) = (SPARE_SLOT + 2, SPARE_SLOT + 1);
    let (pitch, pitch_2) = (format!("pitch@{home}"), format!("pitch@{second}"));
    let swell = format!("swell@{swell}");
    let (pitch, pitch_2, swell) = (pitch.as_str(), pitch_2.as_str(), swell.as_str());
    let lines: [(&[&str], usize); 5] = [
        (&["amps=1", pitch, swell, "amp"], 1),
        (&["amps=1", "amp", pitch, swell], 1),
        (&["amps=1", pitch, "amp", swell], 1),
        (&["amps=1", pitch, pitch_2, swell, "amp"], 2),
        (&["amps=1", pitch, "amp", pitch_2, swell], 2),
    ];
    for latency_ms in [15.0, 50.0] {
        for (ids, pitches) in lines {
            let settings =
                PitchSettings { on: true, semitones: -5, latency_ms, ..Default::default() };
            let late = pitches as f32 * 1000.0 * lag_of(&settings) as f32 / SAMPLE_RATE;
            let played = on_all_cores(vec![OFF, SwellSettings { rise: 0.0, ..SWELL }], |block| {
                let mut settings = AmpSettings {
                    layout: Layout::of(&Chain::from_ids(ids.iter().copied())),
                    pitch: settings,
                    ..swelling(block, Zone::Front, Amp::Clear, 0.2)
                };
                settings.slots[second as usize - 1] = BlockSettings::Pitch(settings.pitch);
                run(&settings, &guitar, SAMPLE_RATE)
            });
            for at in times {
                // The pick comes out of the last pitch pedal now. Rise at 0 is over in 40 ms, so
                // a gain that did not wait would be up before it
                let down = [[0.0, 5.0], [5.0, 10.0], [10.0, 20.0]].map(|[from, to]| {
                    held_down(&played[1], &played[0], at, [late + from, late + to])
                });
                let well_down = down[0] > 7.0 && down[1] > 25.0 && down[2] > 20.0;
                assert!(well_down, "{ids:?}, {latency_ms} ms, {at} s: {down:?} dB");
            }
        }
    }
}

/// How many samples later than its input the pitch pedal plays
fn lag_of(settings: &PitchSettings) -> usize {
    let mut pitch = Pitch::new();
    pitch.set_sample_rate(SAMPLE_RATE);
    pitch.process_mono(settings, &mut [0.0; 64]);
    pitch.lag(settings)
}

/// Writes the Swell in front of a clean, a singing and a high gain amp and behind them, beside
/// the amp without it, and behind them with a long delay and a big hall after it, as WAV files in
/// `target/renders` (`amp_swell_*.wav`). `AMP_INPUT_WAV=<recording>` plays a recording through them
///   cargo test -p amp --profile optimised render_swell -- --ignored
#[test]
#[ignore]
fn render_swell() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (mut input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => (guitar_di(SAMPLE_RATE), SAMPLE_RATE as u32),
    };
    // Room for the hall to ring out
    input.resize(input.len() + 4 * sample_rate as usize, 0.0);
    let in_a_hall = |settings: AmpSettings| {
        let slot = |kind: EffectKind| format!("{}@{}", kind.id(), kind.home().unwrap() + 1);
        let swell = format!("swell@{}", SPARE_SLOT + 1);
        let (delay, reverb) = (slot(EffectKind::Delay), slot(EffectKind::Reverb));
        let ids = ["amps=1", "amp", &swell, &delay, &reverb];
        AmpSettings {
            layout: Layout::of(&Chain::from_ids(ids)),
            delay: DelaySettings {
                on: true,
                time_ms: 480.0,
                feedback: 0.4,
                mix: 0.35,
                ..Default::default()
            },
            reverb: ReverbSettings { on: true, decay_s: 4.5, mix: 0.45, ..Default::default() },
            ..settings
        }
    };
    let mut jobs = Vec::new();
    for (amp, gain) in [(Amp::Clear, 0.3f32), (Amp::Bloom, 0.5), (Amp::Thunder, 0.7)] {
        let behind = swelling(SWELL, Zone::Back, amp, gain);
        for (name, settings) in [
            ("off", swelling(OFF, Zone::Front, amp, gain)),
            ("front", swelling(SWELL, Zone::Front, amp, gain)),
            ("hall", in_a_hall(behind)),
            ("behind", behind),
        ] {
            jobs.push((format!("amp_swell_{amp:?}_{name}.wav").to_lowercase(), settings));
        }
    }
    let played = on_all_cores(jobs.clone(), |(_, settings)| {
        run_stereo(&settings, &input, sample_rate as f32)
    });
    for ((name, _), (left, right)) in jobs.iter().zip(&played) {
        write_wav(&dir.join(name), &[left, right], sample_rate);
    }
}
