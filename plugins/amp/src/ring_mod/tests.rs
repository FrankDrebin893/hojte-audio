//! What makes the Ring Mod the pedal it is, and what every pedal of `stomp.rs` holds

use super::*;
use crate::stomp::tests::*;
use crate::test_util::*;

fn ring(freq: f32, mix: f32) -> RingModSettings {
    RingModSettings { on: true, freq, mix, ..Default::default() }
}

/// The position of Freq that plays `hz`
fn dial_at(hz: f32) -> f32 {
    (hz / FREQ_HZ[0]).ln() / (FREQ_HZ[1] / FREQ_HZ[0]).ln()
}

/// A note comes out as two, one as far over the tone as it is high and one as far under, and
/// nothing else is there: 80 dB under them, on either side of the amp at every rate, up to a C8
/// against the highest tone
#[test]
fn test_a_note_comes_out_as_two_and_nothing_else() {
    for (note_hz, tone_hz) in [(220.0, 700.0), (440.0, 1000.0), (4186.0, 3900.0)] {
        let settings = ring(dial_at(tone_hz), 1.0);
        let two = [(tone_hz - note_hz).abs() as f64, (tone_hz + note_hz) as f64];
        let mut heard = Vec::new();
        for rate in [176_400.0, 192_000.0, 384_000.0] {
            let note = sine(note_hz, 0.178, rate, (0.4 * rate) as usize);
            heard.push((rate, front_in::<RingModVoice>(settings, &note, rate, 128)));
        }
        for rate in [44_100.0, 48_000.0, 88_200.0, 192_000.0] {
            let note = sine(note_hz, 0.178, rate, (0.4 * rate) as usize);
            heard.push((rate, back_in::<RingModVoice>(settings, &note, rate, 64)));
        }
        for (rate, output) in heard {
            let (levels, rest) = fit_partials(&output[output.len() / 2..], rate, &two);
            assert!(rest < -80.0, "{note_hz} and {tone_hz} Hz at {rate} Hz: {rest:.1} dB");
            let apart = to_db((levels[0] / levels[1]) as f32);
            assert!(apart.abs() < 0.5, "{note_hz} and {tone_hz} Hz: {apart:.1} dB apart");
        }
    }
}

/// The tone is only ever heard through a note: in silence there is none of it
#[test]
fn test_the_tone_is_not_heard_without_a_note() {
    for (freq, sweep) in [(0.0, 0.0), (0.5, 1.0), (1.0, 1.0)] {
        let settings = RingModSettings { sweep, level: 1.0, ..ring(freq, 1.0) };
        let output = back_in::<RingModVoice>(settings, &vec![0.0; 48_000], HOST_RATE, 64);
        assert!(peak(&output) < 1e-9, "{settings:?}: {}", peak(&output));
    }
}

/// Mix goes from the guitar alone, to the bit in front of the amp, to none of it
#[test]
fn test_mix_goes_from_the_guitar_alone_to_none_of_it() {
    let input = power_chords(FRONT_RATE, 0.3);
    let faded = (0.011 * FRONT_RATE) as usize;
    assert_eq!(front::<RingModVoice>(ring(0.5, 0.0), &input)[faded..], input[faded..]);
    let note = sine(440.0, 0.1, FRONT_RATE, 96_000);
    let left = |mix| {
        let output = front::<RingModVoice>(ring(dial_at(1000.0), mix), &note);
        to_db(level_at(&output[19_200..], FRONT_RATE, 440.0) / 0.1)
    };
    let (half, none) = (left(0.5), left(1.0));
    assert!((half + 3.0).abs() < 0.1, "Mix 5: {half:.1} dB");
    assert!(none < -80.0, "Mix 10: {none:.1} dB");
}

/// Held against the guitar, at Level 5, wherever Freq and Mix stand, and with the tone wandering
#[test]
fn test_it_is_about_as_loud_as_switched_off() {
    let riff = at_rms_db(&guitar_di(HOST_RATE), PEDAL_DI_DB);
    let off = loudness_lufs(&[&riff], HOST_RATE);
    let mut settings = Vec::new();
    for freq in 0..=10 {
        for mix in [0.0, 0.25, 0.5, 0.75, 1.0] {
            settings.push(ring(freq as f32 * 0.1, mix));
        }
        for speed in [0.0, 1.0] {
            settings.push(RingModSettings { sweep: 1.0, speed, ..ring(freq as f32 * 0.1, 1.0) });
        }
    }
    let heard = on_all_cores(settings, |played| {
        let output = back_in::<RingModVoice>(played, &riff, HOST_RATE, 512);
        (played, loudness_lufs(&[&output], HOST_RATE) - off)
    });
    for (played, apart) in heard {
        assert!(apart.abs() < 1.0, "{played:?}: {apart:+.1} LU");
    }
}

/// Level turns the whole pedal up and down by 24 dB, and nothing else
#[test]
fn test_level_spans_24_decibels() {
    let note = sine(220.0, 0.1, FRONT_RATE, 38_400);
    let at = |level| {
        let output = front::<RingModVoice>(RingModSettings { level, ..ring(0.5, 0.5) }, &note);
        to_db(rms(&output[9600..]))
    };
    let span = at(1.0) - at(0.0);
    assert!((span - 24.0).abs() < 0.1, "{span:.1} dB");
}

/// A signal that stands still comes out as the tone alone: how high it is at every `1 / rate` of a
/// second, from one time it crosses zero to the next
fn tone_heard(settings: RingModSettings, rate: f32, seconds: f32) -> Vec<f32> {
    let output =
        front_in::<RingModVoice>(settings, &vec![0.1; (seconds * rate) as usize], rate, 128);
    let crossed: Vec<f32> = (1..output.len())
        .filter(|&at| output[at - 1] < 0.0 && output[at] >= 0.0)
        .map(|at| at as f32 - output[at] / (output[at] - output[at - 1]))
        .collect();
    crossed.windows(2).map(|pair| rate / (pair[1] - pair[0])).collect()
}

/// Freq is the tone its tape says, at every rate. With Sweep up it wanders to either side of it,
/// an octave at 10, as often as Speed says
#[test]
fn test_the_tone_is_where_freq_says_and_wanders_as_sweep_and_speed_say() {
    for rate in [176_400.0, 192_000.0, 384_000.0] {
        let heard = tone_heard(ring(dial_at(500.0), 1.0), rate, 0.3);
        let settled = &heard[heard.len() / 2..];
        assert!(settled.iter().all(|hz| (hz - 500.0).abs() < 1.0), "{rate}: {settled:?}");
    }
    for (sweep, lowest, highest) in [(1.0, 250.0, 1000.0), (0.5, 353.6, 707.1)] {
        let speed = 0.5;
        let settings = RingModSettings { sweep, speed, ..ring(dial_at(500.0), 1.0) };
        let times = speed_hz(speed);
        let heard = tone_heard(settings, FRONT_RATE, 4.0 / times);
        let heard = &heard[10..];
        let (low, high) =
            heard.iter().fold((f32::MAX, 0.0f32), |(low, high), &hz| (low.min(hz), high.max(hz)));
        assert!((low / lowest - 1.0).abs() < 0.02, "Sweep {sweep}: down to {low:.0} Hz");
        assert!((high / highest - 1.0).abs() < 0.02, "Sweep {sweep}: up to {high:.0} Hz");
        let turns = heard.windows(2).filter(|pair| pair[0] < 500.0 && pair[1] >= 500.0).count();
        assert!((3..=4).contains(&turns), "Sweep {sweep}: {turns} times in 4 turns");
    }
}

/// Behind the cabinet the right channel hears the tone a quarter turn ahead, so what was
/// multiplied is wide, and the guitar at Mix 0 the same on both
#[test]
fn test_behind_the_cabinet_the_channels_are_a_quarter_turn_apart() {
    let still = vec![0.1; 24_000];
    let (left, right) =
        back_both_in::<RingModVoice>(ring(dial_at(1000.0), 1.0), &still, HOST_RATE, 64);
    let whole: Vec<f32> =
        left.iter().zip(&right).skip(4800).map(|(left, right)| left.hypot(*right)).collect();
    let most = whole.iter().fold(0.0f32, |most, &at| most.max(at));
    let least = whole.iter().fold(f32::MAX, |least, &at| least.min(at));
    assert!(least > 0.1 && most / least < 1.01, "{least} to {most}");
    let input = power_chords(HOST_RATE, 0.2);
    let (left, right) = back_both_in::<RingModVoice>(ring(0.5, 0.0), &input, HOST_RATE, 64);
    assert!(left == right);
}

/// The dials at their ends, all combinations, at Level 5
fn corners() -> Vec<RingModSettings> {
    let bit = |corner: usize, place: usize| ((corner >> place) & 1) as f32;
    (0..24)
        .map(|n| {
            let mix = (n / 8) as f32 * 0.5;
            RingModSettings { sweep: bit(n, 1), speed: bit(n, 2), ..ring(bit(n, 0), mix) }
        })
        .collect()
}

/// It never makes more than twice of what it is given, is always finite, and when a note has
/// ended there is nothing left of it
#[test]
fn test_output_is_bounded_and_silence_stays_silent() {
    for rate in [44_100.0, 192_000.0] {
        let mut input = sine(90.0, 0.5, rate, 9600);
        for (sample, high) in input.iter_mut().zip(sine(1100.0, 0.5, rate, 9600)) {
            *sample += high;
        }
        let most = 2.0 * peak(&input);
        input.extend(vec![0.0; rate as usize]);
        for settings in corners() {
            let output = back_in::<RingModVoice>(settings, &input, rate, 64);
            assert!(output.iter().all(|sample| sample.is_finite()), "{settings:?}");
            assert!(peak(&output) < most, "{settings:?} at {rate} Hz: {}", peak(&output));
            let left = peak(&output[output.len() - 4800..]);
            assert!(left < 1e-6, "{settings:?}: {left} in silence");
        }
    }
}

#[test]
fn test_it_holds_what_every_pedal_does() {
    let played = RingModSettings { sweep: 0.6, speed: 0.7, ..ring(0.6, 0.8) };
    off_leaves_the_signal_alone::<RingModVoice>("Ring Mod");
    switching_does_not_click::<RingModVoice>("Ring Mod", ring(0.5, 0.5));
    does_not_depend_on_the_block_size::<RingModVoice>("Ring Mod", played);
    is_the_same_on_either_side::<RingModVoice>("Ring Mod", played);
    dial_jumps_do_not_click::<RingModVoice>(
        "Ring Mod",
        RingModSettings { speed: 0.0, ..ring(0.0, 0.0) },
        RingModSettings { sweep: 1.0, speed: 1.0, ..ring(1.0, 1.0) },
        |a, b, share| RingModSettings {
            freq: lerp(a.freq, b.freq, share),
            mix: lerp(a.mix, b.mix, share),
            sweep: lerp(a.sweep, b.sweep, share),
            speed: lerp(a.speed, b.speed, share),
            ..a
        },
    );
}
