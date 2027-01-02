//! The Ring Mod and the Bitcrusher through an amp: what sounds to hear them at

use super::*;

/// What stands in front of the amp, or behind its cabinet
#[derive(Clone, Copy, Debug, PartialEq)]
enum Played {
    Nothing,
    RingMod(RingModSettings),
    Bitcrusher(BitcrusherSettings),
}

fn settings(played: Played, zone: Zone, amp: Amp, gain: f32) -> AmpSettings {
    let (layout, block) = match played {
        Played::Nothing => (Layout::of(&Chain::from_ids(["amps=1", "amp"])), BlockSettings::None),
        Played::RingMod(s) => {
            (line_of(EffectKind::RingMod, zone, false), BlockSettings::RingMod(s))
        }
        Played::Bitcrusher(s) => {
            (line_of(EffectKind::Bitcrusher, zone, false), BlockSettings::Bitcrusher(s))
        }
    };
    AmpSettings {
        out_level: 0.5,
        gate_on: false,
        ..AmpSettings { amp, gain, ..on_the_spare_slot(layout, block) }
    }
}

fn ring(freq: f32, mix: f32) -> Played {
    Played::RingMod(RingModSettings { on: true, freq, mix, ..Default::default() })
}

fn crusher(bits: f32, rate: f32, mix: f32) -> Played {
    Played::Bitcrusher(BitcrusherSettings { on: true, bits, rate, mix, ..Default::default() })
}

/// Neither pushes the amp from in front of it, as the Drive does: they have no gain to push it with
#[test]
fn test_they_do_not_push_the_amp() {
    let input = power_chords(SAMPLE_RATE, 0.1);
    for played in [ring(0.5, 0.5), crusher(0.5, 0.5, 0.5)] {
        for zone in [Zone::Front, Zone::Back] {
            let mut chain = new_chain(SAMPLE_RATE);
            let settings = settings(played, zone, Amp::Clear, 0.3);
            run_stereo_blocks(&mut chain, &settings, &input, BLOCK);
            assert!(!chain.preamp.is_driven(), "{played:?}, {zone:?}");
        }
    }
}

/// Writes the two pedals at a few settings in front of a clean and a crunchy amp and behind the
/// clean one's cabinet as WAV files in `target/renders` (`amp_machine_*.wav`), each at the loudness
/// of the same amp without a pedal. `AMP_INPUT_WAV=<recording>` plays a recording through them
///   cargo test -p amp --profile optimised render_machines -- --ignored
#[test]
#[ignore]
fn render_machines() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => (guitar_di(SAMPLE_RATE), SAMPLE_RATE as u32),
    };
    let rate = sample_rate as f32;
    let wandering = RingModSettings {
        on: true,
        freq: 0.6,
        mix: 0.5,
        sweep: 0.5,
        speed: 0.2,
        ..Default::default()
    };
    let dying = BitcrusherSettings {
        on: true,
        bits: 0.3,
        rate: 0.5,
        mix: 1.0,
        sputter: 1.0,
        ..Default::default()
    };
    let rows = [
        ("none", Played::Nothing),
        ("ring_shake", ring(0.0, 1.0)),
        ("ring_as_it_comes", ring(0.5, 0.5)),
        ("ring_bells", ring(0.8, 0.7)),
        ("ring_wandering", Played::RingMod(wandering)),
        ("crush_as_it_comes", crusher(0.5, 0.5, 0.5)),
        ("crush_console", crusher(0.3, 0.55, 1.0)),
        ("crush_few_looks", crusher(0.6, 0.25, 0.7)),
        ("crush_one_bit", crusher(0.0, 0.7, 1.0)),
        ("crush_sputter", Played::Bitcrusher(dying)),
    ];
    let places = [
        ("clear", Zone::Front, Amp::Clear, 0.3f32),
        ("roar", Zone::Front, Amp::Roar, 0.5),
        ("behind_clear", Zone::Back, Amp::Clear, 0.3),
    ];
    let jobs: Vec<_> =
        places.iter().flat_map(|&place| rows.iter().map(move |&row| (place, row))).collect();
    let played = on_all_cores(jobs.clone(), |((_, zone, amp, gain), (_, played))| {
        let mut chain = new_chain(rate);
        run_stereo_blocks(&mut chain, &settings(played, zone, amp, gain), &input, BLOCK)
    });
    for (jobs, played) in jobs.chunks(rows.len()).zip(played.chunks(rows.len())) {
        let loudness = |(left, right): &(Vec<f32>, Vec<f32>)| loudness_lufs(&[left, right], rate);
        let off = loudness(&played[0]);
        for (((place, ..), (name, _)), heard) in jobs.iter().zip(played) {
            let gain = 10f32.powf((off - loudness(heard)) / 20.0);
            let [left, right] =
                [&heard.0, &heard.1].map(|side| side.iter().map(|x| x * gain).collect::<Vec<_>>());
            write_wav(
                &dir.join(format!("amp_machine_{place}_{name}.wav")),
                &[&left, &right],
                sample_rate,
            );
        }
    }
}
