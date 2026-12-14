use super::*;
use crate::amp::model::Amp;
use crate::chain::{AmpChain, AmpSettings};
use crate::eq::tests::measured_db;
use crate::eq::{Eq, EqSettings};
use crate::test_util::*;
use nih_plug::prelude::Param;

const FS: f32 = 48_000.0;

fn mean_removed(values: &[f32; BANDS]) -> [f32; BANDS] {
    let mean = values.iter().sum::<f32>() / BANDS as f32;
    values.map(|value| value - mean)
}

/// A tone whose spectrum slopes down and wobbles: nothing like white, nothing like flat
fn tilted_noise(seed: u32, len: usize) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    let mut low = 0.0f32;
    (0..len)
        .map(|_| {
            let white = noise.next();
            low += 0.2 * (white - low);
            0.6 * low + 0.1 * white
        })
        .collect()
}

#[test]
fn test_the_bands_are_third_octaves_from_80_hz_to_8_khz() {
    assert_eq!(BANDS, 21);
    assert!((band_hz(0) - 79.4).abs() < 0.1);
    assert!((band_hz(BANDS - 1) - 7943.0).abs() < 1.0);
    for band in 1..BANDS {
        let ratio = band_hz(band) / band_hz(band - 1);
        assert!((ratio - 2f32.powf(1.0 / 3.0)).abs() < 1e-3, "{ratio}");
    }
}

#[test]
fn test_a_tone_is_heard_in_its_own_band_and_in_no_other_by_much() {
    for band in [0, 5, 10, 15, 20] {
        let tone = sine(band_hz(band), 0.5, FS, 48_000);
        let spectrum = Spectrum::of(&tone, FS);
        let loudest = (0..BANDS)
            .max_by(|&a, &b| spectrum.power[a].partial_cmp(&spectrum.power[b]).unwrap())
            .unwrap();
        assert_eq!(loudest, band);
        // A sine of 0.5 has a mean square of 0.125, all of it in the band at its centre
        assert!((spectrum.power[band] / 0.125 - 1.0).abs() < 0.05, "{}", spectrum.power[band]);
        for other in (0..BANDS).filter(|&other| other.abs_diff(band) >= 4) {
            assert!(spectrum.power[other] < 0.02 * spectrum.power[band], "{band} in {other}");
        }
    }
}

#[test]
fn test_silence_has_no_spectrum_and_nothing_is_matched_to_it() {
    let silent = Spectrum::of(&vec![0.0; 4800], FS);
    assert!(silent.is_silent());
    assert!(Spectrum::SILENT.is_silent());
    let heard = Spectrum::of(&tilted_noise(1, 48_000), FS);
    assert!(!heard.is_silent());
    assert_eq!(MatchCurve::between(&silent, &heard, FS), None);
    assert_eq!(MatchCurve::between(&heard, &silent, FS), None);
}

#[test]
fn test_the_same_sound_matched_to_itself_is_flat() {
    let heard = Spectrum::of(&tilted_noise(2, 96_000), FS);
    let curve = MatchCurve::between(&heard, &heard, FS).unwrap();
    assert!(curve.is_flat(), "{:?}", curve.db);
    // And a louder or quieter one is the same: the level of a recording does not matter
    let louder: Vec<f32> = tilted_noise(2, 96_000).iter().map(|sample| sample * 0.25).collect();
    let quiet = Spectrum::of(&louder, FS);
    assert!(MatchCurve::between(&heard, &quiet, FS).unwrap().is_flat());
}

#[test]
fn test_the_bells_make_the_curve_that_was_asked_for_at_the_centres_of_the_bands() {
    // A shelf, a bump and a dip: the shapes an EQ makes, and the width a curve may have
    let asked: [f32; BANDS] = std::array::from_fn(|band| {
        let at = band as f32;
        8.0 * (-(at - 4.0).powi(2) / 8.0).exp() - 6.0 * (-(at - 14.0).powi(2) / 4.0).exp()
            + 3.0 * (at / 20.0)
    });
    let asked = mean_removed(&asked);
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let curve = MatchCurve::of_response(&asked, rate);
        let made = curve.response_at_centres(rate);
        for band in 0..BANDS {
            assert!((made[band] - asked[band]).abs() < 0.3, "{rate} Hz, band {band}");
        }
        assert!(curve.db.iter().all(|db| db.abs() <= MAX_DB));
    }
}

#[test]
fn test_a_flat_curve_and_none_of_a_curve_leave_the_signal_to_the_bit() {
    let input = guitar_di(FS)[..48_000].to_vec();
    let curve = MatchCurve { db: std::array::from_fn(|band| (band as f32 * 1.3).sin() * 9.0) };
    for settings in [
        EqSettings { on: true, ..EqSettings::default() },
        EqSettings { on: true, match_curve: curve, match_amount: 0.0, ..EqSettings::default() },
    ] {
        let mut eq = Eq::new();
        eq.set_sample_rate(FS);
        let mut output = input.clone();
        output.chunks_mut(64).for_each(|piece| eq.process_mono(&settings, piece));
        assert_eq!(output, input);
    }
}

#[test]
fn test_the_pedal_makes_the_curve_at_each_band_in_front_and_behind() {
    let settings = EqSettings {
        on: true,
        match_curve: MatchCurve { db: std::array::from_fn(|band| (band as f32 * 0.7).sin() * 7.0) },
        ..EqSettings::default()
    };
    let wanted = settings.match_curve.response_at_centres(FS);
    for band in 0..BANDS {
        let measured = measured_db(&settings, band_hz(band), FS);
        assert!(
            (measured - wanted[band]).abs() < 0.2,
            "{band}: {measured} against {}",
            wanted[band]
        );
    }
    // Half of it is half of it in dB
    let half = EqSettings { match_amount: 0.5, ..settings };
    for band in [3, 9, 15] {
        let full = measured_db(&settings, band_hz(band), FS);
        let measured = measured_db(&half, band_hz(band), FS);
        assert!((measured - 0.5 * full).abs() < 0.6, "{band}: {measured} against {full}");
    }
}

fn eq_of_dials(low: f32, mid: f32, freq: f32, high: f32) -> EqSettings {
    EqSettings { on: true, low, mid, freq, high, ..EqSettings::default() }
}

/// What the pedal with `dials` does at each band's centre, measured on sines
fn known_response(dials: &EqSettings) -> [f32; BANDS] {
    std::array::from_fn(|band| measured_db(dials, band_hz(band), FS))
}

fn amp_settings(eq: EqSettings) -> AmpSettings {
    AmpSettings { amp: Amp::Flat, gate_on: false, eq, ..AmpSettings::default() }
}

/// A take as the amp plays it with `eq` behind the cabinet, and what the chain heard of it
fn play_and_hear(eq: EqSettings, take: &[f32]) -> (Vec<f32>, Spectrum) {
    let mut chain = AmpChain::new();
    chain.set_sample_rate(FS);
    chain.spectrum_reading().start();
    let settings = amp_settings(eq);
    let mut left = take.to_vec();
    let mut right = take.to_vec();
    for (l, r) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
        chain.process(&settings, l, Some(r));
    }
    (left, chain.spectrum_reading().spectrum())
}

fn play(eq: EqSettings, take: &[f32]) -> Vec<f32> {
    play_and_hear(eq, take).0
}

/// The take as the amp plays it with the EQ flat, and what the chain heard of it
fn played_and_heard(take: &[f32]) -> (Vec<f32>, Spectrum) {
    play_and_hear(eq_of_dials(0.5, 0.5, 0.5, 0.5), take)
}

/// A take that has something in every band: the guitar recording and a little of the room
fn take(seed: u32) -> Vec<f32> {
    let mut take = at_rms_db(&guitar_di(FS), REFERENCE_DI_DB);
    let mut noise = Noise::new(seed);
    take.iter_mut().for_each(|sample| *sample += 0.002 * noise.next());
    take
}

#[test]
fn test_the_chain_hears_what_it_plays_only_while_asked_to() {
    let input = take(5);
    let mut chain = AmpChain::new();
    chain.set_sample_rate(FS);
    let reading = chain.spectrum_reading();
    let settings = amp_settings(eq_of_dials(0.5, 0.5, 0.5, 0.5));
    let run = |chain: &mut AmpChain| {
        let (mut left, mut right) = (input[..9600].to_vec(), input[..9600].to_vec());
        for (l, r) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
            chain.process(&settings, l, Some(r));
        }
    };
    run(&mut chain);
    assert_eq!(reading.samples(), 0, "It listened without being asked");
    assert!(reading.spectrum().is_silent());
    reading.start();
    assert!(reading.is_listening());
    run(&mut chain);
    assert_eq!(reading.samples(), 9600);
    assert!(!reading.spectrum().is_silent());
    reading.stop();
    run(&mut chain);
    assert_eq!(reading.samples(), 9600, "It went on listening after Stop");
    // Start clears what was heard
    reading.start();
    run(&mut chain);
    assert_eq!(reading.samples(), 9600);
}

#[test]
fn test_what_the_chain_hears_does_not_depend_on_the_block_size() {
    let input = take(6);
    let hear = |block: usize| {
        let mut chain = AmpChain::new();
        chain.set_sample_rate(FS);
        chain.spectrum_reading().start();
        let settings = amp_settings(eq_of_dials(0.5, 0.5, 0.5, 0.5));
        let (mut left, mut right) = (input[..24_000].to_vec(), input[..24_000].to_vec());
        for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
            chain.process(&settings, l, Some(r));
        }
        chain.spectrum_reading().spectrum()
    };
    let (small, large) = (hear(32), hear(480));
    for band in 0..BANDS {
        let apart = (10.0 * (small.power[band] / large.power[band]).log10()).abs();
        assert!(apart < 0.05, "Band {band}: {apart} dB");
    }
}

/// The first milestone's proof: a take played through the amp with a known EQ is the
/// recording, the same take with the EQ flat is what is played, and Match finds the known EQ
#[test]
fn test_round_trip_finds_a_known_eq_within_1_5_db_in_every_third_octave_band() {
    let input = take(7);
    let (_, heard) = played_and_heard(&input);
    for (name, known) in [
        ("a bright, thin tone", eq_of_dials(0.25, 0.4, 0.7, 0.85)),
        ("a dark, warm tone", eq_of_dials(0.8, 0.6, 0.2, 0.15)),
        ("a scooped tone", eq_of_dials(0.7, 0.1, 0.55, 0.7)),
        ("a honk at 800 Hz", eq_of_dials(0.5, 0.9, 0.35, 0.5)),
    ] {
        let recording = play(known, &input);
        let curve = MatchCurve::between(&heard, &Spectrum::of(&recording, FS), FS).unwrap();
        let found = mean_removed(&curve.response_at_centres(FS));
        let wanted = mean_removed(&known_response(&known));
        for band in 0..BANDS {
            assert!(
                (found[band] - wanted[band]).abs() <= 1.5,
                "{name}, band {band} ({:.0} Hz): found {:.2} dB, the EQ makes {:.2}",
                band_hz(band),
                found[band],
                wanted[band]
            );
        }
    }
}

/// The mean distance of the band levels of two sounds, in dB, their overall levels taken out
fn band_delta_db(a: &[f32], b: &[f32]) -> f32 {
    let (a, b) = (Spectrum::of(a, FS).db(), Spectrum::of(b, FS).db());
    let (a, b) = (mean_removed(&a), mean_removed(&b));
    a.iter().zip(&b).map(|(a, b)| (a - b).abs()).sum::<f32>() / BANDS as f32
}

/// The second proof, with made-up pairs standing in for the private corpus's held-out ones: the
/// curve is found on one take and tried on takes it has not heard. The recording of each is the
/// same take played through a different tone
#[test]
fn test_on_takes_it_was_not_found_on_the_band_delta_falls_to_at_most_half() {
    let fit = take(8);
    let (_, heard) = played_and_heard(&fit);
    let held_out = [
        at_rms_db(&power_chords(FS, 4.0), REFERENCE_DI_DB),
        at_rms_db(&palm_mutes(FS, 4.0), REFERENCE_DI_DB),
        at_rms_db(&same_chords(FS, 4.0), REFERENCE_DI_DB),
    ];
    for (name, known) in [
        ("bright", eq_of_dials(0.25, 0.4, 0.7, 0.85)),
        ("dark", eq_of_dials(0.8, 0.6, 0.2, 0.15)),
        ("scooped", eq_of_dials(0.7, 0.1, 0.55, 0.7)),
    ] {
        let recording = play(known, &fit);
        let curve = MatchCurve::between(&heard, &Spectrum::of(&recording, FS), FS).unwrap();
        let matched = EqSettings { match_curve: curve, ..eq_of_dials(0.5, 0.5, 0.5, 0.5) };
        for (index, held) in held_out.iter().enumerate() {
            let reference = play(known, held);
            let before = band_delta_db(&play(eq_of_dials(0.5, 0.5, 0.5, 0.5), held), &reference);
            let after = band_delta_db(&play(matched, held), &reference);
            assert!(
                after <= 0.5 * before,
                "{name} on held-out take {index}: {before:.2} dB before, {after:.2} dB after"
            );
        }
    }
}

#[test]
fn test_a_curve_turned_up_or_away_while_playing_does_not_click() {
    // Two tones, one in a band that is raised and one in a band that is cut, and Amount swept
    // from none to all and back in a step per block of 64
    let tones: Vec<f32> = sine(250.0, 0.2, FS, 96_000)
        .iter()
        .zip(sine(2_500.0, 0.1, FS, 96_000))
        .map(|(a, b)| a + b)
        .collect();
    let curve =
        MatchCurve { db: std::array::from_fn(|band| if band % 2 == 0 { 12.0 } else { -12.0 }) };
    let at_amount = |amount: f32| EqSettings {
        on: true,
        match_curve: curve,
        match_amount: amount,
        ..EqSettings::default()
    };
    // The signal's own largest step with the amount standing anywhere on the way
    let own = (0..=10)
        .map(|share| {
            let mut eq = Eq::new();
            eq.set_sample_rate(FS);
            let mut output = tones.clone();
            let settings = at_amount(share as f32 / 10.0);
            output.chunks_mut(64).for_each(|piece| eq.process_mono(&settings, piece));
            largest_step(&output[24_000..])
        })
        .fold(0.0, f32::max);
    assert!(own > 0.0);
    for rate in [44_100.0, 192_000.0] {
        for (from, to) in [(0.0, 1.0), (1.0, 0.0)] {
            let tones: Vec<f32> = sine(250.0, 0.2, rate, 4 * rate as usize)
                .iter()
                .zip(sine(2_500.0, 0.1, rate, 4 * rate as usize))
                .map(|(a, b)| a + b)
                .collect();
            let mut eq = Eq::new();
            eq.set_sample_rate(rate);
            let mut output = tones.clone();
            let blocks = output.len() / 64;
            for (index, block) in output.chunks_mut(64).enumerate() {
                let share = (index as f32 / (blocks as f32 * 0.5)).min(1.0);
                eq.process_mono(&at_amount(from + (to - from) * share), block);
            }
            let step = largest_step(&output[2_000..]);
            let own_here = (0..=10)
                .map(|share| {
                    let mut eq = Eq::new();
                    eq.set_sample_rate(rate);
                    let mut steady = tones.clone();
                    let settings = at_amount(share as f32 / 10.0);
                    steady.chunks_mut(64).for_each(|piece| eq.process_mono(&settings, piece));
                    largest_step(&steady[tones.len() / 2..])
                })
                .fold(0.0, f32::max);
            assert!(
                step < 1.05 * own_here,
                "{rate} Hz, Amount {from} to {to}: a step of {step}, the signal's own is {own_here}"
            );
        }
    }
}

#[test]
fn test_a_curve_that_comes_back_to_flat_ends_up_untouched() {
    let input = guitar_di(FS)[..96_000].to_vec();
    let curve = MatchCurve { db: std::array::from_fn(|band| (band as f32).cos() * 8.0) };
    let mut eq = Eq::new();
    eq.set_sample_rate(FS);
    let mut output = input.clone();
    for (index, piece) in output.chunks_mut(64).enumerate() {
        let amount = if index < 600 { 1.0 } else { 0.0 };
        let settings = EqSettings {
            on: true,
            match_curve: curve,
            match_amount: amount,
            ..EqSettings::default()
        };
        eq.process_mono(&settings, piece);
    }
    // A band that has become flat runs on a few samples and is then left out: the tail is the input
    assert_eq!(output[60_000..], input[60_000..]);
}

#[test]
fn test_the_stored_curve_keeps_one_step_of_undo_and_a_saved_state_loads() {
    use nih_plug::params::persist::PersistentField;
    let stored = StoredMatch::new();
    assert!(stored.get().is_flat());
    assert!(!stored.can_undo());
    let first = MatchCurve { db: std::array::from_fn(|band| band as f32 - 10.0) };
    let second = MatchCurve { db: std::array::from_fn(|band| 5.0 - band as f32 * 0.5) };
    stored.put(first);
    stored.put(second);
    assert_eq!((stored.get(), stored.can_undo()), (second, true));
    stored.undo();
    assert_eq!((stored.get(), stored.can_undo()), (first, false));
    stored.undo();
    assert_eq!(stored.get(), first, "A second Undo has nothing to go back to");
    // Saved and loaded
    let saved = stored.map(|saved| saved.clone());
    assert_eq!(saved.len(), BANDS);
    let loaded = StoredMatch::new();
    loaded.set(saved);
    assert_eq!(loaded.get(), first);
    // A state from another build, or a damaged one, is kept to what an EQ band does
    loaded.set(vec![99.0, f32::NAN, -99.0]);
    assert_eq!(loaded.get().db[..4], [MAX_DB, 0.0, -MAX_DB, 0.0]);
    loaded.set(Vec::new());
    assert!(loaded.get().is_flat());
}

#[test]
fn test_the_curve_and_its_amount_reach_the_pedal_from_the_parameters_and_from_a_slot() {
    use crate::layout::Layout;
    use crate::slots::{EffectKind, KNOBS, MORE_KNOBS};
    let params = crate::GuitarAmpParams::default();
    assert_eq!(params.eq_match_amt.default_plain_value(), 1.0);
    assert!(params.eq_match_curve.get().is_flat());
    let curve = MatchCurve { db: std::array::from_fn(|band| band as f32 - 10.0) };
    params.eq_match_curve.put(curve);
    let settings = params.settings_on(Layout::of(&params.chain.get()), None);
    assert_eq!((settings.eq.match_curve, settings.eq.match_amount), (curve, 1.0));
    // A slot's EQ reads the same curve and the pedal's amount, and none of its More values
    // for it until the editor gives the More side its third control
    let told = |more: [f32; MORE_KNOBS]| match params.block_settings_from(
        EffectKind::Eq,
        true,
        [0.5; KNOBS],
        more,
        None,
    ) {
        crate::effects::BlockSettings::Eq(eq) => eq,
        other => panic!("{other:?}"),
    };
    for more in [[0.0; MORE_KNOBS], [0.0, 0.0, 1.0], [0.0, 0.0, 0.3]] {
        let slot = told(more);
        assert_eq!((slot.match_curve, slot.match_amount), (curve, 1.0), "{more:?}");
    }
}
