//! What makes the Bitcrusher the pedal it is, and what every pedal of `stomp.rs` holds

use super::*;
use crate::dsp::filters::{Biquad, BiquadCoeffs};
use crate::stomp::tests::*;
use crate::test_util::*;

fn crusher(bits: f32, rate: f32, mix: f32) -> BitcrusherSettings {
    BitcrusherSettings { on: true, bits, rate, mix, ..Default::default() }
}

/// The position of Rate that looks `hz` times a second
fn rate_dial(hz: f32) -> f32 {
    (hz / RATE_HZ[0]).ln() / (RATE_HZ[1] / RATE_HZ[0]).ln()
}

/// What of `output` is at none of `partials`, in dB against the whole, under 10 kHz: a staircase
/// has its edges far over what is heard
fn rest_db(mut output: Vec<f32>, rate: f32, partials: &[f64]) -> f64 {
    for _ in 0..6 {
        let mut lowpass = Biquad::new();
        lowpass.set(BiquadCoeffs::lowpass(10_000.0, 0.707, rate));
        output.iter_mut().for_each(|sample| *sample = lowpass.process(*sample as f64) as f32);
    }
    fit_partials(&output[output.len() / 2..], rate, partials).1
}

/// A note that fits `part` times into `of` looks, and what comes out of `play` for it that is not
/// the pedal's own, in dB against the whole. All that the crusher makes of such a note lies at the
/// multiples of one frequency: the rest is folding at the host's rate. In f64, as a frequency that
/// is off by a millionth would count as folding too
fn folded_db(
    looks_hz: f32,
    (part, of): (f64, f64),
    rate: f32,
    factor: usize,
    play: impl Fn(BitcrusherSettings, &[f32]) -> Vec<f32>,
    settings: BitcrusherSettings,
) -> f64 {
    let settings = BitcrusherSettings { rate: rate_dial(looks_hz), ..settings };
    // What the pedal works out of the dial, a sample of the rate it crushes at
    let crushed_at = rate * factor as f32;
    let looks = (rate_hz(settings.rate) / crushed_at) as f64 * crushed_at as f64;
    let step_hz = looks / of;
    let turn = std::f64::consts::TAU * step_hz * part / rate as f64;
    let note: Vec<f32> =
        (0..(0.3 * rate) as usize).map(|i| 0.178 * (turn * i as f64 + 0.7).sin() as f32).collect();
    let most = (0.5 * rate as f64 / step_hz) as usize;
    let own: Vec<f64> = (1..=most).map(|number| number as f64 * step_hz).collect();
    rest_db(play(settings, &note), rate, &own)
}

/// What folds is the pedal's own and does not come from the host's rate: under 10 kHz, where the
/// guitar is, everything else is 80 dB or more under the sound at Bits 0 to 5, on either side of
/// the amp at every rate. At Bits 10 it is 70 dB or more under it: as little as one of its 4096
/// steps
#[test]
fn test_its_steps_do_not_fold_at_the_hosts_rate() {
    let mut played = Vec::new();
    for (looks_hz, fits) in [
        (3970.0, (3.0, 8.0)),
        (8890.0, (2.0, 7.0)),
        (19_370.0, (1.0, 5.0)),
        (32_000.0, (3.0, 23.0)),
    ] {
        for bits in [0.0, 0.3, 0.5, 1.0] {
            for (rate, factor) in [(176_400.0, 1), (192_000.0, 1), (384_000.0, 1)] {
                played.push((looks_hz, fits, bits, rate, factor));
            }
            for (rate, factor) in [(44_100.0, 4), (48_000.0, 4), (88_200.0, 2), (192_000.0, 2)] {
                played.push((looks_hz, fits, bits, rate, factor));
            }
        }
    }
    let heard = on_all_cores(played, |(looks_hz, fits, bits, rate, factor)| {
        let play = |settings, note: &[f32]| match factor {
            1 => front_in::<BitcrusherVoice>(settings, note, rate, 128),
            _ => back_in::<BitcrusherVoice>(settings, note, rate, 64),
        };
        let folded = folded_db(looks_hz, fits, rate, factor, play, crusher(bits, 0.0, 1.0));
        (format!("{looks_hz} looks, Bits {bits}, {rate} Hz times {factor}"), bits, folded)
    });
    for (what, bits, folded) in heard {
        let most = if bits > 0.5 { -70.0 } else { -80.0 };
        assert!(folded < most, "{what}: {folded:.1} dB");
    }
}

/// Held against the guitar, at Level 5, wherever Bits, Rate, Mix and Sputter stand. Hi cut takes what
/// it takes: up to 5 LU at 10
#[test]
fn test_it_is_about_as_loud_as_switched_off() {
    let riff = at_rms_db(&guitar_di(HOST_RATE), PEDAL_DI_DB);
    let off = loudness_lufs(&[&riff], HOST_RATE);
    let mut settings = Vec::new();
    for bits in [0.0, 0.1, 0.2, 0.3, 0.5, 1.0] {
        for rate in [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.75, 1.0] {
            for mix in [0.25, 0.5, 0.75, 1.0] {
                settings.push(crusher(bits, rate, mix));
            }
        }
    }
    for bits in [0.0, 0.2, 0.5, 1.0] {
        for rate in [0.0, 0.2, 0.4, 0.7, 1.0] {
            for mix in [0.5, 1.0] {
                for (sputter, high_cut) in [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    let crushed = crusher(bits, rate, mix);
                    settings.push(BitcrusherSettings { sputter, high_cut, ..crushed });
                }
            }
        }
    }
    let heard = on_all_cores(settings, |played| {
        let output = back_in::<BitcrusherVoice>(played, &riff, HOST_RATE, 512);
        (played, loudness_lufs(&[&output], HOST_RATE) - off)
    });
    for (played, apart) in heard {
        let quietest = if played.high_cut > 0.0 { -5.0 } else { -1.0 };
        assert!((quietest..1.0).contains(&apart), "{played:?}: {apart:+.1} LU");
    }
}

/// Few looks fold: a 1 kHz note looked at 1500 times a second comes out at 500 Hz as loud as the
/// two of them are, and looked at 32 000 times at 1 kHz alone
#[test]
fn test_few_looks_fold_a_note_into_another() {
    let note = sine(1000.0, 0.1, FRONT_RATE, 96_000);
    let at = |looks_hz, freq_hz| {
        let settings = crusher(1.0, rate_dial(looks_hz), 1.0);
        to_db(level_at(&front::<BitcrusherVoice>(settings, &note)[48_000..], FRONT_RATE, freq_hz))
    };
    let (folded, played) = (at(1500.0, 500.0), at(1500.0, 1000.0));
    assert!(folded > played, "{folded:.1} dB at 500 Hz, {played:.1} dB at 1 kHz");
    let (folded, played) = (at(32_000.0, 500.0), at(32_000.0, 1000.0));
    assert!(folded < played - 60.0, "{folded:.1} dB at 500 Hz, {played:.1} dB at 1 kHz");
}

/// What is not the note in a held A3, in dB against it
fn dirt_db(settings: BitcrusherSettings, level: f32) -> f64 {
    let note = sine(220.0, level, FRONT_RATE, 96_000);
    rest_db(front::<BitcrusherVoice>(settings, &note), FRONT_RATE, &[220.0])
}

/// The further down Bits is turned the more it buzzes, from next to nothing at 10. Until a note
/// that dies breaks up (Sputter), one 40 dB down buzzes as much as a loud one
#[test]
fn test_fewer_bits_buzz_more_and_as_much_on_a_quiet_note() {
    let at = |bits, level| dirt_db(crusher(bits, 1.0, 1.0), level);
    let heard = [1.0, 0.75, 0.5, 0.25, 0.0].map(|bits| at(bits, 0.3));
    assert!(heard[0] < -60.0, "Bits 10: {:.1} dB", heard[0]);
    assert!(heard.windows(2).all(|pair| pair[1] > pair[0] + 3.0), "{heard:.1?} dB");
    for bits in [0.0, 0.5] {
        let (loud, quiet) = (at(bits, 0.3), at(bits, 0.003));
        assert!((loud - quiet).abs() < 0.1, "Bits {bits}: {loud:.1} and {quiet:.1} dB");
    }
}

/// With Sputter at 10 the steps stay where they are: a loud note is crushed as before, and one that
/// does not reach the first step is gone, as at the end of a note. With Sputter off it is heard
#[test]
fn test_sputter_breaks_up_the_end_of_a_note() {
    let heard = |sputter, level| {
        let note = sine(220.0, level, FRONT_RATE, 96_000);
        let settings = BitcrusherSettings { sputter, ..crusher(0.3, 0.5, 1.0) };
        let output = front::<BitcrusherVoice>(settings, &note);
        to_db(rms(&output[48_000..]).max(1e-9) / rms(&note))
    };
    for (sputter, level) in [(0.0, 0.25), (1.0, 0.25), (0.0, 0.01)] {
        let kept = heard(sputter, level);
        assert!(kept.abs() < 2.0, "Sputter {sputter}, a note of {level}: {kept:.1} dB");
    }
    assert!(heard(1.0, 0.01) < -60.0, "{:.1} dB left", heard(1.0, 0.01));
}

/// Mix goes from the guitar alone, to the bit in front of the amp and three samples late there, to
/// none of it
#[test]
fn test_mix_at_0_is_the_guitar_alone() {
    let input = power_chords(FRONT_RATE, 0.3);
    let faded = (0.011 * FRONT_RATE) as usize;
    let output = front::<BitcrusherVoice>(crusher(0.0, 0.0, 0.0), &input);
    assert_eq!(output[faded..], input[faded - LATE..input.len() - LATE]);
    // All bits and the most looks: what was crushed lies on top of the guitar, so the two add up
    let note = sine(1000.0, 0.1, FRONT_RATE, 96_000);
    let level = |mix| {
        let output = front::<BitcrusherVoice>(crusher(1.0, 1.0, mix), &note);
        to_db(level_at(&output[48_000..], FRONT_RATE, 1000.0) / 0.1)
    };
    let (half, whole) = (level(0.5), level(1.0));
    assert!(half.abs() < 0.3 && whole.abs() < 0.3, "{half:.2} and {whole:.2} dB");
}

/// Hi cut takes the top off what was crushed and leaves the guitar at Mix 0 alone
#[test]
fn test_hi_cut_takes_the_top_off_what_was_crushed() {
    let input = power_chords(FRONT_RATE, 0.5);
    let top = |high_cut, mix| {
        let settings = BitcrusherSettings { high_cut, ..crusher(0.1, 0.5, mix) };
        band_level_db(&front::<BitcrusherVoice>(settings, &input), FRONT_RATE, Some(4000.0), None)
    };
    let (off, half, full) = (top(0.0, 1.0), top(0.5, 1.0), top(1.0, 1.0));
    assert!(half < off - 3.0 && full < half - 5.0, "{off:.1}, {half:.1}, {full:.1} dB");
    assert_eq!(top(0.0, 0.0), top(1.0, 0.0));
}

/// Level turns the whole pedal up and down by 24 dB, and nothing else
#[test]
fn test_level_spans_24_decibels() {
    let note = sine(220.0, 0.1, FRONT_RATE, 38_400);
    let at = |level| {
        let settings = BitcrusherSettings { level, ..crusher(0.5, 0.5, 0.5) };
        to_db(rms(&front::<BitcrusherVoice>(settings, &note)[9600..]))
    };
    let span = at(1.0) - at(0.0);
    assert!((span - 24.0).abs() < 0.1, "{span:.1} dB");
}

/// The dials at their ends, all combinations, at Level 5
fn corners() -> Vec<BitcrusherSettings> {
    let bit = |corner: usize, place: usize| ((corner >> place) & 1) as f32;
    (0..48)
        .map(|n| {
            let mix = (n / 16) as f32 * 0.5;
            let played = crusher(bit(n, 0), bit(n, 1), mix);
            BitcrusherSettings { sputter: bit(n, 2), high_cut: bit(n, 3), ..played }
        })
        .collect()
}

/// It never makes more than three times of what it is given, is always finite, and when a note has
/// ended there is nothing left of it
#[test]
fn test_output_is_bounded_and_silence_stays_silent() {
    for rate in [44_100.0, 192_000.0] {
        let mut input = sine(90.0, 0.5, rate, 9600);
        for (sample, high) in input.iter_mut().zip(sine(1100.0, 0.5, rate, 9600)) {
            *sample += high;
        }
        let most = 3.0 * peak(&input);
        input.extend(vec![0.0; rate as usize]);
        for settings in corners() {
            let output = back_in::<BitcrusherVoice>(settings, &input, rate, 64);
            assert!(output.iter().all(|sample| sample.is_finite()), "{settings:?}");
            assert!(peak(&output) < most, "{settings:?} at {rate} Hz: {}", peak(&output));
            let left = peak(&output[output.len() - 4800..]);
            assert!(left < 1e-6, "{settings:?}: {left} in silence");
        }
    }
}

#[test]
fn test_it_holds_what_every_pedal_does() {
    let played = BitcrusherSettings { sputter: 0.3, high_cut: 0.3, ..crusher(0.3, 0.4, 0.8) };
    off_leaves_the_signal_alone::<BitcrusherVoice>("Bitcrusher");
    switching_does_not_click::<BitcrusherVoice>("Bitcrusher", crusher(0.5, 0.5, 0.5));
    does_not_depend_on_the_block_size::<BitcrusherVoice>("Bitcrusher", played);
    is_the_same_on_either_side::<BitcrusherVoice>("Bitcrusher", played);
    dial_jumps_do_not_click::<BitcrusherVoice>(
        "Bitcrusher",
        crusher(1.0, 1.0, 0.0),
        BitcrusherSettings { sputter: 1.0, high_cut: 1.0, ..crusher(0.0, 0.0, 1.0) },
        |a, b, share| BitcrusherSettings {
            bits: lerp(a.bits, b.bits, share),
            rate: lerp(a.rate, b.rate, share),
            mix: lerp(a.mix, b.mix, share),
            sputter: lerp(a.sputter, b.sputter, share),
            high_cut: lerp(a.high_cut, b.high_cut, share),
            ..a
        },
    );
}
