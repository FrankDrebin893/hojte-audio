//! What both distortion pedals hold, and what makes each of them the pedal it is. The helpers at
//! the top are for the tests of any pedal made of a `Voice` (`ring_mod/tests.rs`,
//! `bitcrusher/tests.rs`)

use super::*;
use crate::buzzsaw::{Buzzsaw, BuzzsawSettings, BuzzsawVoice};
use crate::distortion::{Distortion, DistortionSettings, DistortionVoice};
use crate::dsp::{db_to_gain, lerp};
use crate::test_util::*;

/// A host's rate, and the rate the amp makes of it, which the pedal in front of it is called at
pub const HOST_RATE: f32 = 48_000.0;
pub const FRONT_RATE: f32 = 192_000.0;

fn distortion(dist: f32, tone: f32, level: f32) -> DistortionSettings {
    DistortionSettings { on: true, dist, tone, level, tight: 0.0 }
}

fn buzzsaw(dist: f32, low: f32, high: f32, level: f32) -> BuzzsawSettings {
    BuzzsawSettings { on: true, dist, low, high, level, tight: 0.0 }
}

/// Each pedal as it comes, every dial at 5
const DISTORTION: DistortionSettings =
    DistortionSettings { on: true, dist: 0.5, tone: 0.5, level: 0.5, tight: 0.0 };
const BUZZSAW: BuzzsawSettings =
    BuzzsawSettings { on: true, dist: 0.5, low: 0.5, high: 0.5, level: 0.5, tight: 0.0 };

/// `input` through the pedal in front of the amp, at `rate`, in blocks of `block`
pub fn front_in<V: Voice>(
    settings: V::Settings,
    input: &[f32],
    rate: f32,
    block: usize,
) -> Vec<f32> {
    let mut pedal = Stomp::<V>::new();
    pedal.set_sample_rate(rate, false);
    let mut output = input.to_vec();
    for block in output.chunks_mut(block) {
        pedal.process_mono(&settings, block);
    }
    output
}

pub fn front<V: Voice>(settings: V::Settings, input: &[f32]) -> Vec<f32> {
    front_in::<V>(settings, input, FRONT_RATE, 128)
}

/// `input` through the pedal behind the cabinet, at the host's `rate`: the left channel
pub fn back_in<V: Voice>(
    settings: V::Settings,
    input: &[f32],
    rate: f32,
    block: usize,
) -> Vec<f32> {
    back_both_in::<V>(settings, input, rate, block).0
}

/// `input` on both channels through the pedal behind the cabinet, at the host's `rate`
pub fn back_both_in<V: Voice>(
    settings: V::Settings,
    input: &[f32],
    rate: f32,
    block: usize,
) -> (Vec<f32>, Vec<f32>) {
    let mut pedal = Stomp::<V>::new();
    pedal.set_sample_rate(rate, true);
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (left, right) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        pedal.process_stereo(&settings, left, right);
    }
    (left, right)
}

pub fn off_leaves_the_signal_alone<V: Voice>(name: &str) {
    let input = sine(220.0, 0.3, HOST_RATE, 4800);
    assert_eq!(front::<V>(V::Settings::default(), &input), input, "{name} in front");
    assert_eq!(back_in::<V>(V::Settings::default(), &input, HOST_RATE, 64), input, "{name} behind");
}

#[test]
fn test_switched_off_they_leave_the_signal_alone() {
    off_leaves_the_signal_alone::<DistortionVoice>("Distortion");
    off_leaves_the_signal_alone::<BuzzsawVoice>("Buzzsaw");
}

/// Everything that is not a harmonic of the note at least 80 dB under it, in front of the amp at
/// the rates hosts at 44.1, 48, 96 and 192 kHz give, with the dials where they clip hardest and
/// let the most of the top through
#[test]
fn test_they_do_not_alias_in_front_of_the_amp() {
    for rate in [176_400.0, 192_000.0, 384_000.0] {
        for freq_hz in [1245.0, 4186.0] {
            let len = (0.3 * rate) as usize;
            let note = sine(freq_hz, 0.178, rate, len);
            let heard = [
                ("Distortion 5", front_in::<DistortionVoice>(DISTORTION, &note, rate, 128)),
                (
                    "Distortion 10",
                    front_in::<DistortionVoice>(distortion(1.0, 1.0, 0.5), &note, rate, 128),
                ),
                ("Buzzsaw 5", front_in::<BuzzsawVoice>(BUZZSAW, &note, rate, 128)),
                (
                    "Buzzsaw 10",
                    front_in::<BuzzsawVoice>(buzzsaw(1.0, 0.5, 1.0, 0.5), &note, rate, 128),
                ),
            ];
            for (name, output) in heard {
                let partials = harmonics_of(freq_hz, rate);
                let (_, aliasing) = fit_partials(&output[len / 3..], rate, &partials);
                assert!(aliasing < -80.0, "{name} at {rate} Hz, {freq_hz} Hz: {aliasing:.1} dB");
            }
        }
    }
}

/// The same behind the cabinet, where the pedal raises the host's rate itself
#[test]
fn test_they_do_not_alias_behind_the_cabinet() {
    for rate in [44_100.0, 48_000.0, 88_200.0, 192_000.0] {
        for freq_hz in [1245.0, 4186.0] {
            let len = (0.4 * rate) as usize;
            let note = sine(freq_hz, 0.178, rate, len);
            let heard = [
                (
                    "Distortion",
                    back_in::<DistortionVoice>(distortion(1.0, 1.0, 0.5), &note, rate, 64),
                ),
                ("Buzzsaw", back_in::<BuzzsawVoice>(buzzsaw(1.0, 0.5, 1.0, 0.5), &note, rate, 64)),
            ];
            for (name, output) in heard {
                let partials = harmonics_of(freq_hz, rate);
                let (_, aliasing) = fit_partials(&output[len / 3..], rate, &partials);
                assert!(aliasing < -80.0, "{name} at {rate} Hz, {freq_hz} Hz: {aliasing:.1} dB");
            }
        }
    }
}

/// At Level 5 each is as loud as switched off within 1 LU, wherever its other dials stand, for
/// a guitar at the level it was matched at. With Tight at 10 it is no more than 3 LU quieter: with
/// little Dist, what Tight takes out of the low end is not clipped up again
#[test]
fn test_they_are_about_as_loud_as_switched_off() {
    let riff = at_rms_db(&guitar_di(HOST_RATE), PEDAL_DI_DB);
    let off = loudness_lufs(&[&riff], HOST_RATE);
    let ends = [0.0, 0.5, 1.0];
    let mut settings = Vec::new();
    for dist in ends {
        for tone in ends {
            for tight in [0.0, 1.0] {
                let played = DistortionSettings { tight, ..distortion(dist, tone, 0.5) };
                settings.push((Some(played), None));
            }
        }
        for low in ends {
            for (high, tight) in ends.map(|high| [(high, 0.0), (high, 1.0)]).concat() {
                let played = BuzzsawSettings { tight, ..buzzsaw(dist, low, high, 0.5) };
                settings.push((None, Some(played)));
            }
        }
    }
    let heard = on_all_cores(settings, |played| {
        let output = match played {
            (Some(distortion), _) => back_in::<DistortionVoice>(distortion, &riff, HOST_RATE, 512),
            (_, Some(buzzsaw)) => back_in::<BuzzsawVoice>(buzzsaw, &riff, HOST_RATE, 512),
            _ => unreachable!(),
        };
        (played, loudness_lufs(&[&output], HOST_RATE) - off)
    });
    for (played, apart) in &heard {
        println!("{played:?}: {apart:+.2} LU");
    }
    let off_by_more = heard.iter().filter(|(played, apart)| {
        let tight = played.0.map_or_else(|| played.1.unwrap().tight, |played| played.tight);
        let quietest = if tight > 0.0 { -3.0 } else { -1.0 };
        !(quietest..1.0).contains(apart)
    });
    assert_eq!(off_by_more.count(), 0, "the settings above");
}

/// Level turns the whole pedal up and down by forty decibels, and nothing else
#[test]
fn test_level_spans_forty_decibels() {
    let note = sine(220.0, 0.1, FRONT_RATE, 38_400);
    let (quiet, loud) = (
        front::<DistortionVoice>(distortion(0.5, 0.5, 0.0), &note),
        front::<DistortionVoice>(distortion(0.5, 0.5, 1.0), &note),
    );
    let span = to_db(rms(&loud[9600..]) / rms(&quiet[9600..]));
    assert!((span - 40.0).abs() < 0.1, "Distortion: {span:.1} dB");
    let (quiet, loud) = (
        front::<BuzzsawVoice>(buzzsaw(0.5, 0.5, 0.5, 0.0), &note),
        front::<BuzzsawVoice>(buzzsaw(0.5, 0.5, 0.5, 1.0), &note),
    );
    let span = to_db(rms(&loud[9600..]) / rms(&quiet[9600..]));
    assert!((span - 40.0).abs() < 0.1, "Buzzsaw: {span:.1} dB");
}

pub fn switching_does_not_click<V: Voice>(name: &str, on: V::Settings) {
    let input = sine(220.0, 0.3, HOST_RATE, 48_000);
    let mut pedal = Stomp::<V>::new();
    pedal.set_sample_rate(HOST_RATE, true);
    let (mut left, mut right) = (input.clone(), input.clone());
    for (index, (left, right)) in left.chunks_mut(64).zip(right.chunks_mut(64)).enumerate() {
        let settings = if (250..500).contains(&index) { V::Settings::default() } else { on };
        pedal.process_stereo(&settings, left, right);
    }
    let (off, back) = (250 * 64, 500 * 64);
    let fade = (FADE_MS * 0.001 * HOST_RATE) as usize + 1;
    // Off it is the input again, to the bit, once faded, and on it is heard again
    assert_eq!(left[off + fade..back], input[off + fade..back], "{name}");
    assert!(left[back + fade..] != input[back + fade..], "{name}: not on again");
    let own_step = largest_step(&left[fade..off]).max(largest_step(&input));
    for at in [off, back] {
        let step = largest_step(&left[at - 1..at + fade + 1]);
        assert!(step < own_step * 1.1, "{name}: {step} against {own_step} at {at}");
    }
}

#[test]
fn test_switching_does_not_click() {
    switching_does_not_click::<DistortionVoice>("Distortion", DISTORTION);
    switching_does_not_click::<BuzzsawVoice>("Buzzsaw", BUZZSAW);
}

pub fn dial_jumps_do_not_click<V: Voice>(
    name: &str,
    from: V::Settings,
    to: V::Settings,
    on_the_way: impl Fn(V::Settings, V::Settings, f32) -> V::Settings,
) {
    let input = sine(220.0, 0.2, HOST_RATE, 24_000);
    for (from, to) in [(from, to), (to, from)] {
        let mut pedal = Stomp::<V>::new();
        pedal.set_sample_rate(HOST_RATE, true);
        let (mut left, mut right) = (input.clone(), input.clone());
        for (index, (left, right)) in left.chunks_mut(64).zip(right.chunks_mut(64)).enumerate() {
            pedal.process_stereo(if index < 150 { &from } else { &to }, left, right);
        }
        let at = 150 * 64;
        // The dials pass through what lies between the two, so the steps there count as well
        let between = [0.25, 0.5, 0.75].map(|share| {
            let output = back_in::<V>(on_the_way(from, to, share), &input, HOST_RATE, 64);
            largest_step(&output[9600..])
        });
        let own_step = largest_step(&left[at + 9600..])
            .max(largest_step(&left[600..at]))
            .max(between.into_iter().fold(0.0, f32::max));
        let step = largest_step(&left[at - 1..at + 9600]);
        assert!(step < own_step * 1.1, "{name}: {step} against {own_step}");
    }
}

#[test]
fn test_dial_jumps_do_not_click() {
    dial_jumps_do_not_click::<DistortionVoice>(
        "Distortion",
        distortion(0.0, 0.0, 0.5),
        DistortionSettings { tight: 1.0, ..distortion(1.0, 1.0, 0.5) },
        |a, b, share| DistortionSettings {
            dist: lerp(a.dist, b.dist, share),
            tone: lerp(a.tone, b.tone, share),
            tight: lerp(a.tight, b.tight, share),
            ..a
        },
    );
    dial_jumps_do_not_click::<BuzzsawVoice>(
        "Buzzsaw",
        buzzsaw(0.0, 0.0, 0.0, 0.5),
        BuzzsawSettings { tight: 1.0, ..buzzsaw(1.0, 1.0, 1.0, 0.5) },
        |a, b, share| BuzzsawSettings {
            dist: lerp(a.dist, b.dist, share),
            low: lerp(a.low, b.low, share),
            high: lerp(a.high, b.high, share),
            tight: lerp(a.tight, b.tight, share),
            ..a
        },
    );
}

pub fn does_not_depend_on_the_block_size<V: Voice>(name: &str, settings: V::Settings) {
    let mut input = power_chords(HOST_RATE, 0.25);
    input.extend([0.0; 4801]);
    let whole = back_in::<V>(settings, &input, HOST_RATE, input.len());
    for block in [32, 64, 7, 1] {
        assert!(back_in::<V>(settings, &input, HOST_RATE, block) == whole, "{name}: {block}");
    }
    // In front of the amp the blocks are even, as its oversampling makes them
    let whole = front_in::<V>(settings, &input[..12_000], FRONT_RATE, 128);
    for block in [64, 28, 4] {
        let pieces = front_in::<V>(settings, &input[..12_000], FRONT_RATE, block);
        assert!(pieces == whole, "{name} in front: {block}");
    }
}

#[test]
fn test_output_does_not_depend_on_block_size() {
    does_not_depend_on_the_block_size::<DistortionVoice>("Distortion", distortion(0.8, 0.3, 0.6));
    does_not_depend_on_the_block_size::<BuzzsawVoice>("Buzzsaw", buzzsaw(0.8, 0.3, 0.9, 0.6));
}

/// The dials at their ends, all combinations, each pedal's loudest among them
fn corners() -> (Vec<DistortionSettings>, Vec<BuzzsawSettings>) {
    let bit = |corner: usize, place: usize| ((corner >> place) & 1) as f32;
    let distortions = (0..8)
        .map(|n| DistortionSettings { tight: bit(n, 2), ..distortion(bit(n, 0), bit(n, 1), 1.0) })
        .collect();
    let buzzsaws = (0..16)
        .map(|n| BuzzsawSettings {
            tight: bit(n, 3),
            ..buzzsaw(bit(n, 0), bit(n, 1), bit(n, 2), 1.0)
        })
        .collect();
    (distortions, buzzsaws)
}

/// Whatever goes in, what comes out is finite, and with Level at 5 never over full scale: the
/// clippers hold it
#[test]
fn test_output_is_bounded_and_finite() {
    let (distortions, buzzsaws) = corners();
    for rate in [44_100.0, 192_000.0] {
        // Loud, with a low note and a high one, and a jump
        let mut input = sine(90.0, 4.0, rate, 9600);
        for (sample, high) in input.iter_mut().zip(sine(1100.0, 2.0, rate, 9600)) {
            *sample += high;
        }
        input[4800..].iter_mut().for_each(|sample| *sample = -*sample);
        let faded = (FADE_MS * 0.001 * rate) as usize + 1;
        let holds = |name: &str, output: Vec<f32>| {
            assert!(output.iter().all(|sample| sample.is_finite()), "{name}");
            let peak = peak(&output[faded..]) / db_to_gain(20.0);
            assert!(peak < 1.0, "{name} at {rate} Hz: {peak} at Level 5");
        };
        for &settings in &distortions {
            let output = back_in::<DistortionVoice>(settings, &input, rate, 64);
            holds(&format!("{settings:?}"), output);
        }
        for &settings in &buzzsaws {
            let output = back_in::<BuzzsawVoice>(settings, &input, rate, 64);
            holds(&format!("{settings:?}"), output);
        }
    }
}

/// Nothing in, nothing out: no clipper leaves an offset, and a note that ended has died away
#[test]
fn test_silence_stays_silent() {
    let mut input = sine(110.0, 0.3, HOST_RATE, 9600);
    input.extend([0.0; 48_000]);
    let (distortions, buzzsaws) = corners();
    for settings in distortions {
        let output = back_in::<DistortionVoice>(settings, &input, HOST_RATE, 64);
        let left = peak(&output[48_000..]);
        assert!(left < 1e-4, "{settings:?}: {left} in silence");
    }
    for settings in buzzsaws {
        let output = back_in::<BuzzsawVoice>(settings, &input, HOST_RATE, 64);
        let left = peak(&output[48_000..]);
        assert!(left < 1e-4, "{settings:?}: {left} in silence");
    }
}

/// `power_chords` behind the cabinet and in front of the amp, where the amp has raised the rate
/// already: the same pedal
pub fn is_the_same_on_either_side<V: Voice>(name: &str, settings: V::Settings) {
    let input = power_chords(HOST_RATE, 0.5);
    let behind = back_in::<V>(settings, &input, HOST_RATE, 64);
    let factor = factor_for(HOST_RATE);
    let mut rate = Oversampler::new();
    rate.set_factor(factor);
    let mut high = vec![0.0; input.len() * factor];
    rate.upsample(&input, &mut high);
    let high = front_in::<V>(settings, &high, HOST_RATE * factor as f32, 128);
    let mut front = vec![0.0; input.len()];
    rate.downsample(&high, &mut front);
    // Once both have faded in: behind the cabinet the rate is raised for the pedal alone
    let faded = (2.0 * FADE_MS * 0.001 * HOST_RATE) as usize;
    let apart =
        front[faded..].iter().zip(&behind[faded..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(apart < 1e-3, "{name}: {apart} apart");
}

#[test]
fn test_it_is_the_same_pedal_on_either_side() {
    is_the_same_on_either_side::<DistortionVoice>("Distortion", DISTORTION);
    is_the_same_on_either_side::<BuzzsawVoice>("Buzzsaw", BUZZSAW);
}

/// The two channels behind the cabinet are two pedals: what one plays is not heard in the other
#[test]
fn test_the_channels_do_not_hear_each_other() {
    // The same on both comes out the same
    let (left, right) =
        back_both_in::<DistortionVoice>(DISTORTION, &power_chords(HOST_RATE, 0.2), HOST_RATE, 64);
    assert!(left == right);
    let (left, right) =
        back_both_in::<BuzzsawVoice>(BUZZSAW, &power_chords(HOST_RATE, 0.2), HOST_RATE, 64);
    assert!(left == right);
    let note = sine(220.0, 0.2, HOST_RATE, 9600);
    let (mut left, mut right) = (note.clone(), vec![0.0; 9600]);
    let mut pedal = Distortion::new();
    pedal.set_sample_rate(HOST_RATE, true);
    pedal.process_stereo(&DISTORTION, &mut left, &mut right);
    assert!(rms(&left) > 0.01 && peak(&right) < 1e-6);
    let (mut left, mut right) = (vec![0.0; 9600], note);
    let mut pedal = Buzzsaw::new();
    pedal.set_sample_rate(HOST_RATE, true);
    pedal.process_stereo(&BUZZSAW, &mut left, &mut right);
    assert!(rms(&right) > 0.01 && peak(&left) < 1e-6);
}

/// The distortion of a held `freq_hz` at `level` in dB
fn held_thd_db<V: Voice>(settings: V::Settings, freq_hz: f32, level: f32) -> f32 {
    let note = sine(freq_hz, level, FRONT_RATE, 57_600);
    thd_db(&front::<V>(settings, &note)[19_200..], FRONT_RATE, freq_hz)
}

/// The Distortion goes from a note it leaves clean at Dist 0 to a square one at Dist 10: a held
/// A3 at the level of a guitar's sustain
#[test]
fn test_the_distortions_dist_goes_from_clean_to_a_wall() {
    let at = |dist| held_thd_db::<DistortionVoice>(distortion(dist, 0.5, 0.5), 220.0, 0.045);
    let (none, half, full) = (at(0.0), at(0.5), at(1.0));
    assert!(none < -60.0, "Dist 0: {none:.1} dB");
    assert!((-12.0..-8.5).contains(&half), "Dist 5: {half:.1} dB");
    assert!(full > half + 0.8 && full > -8.5, "Dist 10: {full:.1} dB, Dist 5: {half:.1} dB");
}

/// The Buzzsaw's Dist is how long it holds a note: one that is played is heavy from Dist 0 on,
/// and when it has died away by 20 dB it is as loud as before at Dist 10, and 9 dB or more
/// quieter at Dist 0
#[test]
fn test_the_buzzsaws_dist_is_how_long_it_holds_a_note() {
    let level_db = |dist, level| {
        let note = sine(220.0, level, FRONT_RATE, 57_600);
        to_db(rms(&front::<BuzzsawVoice>(buzzsaw(dist, 0.5, 0.5, 0.5), &note)[19_200..]))
    };
    for dist in [0.0, 0.5, 1.0] {
        let thd = held_thd_db::<BuzzsawVoice>(buzzsaw(dist, 0.5, 0.5, 0.5), 220.0, 0.09);
        assert!(thd > -14.0, "Dist {}: {thd:.1} dB", dist * 10.0);
    }
    let drop = |dist| level_db(dist, 0.09) - level_db(dist, 0.009);
    let (none, half, full) = (drop(0.0), drop(0.5), drop(1.0));
    assert!(
        none > 9.0 && (1.0..5.0).contains(&half) && full < 0.5,
        "{none:.1}, {half:.1}, {full:.1} dB quieter"
    );
}

/// How much louder a tone too quiet to clip comes out at `freq_hz` than at 800 Hz, in dB
fn against_the_mids<V: Voice>(settings: V::Settings, freq_hz: f32) -> f32 {
    let gain = |freq_hz: f32| {
        // Under the Distortion's knee at Dist 10: 62 dB of gain
        let tone = sine(freq_hz, 1e-4, FRONT_RATE, 57_600);
        to_db(rms(&front::<V>(settings, &tone)[19_200..]) / rms(&tone))
    };
    gain(freq_hz) - gain(800.0)
}

/// What the Distortion is made of: the further Dist is turned up, the less of the top goes into
/// the clipping with it, so that it gets thicker and not fizzier
#[test]
fn test_the_distortion_narrows_as_it_is_turned_up() {
    let top = |dist| against_the_mids::<DistortionVoice>(distortion(dist, 1.0, 0.5), 5000.0);
    let (none, half, full) = (top(0.0), top(0.5), top(1.0));
    assert!(half < none - 2.0 && full < half - 4.0, "{none:.1}, {half:.1}, {full:.1} dB");
}

/// Tone goes from dark to bright
#[test]
fn test_tone_goes_from_dark_to_bright() {
    let input = power_chords(FRONT_RATE, 0.5);
    let top = |tone| {
        let output = front::<DistortionVoice>(distortion(0.5, tone, 0.5), &input);
        band_level_db(&output, FRONT_RATE, Some(2000.0), None)
    };
    let (dark, middle, bright) = (top(0.0), top(0.5), top(1.0));
    assert!(
        middle > dark + 3.0 && bright > middle + 1.5,
        "Above 2 kHz: {dark:.1}, {middle:.1}, {bright:.1} dB"
    );
}

/// Tight takes the low end out in front of the clipping: in proportion to the rest, palm mutes
/// lose at least 5 dB under 120 Hz on the Distortion and 3 dB on the Buzzsaw, whose Low puts
/// some of it back
#[test]
fn test_tight_keeps_the_low_end_out_of_the_clipping() {
    let input = at_rms_db(&palm_mutes(FRONT_RATE, 1.5), PEDAL_DI_DB);
    let lows = |output: Vec<f32>| band_level_db(&output, FRONT_RATE, None, Some(120.0));
    let loose = lows(front::<DistortionVoice>(DISTORTION, &input));
    let tight =
        lows(front::<DistortionVoice>(DistortionSettings { tight: 1.0, ..DISTORTION }, &input));
    assert!(tight < loose - 5.0, "Distortion: {loose:.1} to {tight:.1} dB");
    let loose = lows(front::<BuzzsawVoice>(BUZZSAW, &input));
    let tight = lows(front::<BuzzsawVoice>(BuzzsawSettings { tight: 1.0, ..BUZZSAW }, &input));
    assert!(tight < loose - 3.0, "Buzzsaw: {loose:.1} to {tight:.1} dB");
}

/// The Buzzsaw's Low pushes the bottom and its High the upper mids, each by 10 dB or more from 0
/// to 10 against the rest of the sound
#[test]
fn test_low_and_high_push_the_growl_and_the_bite_a_long_way() {
    let input = at_rms_db(&power_chords(FRONT_RATE, 1.0), PEDAL_DI_DB);
    let band = |settings, from, to| {
        let output = front::<BuzzsawVoice>(settings, &input);
        band_level_db(&output, FRONT_RATE, Some(from), Some(to))
    };
    // Against a band the other dial leaves alone, as the whole is held level
    let growl = |low| {
        let settings = buzzsaw(0.5, low, 0.5, 0.5);
        band(settings, 70.0, 150.0) - band(settings, 2500.0, 5000.0)
    };
    let bite = |high| {
        let settings = buzzsaw(0.5, 0.5, high, 0.5);
        band(settings, 800.0, 1500.0) - band(settings, 70.0, 150.0)
    };
    assert!(growl(1.0) > growl(0.0) + 10.0, "Low: {:.1} to {:.1} dB", growl(0.0), growl(1.0));
    assert!(bite(1.0) > bite(0.0) + 10.0, "High: {:.1} to {:.1} dB", bite(0.0), bite(1.0));
}

/// The notch of silence round zero (`CORE` in `buzzsaw.rs`): with Dist up to 5, hum that peaks at
/// -80 dBFS is not heard at all (900 Hz, the middle of the push, is the hardest), nor 150 Hz at
/// -70 dBFS, which the Distortion makes louder. Further up, the gain lifts hum over the notch: at
/// Dist 10 the Buzzsaw holds on to it as well
#[test]
fn test_the_buzzsaw_is_quiet_between_the_notes_with_dist_up_to_the_middle() {
    let hum = |hz, peak_db| sine(hz, db_to_gain(peak_db), FRONT_RATE, 57_600);
    let gain_db = |output: &[f32], hum: &[f32]| to_db(rms(&output[19_200..]) / rms(hum));
    let buzz =
        |dist, hum: &[f32]| gain_db(&front::<BuzzsawVoice>(buzzsaw(dist, 0.5, 0.5, 0.5), hum), hum);
    for (hz, peak_db) in [(50.0, -80.0), (150.0, -80.0), (900.0, -80.0), (150.0, -70.0)] {
        let hum = hum(hz, peak_db);
        for dist in [0.0, 0.25, 0.5] {
            let heard = buzz(dist, &hum);
            assert!(heard < -30.0, "Dist {dist}, {hz} Hz at {peak_db}: {heard:.1} dB");
        }
    }
    let hum = hum(150.0, -80.0);
    assert!(buzz(1.0, &hum) > 20.0, "Dist 1: {:.1} dB", buzz(1.0, &hum));
    let heard = gain_db(&front::<DistortionVoice>(DISTORTION, &hum), &hum);
    assert!(heard > 6.0, "Distortion: {heard:.1} dB");
}
