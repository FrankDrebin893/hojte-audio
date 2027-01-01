use super::*;
use crate::delay::tests as delay_tests;
use crate::delay::{Delay, DelaySettings, FEEDBACK_MAX, TIME_MAX_MS, TIME_MIN_MS};
use crate::test_util::*;
use std::time::Instant;

const SAMPLE_RATE: f32 = 48000.0;
const BLOCK: usize = 64;
/// The rate in front of the amp at a host's 48 kHz
const FRONT_RATE: f32 = 192000.0;

fn new_reverb(sample_rate: f32) -> Reverb {
    let mut reverb = Reverb::new();
    reverb.set_sample_rate(sample_rate);
    reverb
}

fn settings(decay_s: f32, mix: f32) -> ReverbSettings {
    ReverbSettings { on: true, decay_s, mix, ..ReverbSettings::default() }
}

/// `settings` in a voicing
fn voiced(voicing: ReverbVoicing, decay_s: f32, mix: f32) -> ReverbSettings {
    ReverbSettings { voicing, ..settings(decay_s, mix) }
}

fn off() -> ReverbSettings {
    ReverbSettings { on: false, ..settings(0.5, 1.0) }
}

/// Runs a mono signal through in blocks. Returns left and right
fn run_blocks(
    reverb: &mut Reverb,
    settings: &ReverbSettings,
    input: &[f32],
    block: usize,
) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        reverb.process(settings, l, r);
    }
    (left, right)
}

fn run(settings: &ReverbSettings, input: &[f32], sample_rate: f32) -> (Vec<f32>, Vec<f32>) {
    run_blocks(&mut new_reverb(sample_rate), settings, input, BLOCK)
}

fn noise(level: f32, len: usize) -> Vec<f32> {
    let mut noise = Noise::new(5);
    (0..len).map(|_| level * noise.next()).collect()
}

fn seconds(time_s: f32, sample_rate: f32) -> usize {
    (time_s * sample_rate) as usize
}

fn without(output: &[f32], dry: &[f32]) -> Vec<f32> {
    output.iter().zip(dry).map(|(out, dry)| out - dry).collect()
}

/// The tail of a single full-scale sample at mix 1.0, left and right
fn impulse_response(decay_s: f32, sample_rate: f32, len_s: f32) -> (Vec<f32>, Vec<f32>) {
    response_of(ReverbVoicing::Room, decay_s, sample_rate, len_s)
}

/// `impulse_response` of a voicing
fn response_of(
    voicing: ReverbVoicing,
    decay_s: f32,
    sample_rate: f32,
    len_s: f32,
) -> (Vec<f32>, Vec<f32>) {
    let mut input = vec![0.0; seconds(len_s, sample_rate)];
    input[0] = 1.0;
    let (left, right) = run(&voiced(voicing, decay_s, 1.0), &input, sample_rate);
    (without(&left, &input), without(&right, &input))
}

/// Reverb time in the octave around a frequency
fn decay_at(response: &[f32], sample_rate: f32, centre_hz: f32) -> f32 {
    decay_time_s(&octave_band(response, sample_rate, centre_hz), sample_rate, -5.0, -25.0)
}

#[test]
fn test_line_lengths_share_no_factor() {
    for (sample_rate, voicing) in [44100.0, 48000.0, 96000.0, 192000.0]
        .into_iter()
        .flat_map(|rate| ReverbVoicing::ALL.map(|voicing| (rate, voicing)))
    {
        let mut reverb = new_reverb(sample_rate);
        reverb.take_voicing(voicing);
        let tuning = voicing.tuning();
        let lengths: Vec<usize> = reverb.lines[..tuning.line_ms.len()]
            .iter()
            .map(|line| line.delay)
            .chain(reverb.diffusers[..tuning.diffuser_ms.len()].iter().map(|d| d.len))
            .collect();
        for (index, &a) in lengths.iter().enumerate() {
            for &b in &lengths[index + 1..] {
                assert_eq!(gcd(a, b), 1, "{} and {} at {} Hz", a, b, sample_rate);
            }
        }
        // A spring's line is shorter by what its chirp hands over late
        let handed_over = if tuning.springs { CHIRP_STAGES as f32 } else { 0.0 };
        for (line, time_ms) in reverb.lines.iter().zip(tuning.line_ms) {
            let wanted = time_ms * 0.001 * sample_rate - handed_over;
            assert!((line.delay as f32 - wanted).abs() < 0.01 * wanted + 8.0);
        }
    }
}

#[test]
fn test_mixing_keeps_the_energy() {
    let mut lines = [0.3, -0.2, 0.9, 0.1, -0.7, 0.4, 0.0, 0.5];
    let before: f32 = lines.iter().map(|x| x * x).sum();
    mix_lines(&mut lines);
    let after: f32 = lines.iter().map(|x| x * x).sum::<f32>() / LINES as f32;
    assert!((after - before).abs() < 1e-5);
}

#[test]
fn test_decay_time_follows_the_setting() {
    for voicing in ReverbVoicing::ALL {
        for sample_rate in [44100.0, 96000.0] {
            for decay_s in [0.5, 2.0] {
                let (left, right) =
                    response_of(voicing, decay_s, sample_rate, 0.75 * decay_s + 0.3);
                for channel in [&left, &right] {
                    let measured = decay_at(channel, sample_rate, 1000.0);
                    assert!(
                        (measured / decay_s - 1.0).abs() < 0.2,
                        "{voicing:?}, {sample_rate} Hz, set {decay_s} s: {measured} s"
                    );
                }
            }
        }
    }
}

#[test]
fn test_highs_die_faster() {
    // Plate's highs last longer than Room's (#731). Spring has next to none left up there: its
    // bound is only that they do not outlast the middle
    for (voicing, bound) in [
        (ReverbVoicing::Room, 0.35..0.65),
        (ReverbVoicing::Plate, 0.65..0.9),
        (ReverbVoicing::Spring, 0.0..1.0),
    ] {
        let (left, _) = response_of(voicing, 2.0, SAMPLE_RATE, 1.8);
        let (mid, high) =
            (decay_at(&left, SAMPLE_RATE, 1000.0), decay_at(&left, SAMPLE_RATE, 5000.0));
        assert!(bound.contains(&(high / mid)), "{voicing:?}: {mid} s at 1 kHz, {high} s at 5 kHz");
    }
}

#[test]
fn test_tail_has_no_lows_and_starts_after_the_attack() {
    for voicing in ReverbVoicing::ALL {
        // An octave of noise, and how loud its tail is against it
        let tail_of = |centre_hz: f32| {
            let input = octave_band(&noise(0.5, seconds(2.0, SAMPLE_RATE)), SAMPLE_RATE, centre_hz);
            let (left, _) = run(&voiced(voicing, 1.0, 1.0), &input, SAMPLE_RATE);
            let from = seconds(1.0, SAMPLE_RATE);
            to_db(rms(&without(&left, &input)[from..]) / rms(&input[from..]))
        };
        let (low, mid) = (tail_of(62.5), tail_of(500.0));
        assert!(low < mid - 8.0, "{voicing:?}: {low} dB around 62.5 Hz, {mid} dB around 500 Hz");

        let (left, right) = response_of(voicing, 1.0, SAMPLE_RATE, 0.2);
        let start = seconds(0.010, SAMPLE_RATE);
        assert!(peak(&left[..start]) == 0.0 && peak(&right[..start]) == 0.0);
        assert!(peak(&left[start..seconds(0.045, SAMPLE_RATE)]) > 0.0);
    }
}

#[test]
fn test_tail_is_dense_and_does_not_ring() {
    for voicing in ReverbVoicing::ALL {
        let (left, _) = response_of(voicing, 2.0, SAMPLE_RATE, 1.2);
        let window = seconds(0.01, SAMPLE_RATE);
        // 3.0 is noise. Single echoes standing out push it up, a tail that rings on a few
        // tones pulls it down towards 1.5
        let mut values: Vec<f32> =
            left[seconds(0.15, SAMPLE_RATE)..].chunks_exact(window).map(kurtosis).collect();
        values.sort_by(|a, b| a.total_cmp(b));
        let (lowest, median, highest) =
            (values[0], values[values.len() / 2], values[values.len() - 1]);
        assert!(lowest > 1.9 && median > 2.4, "{voicing:?}: {lowest}, median {median}");
        // The echoes of Spring are meant to be heard, so nothing holds them down
        if voicing != ReverbVoicing::Spring {
            assert!(median < 3.6 && highest < 8.0, "{voicing:?}: median {median}, to {highest}");
        }
    }
}

#[test]
fn test_left_and_right_of_the_tail_differ() {
    for voicing in ReverbVoicing::ALL {
        let input = guitar_di(SAMPLE_RATE)[..seconds(3.0, SAMPLE_RATE)].to_vec();
        let (left, right) = run(&voiced(voicing, 2.0, 1.0), &input, SAMPLE_RATE);
        let (tail_left, tail_right) = (without(&left, &input), without(&right, &input));
        assert!(rms(&tail_left) > 0.01);
        let alike = correlation(&tail_left, &tail_right);
        assert!(alike.abs() < 0.3, "{voicing:?}: correlation {alike}");
        let balance = to_db(rms(&tail_left) / rms(&tail_right));
        assert!(balance.abs() < 1.5, "{voicing:?}: left against right {balance} dB");

        // The dry signal is the same on both sides: until the tail starts there is nothing else
        let first = input.iter().position(|sample| sample.abs() >= SILENCE).unwrap();
        let start = first + seconds(0.010, SAMPLE_RATE);
        assert!(first > seconds(0.1, SAMPLE_RATE));
        assert_eq!(left[..start], input[..start]);
        assert_eq!(right[..start], input[..start]);
    }
}

#[test]
fn test_mono_sum_keeps_the_dry_level() {
    for voicing in ReverbVoicing::ALL {
        let input = guitar_di(SAMPLE_RATE)[..seconds(3.0, SAMPLE_RATE)].to_vec();
        let (left, right) = run(&voiced(voicing, 2.0, 1.0), &input, SAMPLE_RATE);
        let mono: Vec<f32> = left.iter().zip(&right).map(|(l, r)| 0.5 * (l + r)).collect();
        let dry = dot(&mono, &input) / dot(&input, &input);
        // The tail of a held note is partly in step with the note itself
        assert!((dry - 1.0).abs() < 0.15, "{voicing:?}: dry signal in the mono sum: {dry}");
        assert!(rms(&mono) >= rms(&input));
    }
}

#[test]
fn test_mix_one_is_wet_but_usable() {
    for voicing in ReverbVoicing::ALL {
        // The tail about as loud as the playing, at every decay
        let input = guitar_di(SAMPLE_RATE)[..seconds(6.0, SAMPLE_RATE)].to_vec();
        for decay_s in [DECAY_MIN_S, 2.0, DECAY_MAX_S] {
            let (left, _) = run(&voiced(voicing, decay_s, 1.0), &input, SAMPLE_RATE);
            let level = to_db(rms(&without(&left, &input)) / rms(&input));
            assert!(
                (-12.0..4.0).contains(&level),
                "{voicing:?}, decay {decay_s} s: tail at {level} dB"
            );
        }
    }
}

#[test]
fn test_tail_at_full_scale_stays_under_the_output_clip() {
    for voicing in ReverbVoicing::ALL {
        // Full-scale noise for 10 s into the longest decay at mix 1.0: the tail alone is
        // rounded off under 1.0 instead of reaching three times that
        let input = noise(1.0, seconds(10.0, SAMPLE_RATE));
        let (left, right) = run(&voiced(voicing, DECAY_MAX_S, 1.0), &input, SAMPLE_RATE);
        for channel in [&left, &right] {
            let tail = peak(&without(channel, &input));
            assert!(tail < 1.0, "Tail at {}", tail);
        }
    }
}

#[test]
fn test_off_is_transparent_once_the_tail_has_died() {
    for voicing in ReverbVoicing::ALL {
        let off = || ReverbSettings { voicing, ..off() };
        let mut reverb = new_reverb(SAMPLE_RATE);
        let input = noise(0.5, seconds(0.2, SAMPLE_RATE));
        run_blocks(&mut reverb, &voiced(voicing, DECAY_MIN_S, 1.0), &input, BLOCK);
        assert!(!reverb.is_idle());

        // Switched off, the tail rings out: 120 dB at this decay is 0.6 s
        let (trail, _) =
            run_blocks(&mut reverb, &off(), &vec![0.0; seconds(0.1, SAMPLE_RATE)], BLOCK);
        assert!(peak(&trail[seconds(0.05, SAMPLE_RATE)..]) > 0.001);
        let (late, _) =
            run_blocks(&mut reverb, &off(), &vec![0.0; seconds(1.4, SAMPLE_RATE)], BLOCK);
        assert!(reverb.is_idle());
        assert!(late[seconds(1.3, SAMPLE_RATE)..].iter().all(|&sample| sample == 0.0));
        assert!(reverb.lines.iter().all(|line| line.buffer.iter().all(|&sample| sample == 0.0)));
        assert!(reverb
            .diffusers
            .iter()
            .all(|diffuser| diffuser.buffer.iter().all(|&sample| sample == 0.0)));

        assert!(reverb.chirp.rows.iter().flatten().flatten().all(|&sample| sample == 0.0));

        let (left, right) = run_blocks(&mut reverb, &off(), &input, BLOCK);
        assert_eq!(left, input);
        assert_eq!(right, input);
        assert!(reverb.is_idle());
    }
}

#[test]
fn test_off_from_the_start_leaves_both_channels_untouched() {
    let mut reverb = new_reverb(SAMPLE_RATE);
    let (mut left, mut right) = (noise(0.5, 4800), sine(330.0, 0.4, SAMPLE_RATE, 4800));
    let (left_in, right_in) = (left.clone(), right.clone());
    reverb.process(&off(), &mut left, &mut right);
    assert_eq!(left, left_in);
    assert_eq!(right, right_in);
}

#[test]
fn test_mix_zero_is_transparent() {
    for voicing in ReverbVoicing::ALL {
        let input = guitar_di(SAMPLE_RATE)[..seconds(1.0, SAMPLE_RATE)].to_vec();
        let (left, right) = run(&voiced(voicing, DECAY_MAX_S, 0.0), &input, SAMPLE_RATE);
        assert_eq!(left, input);
        assert_eq!(right, input);
    }
}

#[test]
fn test_tail_dies_to_exact_silence_and_is_not_slower() {
    for voicing in ReverbVoicing::ALL {
        // Denormal numbers in the tail would make its blocks many times slower
        let mut reverb = new_reverb(SAMPLE_RATE);
        let setting = voiced(voicing, DECAY_MIN_S, 1.0);
        let playing = block_time_us(&mut reverb, &setting, &noise(0.5, seconds(0.25, SAMPLE_RATE)));
        // 100 dB at this decay is half a second: three of these end a little before
        let silence = vec![0.0; seconds(0.13, SAMPLE_RATE)];
        let mut slowest: f64 = 0.0;
        for _ in 0..3 {
            slowest = slowest.max(block_time_us(&mut reverb, &setting, &silence));
        }
        assert!(!reverb.is_idle());
        assert!(
            slowest < playing * SLOWED_DOWN,
            "{:.1} us per block playing, {:.1} us in the tail",
            playing,
            slowest
        );

        let (left, right) =
            run_blocks(&mut reverb, &setting, &vec![0.0; seconds(0.6, SAMPLE_RATE)], BLOCK);
        assert!(reverb.is_idle());
        let end = seconds(0.55, SAMPLE_RATE);
        assert!(left[end..].iter().chain(&right[end..]).all(|&sample| sample == 0.0));
    }
}

#[test]
fn test_decay_change_does_not_click() {
    for voicing in ReverbVoicing::ALL {
        let input = sine(440.0, 0.5, SAMPLE_RATE, seconds(3.0, SAMPLE_RATE));
        // The dry sine and the loudest a tail of it gets
        let limit =
            |output: &[f32]| 1.5 * peak(output) * std::f32::consts::TAU * 440.0 / SAMPLE_RATE;
        for (from_s, to_s) in [(DECAY_MIN_S, DECAY_MAX_S), (DECAY_MAX_S, DECAY_MIN_S), (1.0, 2.0)] {
            let mut reverb = new_reverb(SAMPLE_RATE);
            let half = input.len() / 2;
            let (mut output, _) =
                run_blocks(&mut reverb, &voiced(voicing, from_s, 1.0), &input[..half], BLOCK);
            output.extend(
                run_blocks(&mut reverb, &voiced(voicing, to_s, 1.0), &input[half..], BLOCK).0,
            );
            let step = largest_step(&output[half - 100..]);
            assert!(
                step < limit(&output),
                "{} to {} s: step {} against {}",
                from_s,
                to_s,
                step,
                limit(&output)
            );
            assert_eq!(reverb.decay_s, to_s);
            assert!(reverb.current == reverb.design(to_s));
        }
    }
}

#[test]
fn test_toggling_does_not_click_and_leaves_a_tail() {
    for voicing in ReverbVoicing::ALL {
        let input = sine(440.0, 0.5, SAMPLE_RATE, seconds(1.5, SAMPLE_RATE));
        let on = voiced(voicing, 1.5, 1.0);
        let off = ReverbSettings { on: false, ..on };
        let mut reverb = new_reverb(SAMPLE_RATE);
        let mut output = Vec::new();
        for (index, block) in input.chunks(BLOCK).enumerate() {
            let now = if (index * BLOCK / seconds(0.3, SAMPLE_RATE)).is_multiple_of(2) {
                &on
            } else {
                &off
            };
            output.extend(run_blocks(&mut reverb, now, block, BLOCK).0);
        }
        let limit = 1.5 * peak(&output) * std::f32::consts::TAU * 440.0 / SAMPLE_RATE;
        assert!(largest_step(&output) < limit, "step {} against {}", largest_step(&output), limit);

        let mut reverb = new_reverb(SAMPLE_RATE);
        run_blocks(&mut reverb, &on, &input, BLOCK);
        let (trail, _) =
            run_blocks(&mut reverb, &off, &vec![0.0; seconds(0.5, SAMPLE_RATE)], BLOCK);
        assert!(peak(&trail[seconds(0.3, SAMPLE_RATE)..]) > 0.01);
    }
}

#[test]
fn test_output_does_not_depend_on_block_size() {
    for voicing in ReverbVoicing::ALL {
        // Playing, a silence long enough to fall idle in, playing again, and a new decay
        let mut input = guitar_di(SAMPLE_RATE)[..seconds(0.6, SAMPLE_RATE)].to_vec();
        input.extend(vec![0.0; seconds(1.0, SAMPLE_RATE)]);
        input.extend(noise(0.3, seconds(0.4, SAMPLE_RATE)));
        let half = seconds(1.8, SAMPLE_RATE);
        let pass = |block: usize| {
            let mut reverb = new_reverb(SAMPLE_RATE);
            let (mut left, mut right) =
                run_blocks(&mut reverb, &voiced(voicing, DECAY_MIN_S, 0.8), &input[..half], block);
            let (l, r) = run_blocks(&mut reverb, &voiced(voicing, 1.5, 0.5), &input[half..], block);
            left.extend(l);
            right.extend(r);
            assert!(!reverb.is_idle());
            (left, right)
        };
        let whole = pass(input.len());
        for block in [1, 7, 64, 500] {
            assert!(pass(block) == whole, "block of {}", block);
        }
    }
}

#[test]
fn test_output_is_bounded_at_all_sample_rates() {
    for voicing in ReverbVoicing::ALL {
        for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
            for decay_s in [DECAY_MIN_S, DECAY_MAX_S] {
                let mut signal = noise(1.0, seconds(0.5, sample_rate));
                signal.extend((0..seconds(0.5, sample_rate)).map(|i| {
                    if (i / 100) % 2 == 0 {
                        1.0
                    } else {
                        -1.0
                    }
                }));
                let (left, right) = run(&voiced(voicing, decay_s, 1.0), &signal, sample_rate);
                for channel in [&left, &right] {
                    assert!(channel.iter().all(|sample| sample.is_finite()));
                    assert!(
                        peak(channel) < 8.0,
                        "{voicing:?}, {} Hz, {} s: peak {}",
                        sample_rate,
                        decay_s,
                        peak(channel)
                    );
                }
            }
        }
    }
}

#[test]
fn test_nothing_is_allocated_after_the_sample_rate_is_set() {
    let layout = |reverb: &Reverb| {
        let lines = reverb.lines.iter().map(|line| &line.buffer);
        let diffusers = reverb.diffusers.iter().map(|diffuser| &diffuser.buffer);
        let chirp = &reverb.chirp.rows;
        lines
            .chain(diffusers)
            .map(|buffer| (buffer.as_ptr() as usize, buffer.len(), buffer.capacity()))
            .chain([(chirp.as_ptr() as usize, chirp.len(), chirp.capacity())])
            .collect::<Vec<_>>()
    };
    let mut reverb = new_reverb(192000.0);
    let before = layout(&reverb);
    let input = noise(0.5, 48_000);
    for (index, block) in input.chunks(BLOCK).enumerate() {
        let setting = ReverbSettings {
            on: (index / 100) % 2 == 0,
            voicing: ReverbVoicing::ALL[(index / 30) % 3],
            ..settings([DECAY_MIN_S, DECAY_MAX_S, 1.0][(index / 60) % 3], 1.0)
        };
        run_blocks(&mut reverb, &setting, block, BLOCK);
    }
    reverb.reset();
    assert_eq!(layout(&reverb), before);
}

#[test]
fn test_reset_starts_over() {
    for voicing in ReverbVoicing::ALL {
        let mut reverb = new_reverb(SAMPLE_RATE);
        let input = guitar_di(SAMPLE_RATE)[..seconds(0.5, SAMPLE_RATE)].to_vec();
        let first = run_blocks(&mut reverb, &voiced(voicing, 2.0, 1.0), &input, BLOCK);
        reverb.reset();
        assert!(reverb.is_idle());
        assert!(run_blocks(&mut reverb, &voiced(voicing, 2.0, 1.0), &input, BLOCK) == first);
    }
}

/// Decay 1 s, all wet, with the three More dials at these positions
fn more(pre_delay: f32, tail_low_cut: f32, tail_high_cut: f32) -> ReverbSettings {
    ReverbSettings { pre_delay, tail_low_cut, tail_high_cut, ..settings(1.0, 1.0) }
}

#[test]
fn test_the_more_dials_are_off_under_a_hundredth_and_map_to_their_ends() {
    for dial in [0.0, 0.005, 0.0099] {
        assert_eq!(pre_delay_ms(dial), None);
        assert_eq!((tail_low_cut_hz(dial), tail_high_cut_hz(dial)), (None, None));
    }
    assert_eq!(ReverbSettings::default().pre_delay, 0.0);
    assert_eq!(
        (ReverbSettings::default().tail_low_cut, ReverbSettings::default().tail_high_cut),
        (0.0, 0.0)
    );
    assert!((pre_delay_ms(0.01).unwrap() - 1.0).abs() < 1e-4);
    assert!((pre_delay_ms(1.0).unwrap() - PRE_DELAY_MAX_MS).abs() < 1e-4);
    assert!((tail_low_cut_hz(1.0).unwrap() - 800.0).abs() < 1e-2);
    assert!((tail_high_cut_hz(1.0).unwrap() - 1500.0).abs() < 1e-2);
    assert!((tail_low_cut_hz(0.01).unwrap() - 120.0).abs() < 5.0);
    assert!((tail_high_cut_hz(0.01).unwrap() - 10_000.0).abs() < 300.0);
    // The corners only go one way
    let (mut low, mut high) = (0.0, f32::MAX);
    for step in 1..=100 {
        let dial = step as f32 / 100.0;
        assert!(tail_low_cut_hz(dial).unwrap() > low && tail_high_cut_hz(dial).unwrap() < high);
        (low, high) = (tail_low_cut_hz(dial).unwrap(), tail_high_cut_hz(dial).unwrap());
    }
}

#[test]
fn test_a_dial_under_a_hundredth_is_the_reverb_as_it_was_to_the_bit() {
    let input = guitar_di(SAMPLE_RATE)[..seconds(1.5, SAMPLE_RATE)].to_vec();
    let plain = run(&settings(1.0, 0.6), &input, SAMPLE_RATE);
    let under = ReverbSettings {
        pre_delay: 0.005,
        tail_low_cut: 0.009,
        tail_high_cut: 0.001,
        ..settings(1.0, 0.6)
    };
    assert!(run(&under, &input, SAMPLE_RATE) == plain);
}

#[test]
fn test_the_pre_delay_starts_the_tail_later_and_leaves_the_dry_and_the_decay_alone() {
    let first_tail = |output: &[f32], input: &[f32]| {
        without(output, input).iter().position(|&sample| sample != 0.0).unwrap()
    };
    let mut input = vec![0.0; seconds(2.2, SAMPLE_RATE)];
    input[0] = 1.0;
    let (off, _) = run(&more(0.0, 0.0, 0.0), &input, SAMPLE_RATE);
    let (full, _) = run(&more(1.0, 0.0, 0.0), &input, SAMPLE_RATE);
    let (half, _) = run(&more(0.5, 0.0, 0.0), &input, SAMPLE_RATE);
    let hundred_ms = seconds(0.1, SAMPLE_RATE);
    let (start_off, start_half, start_full) =
        (first_tail(&off, &input), first_tail(&half, &input), first_tail(&full, &input));
    assert!(start_full.abs_diff(start_off + hundred_ms) <= 1, "{start_off} to {start_full}");
    assert!(start_half.abs_diff(start_off + hundred_ms / 2) <= 1, "{start_off} to {start_half}");
    // The dry signal is never delayed: the sample is there at once and nothing else is before
    // the tail
    assert_eq!(full[0], 1.0);
    assert_eq!(full[1..start_full], input[1..start_full]);
    // The tail is as long as it was
    let (tail_off, tail_full) = (without(&off, &input), without(&full, &input));
    for centre_hz in [500.0, 2000.0] {
        let (a, b) = (
            decay_at(&tail_off, SAMPLE_RATE, centre_hz),
            decay_at(&tail_full, SAMPLE_RATE, centre_hz),
        );
        assert!((b / a - 1.0).abs() < 0.1, "{a} s against {b} s around {centre_hz} Hz");
    }
}

/// The tail's level at one frequency with the dials, against the tail without them, in dB
fn tail_change_db(dials: ReverbSettings, freq_hz: f32) -> f32 {
    let input = sine(freq_hz, 0.3, SAMPLE_RATE, seconds(2.0, SAMPLE_RATE));
    let level = |settings: &ReverbSettings| {
        let (left, _) = run(settings, &input, SAMPLE_RATE);
        let from = seconds(1.0, SAMPLE_RATE);
        level_at_fast(&without(&left, &input)[from..], SAMPLE_RATE, freq_hz as f64)
    };
    (20.0 * (level(&dials) / level(&more(0.0, 0.0, 0.0))).log10()) as f32
}

#[test]
fn test_low_cut_takes_the_lows_out_of_the_tail_and_leaves_the_highs() {
    let full = more(0.0, 1.0, 0.0);
    let (at_200, at_2k) = (tail_change_db(full, 200.0), tail_change_db(full, 2000.0));
    assert!(at_200 < -12.0, "{at_200} dB at 200 Hz");
    // A one-pole high-pass (the tail less its low-pass) at its highest corner, 800 Hz, is
    // still 1.1 dB down at 2 kHz
    assert!(at_2k > -1.3, "{at_2k} dB at 2 kHz");
    // The first turn is gentle and it grows with the dial
    let (small, middle) =
        (tail_change_db(more(0.0, 0.1, 0.0), 200.0), tail_change_db(more(0.0, 0.5, 0.0), 200.0));
    assert!(small > middle && middle > at_200, "{small} {middle} {at_200}");
    // The highs have nothing to do with it
    let at_6k = tail_change_db(more(0.0, 1.0, 0.0), 6000.0);
    assert!(at_6k.abs() < 0.8, "{at_6k} dB at 6 kHz");
}

#[test]
fn test_high_cut_darkens_the_tail_and_leaves_the_lows() {
    let full = more(0.0, 0.0, 1.0);
    let (at_6k, at_500) = (tail_change_db(full, 6000.0), tail_change_db(full, 500.0));
    assert!(at_6k < -12.0, "{at_6k} dB at 6 kHz");
    assert!(at_500 > -0.5, "{at_500} dB at 500 Hz");
    let (small, middle) =
        (tail_change_db(more(0.0, 0.0, 0.1), 6000.0), tail_change_db(more(0.0, 0.0, 0.5), 6000.0));
    assert!(small > middle && middle > at_6k, "{small} {middle} {at_6k}");
}

#[test]
fn test_the_cuts_act_on_the_tail_only() {
    // The dry signal is the same with the cuts at full as with them Off, until the tail
    // starts: and a dry sample is never in the tail's filters
    let input = noise(0.5, seconds(0.3, SAMPLE_RATE));
    let (plain, _) = run(&more(0.0, 0.0, 0.0), &input, SAMPLE_RATE);
    let (cut, _) = run(&more(0.0, 1.0, 1.0), &input, SAMPLE_RATE);
    let start = seconds(0.010, SAMPLE_RATE);
    assert_eq!(plain[..start], cut[..start]);
    assert_eq!(cut[..start], input[..start]);
    // With the mix at 0.0 nothing of the tail is left to cut
    let dry = ReverbSettings { mix: 0.0, ..more(1.0, 1.0, 1.0) };
    let (left, right) = run(&dry, &input, SAMPLE_RATE);
    assert!(left == input && right == input);
}

/// How far a tail steps while a dial is turned at `from` to `to` (while a 440 Hz sine plays),
/// against how far it steps when the dial is left where it was and where it goes
fn tail_steps(from: ReverbSettings, to: ReverbSettings, sample_rate: f32) -> (f32, f32) {
    let input = sine(440.0, 0.5, sample_rate, seconds(3.0, sample_rate));
    let half = input.len() / 2;
    let window = half - 100..half + seconds(0.8, sample_rate);
    let step_of = |first: &ReverbSettings, second: &ReverbSettings| {
        let mut reverb = new_reverb(sample_rate);
        let (mut output, _) = run_blocks(&mut reverb, first, &input[..half], BLOCK);
        output.extend(run_blocks(&mut reverb, second, &input[half..], BLOCK).0);
        largest_step(&without(&output, &input)[window.clone()])
    };
    let steady = step_of(&from, &from).max(step_of(&to, &to));
    (step_of(&from, &to), steady)
}

#[test]
fn test_a_dial_turned_while_playing_steps_no_higher_than_the_tail_does_by_itself() {
    let turns = [
        (more(0.0, 0.0, 0.0), more(0.0, 1.0, 0.0)),
        (more(0.0, 1.0, 0.0), more(0.0, 0.0, 0.0)),
        (more(0.0, 0.0, 0.0), more(0.0, 0.0, 1.0)),
        (more(0.0, 0.0, 1.0), more(0.0, 0.0, 0.0)),
        // Off to the first turn and back: nothing steps where a cut comes in
        (more(0.0, 0.0, 0.0), more(0.0, 0.01, 0.01)),
        (more(0.0, 0.01, 0.01), more(0.0, 0.0, 0.0)),
    ];
    for sample_rate in [44100.0, 192000.0] {
        for (from, to) in turns {
            let (turned, steady) = tail_steps(from, to, sample_rate);
            assert!(
                turned <= 1.5 * steady,
                "{sample_rate} Hz, {from:?} to {to:?}: step {turned} against {steady}"
            );
        }
    }
}

/// The pre-delay on its own, a 440 Hz sine through it while the delay moves from `from` to
/// `to` ms: the largest step of what comes out, against the sine's own largest step
fn pre_delay_steps(from_ms: f32, to_ms: f32, sample_rate: f32) -> (f32, f32) {
    let mut reverb = new_reverb(sample_rate);
    reverb.pre_now = from_ms * 0.001 * sample_rate;
    let target = to_ms * 0.001 * sample_rate;
    let input = sine(440.0, 0.5, sample_rate, seconds(2.0, sample_rate));
    let output: Vec<f32> = input.iter().map(|&sample| reverb.pre_stage(sample, target)).collect();
    assert_eq!(reverb.pre_now, target);
    // From where the sine has come through the whole delay
    let from = seconds(from_ms.max(to_ms) * 0.001, sample_rate) + 10;
    (largest_step(&output[from.min(output.len() - 1000)..]), largest_step(&input))
}

#[test]
fn test_the_pre_delay_glide_steps_no_more_than_its_slew_allows_at_every_rate() {
    for sample_rate in [44100.0, 192000.0] {
        for (from, to) in [
            (0.0, 100.0),
            (100.0, 0.0),
            (1.0, 100.0),
            (100.0, 1.0),
            (30.0, 60.0),
            (60.0, 30.0),
            (0.0, 1.0),
        ] {
            let (turned, own) = pre_delay_steps(from, to, sample_rate);
            // A read point that moves by the slew against the signal turns its steps up or
            // down by that much, no more
            let limit = (1.0 + PRE_DELAY_SLEW) * own * 1.001;
            assert!(
                turned <= limit,
                "{sample_rate} Hz, {from} to {to} ms: step {turned} against {own}"
            );
            // The way up reads slower than the signal does: no step is larger than its own
            if to > from {
                assert!(
                    turned <= own * 1.001,
                    "{sample_rate} Hz, {from} to {to} ms: step {turned} against {own}"
                );
            }
        }
    }
}

#[test]
fn test_a_pre_delay_turned_while_playing_does_not_click_in_the_whole_output() {
    for sample_rate in [44100.0, 192000.0] {
        let input = sine(440.0, 0.5, sample_rate, seconds(3.0, sample_rate));
        let half = input.len() / 2;
        for (from, to) in [(0.0, 1.0), (1.0, 0.0), (0.2, 0.9), (0.9, 0.2), (0.0, 0.01)] {
            let mut reverb = new_reverb(sample_rate);
            let (mut output, _) =
                run_blocks(&mut reverb, &more(from, 0.0, 0.0), &input[..half], BLOCK);
            output.extend(run_blocks(&mut reverb, &more(to, 0.0, 0.0), &input[half..], BLOCK).0);
            let limit = 1.5 * peak(&output) * std::f32::consts::TAU * 440.0 / sample_rate;
            let step = largest_step(&output[half - 100..]);
            assert!(step < limit, "{sample_rate} Hz, {from} to {to}: step {step} against {limit}");
        }
    }
}

#[test]
fn test_the_pre_delay_glides_to_where_it_is_set_and_a_cut_that_comes_in_does_not_step() {
    let mut reverb = new_reverb(SAMPLE_RATE);
    let input = sine(440.0, 0.5, SAMPLE_RATE, seconds(1.5, SAMPLE_RATE));
    run_blocks(&mut reverb, &more(1.0, 0.0, 0.0), &input[..seconds(0.5, SAMPLE_RATE)], BLOCK);
    assert!((reverb.pre_now - 0.1 * SAMPLE_RATE).abs() < 0.01, "{}", reverb.pre_now);
    // Off again: the read point comes back to 0.0 by itself, at no more than a quarter of a
    // sample a sample, and then the buffer is out of the way
    run_blocks(&mut reverb, &more(0.0, 0.0, 0.0), &input[..seconds(0.1, SAMPLE_RATE)], BLOCK);
    assert!(reverb.pre_now > 0.0);
    run_blocks(&mut reverb, &more(0.0, 0.0, 0.0), &input[..seconds(0.5, SAMPLE_RATE)], BLOCK);
    assert_eq!(reverb.pre_now, 0.0);
    // A cut at its first turn is as good as nothing, and then it grows
    let first = tail_change_db(more(0.0, 0.01, 0.01), 200.0).abs();
    assert!(first < 0.05, "{first} dB at the first turn");
}

#[test]
fn test_with_all_three_dials_at_full_the_tail_still_dies_to_exact_silence_and_the_reverb_goes_idle()
{
    let mut reverb = new_reverb(SAMPLE_RATE);
    let setting = more(1.0, 1.0, 1.0);
    let setting = ReverbSettings { decay_s: DECAY_MIN_S, ..setting };
    run_blocks(&mut reverb, &setting, &noise(0.5, seconds(0.25, SAMPLE_RATE)), BLOCK);
    assert!(!reverb.is_idle());
    let (left, right) =
        run_blocks(&mut reverb, &setting, &vec![0.0; seconds(1.4, SAMPLE_RATE)], BLOCK);
    assert!(reverb.is_idle());
    let end = seconds(1.2, SAMPLE_RATE);
    assert!(left[end..].iter().chain(&right[end..]).all(|&sample| sample == 0.0));
    // And it is as idle as ever: the next block comes out as it goes in with the reverb off
    let input = noise(0.5, 4800);
    let (left, _) = run_blocks(&mut reverb, &off(), &input, BLOCK);
    assert_eq!(left, input);
}

#[test]
fn test_what_waits_in_the_pre_delay_is_not_lost_when_the_reverb_falls_idle() {
    // A burst, and a second burst that goes into the pre-delay just before the reverb would
    // fall idle: it is heard when it comes out, the reverb does not drop it
    let setting = ReverbSettings { decay_s: DECAY_MIN_S, ..more(0.5, 0.0, 0.0) };
    let burst = |at_ms: f32, input: &mut Vec<f32>| {
        let at = seconds(at_ms * 0.001, SAMPLE_RATE);
        input[at..at + seconds(0.01, SAMPLE_RATE)]
            .copy_from_slice(&noise(0.5, seconds(0.01, SAMPLE_RATE)));
    };
    let mut probe = vec![0.0; seconds(2.0, SAMPLE_RATE)];
    burst(0.0, &mut probe);
    let mut reverb = new_reverb(SAMPLE_RATE);
    let mut idle_at = None;
    for (index, sample) in probe.iter().enumerate() {
        let (mut left, mut right) = ([*sample], [*sample]);
        reverb.process(&setting, &mut left, &mut right);
        if reverb.is_idle() && idle_at.is_none() && index > seconds(0.05, SAMPLE_RATE) {
            idle_at = Some(index);
        }
    }
    let idle_at = idle_at.expect("the reverb falls idle");
    let mut input = vec![0.0; seconds(2.0, SAMPLE_RATE)];
    burst(0.0, &mut input);
    let second = idle_at - seconds(0.03, SAMPLE_RATE);
    burst(second as f32 * 1000.0 / SAMPLE_RATE, &mut input);
    let mut reverb = new_reverb(SAMPLE_RATE);
    let mut output = Vec::new();
    for sample in &input {
        let (mut left, mut right) = ([*sample], [*sample]);
        reverb.process(&setting, &mut left, &mut right);
        output.push(left[0]);
    }
    // The second burst is out of the pre-delay 50 ms after it went in, and its tail follows
    let tail = without(&output, &input);
    let from = second + seconds(0.05 + 0.02, SAMPLE_RATE);
    assert!(
        peak(&tail[from..from + seconds(0.1, SAMPLE_RATE)]) > 1e-3,
        "no tail after the second burst"
    );
}

#[test]
fn test_the_output_with_the_three_dials_on_does_not_depend_on_the_block_size() {
    let mut input = guitar_di(SAMPLE_RATE)[..seconds(0.6, SAMPLE_RATE)].to_vec();
    input.extend(vec![0.0; seconds(1.0, SAMPLE_RATE)]);
    input.extend(noise(0.3, seconds(0.4, SAMPLE_RATE)));
    let half = seconds(1.8, SAMPLE_RATE);
    let pass = |block: usize| {
        let mut reverb = new_reverb(SAMPLE_RATE);
        let (mut left, mut right) =
            run_blocks(&mut reverb, &more(0.7, 0.4, 0.6), &input[..half], block);
        let (l, r) = run_blocks(&mut reverb, &more(0.3, 0.9, 0.2), &input[half..], block);
        left.extend(l);
        right.extend(r);
        (left, right)
    };
    let whole = pass(input.len());
    for block in [1, 7, 64, 500] {
        assert!(pass(block) == whole, "block of {}", block);
    }
}

#[test]
fn test_the_more_dials_allocate_nothing_when_they_move() {
    let mut reverb = new_reverb(192000.0);
    let before = reverb.buffers();
    let input = noise(0.5, 48_000);
    for (index, block) in input.chunks(BLOCK).enumerate() {
        let dial = (index % 40) as f32 / 40.0;
        let setting = ReverbSettings {
            on: (index / 100) % 2 == 0,
            ..more(dial, 1.0 - dial, (dial * 3.0) % 1.0)
        };
        run_blocks(&mut reverb, &setting, block, BLOCK);
    }
    reverb.reset();
    assert_eq!(reverb.buffers(), before);
}

/// Median time to process one block, in microseconds
fn block_time_us(reverb: &mut Reverb, settings: &ReverbSettings, input: &[f32]) -> f64 {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    let mut times: Vec<f64> = left
        .chunks_mut(BLOCK)
        .zip(right.chunks_mut(BLOCK))
        .map(|(l, r)| {
            let start = Instant::now();
            reverb.process(settings, l, r);
            start.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    times[times.len() / 2]
}

/// Delay, then reverb, as the chain runs them
fn run_both(
    delay: &mut Delay,
    reverb: &mut Reverb,
    delay_settings: &DelaySettings,
    reverb_settings: &ReverbSettings,
    input: &[f32],
) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
        delay.process(delay_settings, l, r);
        reverb.process(reverb_settings, l, r);
    }
    (left, right)
}

fn new_delay(sample_rate: f32) -> Delay {
    let mut delay = Delay::new();
    delay.set_sample_rate(sample_rate);
    delay
}

/// Level at one frequency, by correlation with a sine and a cosine
fn level_at_fast(signal: &[f32], sample_rate: f32, freq_hz: f64) -> f64 {
    let step = TAU * freq_hz / sample_rate as f64;
    let (mut sine, mut cosine) = (0.0, 0.0);
    for (index, sample) in signal.iter().enumerate() {
        let (s, c) = (index as f64 * step).sin_cos();
        sine += *sample as f64 * s;
        cosine += *sample as f64 * c;
    }
    2.0 * sine.hypot(cosine) / signal.len() as f64
}

/// How loud the tail of a recording of playing is, both sides together, in dB against it
fn tail_level_db(input: &[f32], voicing: ReverbVoicing, decay_s: f32, mix: f32) -> f32 {
    tail_level_at_db(input, SAMPLE_RATE, voicing, decay_s, mix)
}

/// `tail_level_db` at any rate
fn tail_level_at_db(
    input: &[f32],
    sample_rate: f32,
    voicing: ReverbVoicing,
    decay_s: f32,
    mix: f32,
) -> f32 {
    let (left, right) = run(&voiced(voicing, decay_s, mix), input, sample_rate);
    let (left, right) = (without(&left, input), without(&right, input));
    to_db((0.5 * (dot(&left, &left) + dot(&right, &right)) / dot(input, input)).sqrt())
}

/// `tail_level_db` of the pedal in front of the amp, where it has one channel and the oversampled
/// rate. `input` is a recording at that rate
fn front_tail_level_db(
    input: &[f32],
    front_rate: f32,
    voicing: ReverbVoicing,
    decay_s: f32,
    mix: f32,
) -> f32 {
    let mut pedal = ReverbEffect::new();
    pedal.set_sample_rate(Rates { host: SAMPLE_RATE, oversampled: front_rate });
    let mut output = input.to_vec();
    for block in output.chunks_mut(BLOCK) {
        pedal.process_front(&voiced(voicing, decay_s, mix), block);
    }
    let tail = without(&output, input);
    to_db((dot(&tail, &tail) / dot(input, input)).sqrt())
}

/// How loud the octaves around 1 and 8 kHz are in the tail of one sample, in dB
fn tail_octaves_db(voicing: ReverbVoicing, decay_s: f32) -> [f32; 2] {
    let (left, _) = response_of(voicing, decay_s, SAMPLE_RATE, decay_s);
    [1000.0, 8000.0].map(|centre_hz| to_db(rms(&octave_band(&left, SAMPLE_RATE, centre_hz))))
}

/// The level of a response around a frequency over time: an octave of it, squared and smoothed
/// over 2 ms
fn envelope(response: &[f32], sample_rate: f32, centre_hz: f32) -> Vec<f32> {
    let coeff = crate::dsp::smoothing_coeff(1.0, sample_rate);
    let (mut once, mut twice) = (0.0, 0.0);
    octave_band(response, sample_rate, centre_hz)
        .iter()
        .map(|sample| {
            once += coeff * (sample * sample - once);
            twice += coeff * (once - twice);
            twice
        })
        .collect()
}

/// When the first echo of a spring arrives at a frequency, in ms: how much later than a short
/// swell of that tone (15 ms wide) its middle comes out of the shortest spring
fn first_echo_ms(sample_rate: f32, freq_hz: f32) -> f32 {
    let mut reverb = new_reverb(sample_rate);
    reverb.take_voicing(ReverbVoicing::Spring);
    reverb.tick(1.5);
    let at = 0.012 * sample_rate;
    let swell: Vec<f32> = sine(freq_hz, 1.0, sample_rate, seconds(0.055, sample_rate))
        .iter()
        .enumerate()
        .map(|(index, sample)| {
            let away = (index as f32 - at) / (0.004 * sample_rate);
            sample * (-away * away).exp()
        })
        .collect();
    let echo: Vec<f32> = swell
        .iter()
        .map(|&sample| {
            reverb.springs(sample as f64);
            let newest = usize::from(!reverb.chirp.odd);
            reverb.chirp.given[newest][CHIRP_STAGES][0]
        })
        .collect();
    1000.0 * (middle_of(&echo) - middle_of(&swell)) as f32 / sample_rate
}

/// The middle of a signal's energy, in samples from its start
fn middle_of(signal: &[f32]) -> f64 {
    let (mut moment, mut energy) = (0.0f64, 0.0f64);
    for (at, sample) in signal.iter().enumerate() {
        let power = (*sample as f64).powi(2);
        moment += at as f64 * power;
        energy += power;
    }
    moment / energy
}

/// How a tail repeats: the time after which its level (of the octave around 500 Hz, its fall
/// taken out) is most like itself again, from 10 to 60 ms, and how like, 1.0 being the same
fn repeat_of(voicing: ReverbVoicing, decay_s: f32) -> (f32, f32) {
    let (left, _) = response_of(voicing, decay_s, SAMPLE_RATE, 0.25);
    let level: Vec<f32> = envelope(&left, SAMPLE_RATE, 500.0)
        .iter()
        .enumerate()
        .step_by(48)
        .skip(20)
        .map(|(at, level)| {
            to_db(level.sqrt()).max(-120.0) + 60.0 * at as f32 / (decay_s * SAMPLE_RATE)
        })
        .collect();
    let mean = level.iter().sum::<f32>() / level.len() as f32;
    let level: Vec<f32> = level.iter().map(|now| now - mean).collect();
    (10..=60)
        .map(|lag| (lag as f32, correlation(&level[..level.len() - lag], &level[lag..])))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}

/// The recordings the level of a voicing is held on, by name
fn played(sample_rate: f32) -> [(&'static str, Vec<f32>); 3] {
    [
        ("phrase", guitar_di(sample_rate)),
        ("clean", clean_di(sample_rate)),
        ("chords", power_chords(sample_rate, 4.0)),
    ]
}

/// The three voicings at the same Mix and Decay are as loud as each other: a voicing is not a
/// volume control (#731)
#[test]
fn test_every_voicing_is_as_loud_as_room() {
    for (name, input) in played(SAMPLE_RATE) {
        for (decay_s, mix) in
            [(DECAY_MIN_S, 1.0), (0.5, 0.2), (1.5, 0.2), (1.5, 1.0), (3.0, 0.5), (DECAY_MAX_S, 1.0)]
        {
            let room = tail_level_db(&input, ReverbVoicing::Room, decay_s, mix);
            for voicing in [ReverbVoicing::Plate, ReverbVoicing::Spring] {
                let against = tail_level_db(&input, voicing, decay_s, mix) - room;
                assert!(
                    against.abs() <= 1.5,
                    "{voicing:?}, {name}, decay {decay_s} s, mix {mix}: {against} dB against Room"
                );
            }
        }
    }
}

/// The same in front of the amp, where the two sides of the tail become one channel (#731): heard
/// as on two, half of a voicing's lines would cancel there. At the amp's rate for a host at 44.1
/// kHz as well, since the lines are a few samples longer or shorter at each
#[test]
fn test_every_voicing_is_as_loud_as_room_in_front_of_the_amp() {
    let settings = [(DECAY_MIN_S, 0.2), (1.5, 0.2), (1.5, 1.0), (DECAY_MAX_S, 0.2)];
    for front_rate in [176_400.0, FRONT_RATE] {
        for (name, input) in played(front_rate) {
            for (decay_s, mix) in settings {
                let level =
                    |voicing| front_tail_level_db(&input, front_rate, voicing, decay_s, mix);
                let room = level(ReverbVoicing::Room);
                for voicing in [ReverbVoicing::Plate, ReverbVoicing::Spring] {
                    let against = level(voicing) - room;
                    assert!(
                        against.abs() <= 1.5,
                        "{voicing:?}, {name}, {front_rate} Hz, decay {decay_s} s, mix {mix}: {against} dB"
                    );
                }
            }
        }
    }
}

/// Plate is the bright one and full sooner than Room, Spring has little left above 5 kHz
#[test]
fn test_plate_is_brighter_than_room_and_spring_is_darker() {
    for decay_s in [0.5, 1.5, 4.0] {
        let [room, plate, spring] =
            ReverbVoicing::ALL.map(|voicing| tail_octaves_db(voicing, decay_s));
        let brighter = (plate[1] - plate[0]) - (room[1] - room[0]);
        assert!(brighter >= 4.0, "decay {decay_s} s: Plate's top {brighter} dB over Room's");
        let darker = room[1] - spring[1];
        assert!(darker >= 10.0, "decay {decay_s} s: Spring {darker} dB under Room at 8 kHz");
    }
    // Single echoes stand out of Room 20 ms in, and of Plate no more
    let early = |voicing| {
        let (left, _) = response_of(voicing, 2.0, SAMPLE_RATE, 0.1);
        kurtosis(&left[seconds(0.02, SAMPLE_RATE)..seconds(0.03, SAMPLE_RATE)])
    };
    let (room, plate) = (early(ReverbVoicing::Room), early(ReverbVoicing::Plate));
    assert!(plate < 6.0 && plate < 0.5 * room, "Plate {plate}, Room {room}");
}

/// What makes Spring a spring: a bounce that comes back every 25 to 45 ms, and the lows of it
/// before the highs
#[test]
fn test_spring_bounces_and_drips() {
    for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0, 384000.0] {
        let mut reverb = new_reverb(sample_rate);
        reverb.take_voicing(ReverbVoicing::Spring);
        // Every spring by itself, from the lows to where the top is cut
        for line in &reverb.lines[..SPRINGS] {
            for freq_hz in [200.0, 500.0, 1000.0, 3000.0] {
                let round = line.delay as f64 + reverb.chirp.delay_at(freq_hz, sample_rate);
                let round_ms = 1000.0 * round / sample_rate as f64;
                assert!(
                    (25.0..=45.0).contains(&round_ms),
                    "{sample_rate} Hz: {round_ms} ms round a spring at {freq_hz} Hz"
                );
            }
        }
        let [low, high] = [500.0, 3000.0].map(|hz| first_echo_ms(sample_rate, hz));
        assert!(
            high - low >= 3.0,
            "{sample_rate} Hz: 500 Hz after {low} ms, 3 kHz after {high} ms"
        );
    }
    // And it is heard in the tail of all four
    let (every_ms, alike) = repeat_of(ReverbVoicing::Spring, 2.0);
    assert!((25.0..=45.0).contains(&every_ms) && alike > 0.4, "{every_ms} ms, {alike}");
}

/// The chirp holds a frequency back as long as `delay_at` says, and passes them all alike
#[test]
fn test_the_chirp_delays_what_it_says_and_changes_no_level() {
    for sample_rate in [44100.0, 96000.0] {
        for freq_hz in [300.0, 1000.0, 3000.0] {
            let mut chirp = Chirp::new();
            chirp.set_sample_rate(sample_rate);
            let input = sine(freq_hz, 0.5, sample_rate, seconds(0.4, sample_rate));
            let output: Vec<f32> =
                input.iter().map(|&x| chirp.process([x; SPRINGS]).0[1]).collect();
            let half = input.len() / 2;
            let level = to_db(rms(&output[half..]) / rms(&input[half..]));
            assert!(level.abs() < 0.05, "{level} dB at {freq_hz} Hz");

            // A short swell of the tone: its middle comes out that much later
            let swell: Vec<f32> = (0..input.len())
                .map(|at| {
                    let away = (at as f32 - half as f32) / (0.02 * sample_rate);
                    input[at] * (-away * away).exp()
                })
                .collect();
            let mut chirp = Chirp::new();
            chirp.set_sample_rate(sample_rate);
            let output: Vec<f32> =
                swell.iter().map(|&x| chirp.process([x; SPRINGS]).0[3]).collect();
            let (late, said) = (
                middle_of(&output) - middle_of(&swell),
                chirp.delay_at(freq_hz as f64, sample_rate),
            );
            assert!(
                (late / said - 1.0).abs() < 0.03,
                "{sample_rate} Hz, {freq_hz} Hz: {late} samples late, {said} said"
            );
        }
    }
}

/// Pre-delay, Low cut and High cut work on every voicing (#731)
#[test]
fn test_the_more_dials_work_on_every_voicing() {
    for voicing in ReverbVoicing::ALL {
        let dialled =
            |pre_delay, low, high| ReverbSettings { voicing, ..more(pre_delay, low, high) };
        let plain = dialled(0.0, 0.0, 0.0);
        let change_db = |dials: &ReverbSettings, freq_hz: f32| {
            let input = sine(freq_hz, 0.3, SAMPLE_RATE, seconds(2.0, SAMPLE_RATE));
            let level = |settings: &ReverbSettings| {
                let (left, _) = run(settings, &input, SAMPLE_RATE);
                let tail = without(&left, &input);
                level_at_fast(&tail[seconds(1.0, SAMPLE_RATE)..], SAMPLE_RATE, freq_hz as f64)
            };
            20.0 * (level(dials) / level(&plain)).log10()
        };
        let low = change_db(&dialled(0.0, 1.0, 0.0), 200.0);
        assert!(low < -12.0, "{voicing:?}: Low cut {low} dB at 200 Hz");
        let high = change_db(&dialled(0.0, 0.0, 1.0), 6000.0);
        assert!(high < -11.5, "{voicing:?}: High cut {high} dB at 6 kHz");

        let mut input = vec![0.0; seconds(0.3, SAMPLE_RATE)];
        input[0] = 1.0;
        let start = |settings: &ReverbSettings| {
            let (left, _) = run(settings, &input, SAMPLE_RATE);
            without(&left, &input).iter().position(|&sample| sample != 0.0).unwrap()
        };
        let later = start(&dialled(1.0, 0.0, 0.0)) - start(&plain);
        assert!(later.abs_diff(seconds(0.1, SAMPLE_RATE)) <= 1, "{voicing:?}: {later}");
    }
}

/// Every voicing to the other two
fn changes() -> Vec<(ReverbVoicing, ReverbVoicing)> {
    let pairs = ReverbVoicing::ALL.into_iter().flat_map(|a| ReverbVoicing::ALL.map(|b| (a, b)));
    pairs.filter(|(a, b)| a != b).collect()
}

/// The tail of a held note through a change of voicing, against the tails of the two voicings by
/// themselves from where the note starts: a new tail builds from silence, as one does there
#[test]
fn test_a_change_of_voicing_while_sounding_steps_no_higher_than_the_tail_itself() {
    for sample_rate in [44100.0, 192000.0] {
        let input = sine(440.0, 0.5, sample_rate, seconds(2.0, sample_rate));
        let half = input.len() / 2;
        let own = ReverbVoicing::ALL.map(|voicing| {
            let (left, _) = run(&voiced(voicing, 1.0, 1.0), &input, sample_rate);
            largest_step(&without(&left, &input))
        });
        for (from, to) in changes() {
            let mut reverb = new_reverb(sample_rate);
            let (mut left, _) =
                run_blocks(&mut reverb, &voiced(from, 1.0, 1.0), &input[..half], BLOCK);
            left.extend(run_blocks(&mut reverb, &voiced(to, 1.0, 1.0), &input[half..], BLOCK).0);
            let turned = largest_step(&without(&left, &input)[half - 100..]);
            let itself = own[from as usize].max(own[to as usize]);
            assert!(
                turned <= itself,
                "{sample_rate} Hz, {from:?} to {to:?}: step {turned} against {itself}"
            );
        }
    }
}

/// A change fades the tail out over 10 ms, and the new voicing builds from silence: what follows
/// has nothing of the old tail in it
#[test]
fn test_a_change_of_voicing_drops_the_tail_and_builds_from_silence() {
    let fade = seconds(0.001 * FADE_MS, SAMPLE_RATE);
    for (from, to) in changes() {
        let (from, to) = (voiced(from, 2.0, 1.0), voiced(to, 2.0, 1.0));
        let mut reverb = new_reverb(SAMPLE_RATE);
        run_blocks(&mut reverb, &from, &noise(0.5, seconds(0.5, SAMPLE_RATE)), BLOCK);
        // Silence goes in: the old tail is gone after the fade, and the reverb falls idle
        let silence = vec![0.0; seconds(0.3, SAMPLE_RATE)];
        let (left, right) = run_blocks(&mut reverb, &to, &silence, BLOCK);
        let (early, late) = (peak(&left[..fade / 4]), peak(&left[3 * fade / 4..fade]));
        assert!(early > 0.05 && late < 0.5 * early, "{early} to {late}");
        for channel in [&left, &right] {
            assert!(channel[fade + 2..].iter().all(|&sample| sample == 0.0), "{from:?} {to:?}");
        }
        assert!(reverb.is_idle() && reverb.voicing == to.voicing);
        // What is played from here on is played by a reverb that never was another voicing
        let played = guitar_di(SAMPLE_RATE)[..seconds(0.5, SAMPLE_RATE)].to_vec();
        let output = run_blocks(&mut reverb, &to, &played, BLOCK);
        assert!(output == run(&to, &played, SAMPLE_RATE), "{from:?} {to:?}");
    }
}

/// A pedal that is idle takes a voicing at once, and one that is turned back before the fade is
/// over keeps its tail
#[test]
fn test_an_idle_reverb_takes_a_voicing_at_once_and_a_change_undone_in_time_keeps_the_tail() {
    let input = guitar_di(SAMPLE_RATE)[..seconds(0.6, SAMPLE_RATE)].to_vec();
    for (from, to) in changes() {
        let mut reverb = new_reverb(SAMPLE_RATE);
        reverb.take_voicing(from);
        reverb.reset();
        let to = voiced(to, 1.0, 0.7);
        assert!(run_blocks(&mut reverb, &to, &input, BLOCK) == run(&to, &input, SAMPLE_RATE));

        let from = voiced(from, 1.0, 1.0);
        let mut reverb = new_reverb(SAMPLE_RATE);
        run_blocks(&mut reverb, &from, &noise(0.5, seconds(0.5, SAMPLE_RATE)), BLOCK);
        let blink = vec![0.0; seconds(0.005, SAMPLE_RATE)];
        run_blocks(&mut reverb, &to, &blink, BLOCK);
        let rest = vec![0.0; seconds(0.2, SAMPLE_RATE)];
        let (left, _) = run_blocks(&mut reverb, &from, &rest, BLOCK);
        assert!(reverb.voicing == from.voicing && reverb.fade == 1.0);
        assert!(peak(&left[seconds(0.1, SAMPLE_RATE)..]) > 0.05);
    }
}

#[test]
fn test_a_change_of_voicing_does_not_depend_on_the_block_size() {
    let input = guitar_di(SAMPLE_RATE)[..seconds(1.2, SAMPLE_RATE)].to_vec();
    let parts: Vec<(ReverbSettings, &[f32])> = [
        voiced(ReverbVoicing::Room, 1.0, 0.8),
        ReverbSettings { pre_delay: 0.4, ..voiced(ReverbVoicing::Spring, 1.0, 0.8) },
        // Undone before the fade is over, as the next part is short
        voiced(ReverbVoicing::Plate, 2.0, 0.5),
        voiced(ReverbVoicing::Spring, 1.0, 0.8),
        voiced(ReverbVoicing::Plate, 2.0, 0.5),
    ]
    .into_iter()
    .zip([0..20_000, 20_000..40_000, 40_000..40_200, 40_200..48_000, 48_000..57_600])
    .map(|(settings, part)| (settings, &input[part]))
    .collect();
    let pass = |block: usize| {
        let mut reverb = new_reverb(SAMPLE_RATE);
        let mut output = Vec::new();
        for (settings, part) in &parts {
            let (left, right) = run_blocks(&mut reverb, settings, part, block);
            output.extend(left);
            output.extend(right);
        }
        output
    };
    let whole = pass(input.len());
    for block in [1, 7, 64, 500] {
        assert!(pass(block) == whole, "block of {block}");
    }
}

/// How loud each voicing's tail is, by recording and decay, for `print_voicings`
fn print_levels(
    place: &str,
    sample_rate: f32,
    level_db: impl Fn(&[f32], ReverbVoicing, f32, f32) -> f32 + Sync,
) {
    println!("\nTail at Mix 20 % against the playing (dB), and against Room's, {place}");
    let decays = [DECAY_MIN_S, 0.5, 1.0, 1.5, 2.0, 3.0, DECAY_MAX_S];
    println!("{:>18} {}", "decay", decays.map(|decay_s| format!("{decay_s:>13.1}")).concat());
    // A thread for each recording, since a report over every rate takes minutes one by one
    std::thread::scope(|scope| {
        let level_db = &level_db;
        let tables = played(sample_rate).map(|(name, input)| {
            scope.spawn(move || {
                let level = |voicing| decays.map(|decay_s| level_db(&input, voicing, decay_s, 0.2));
                let levels = ReverbVoicing::ALL.map(level);
                (name, levels)
            })
        });
        for table in tables {
            let (name, levels) = table.join().unwrap();
            for (voicing, row) in ReverbVoicing::ALL.into_iter().zip(levels) {
                let row: Vec<String> = row
                    .iter()
                    .zip(levels[0])
                    .map(|(level, room)| format!("{level:>6.1} ({:>+5.2})", level - room))
                    .collect();
                println!("{:>8} {:>9} {}", name, format!("{voicing:?}"), row.concat());
            }
        }
    });
}

/// The voicings side by side (#731), for `effects_report`
fn print_voicings() {
    println!("\n== REVERB VOICINGS ==");
    println!("\nDecay time (s) around 250 Hz, 1, 3 and 5 kHz, left channel");
    for voicing in ReverbVoicing::ALL {
        for decay_s in [0.5, 1.5, 4.0] {
            let (left, _) = response_of(voicing, decay_s, SAMPLE_RATE, decay_s + 0.3);
            let times = [250.0, 1000.0, 3000.0, 5000.0].map(|hz| decay_at(&left, SAMPLE_RATE, hz));
            println!(
                "  {:<7} set {:.1}: {:.2} {:.2} {:.2} {:.2}, 5k / 1k {:.2}",
                format!("{voicing:?}"),
                decay_s,
                times[0],
                times[1],
                times[2],
                times[3],
                times[3] / times[1]
            );
        }
    }
    println!(
        "\nDensity: kurtosis in 10 ms windows of the tail of one sample, decay 2 s (3.0 is noise)"
    );
    println!(
        "{:>9} {:>7} {:>7} {:>7} {:>7} | from 0.15 s: low/median/high",
        "", "20 ms", "40 ms", "60 ms", "100 ms"
    );
    let window = seconds(0.01, SAMPLE_RATE);
    for voicing in ReverbVoicing::ALL {
        let (left, _) = response_of(voicing, 2.0, SAMPLE_RATE, 1.2);
        let at = |time_s: f32| {
            let from = seconds(time_s, SAMPLE_RATE);
            kurtosis(&left[from..from + window])
        };
        let mut late: Vec<f32> =
            left[seconds(0.15, SAMPLE_RATE)..].chunks_exact(window).map(kurtosis).collect();
        late.sort_by(|a, b| a.total_cmp(b));
        println!(
            "{:>9} {:>7.1} {:>7.1} {:>7.1} {:>7.1} | {:.1} {:.1} {:.1}",
            format!("{voicing:?}"),
            at(0.02),
            at(0.04),
            at(0.06),
            at(0.1),
            late[0],
            late[late.len() / 2],
            late[late.len() - 1]
        );
    }
    println!("\nWhen the tail of one sample is full: ms until the level (10 ms) is within 6 dB of its most");
    for voicing in ReverbVoicing::ALL {
        let (left, _) = response_of(voicing, 2.0, SAMPLE_RATE, 0.6);
        let levels: Vec<f32> =
            left.windows(window).step_by(48).map(|part| to_db(rms(part))).collect();
        let most = levels.iter().copied().fold(f32::MIN, f32::max);
        let full = levels.iter().position(|&level| level > most - 6.0).unwrap();
        println!("  {voicing:?}: {full}");
    }
    for rate in [44_100.0, SAMPLE_RATE, 96_000.0, 192_000.0] {
        let place = format!("behind the cabinet, {rate:.0} Hz");
        print_levels(&place, rate, |input, voicing, decay_s, mix| {
            tail_level_at_db(input, rate, voicing, decay_s, mix)
        });
    }
    for front_rate in [176_400.0, FRONT_RATE, 352_800.0, 384_000.0] {
        let place = format!("in front of the amp, {front_rate:.0} Hz");
        print_levels(&place, front_rate, |input, voicing, decay_s, mix| {
            front_tail_level_db(input, front_rate, voicing, decay_s, mix)
        });
    }
    println!("\nTail of one sample: the octave around 8 kHz against the one around 1 kHz (dB), and 8 kHz against Room's");
    for decay_s in [0.5, 1.5, 4.0] {
        let room = tail_octaves_db(ReverbVoicing::Room, decay_s);
        for voicing in ReverbVoicing::ALL {
            let [mid, high] = tail_octaves_db(voicing, decay_s);
            println!(
                "  decay {decay_s:.1} {:<7} {:>6.1} {:>6.1}",
                format!("{voicing:?}"),
                high - mid,
                high - room[1]
            );
        }
    }
    println!("\nWhat a tail repeats after (ms), and how alike; and the first echo of a spring (ms) around 500 Hz and 3 kHz");
    for voicing in ReverbVoicing::ALL {
        let (every, alike) = repeat_of(voicing, 2.0);
        println!("  {:<7} {every:.0} ms, {alike:.2}", format!("{voicing:?}"));
    }
    for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
        let [low, high] = [500.0, 3000.0].map(|hz| first_echo_ms(sample_rate, hz));
        println!("  {sample_rate:.0} Hz: {low:.1} and {high:.1}, {:.1} apart", high - low);
    }
    println!("\nLeft and right, guitar phrase, decay 2 s: correlation, left against right (dB)");
    let di = guitar_di(SAMPLE_RATE);
    for voicing in ReverbVoicing::ALL {
        let (left, right) = run(&voiced(voicing, 2.0, 1.0), &di, SAMPLE_RATE);
        let (left, right) = (without(&left, &di), without(&right, &di));
        println!(
            "  {voicing:?}: {:.2}, {:+.1}",
            correlation(&left, &right),
            to_db(rms(&left) / rms(&right))
        );
    }
    println!("\nCost per block of {BLOCK} samples (median, microseconds), playing and in the tail, and playing");
    println!("against Room; and the block a change of voicing empties the buffers in (the slowest of it)");
    for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0, 384000.0] {
        let playing = guitar_di(sample_rate);
        let silence = vec![0.0; seconds(0.5, sample_rate)];
        let mut room = 0.0;
        for voicing in ReverbVoicing::ALL {
            let setting = voiced(voicing, 1.8, 0.5);
            // The fastest of five runs, so that what else the machine does is not counted
            let mut reverb = new_reverb(sample_rate);
            let (mut play, mut tail) = (f64::MAX, f64::MAX);
            for _ in 0..5 {
                play = play.min(block_time_us(&mut reverb, &setting, &playing));
                tail = tail.min(block_time_us(&mut reverb, &setting, &silence));
            }
            if voicing == ReverbVoicing::Room {
                room = play;
            }
            let other = voiced(ReverbVoicing::ALL[(voicing as usize + 1) % 3], 1.8, 0.5);
            let mut slowest = 0.0f64;
            let (mut left, mut right) = (playing.clone(), playing.clone());
            for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).take(200) {
                let start = Instant::now();
                reverb.process(&other, l, r);
                slowest = slowest.max(start.elapsed().as_secs_f64() * 1e6);
            }
            println!(
                "{:>8.0} {:<7} {:>6.2} {:>6.2} {:>5.2}x  {:>6.1} of {:.0} us",
                sample_rate,
                format!("{voicing:?}"),
                play,
                tail,
                play / room,
                slowest,
                BLOCK as f64 / sample_rate as f64 * 1e6
            );
        }
    }
}

/// Prints what the delay and the reverb do, and what they cost:
///   cargo test -p amp --release effects_report -- --ignored --nocapture
#[test]
#[ignore]
fn effects_report() {
    crate::test_util::pin_thread();
    let at = |time_ms: f32| seconds(time_ms * 0.001, SAMPLE_RATE);
    let di = guitar_di(SAMPLE_RATE);

    println!("\n== DELAY ==");
    println!(
        "\nEcho time, single sample in, feedback 0.5, mix 1.0 (ms; the lines feed each other)"
    );
    println!(
        "{:>8} {:>19} {:>19} {:>19} {:>19}",
        "set", "1st left / right", "2nd left / right", "3rd left / right", "4th left / right"
    );
    for time_ms in [TIME_MIN_MS, 125.0, 350.0, 500.0, TIME_MAX_MS] {
        let mut input = vec![0.0; at(time_ms * 4.6)];
        input[0] = 1.0;
        let (left, right) =
            delay_tests::run(&delay_tests::settings(time_ms, 0.5, 1.0), &input, SAMPLE_RATE);
        let mut row = format!("{:>8.1}", time_ms);
        for repeat in 1..=4 {
            let window = at(time_ms * (repeat as f32 - 0.5))..at(time_ms * (repeat as f32 + 0.5));
            let found = |channel: &[f32]| {
                let slice = &channel[window.clone()];
                let index = (0..slice.len())
                    .max_by(|&a, &b| slice[a].abs().total_cmp(&slice[b].abs()))
                    .unwrap();
                (window.start + index) as f32 * 1000.0 / SAMPLE_RATE
            };
            row += &format!(" {:>9.2} {:>9.2}", found(&left), found(&right));
        }
        println!("{}", row);
    }

    println!(
        "\nLevel of each repeat of a 20 ms noise burst against the burst (dB), 300 ms, mix 1.0"
    );
    println!(
        "{:>9} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7}   per repeat, set",
        "feedback", "1", "2", "3", "4", "5", "6"
    );
    let mut burst = vec![0.0; at(2200.0)];
    burst[..at(20.0)].copy_from_slice(&noise(0.25, at(20.0)));
    let burst_level = rms(&burst[..at(20.0)]);
    let repeat_of = |channel: &[f32], number: usize| {
        channel[at(300.0 * number as f32 - 8.0)..at(300.0 * number as f32 + 28.0)].to_vec()
    };
    for feedback in [0.0, 0.3, 0.6, FEEDBACK_MAX] {
        let (left, _) =
            delay_tests::run(&delay_tests::settings(300.0, feedback, 1.0), &burst, SAMPLE_RATE);
        let mut row = format!("{:>9.2}", feedback);
        for number in 1..=6 {
            row += &format!(
                " {:>7.1}",
                to_db(rms(&repeat_of(&left, number)) * (36.0f32 / 20.0).sqrt() / burst_level)
            );
        }
        println!("{}   {:.1} dB", row, to_db(feedback));
    }

    println!(
        "\nSpectrum of each repeat at feedback 0.9 (dB against the burst's own level in the band)"
    );
    println!(
        "{:>8} {:>9} {:>9} {:>9} {:>9} {:>9}",
        "repeat", "<120 Hz", "120-500", "500-2k", "2k-5k", ">5 kHz"
    );
    let (left, _) =
        delay_tests::run(&delay_tests::settings(300.0, FEEDBACK_MAX, 1.0), &burst, SAMPLE_RATE);
    let bands: [(Option<f32>, Option<f32>); 5] = [
        (None, Some(120.0)),
        (Some(120.0), Some(500.0)),
        (Some(500.0), Some(2000.0)),
        (Some(2000.0), Some(5000.0)),
        (Some(5000.0), None),
    ];
    let in_band = |signal: &[f32], band: (Option<f32>, Option<f32>)| {
        band_level_db(signal, SAMPLE_RATE, band.0, band.1) + to_db(rms(signal))
    };
    // The burst with silence around it, as long as the pieces the repeats are cut into
    let mut dry_piece = vec![0.0; at(36.0)];
    dry_piece[at(8.0)..at(28.0)].copy_from_slice(&burst[..at(20.0)]);
    for number in 1..=6 {
        let piece = repeat_of(&left, number);
        let mut row = format!("{:>8}", number);
        for band in bands {
            row += &format!(" {:>9.1}", in_band(&piece, band) - in_band(&dry_piece, band));
        }
        println!("{}", row);
    }

    println!("\nLoudest output after 30 s of input, feedback 0.9, mix 1.0");
    let chords = power_chords(SAMPLE_RATE, 30.0);
    let loud_chords: Vec<f32> =
        chords.iter().map(|sample| (sample * 8.0).clamp(-1.0, 1.0)).collect();
    let full_noise = noise(1.0, seconds(30.0, SAMPLE_RATE));
    let square: Vec<f32> = (0..seconds(30.0, SAMPLE_RATE))
        .map(|i| if (i / at(20.0)) % 2 == 0 { 1.0 } else { -1.0 })
        .collect();
    for (name, signal, time_ms) in [
        ("power chords at -18 dBFS, 350 ms", &chords, 350.0),
        ("power chords clipped at full scale, 350 ms", &loud_chords, 350.0),
        ("full-scale noise, 350 ms", &full_noise, 350.0),
        ("full-scale square in tune with the loop, 20 ms", &square, 20.0),
    ] {
        let (left, right) = delay_tests::run(
            &delay_tests::settings(time_ms, FEEDBACK_MAX, 1.0),
            signal,
            SAMPLE_RATE,
        );
        let last = seconds(25.0, SAMPLE_RATE);
        println!(
            "  {:<48} input peak {:.2}, output peak {:.2}, repeats alone {:.2}",
            name,
            peak(signal),
            peak(&left).max(peak(&right)),
            peak(&without(&left[last..], &signal[last..]))
                .max(peak(&without(&right[last..], &signal[last..])))
        );
    }

    println!(
        "\nRepeats of a noise burst at 300 ms, feedback 0.6, mix 1.0: the mono sum against the"
    );
    println!(
        "left side (dB) and the correlation of left against right. The odd repeats are wide and"
    );
    println!("lose 3 dB in mono, the even ones land on both sides at once (by design, #36)");
    println!("{:>12} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7}", "repeat", "1", "2", "3", "4", "5", "6");
    let repeats = delay_tests::repeats_in_mono(0.6);
    print!("{:>12}", "mono, dB");
    for (mono_db, _) in &repeats {
        print!(" {mono_db:>7.1}");
    }
    print!("\n{:>12}", "correlation");
    for (_, correlation) in &repeats {
        print!(" {correlation:>7.2}");
    }
    println!();

    println!("\nWidth: guitar phrase, 350 ms, feedback 0.4, mix 1.0");
    let (left, right) = delay_tests::run(&delay_tests::settings(350.0, 0.4, 1.0), &di, SAMPLE_RATE);
    let (wet_left, wet_right) = (without(&left, &di), without(&right, &di));
    let mono: Vec<f32> = left.iter().zip(&right).map(|(l, r)| 0.5 * (l + r)).collect();
    let wet_mono: Vec<f32> = wet_left.iter().zip(&wet_right).map(|(l, r)| 0.5 * (l + r)).collect();
    println!(
        "  correlation of the repeats, left against right: {:.2}",
        correlation(&wet_left, &wet_right)
    );
    println!(
        "  repeats against dry: {:.1} dB left, {:.1} dB right",
        to_db(rms(&wet_left) / rms(&di)),
        to_db(rms(&wet_right) / rms(&di))
    );
    println!(
        "  repeats in the mono sum against one side: {:.1} dB",
        to_db(rms(&wet_mono) / rms(&wet_left))
    );
    println!("  dry signal in the mono sum: {:.3} of the input", dot(&mono, &di) / dot(&di, &di));
    println!("  mono sum against one side: {:.1} dB", to_db(rms(&mono) / rms(&left)));

    println!(
        "\nTime dial moved while a 220 Hz sine plays (largest step between samples; steady {:.4})",
        {
            let (steady, _) = delay_tests::run(
                &delay_tests::settings(300.0, 0.5, 1.0),
                &sine(220.0, 0.5, SAMPLE_RATE, at(2000.0)),
                SAMPLE_RATE,
            );
            largest_step(&steady[at(1500.0)..])
        }
    );
    for (from_ms, to_ms) in
        [(300.0, 450.0), (450.0, 300.0), (TIME_MIN_MS, TIME_MAX_MS), (TIME_MAX_MS, TIME_MIN_MS)]
    {
        let input = sine(220.0, 0.5, SAMPLE_RATE, at(6000.0));
        let mut delay = new_delay(SAMPLE_RATE);
        delay_tests::run_blocks(
            &mut delay,
            &delay_tests::settings(from_ms, 0.5, 1.0),
            &input[..at(2000.0)],
            BLOCK,
        );
        let (left, _) = delay_tests::run_blocks(
            &mut delay,
            &delay_tests::settings(to_ms, 0.5, 1.0),
            &input[at(2000.0)..],
            BLOCK,
        );
        // Where the repeats are steady again: the step is back at what it ends up as
        let settled = largest_step(&left[left.len() - at(200.0)..]);
        let glide = (0..left.len() - at(50.0))
            .step_by(at(10.0))
            .rev()
            .find(|&start| {
                (largest_step(&left[start..start + at(50.0)]) / settled - 1.0).abs() > 0.05
            })
            .unwrap_or(0);
        println!(
            "  {:>6.0} to {:>6.0} ms: largest step {:.4}, glide over after about {:.2} s",
            from_ms,
            to_ms,
            largest_step(&left),
            glide as f32 / SAMPLE_RATE
        );
    }

    println!("\n== REVERB ==");
    println!("\nReverb time (s to fall 60 dB, from the fall between -5 and -25 dB), left channel");
    println!(
        "{:>8} {:>8} | {:>8} {:>8} {:>8} {:>8} | {:>10} {:>10}",
        "rate", "set", "250 Hz", "1 kHz", "5 kHz", "5k / 1k", "1 kHz/set", "right 1k"
    );
    for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
        let decays: &[f32] = if sample_rate == 48000.0 {
            &[DECAY_MIN_S, 0.6, 1.0, 1.8, 3.0, DECAY_MAX_S]
        } else {
            &[1.8]
        };
        for &decay_s in decays {
            let (left, right) = impulse_response(decay_s, sample_rate, decay_s + 0.4);
            let (low, mid, high) = (
                decay_at(&left, sample_rate, 250.0),
                decay_at(&left, sample_rate, 1000.0),
                decay_at(&left, sample_rate, 5000.0),
            );
            println!(
                "{:>8.0} {:>8.2} | {:>8.2} {:>8.2} {:>8.2} {:>8.2} | {:>10.2} {:>10.2}",
                sample_rate,
                decay_s,
                low,
                mid,
                high,
                high / mid,
                mid / decay_s,
                decay_at(&right, sample_rate, 1000.0)
            );
        }
    }

    println!("\nDensity of the tail of one sample: kurtosis in 10 ms windows, left channel");
    println!("(3.0 is noise; higher is single echoes standing out; towards 1.5 is ringing on a few tones)");
    println!(
        "{:>8} | {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} | {:>24}",
        "decay",
        "20 ms",
        "40 ms",
        "60 ms",
        "100 ms",
        "150 ms",
        "250 ms",
        "0.3 s on: low/median/high"
    );
    let window = at(10.0);
    for decay_s in [DECAY_MIN_S, 1.8, DECAY_MAX_S] {
        let (left, _) = impulse_response(decay_s, SAMPLE_RATE, (decay_s * 0.6).max(0.9));
        let mut row = format!("{:>8.1} |", decay_s);
        for start_ms in [20.0, 40.0, 60.0, 100.0, 150.0, 250.0] {
            row += &format!(" {:>7.1}", kurtosis(&left[at(start_ms)..at(start_ms) + window]));
        }
        let end = seconds((decay_s * 0.6).max(0.9).min(decay_s * 1.5), SAMPLE_RATE);
        let mut late: Vec<f32> =
            left[at(300.0)..end.max(at(320.0))].chunks_exact(window).map(kurtosis).collect();
        late.sort_by(|a, b| a.total_cmp(b));
        println!(
            "{} | {:>7.1} {:>7.1} {:>7.1}",
            row,
            late[0],
            late[late.len() / 2],
            late[late.len() - 1]
        );
    }

    println!("\nStart of the tail of one sample, decay 1.8 s");
    let (left, _) = impulse_response(1.8, SAMPLE_RATE, 0.5);
    let first = left.iter().position(|sample| sample.abs() > 0.0).unwrap();
    let smooth = at(5.0);
    let loudest = (0..left.len() - smooth)
        .step_by(at(1.0))
        .max_by(|&a, &b| rms(&left[a..a + smooth]).total_cmp(&rms(&left[b..b + smooth])))
        .unwrap();
    let level_in = |from_ms: f32, to_ms: f32| {
        to_db(rms(&left[at(from_ms)..at(to_ms)]) / rms(&left[loudest..loudest + smooth]))
    };
    println!(
        "  first sound after {:.1} ms; loudest 5 ms from {:.0} ms",
        first as f32 * 1000.0 / SAMPLE_RATE,
        loudest as f32 * 1000.0 / SAMPLE_RATE
    );
    println!(
        "  level against the loudest 5 ms (dB): 15-20 ms {:.1}, 20-30 ms {:.1}, 30-50 ms {:.1}, 50-100 ms {:.1}, 100-200 ms {:.1}",
        level_in(15.0, 20.0),
        level_in(20.0, 30.0),
        level_in(30.0, 50.0),
        level_in(50.0, 100.0),
        level_in(100.0, 200.0)
    );

    println!("\nRinging: the resonances from 400 to 1600 Hz in 1 Hz steps, in the tail from 0.5 s to 1.5 s:");
    println!("the strongest and the 99th percentile against the median one (dB)");
    let spread = |late: &[f32]| {
        let mut levels: Vec<f64> =
            (400..1600).map(|freq_hz| level_at_fast(late, SAMPLE_RATE, freq_hz as f64)).collect();
        levels.sort_by(|a, b| a.total_cmp(b));
        let against_median =
            |index: usize| 20.0 * (levels[index] / levels[levels.len() / 2]).log10();
        (against_median(levels.len() - 1), against_median(levels.len() * 99 / 100))
    };
    for decay_s in [1.8, DECAY_MAX_S] {
        let (left, _) = impulse_response(decay_s, SAMPLE_RATE, 1.5);
        let (strongest, most) = spread(&left[seconds(0.5, SAMPLE_RATE)..]);
        println!("  decay {:.1} s: {:.1} / {:.1}", decay_s, strongest, most);
        // What no reverb can beat: noise that dies away at the same rate
        let mut source = Noise::new(11);
        let ideal: Vec<f32> = (0..seconds(1.0, SAMPLE_RATE))
            .map(|index| {
                source.next() * 10.0f32.powf(-3.0 * index as f32 / (decay_s * SAMPLE_RATE))
            })
            .collect();
        let (strongest, most) = spread(&ideal);
        println!("  noise dying away at that rate: {:.1} / {:.1}", strongest, most);
    }

    println!(
        "\nPalm mutes into the reverb (decay 1.8 s, mix 1.0): kurtosis of the tail in the gaps"
    );
    let mutes = palm_mutes(SAMPLE_RATE, 2.4);
    let (left, right) = run(&settings(1.8, 1.0), &mutes, SAMPLE_RATE);
    let tail = without(&left, &mutes);
    let mut gaps: Vec<f32> = tail[at(300.0)..].chunks_exact(window).map(kurtosis).collect();
    gaps.sort_by(|a, b| a.total_cmp(b));
    println!(
        "  low / median / high: {:.1} / {:.1} / {:.1}",
        gaps[0],
        gaps[gaps.len() / 2],
        gaps[gaps.len() - 1]
    );
    println!(
        "  tail against dry: {:.1} dB, peak of the output {:.2} (dry {:.2})",
        to_db(rms(&tail) / rms(&mutes)),
        peak(&left).max(peak(&right)),
        peak(&mutes)
    );

    println!("\nLevel and width: guitar phrase, mix 1.0");
    println!(
        "{:>8} {:>14} {:>14} {:>13} {:>16} {:>14}",
        "decay", "tail left dB", "tail right dB", "correlation", "mono sum dB", "dry in mono"
    );
    for decay_s in [DECAY_MIN_S, 1.0, 1.8, 3.0, DECAY_MAX_S] {
        let (left, right) = run(&settings(decay_s, 1.0), &di, SAMPLE_RATE);
        let (tail_left, tail_right) = (without(&left, &di), without(&right, &di));
        let mono: Vec<f32> = left.iter().zip(&right).map(|(l, r)| 0.5 * (l + r)).collect();
        println!(
            "{:>8.1} {:>14.1} {:>14.1} {:>13.2} {:>16.1} {:>14.3}",
            decay_s,
            to_db(rms(&tail_left) / rms(&di)),
            to_db(rms(&tail_right) / rms(&di)),
            correlation(&tail_left, &tail_right),
            to_db(rms(&mono) / rms(&left)),
            dot(&mono, &di) / dot(&di, &di)
        );
    }

    println!("\nTail of an octave of noise against that noise (dB), decay 1.8 s, mix 1.0: the low cut and the damping");
    let mut row = String::new();
    for centre_hz in [62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0] {
        let input = octave_band(&noise(0.25, seconds(6.0, SAMPLE_RATE)), SAMPLE_RATE, centre_hz);
        let (left, _) = run(&settings(1.8, 1.0), &input, SAMPLE_RATE);
        let from = seconds(2.0, SAMPLE_RATE);
        row += &format!(
            "  {} Hz {:.1}",
            centre_hz,
            to_db(rms(&without(&left, &input)[from..]) / rms(&input[from..]))
        );
    }
    println!("{}", row);
    let (left, right) = impulse_response(1.8, SAMPLE_RATE, 2.0);
    println!(
        "Left against right of the tail of one sample: correlation {:.3}",
        correlation(&left, &right)
    );

    println!("\nLoudest output, mix 1.0, decay 6 s, 10 s of input");
    for (name, signal) in [
        ("power chords clipped at full scale", &loud_chords[..seconds(10.0, SAMPLE_RATE)]),
        ("full-scale noise", &full_noise[..seconds(10.0, SAMPLE_RATE)]),
        ("full-scale 440 Hz sine", &sine(440.0, 1.0, SAMPLE_RATE, seconds(10.0, SAMPLE_RATE))[..]),
    ] {
        let (left, right) = run(&settings(DECAY_MAX_S, 1.0), signal, SAMPLE_RATE);
        println!(
            "  {:<40} output peak {:.2}, tail alone {:.2}",
            name,
            peak(&left).max(peak(&right)),
            peak(&without(&left, signal)).max(peak(&without(&right, signal)))
        );
    }

    println!("\nDecay dial moved while a 440 Hz sine plays (largest step; the dry sine alone makes {:.4})", 0.5 * std::f32::consts::TAU * 440.0 / SAMPLE_RATE);
    for (from_s, to_s) in [(DECAY_MIN_S, DECAY_MAX_S), (DECAY_MAX_S, DECAY_MIN_S)] {
        let input = sine(440.0, 0.5, SAMPLE_RATE, seconds(4.0, SAMPLE_RATE));
        let mut reverb = new_reverb(SAMPLE_RATE);
        let half = input.len() / 2;
        let (before, _) = run_blocks(&mut reverb, &settings(from_s, 1.0), &input[..half], BLOCK);
        let (after, _) = run_blocks(&mut reverb, &settings(to_s, 1.0), &input[half..], BLOCK);
        println!(
            "  {:.1} to {:.1} s: before {:.4}, after {:.4}",
            from_s,
            to_s,
            largest_step(&before[half / 2..]),
            largest_step(&after)
        );
    }

    print_voicings();

    println!("\n== TAILS AND COST ==");
    println!("\nSeconds from the end of the input until idle, at mix 1.0, and the peak of what was still");
    println!("coming out in the last 10 ms before that and in the 10 ms a second earlier, in dBFS");
    // Runs `process` on silence until `is_idle`. Returns the seconds and the two peaks
    fn ring_out(mut process: impl FnMut(&mut [f32], &mut [f32]) -> bool) -> (f32, f32, f32) {
        let mut heard = Vec::new();
        let mut idle = false;
        while !idle && heard.len() < 200 * SAMPLE_RATE as usize {
            let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
            idle = process(&mut left, &mut right);
            heard.extend(left.iter().zip(&right).map(|(l, r)| l.abs().max(r.abs())));
        }
        let window = (0.01 * SAMPLE_RATE) as usize;
        let peak_before = |back: usize| {
            let end = heard.len().saturating_sub(back);
            to_db(peak(&heard[end.saturating_sub(window)..end]))
        };
        (heard.len() as f32 / SAMPLE_RATE, peak_before(0), peak_before(SAMPLE_RATE as usize))
    }
    for (time_ms, feedback) in
        [(TIME_MIN_MS, 0.35), (350.0, 0.35), (350.0, FEEDBACK_MAX), (TIME_MAX_MS, FEEDBACK_MAX)]
    {
        let mut delay = new_delay(SAMPLE_RATE);
        let setting = delay_tests::settings(time_ms, feedback, 1.0);
        delay_tests::run_blocks(&mut delay, &setting, &di[..seconds(2.0, SAMPLE_RATE)], BLOCK);
        let (time_s, last, earlier) = ring_out(|left, right| {
            delay.process(&setting, left, right);
            delay.is_idle()
        });
        println!(
            "  delay {:>6.0} ms, feedback {:.2}: {:>5.1} s {:>8.1} {:>8.1}",
            time_ms, feedback, time_s, last, earlier
        );
    }
    for decay_s in [DECAY_MIN_S, 1.8, DECAY_MAX_S] {
        let mut reverb = new_reverb(SAMPLE_RATE);
        run_blocks(&mut reverb, &settings(decay_s, 1.0), &di[..seconds(2.0, SAMPLE_RATE)], BLOCK);
        let (time_s, last, earlier) = ring_out(|left, right| {
            reverb.process(&settings(decay_s, 1.0), left, right);
            reverb.is_idle()
        });
        println!(
            "  reverb decay {:.1} s:               {:>5.1} s {:>8.1} {:>8.1}",
            decay_s, time_s, last, earlier
        );
    }

    println!(
        "\nCost per block of {} samples (median, microseconds, and share of real time)",
        BLOCK
    );
    println!("{:>10} {:<34} {:>9} {:>9}", "rate", "", "us", "%");
    for sample_rate in [48000.0, 192000.0] {
        let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
        let playing = guitar_di(sample_rate);
        let silence = vec![0.0; seconds(1.0, sample_rate)];
        let delay_on = delay_tests::settings(350.0, 0.5, 0.5);
        let reverb_on = settings(1.8, 0.5);
        let print = |name: &str, time_us: f64| {
            println!(
                "{:>10.0} {:<34} {:>9.2} {:>9.3}",
                sample_rate,
                name,
                time_us,
                100.0 * time_us / block_us
            )
        };

        let mut delay = new_delay(sample_rate);
        print("delay playing", delay_tests::block_time_us(&mut delay, &delay_on, &playing));
        print("delay tail", delay_tests::block_time_us(&mut delay, &delay_on, &silence));
        delay.reset();
        print("delay on, idle", delay_tests::block_time_us(&mut delay, &delay_on, &silence));
        print(
            "delay off, idle, input playing",
            delay_tests::block_time_us(
                &mut delay,
                &DelaySettings { on: false, ..delay_on },
                &playing,
            ),
        );

        let mut reverb = new_reverb(sample_rate);
        print("reverb playing", block_time_us(&mut reverb, &reverb_on, &playing));
        print("reverb tail", block_time_us(&mut reverb, &reverb_on, &silence));
        print("reverb, decay dial moving", {
            let mut times: Vec<f64> = playing
                .chunks(BLOCK)
                .enumerate()
                .map(|(index, block)| {
                    let (mut l, mut r) = (block.to_vec(), block.to_vec());
                    let setting = settings(
                        if (index / 200) % 2 == 0 { DECAY_MIN_S } else { DECAY_MAX_S },
                        0.5,
                    );
                    let start = Instant::now();
                    reverb.process(&setting, &mut l, &mut r);
                    start.elapsed().as_secs_f64() * 1e6
                })
                .collect();
            times.sort_by(|a, b| a.total_cmp(b));
            times[times.len() / 2]
        });
        reverb.reset();
        print("reverb on, idle", block_time_us(&mut reverb, &reverb_on, &silence));
        print(
            "reverb off, idle, input playing",
            block_time_us(&mut reverb, &ReverbSettings { on: false, ..reverb_on }, &playing),
        );

        let both = |delay: &mut Delay,
                    reverb: &mut Reverb,
                    delay_settings: &DelaySettings,
                    reverb_settings: &ReverbSettings,
                    input: &[f32]| {
            let (mut left, mut right) = (input.to_vec(), input.to_vec());
            let mut times: Vec<f64> = left
                .chunks_mut(BLOCK)
                .zip(right.chunks_mut(BLOCK))
                .map(|(l, r)| {
                    let start = Instant::now();
                    delay.process(delay_settings, l, r);
                    reverb.process(reverb_settings, l, r);
                    start.elapsed().as_secs_f64() * 1e6
                })
                .collect();
            times.sort_by(|a, b| a.total_cmp(b));
            (times[times.len() / 2], times[times.len() * 99 / 100], times[times.len() * 999 / 1000])
        };
        let (mut delay, mut reverb) = (new_delay(sample_rate), new_reverb(sample_rate));
        let (median, most, worst) = both(&mut delay, &mut reverb, &delay_on, &reverb_on, &playing);
        print("both playing", median);
        print("both playing, 99th percentile", most);
        print("both playing, 99.9th percentile", worst);
        let (median, _, _) = both(&mut delay, &mut reverb, &delay_on, &reverb_on, &silence);
        print("both, tail", median);
        let off =
            (DelaySettings { on: false, ..delay_on }, ReverbSettings { on: false, ..reverb_on });
        let (_, _, worst) =
            both(&mut delay, &mut reverb, &off.0, &off.1, &vec![0.0; seconds(30.0, sample_rate)]);
        assert!(delay.is_idle() && reverb.is_idle());
        print("both ringing out, 99.9th percentile", worst);
        let (median, _, _) = both(&mut delay, &mut reverb, &off.0, &off.1, &playing);
        print("both off, idle, input playing", median);
    }
}

/// Writes stereo WAV files to target/renders for listening:
///   cargo test -p amp --release render_effects -- --ignored
#[test]
#[ignore]
fn render_effects() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let rate = SAMPLE_RATE as u32;

    // The phrase with room after it for the tails
    let mut phrase = guitar_di(SAMPLE_RATE);
    phrase.extend(vec![0.0; seconds(5.0, SAMPLE_RATE)]);
    let mut mutes = palm_mutes(SAMPLE_RATE, 4.8);
    mutes.extend(vec![0.0; seconds(4.0, SAMPLE_RATE)]);
    let mut click = vec![0.0; seconds(7.0, SAMPLE_RATE)];
    click[0] = 0.9;
    write_wav(&dir.join("amp_fx_dry.wav"), &[&phrase, &phrase], rate);

    let delay_off = DelaySettings::default();
    let reverb_off = ReverbSettings::default();
    let delay =
        |time_ms: f32, feedback: f32, mix: f32| delay_tests::settings(time_ms, feedback, mix);
    let renders: [(&str, &[f32], DelaySettings, ReverbSettings); 12] = [
        ("delay_350ms", &phrase, delay(350.0, 0.4, 0.4), reverb_off),
        ("delay_slap_90ms", &phrase, delay(90.0, 0.15, 0.5), reverb_off),
        ("delay_long_feedback9", &phrase, delay(600.0, FEEDBACK_MAX, 0.5), reverb_off),
        ("reverb_short", &phrase, delay_off, settings(0.6, 0.4)),
        ("reverb_medium", &phrase, delay_off, settings(1.8, 0.35)),
        ("reverb_long", &phrase, delay_off, settings(DECAY_MAX_S, 0.4)),
        ("reverb_wet", &phrase, delay_off, settings(2.5, 1.0)),
        ("reverb_palm_mutes", &mutes, delay_off, settings(1.8, 0.5)),
        ("both", &phrase, delay(350.0, 0.4, 0.35), settings(1.8, 0.3)),
        ("impulse_delay", &click, delay(350.0, 0.6, 1.0), reverb_off),
        ("impulse_reverb_1s8", &click, delay_off, settings(1.8, 1.0)),
        ("impulse_reverb_6s", &click, delay_off, settings(DECAY_MAX_S, 1.0)),
    ];
    for (name, input, delay_settings, reverb_settings) in renders {
        let (left, right) = run_both(
            &mut new_delay(SAMPLE_RATE),
            &mut new_reverb(SAMPLE_RATE),
            &delay_settings,
            &reverb_settings,
            input,
        );
        write_wav(&dir.join(format!("amp_fx_{}.wav", name)), &[&left, &right], rate);
    }

    // The voicings one after the other (#731), on the same playing at the same dials: the phrase,
    // palm mutes and a single pick
    for voicing in ReverbVoicing::ALL {
        let name = format!("{voicing:?}").to_lowercase();
        for (played, input) in [("phrase", &phrase), ("mutes", &mutes), ("pick", &click)] {
            let (left, right) = run(&voiced(voicing, 1.5, 0.5), input, SAMPLE_RATE);
            let file = format!("amp_fx_reverb_{name}_{played}.wav");
            write_wav(&dir.join(file), &[&left, &right], rate);
        }
    }

    // The dials moved and the effects switched while the playing goes on
    let (mut delay_unit, mut reverb_unit) = (new_delay(SAMPLE_RATE), new_reverb(SAMPLE_RATE));
    let (mut left, mut right) = (phrase.clone(), phrase.clone());
    for (index, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
        let turn = index * BLOCK / seconds(1.5, SAMPLE_RATE);
        let delay_settings =
            DelaySettings { on: turn % 4 != 3, ..delay([350.0, 500.0, 200.0][turn % 3], 0.5, 0.4) };
        let reverb_settings =
            ReverbSettings { on: turn % 5 != 4, ..settings([1.0, 4.0][turn % 2], 0.35) };
        delay_unit.process(&delay_settings, l, r);
        reverb_unit.process(&reverb_settings, l, r);
    }
    write_wav(&dir.join("amp_fx_dials_moving.wav"), &[&left, &right], rate);

    println!("Wrote renders to {}", dir.display());
}

/// What the reverb gives out for a burst, a rest and another burst, hashed: the pedal as the chain
/// plays it, in front of the amp (one channel, 192 kHz) and behind the cabinet (two, 48 kHz)
fn fingerprints(settings: &ReverbSettings) -> [u64; 2] {
    let burst = |sample_rate: f32| {
        let mut input = noise(0.4, seconds(0.2, sample_rate));
        input.extend(vec![0.0; seconds(0.3, sample_rate)]);
        input.extend(noise(0.2, seconds(0.1, sample_rate)));
        input.extend(vec![0.0; seconds(0.2, sample_rate)]);
        input
    };
    let hash = |hash: u64, samples: &[f32]| {
        samples.iter().fold(hash, |hash, sample| {
            (hash ^ u64::from(sample.to_bits())).wrapping_mul(0x0100_0000_01b3)
        })
    };
    let mut pedal = ReverbEffect::new();
    pedal.set_sample_rate(Rates { host: 48_000.0, oversampled: 192_000.0 });
    let mut front = burst(192_000.0);
    for block in front.chunks_mut(128) {
        pedal.process_front(settings, block);
    }
    let mut left = burst(48_000.0);
    let mut right: Vec<f32> = left.iter().map(|sample| 0.7 * sample).collect();
    for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
        pedal.process_back(settings, l, r);
    }
    [hash(0xcbf2_9ce4_8422_2325, &front), hash(hash(0xcbf2_9ce4_8422_2325, &left), &right)]
}

/// Room is the reverb that was before there were voicings (#731), to the bit: the hashes were
/// taken on `main` before it, with the More dials Off and on
#[test]
fn test_room_is_the_reverb_that_was_to_the_bit() {
    const GOLDEN: [[u64; 2]; 4] = [
        [0xaff1bc0f9429d521, 0x37d0b761a7ac3984],
        [0xcefdd53b02eebb80, 0xd107923f84d18f65],
        [0xc2fb9995c5e9c8d7, 0x877b5967a06c94aa],
        [0x223f2035511b1c1a, 0x9d74aaeac7e4a9f3],
    ];
    let dialled = [
        settings(1.5, 0.2),
        settings(DECAY_MIN_S, 1.0),
        more(0.3, 0.5, 0.5),
        ReverbSettings { decay_s: 4.0, ..more(1.0, 1.0, 1.0) },
    ];
    let hashes = dialled.map(|settings| fingerprints(&settings));
    assert!(hashes == GOLDEN, "{hashes:#018x?}");
}
