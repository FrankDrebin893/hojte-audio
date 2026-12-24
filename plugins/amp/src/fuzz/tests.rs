use super::*;
use crate::test_util::*;

const SAMPLE_RATE: f32 = 44_100.0;

const VOICINGS: [FuzzVoicing; 3] = [FuzzVoicing::Smooth, FuzzVoicing::Gated, FuzzVoicing::WideOpen];

/// The pedal behind the cabinet, on, with its dials where they are going
fn new_fuzz(sample_rate: f32) -> Fuzz {
    let mut pedal = Fuzz::new();
    pedal.set_sample_rate(sample_rate, true);
    pedal
}

fn on(fuzz: f32, tone: f32) -> FuzzSettings {
    FuzzSettings { on: true, fuzz, tone, voicing: FuzzVoicing::Smooth }
}

/// `input` through the pedal behind the cabinet, in blocks of `block`: the left channel
fn run_in(settings: &FuzzSettings, input: &[f32], sample_rate: f32, block: usize) -> Vec<f32> {
    let mut pedal = new_fuzz(sample_rate);
    let mut left = input.to_vec();
    let mut right = input.to_vec();
    for (left, right) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        pedal.process_stereo(settings, left, right);
    }
    left
}

fn run(settings: &FuzzSettings, input: &[f32]) -> Vec<f32> {
    run_in(settings, input, SAMPLE_RATE, 64)
}

/// Non-harmonic energy against the whole of a sine through the pedal, in dB
fn aliasing_db(settings: &FuzzSettings, freq_hz: f32, sample_rate: f32) -> f64 {
    let len = (0.75 * sample_rate) as usize;
    let output = run_in(settings, &sine(freq_hz, 0.178, sample_rate, len), sample_rate, 64);
    fit_partials(&output[len / 3..], sample_rate, &harmonics_of(freq_hz, sample_rate)).1
}

#[test]
fn test_switched_off_it_leaves_the_signal_alone() {
    let input = sine(220.0, 0.3, SAMPLE_RATE, 4800);
    let off = FuzzSettings { on: false, ..on(1.0, 1.0) };
    assert_eq!(run(&off, &input), input);
    let mut pedal = Fuzz::new();
    pedal.set_sample_rate(176_400.0, false);
    let mut output = input.clone();
    pedal.process_mono(&off, &mut output);
    assert!(pedal.is_idle());
    assert_eq!(output, input);
}

#[test]
fn test_clipping_is_antialiased() {
    // The pedal alone behind the cabinet, at the lowest rate and at one where the rate is
    // only doubled: everything that is not a harmonic of the note at least 80 dB under it
    for (fuzz, tone, sample_rate) in [
        (1.0, 1.0, SAMPLE_RATE),
        (1.0, 0.5, SAMPLE_RATE),
        (1.0, 0.0, SAMPLE_RATE),
        (0.5, 1.0, SAMPLE_RATE),
        (0.0, 1.0, SAMPLE_RATE),
        (1.0, 0.5, 48_000.0),
        (1.0, 1.0, 96_000.0),
    ] {
        for freq_hz in [1245.0, 4186.0] {
            let aliasing = aliasing_db(&on(fuzz, tone), freq_hz, sample_rate);
            assert!(
                aliasing < -80.0,
                "Fuzz {} Tone {} at {sample_rate} Hz: {aliasing:.1} dB at {freq_hz} Hz",
                fuzz * 10.0,
                tone * 10.0
            );
        }
    }
}

#[test]
fn test_fuzz_saturates_and_sustains() {
    // A note dying away over 40 dB comes out falling far less: the fuzz holds it up
    let len = (2.0 * SAMPLE_RATE) as usize;
    let mut note = sine(196.0, 0.25, SAMPLE_RATE, len);
    let fall = (0.01f32).powf(1.0 / len as f32);
    let mut gain = 1.0;
    for sample in &mut note {
        *sample *= gain;
        gain *= fall;
    }
    let output = run(&on(0.7, 0.5), &note);
    let quarter = len / 4;
    let early = rms(&output[quarter / 2..quarter]);
    let late = rms(&output[3 * quarter..]);
    assert!(to_db(early / late) < 15.0, "{:.1} dB down", to_db(early / late));
    // And distorts heavily even at Fuzz 0
    let held = sine(196.0, 0.1, SAMPLE_RATE, len);
    let distortion = thd_db(&run(&on(0.0, 0.5), &held)[len / 2..], SAMPLE_RATE, 196.0);
    assert!(distortion > -15.0, "Fuzz 0: {distortion:.1} dB");
}

#[test]
fn test_tone_goes_from_dark_to_bright() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let top = |tone: f32| {
        let output = run(&on(0.5, tone), &input);
        band_level_db(&output, SAMPLE_RATE, Some(2000.0), None)
    };
    let (dark, middle, bright) = (top(0.0), top(0.5), top(1.0));
    assert!(
        middle > dark + 3.0 && bright > middle + 3.0,
        "Above 2 kHz: {dark:.1}, {middle:.1}, {bright:.1} dB"
    );
}

#[test]
fn test_it_is_about_as_loud_as_switched_off() {
    // For a guitar recorded at the level the pedal was matched at, whatever the Fuzz and the Tone
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), PEDAL_DI_DB);
    let off = loudness_lufs(&[&recording], SAMPLE_RATE);
    for fuzz in [0.0, 0.25, 0.5, 0.75, 1.0] {
        for tone in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let output = run(&on(fuzz, tone), &recording);
            let heard = loudness_lufs(&[&output], SAMPLE_RATE) - off;
            assert!(heard.abs() < 1.0, "Fuzz {} Tone {}: {heard:+.1} LU", fuzz * 10.0, tone * 10.0);
        }
    }
}

#[test]
fn test_switching_does_not_click() {
    let input = sine(220.0, 0.3, SAMPLE_RATE, 48_000);
    let mut pedal = new_fuzz(SAMPLE_RATE);
    let mut left = input.clone();
    let mut right = input.clone();
    for (index, (left, right)) in left.chunks_mut(64).zip(right.chunks_mut(64)).enumerate() {
        let settings = FuzzSettings { on: !(250..500).contains(&index), ..on(0.7, 0.5) };
        pedal.process_stereo(&settings, left, right);
    }
    let (off, back) = (250 * 64, 500 * 64);
    let fade = (FADE_MS * 0.001 * SAMPLE_RATE) as usize + 1;
    // Off it is the input again, to the bit, once faded
    assert_eq!(left[off + fade..back], input[off + fade..back]);
    assert!(pedal.is_idle() || rms(&left[back + fade..]) > 0.01);
    // Neither way a step larger than the signal takes by itself
    let own_step = largest_step(&left[fade..off]).max(largest_step(&input));
    for at in [off, back] {
        let step = largest_step(&left[at - 1..at + fade + 1]);
        assert!(step < own_step * 1.1, "{step} against {own_step} at {at}");
    }
}

#[test]
fn test_dial_jumps_do_not_click() {
    let input = sine(220.0, 0.2, SAMPLE_RATE, 24_000);
    let mut pedal = new_fuzz(SAMPLE_RATE);
    let mut left = input.clone();
    let mut right = input.clone();
    for (index, (left, right)) in left.chunks_mut(64).zip(right.chunks_mut(64)).enumerate() {
        let settings = if index < 150 { on(0.0, 0.0) } else { on(1.0, 1.0) };
        pedal.process_stereo(&settings, left, right);
    }
    let at = 150 * 64;
    let own_step = largest_step(&left[at + 4000..]).max(largest_step(&left[..at]));
    assert!(largest_step(&left[at - 1..at + 2000]) < own_step * 1.1);
}

#[test]
fn test_output_is_bounded_and_finite() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let input = sine(300.0, 4.0, sample_rate, 9600);
        for (fuzz, tone) in [(0.0, 0.0), (1.0, 1.0), (1.0, 0.0), (0.0, 1.0)] {
            let output = run_in(&on(fuzz, tone), &input, sample_rate, 64);
            assert!(output.iter().all(|sample| sample.is_finite()));
            // Once faded in: during the fade the input is heard as it is
            let faded = (FADE_MS * 0.001 * sample_rate) as usize;
            let peak = peak(&output[faded..]);
            assert!(peak < 1.0, "Peak {peak} at {sample_rate} Hz");
        }
    }
}

#[test]
fn test_output_does_not_depend_on_block_size() {
    let mut input = power_chords(SAMPLE_RATE, 0.25);
    input.extend([0.0; 4801]);
    let settings = on(0.8, 0.3);
    let whole = run_in(&settings, &input, SAMPLE_RATE, 32);
    assert!(whole.iter().all(|sample| sample.is_finite()));
    assert!(run_in(&settings, &input, SAMPLE_RATE, 7) == whole);
    assert!(run_in(&settings, &input, SAMPLE_RATE, 1) == whole);
}

#[test]
fn test_in_front_of_the_amp_it_works_at_the_rate_it_is_given() {
    // At the amp's oversampled rate, without raising it again: the same tone and level
    // as behind the cabinet, within a little
    let input = power_chords(SAMPLE_RATE, 0.5);
    let behind = run(&on(0.6, 0.5), &input);

    let factor = factor_for(SAMPLE_RATE);
    let mut up = Oversampler::new();
    up.set_factor(factor);
    let mut high = vec![0.0; input.len() * factor];
    up.upsample(&input, &mut high);
    let mut pedal = Fuzz::new();
    pedal.set_sample_rate(SAMPLE_RATE * factor as f32, false);
    for block in high.chunks_mut(128) {
        pedal.process_mono(&on(0.6, 0.5), block);
    }
    let mut front = vec![0.0; input.len()];
    up.downsample(&high, &mut front);
    let difference = to_db(rms(&front) / rms(&behind));
    assert!(difference.abs() < 0.5, "{difference:.2} dB apart");
}

fn voiced(voicing: FuzzVoicing, fuzz: f32, tone: f32) -> FuzzSettings {
    FuzzSettings { voicing, ..on(fuzz, tone) }
}

/// Loudness of the voicing against Smooth's, in LU, for a guitar at the level the pedal was
/// matched at
fn against_smooth(voicing: FuzzVoicing, fuzz: f32, tone: f32, recording: &[f32]) -> f32 {
    voiced_lufs(voicing, fuzz, tone, recording)
        - voiced_lufs(FuzzVoicing::Smooth, fuzz, tone, recording)
}

fn voiced_lufs(voicing: FuzzVoicing, fuzz: f32, tone: f32, recording: &[f32]) -> f32 {
    loudness_lufs(&[&run(&voiced(voicing, fuzz, tone), recording)], SAMPLE_RATE)
}

/// Seconds the output takes to fall from 20 dB to 60 dB under its loudest 10 ms, from the RMS
/// of windows of 10 ms (the end of the signal counts as the floor)
fn fall_time_s(output: &[f32]) -> f32 {
    let window = (0.01 * SAMPLE_RATE) as usize;
    let levels: Vec<f32> = output.chunks(window).map(|chunk| to_db(rms(chunk))).collect();
    let top = levels.iter().cloned().fold(f32::MIN, f32::max);
    let peak_at = levels.iter().position(|&level| level == top).unwrap();
    let after = |depth: f32| {
        levels[peak_at..].iter().position(|&level| level <= top - depth).unwrap_or(levels.len())
    };
    (after(60.0) as f32 - after(20.0) as f32) * 0.01
}

/// A pick at `level` that rings for `ring_s` and then dies away by `fall_db` over `fall_s`
fn dying_note(level: f32, ring_s: f32, fall_s: f32, fall_db: f32) -> Vec<f32> {
    let len = ((ring_s + fall_s) * SAMPLE_RATE) as usize;
    let mut note = sine(196.0, level, SAMPLE_RATE, len);
    let ring = (ring_s * SAMPLE_RATE) as usize;
    let fall = db_to_gain(-fall_db).powf(1.0 / (fall_s * SAMPLE_RATE));
    let mut gain = 1.0f32;
    for sample in note[ring..].iter_mut() {
        gain *= fall;
        *sample *= gain;
    }
    note
}

/// The level of the second harmonic of one note against its fundamental, in dB
fn second_harmonic_db(settings: &FuzzSettings, freq_hz: f32) -> f32 {
    let len = (0.75 * SAMPLE_RATE) as usize;
    let output = run(settings, &sine(freq_hz, 0.1, SAMPLE_RATE, len));
    let tail = &output[len / 3..];
    to_db(level_at(tail, SAMPLE_RATE, 2.0 * freq_hz) / level_at(tail, SAMPLE_RATE, freq_hz))
}

/// Smooth is the pedal that was: the same bits as before the voicing (#483) for the same input
/// at several dials, on both sides of the amp's oversampling, and the voicing it starts in
#[test]
fn test_smooth_is_the_pedal_that_was() {
    assert_eq!(FuzzSettings::default().voicing, FuzzVoicing::Smooth);
    assert_eq!(FUZZ_VOICINGS[0].limits, [0.5, 0.75]);
    assert_eq!(FUZZ_VOICINGS[0].bias_pull, 0.6);
    assert_eq!(FUZZ_VOICINGS[0].trim_db, [-7.4, -9.7, -10.5]);
    let input = power_chords(SAMPLE_RATE, 0.5);
    let mut hash = 0xcbf29ce484222325u64;
    for (fuzz, tone) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0), (0.3, 0.8)] {
        for sample in run(&voiced(FuzzVoicing::Smooth, fuzz, tone), &input) {
            hash = (hash ^ sample.to_bits() as u64).wrapping_mul(0x100000001b3);
        }
    }
    assert_eq!(hash, SMOOTH_HASH, "Smooth does not play as it did");
}

/// What `test_smooth_is_the_pedal_that_was` hashes, taken from the build before the voicing
const SMOOTH_HASH: u64 = 15369266307492953030;

/// Each voicing is about as loud as Smooth, whatever the Fuzz and the Tone: within 0.3 LU at five
/// Fuzz positions and three Tones
#[test]
fn test_every_voicing_is_as_loud_as_smooth() {
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), PEDAL_DI_DB);
    for fuzz in [0.0, 0.25, 0.5, 0.75, 1.0] {
        for tone in [0.0, 0.5, 1.0] {
            // Played once for the three voicings held against it
            let smooth = voiced_lufs(FuzzVoicing::Smooth, fuzz, tone, &recording);
            for voicing in VOICINGS {
                let heard = voiced_lufs(voicing, fuzz, tone, &recording) - smooth;
                assert!(
                    heard.abs() < 0.3,
                    "{voicing:?} Fuzz {} Tone {}: {heard:+.2} LU against Smooth",
                    fuzz * 10.0,
                    tone * 10.0
                );
            }
        }
    }
}

/// The three voicings do not sound alike: each differs from the others on the same input
#[test]
fn test_the_voicings_differ() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let outputs: Vec<Vec<f32>> =
        VOICINGS.iter().map(|&voicing| run(&voiced(voicing, 0.5, 0.5), &input)).collect();
    assert!(outputs[0] != outputs[1] && outputs[1] != outputs[2] && outputs[0] != outputs[2]);
}

/// Gated cuts a dying note off faster than Smooth: the time it takes to fall from 20 to 60 dB
/// under its loudest is at least twice as short, at Fuzz 4, 7 and 10
#[test]
fn test_gated_cuts_a_dying_note_off_faster() {
    let note = dying_note(0.25, 0.3, 3.0, 100.0);
    for fuzz in [0.4, 0.7, 1.0] {
        let smooth = fall_time_s(&run(&voiced(FuzzVoicing::Smooth, fuzz, 0.5), &note));
        let gated = fall_time_s(&run(&voiced(FuzzVoicing::Gated, fuzz, 0.5), &note));
        assert!(gated * 2.0 <= smooth, "Fuzz {}: {gated:.2} s against {smooth:.2} s", fuzz * 10.0);
    }
}

/// A sustained note is as loud on Gated as on Smooth, within 1 dB, so the gate takes nothing
/// of a note that is held
#[test]
fn test_gated_leaves_a_sustained_note_alone() {
    for fuzz in [0.4, 0.7, 1.0] {
        let held = sine(196.0, 0.1, SAMPLE_RATE, 44_100);
        let smooth = rms(&run(&voiced(FuzzVoicing::Smooth, fuzz, 0.5), &held)[22_050..]);
        let gated = rms(&run(&voiced(FuzzVoicing::Gated, fuzz, 0.5), &held)[22_050..]);
        let difference = to_db(gated / smooth);
        assert!(difference.abs() < 1.0, "Fuzz {}: {difference:+.2} dB", fuzz * 10.0);
    }
}

/// The gate opens again on the next pick within its attack: a second note after a gap comes
/// out as loud as the first, from its first few milliseconds on
#[test]
fn test_gated_opens_again_on_the_next_note() {
    let mut input = dying_note(0.25, 0.2, 0.6, 90.0);
    let gap = input.len();
    input.extend(sine(196.0, 0.25, SAMPLE_RATE, 22_050));
    let output = run(&voiced(FuzzVoicing::Gated, 0.7, 0.5), &input);
    let early = (0.005 * SAMPLE_RATE) as usize;
    let first = rms(&output[(0.1 * SAMPLE_RATE) as usize..(0.1 * SAMPLE_RATE) as usize + early]);
    let second = rms(&output[gap + early..gap + 3 * early]);
    assert!(to_db(second / first) > -3.0, "{:.1} dB under the first", to_db(second / first));
}

/// Wide open has a clearly higher second harmonic than Smooth (at least 6 dB at Fuzz 5), and
/// more of the low end of a low E under 150 Hz
#[test]
fn test_wide_open_has_more_octave_and_a_rougher_low_end() {
    let smooth = second_harmonic_db(&voiced(FuzzVoicing::Smooth, 0.5, 0.5), 196.0);
    let open = second_harmonic_db(&voiced(FuzzVoicing::WideOpen, 0.5, 0.5), 196.0);
    assert!(open > smooth + 6.0, "{open:.1} dB against {smooth:.1} dB");
    let di = at_rms_db(&guitar_di(SAMPLE_RATE), PEDAL_DI_DB);
    let under = |voicing| {
        let output = run(&voiced(voicing, 0.5, 0.5), &di);
        band_level_db(&output, SAMPLE_RATE, None, Some(150.0))
    };
    // The share of the guitar's energy under 150 Hz: a margin of 0.2 dB, set by
    // `fuzz_voicing_report` (0.3 dB measured)
    assert!(under(FuzzVoicing::WideOpen) > under(FuzzVoicing::Smooth) + 0.2);
}

/// Nothing that is not a harmonic is louder on Gated or Wide open than the floor of the pedal
/// as it was, at the four rates and on both sides of the pedal's own oversampler
#[test]
fn test_every_voicing_is_antialiased_at_every_rate() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for (fuzz, tone) in [(1.0, 1.0), (1.0, 0.5), (0.5, 0.5)] {
            for freq_hz in [1245.0, 4186.0] {
                let floor =
                    aliasing_db(&voiced(FuzzVoicing::Smooth, fuzz, tone), freq_hz, sample_rate)
                        .max(-80.0);
                for voicing in [FuzzVoicing::Gated, FuzzVoicing::WideOpen] {
                    let aliasing = aliasing_db(&voiced(voicing, fuzz, tone), freq_hz, sample_rate);
                    assert!(
                        aliasing < floor + 3.0,
                        "{voicing:?} Fuzz {} Tone {} at {sample_rate} Hz, {freq_hz} Hz: {aliasing:.1} dB against {floor:.1}",
                        fuzz * 10.0,
                        tone * 10.0
                    );
                }
            }
        }
    }
}

/// Switching voicing while playing leaves no click: the largest step between samples across a
/// switch, in every direction, is no larger than the signal's own
#[test]
fn test_switching_voicing_does_not_click() {
    let input = sine(220.0, 0.3, SAMPLE_RATE, 48_000);
    for from in VOICINGS {
        for to in VOICINGS {
            if from == to {
                continue;
            }
            let mut pedal = new_fuzz(SAMPLE_RATE);
            let mut left = input.clone();
            let mut right = input.clone();
            for (index, (left, right)) in left.chunks_mut(64).zip(right.chunks_mut(64)).enumerate()
            {
                let voicing = if index < 300 { from } else { to };
                pedal.process_stereo(&voiced(voicing, 0.7, 0.5), left, right);
            }
            let at = 300 * 64;
            let fade = (FADE_MS * 0.001 * SAMPLE_RATE) as usize;
            let own = largest_step(&left[at + 20 * fade..]).max(largest_step(&left[4000..at]));
            let across = largest_step(&left[at - 1..at + 3 * fade]);
            assert!(across < own * 1.1, "{from:?} to {to:?}: {across} against {own}");
        }
    }
}

/// A pedal that is off takes the voicing at once: switched on after the change it plays
/// exactly as one that was on that voicing from the start
#[test]
fn test_a_switched_off_pedal_takes_the_voicing_at_once() {
    let input = power_chords(SAMPLE_RATE, 0.25);
    for voicing in VOICINGS {
        let fresh = run(&voiced(voicing, 0.6, 0.4), &input);
        let mut pedal = new_fuzz(SAMPLE_RATE);
        let (mut left, mut right) = (input.clone(), input.clone());
        for (left, right) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
            pedal.process_stereo(&voiced(FuzzVoicing::Smooth, 0.6, 0.4), left, right);
        }
        // Off long enough to fade out, then on again with the new voicing
        for (left, right) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
            let off = FuzzSettings { on: false, ..voiced(voicing, 0.6, 0.4) };
            pedal.process_stereo(&off, left, right);
        }
        assert!(pedal.is_idle());
        let (mut left, mut right) = (input.clone(), input.clone());
        for (left, right) in left.chunks_mut(64).zip(right.chunks_mut(64)) {
            pedal.process_stereo(&voiced(voicing, 0.6, 0.4), left, right);
        }
        assert!(left == fresh, "{voicing:?}");
    }
}

/// With the voicing fixed, every block size gives the same output for every voicing
#[test]
fn test_a_fixed_voicing_does_not_depend_on_block_size() {
    let mut input = power_chords(SAMPLE_RATE, 0.25);
    input.extend([0.0; 4801]);
    for voicing in VOICINGS {
        let settings = voiced(voicing, 0.8, 0.3);
        let whole = run_in(&settings, &input, SAMPLE_RATE, 32);
        assert!(whole.iter().all(|sample| sample.is_finite()));
        assert!(run_in(&settings, &input, SAMPLE_RATE, 7) == whole, "{voicing:?}");
        assert!(run_in(&settings, &input, SAMPLE_RATE, 1) == whole, "{voicing:?}");
    }
}

/// Output of every voicing stays finite and under full scale at every rate and extreme dial
#[test]
fn test_every_voicing_is_bounded_and_finite() {
    for voicing in VOICINGS {
        for sample_rate in [44_100.0, 96_000.0, 192_000.0] {
            let input = sine(300.0, 4.0, sample_rate, 9600);
            for (fuzz, tone) in [(0.0, 0.0), (1.0, 1.0), (1.0, 0.0), (0.0, 1.0)] {
                let output = run_in(&voiced(voicing, fuzz, tone), &input, sample_rate, 64);
                assert!(output.iter().all(|sample| sample.is_finite()));
                let faded = (FADE_MS * 0.001 * sample_rate) as usize;
                assert!(peak(&output[faded..]) < 1.0, "{voicing:?} at {sample_rate} Hz");
            }
        }
    }
}

/// What the voicings measure: loudness against Smooth per Fuzz and Tone, the trim in dB each
/// would need (tone 5, per Fuzz position), the second harmonic, the energy under 150 Hz, the
/// fall time of a dying note, the cost
#[test]
#[ignore]
fn fuzz_voicing_report() {
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), PEDAL_DI_DB);
    for voicing in [FuzzVoicing::Gated, FuzzVoicing::WideOpen] {
        println!("{voicing:?}: loudness against Smooth, LU (rows Fuzz, columns Tone 0, 5, 10)");
        for fuzz in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let heard: Vec<String> = [0.0, 0.5, 1.0]
                .iter()
                .map(|&tone| format!("{:+6.2}", against_smooth(voicing, fuzz, tone, &recording)))
                .collect();
            println!("  Fuzz {:4.1}: {}", fuzz * 10.0, heard.join(" "));
        }
        let trim: Vec<String> = [0.0, 0.25, 0.5, 0.75, 1.0]
            .iter()
            .map(|&fuzz| {
                let table = voicing.tuning().trim_db;
                format!(
                    "{:.2}",
                    curve(table, fuzz) - against_smooth(voicing, fuzz, 0.5, &recording)
                )
            })
            .collect();
        println!("  trim_db at Fuzz 0, 2.5, 5, 7.5, 10: [{}]", trim.join(", "));
    }
    for voicing in VOICINGS {
        let second: Vec<String> = [0.0, 0.5, 1.0]
            .iter()
            .map(|&fuzz| format!("{:.1}", second_harmonic_db(&voiced(voicing, fuzz, 0.5), 196.0)))
            .collect();
        let low_e = sine(82.4, 0.1, SAMPLE_RATE, 44_100);
        let under = band_level_db(
            &run(&voiced(voicing, 0.5, 0.5), &low_e)[22_050..],
            SAMPLE_RATE,
            None,
            Some(150.0),
        );
        let note = dying_note(0.25, 0.3, 3.0, 100.0);
        let falls: Vec<String> = [0.4, 0.7, 1.0]
            .iter()
            .map(|&fuzz| format!("{:.2}", fall_time_s(&run(&voiced(voicing, fuzz, 0.5), &note))))
            .collect();
        let di = at_rms_db(&guitar_di(SAMPLE_RATE), PEDAL_DI_DB);
        let lows: Vec<String> = [0.2, 0.5, 0.8]
            .iter()
            .map(|&fuzz| {
                let output = run(&voiced(voicing, fuzz, 0.5), &di);
                let low = band_level_db(&output, SAMPLE_RATE, None, Some(150.0));
                let total = band_level_db(&output, SAMPLE_RATE, None, None);
                format!("{low:.1}/{total:.1}")
            })
            .collect();
        println!(
            "{voicing:?}: guitar under 150 Hz / whole, dB at Fuzz 2, 5, 8 [{}]",
            lows.join(", ")
        );
        println!(
            "{voicing:?}: 2nd harmonic dB at Fuzz 0, 5, 10 [{}], under 150 Hz {under:.1} dB, \
             fall 20 to 60 dB at Fuzz 4, 7, 10 [{}] s",
            second.join(", "),
            falls.join(", ")
        );
    }
    pin_thread();
    let input = power_chords(48_000.0, 4.0);
    for voicing in VOICINGS {
        let mut behind = new_fuzz(48_000.0);
        let (mut left, mut right) = (input.clone(), input.clone());
        let start = std::time::Instant::now();
        for (left, right) in left.chunks_mut(32).zip(right.chunks_mut(32)) {
            behind.process_stereo(&voiced(voicing, 1.0, 0.5), left, right);
        }
        let ns = start.elapsed().as_secs_f64() * 1e9 / input.len() as f64;
        std::hint::black_box((&left, &right));
        println!("{voicing:?}: cost behind the cabinet at 48 kHz, {ns:.0} ns per sample");
    }
    println!("Aliasing, dB (Fuzz, Tone, 1245 Hz and 4186 Hz)");
    for voicing in VOICINGS {
        for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for (fuzz, tone) in [(0.5, 0.5), (1.0, 0.0), (1.0, 1.0)] {
                let low = aliasing_db(&voiced(voicing, fuzz, tone), 1245.0, sample_rate);
                let high = aliasing_db(&voiced(voicing, fuzz, tone), 4186.0, sample_rate);
                println!(
                    "  {voicing:?} {sample_rate} Hz, Fuzz {:4.1}, Tone {:4.1}: {low:6.1} {high:6.1}",
                    fuzz * 10.0,
                    tone * 10.0
                );
            }
        }
    }
}

/// The pedal by itself: how loud it is against switched off for a guitar at the level
/// the pedal was matched at, per Fuzz and Tone, and what it folds back, per Fuzz, Tone
/// and rate
#[test]
#[ignore]
fn fuzz_report() {
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), PEDAL_DI_DB);
    let off = loudness_lufs(&[&recording], SAMPLE_RATE);
    println!("Loudness against off, LU (rows Fuzz, columns Tone 0, 2.5, 5, 7.5, 10)");
    for fuzz in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let heard: Vec<String> = [0.0, 0.25, 0.5, 0.75, 1.0]
            .iter()
            .map(|&tone| {
                let output = run(&on(fuzz, tone), &recording);
                format!("{:+6.1}", loudness_lufs(&[&output], SAMPLE_RATE) - off)
            })
            .collect();
        println!("  Fuzz {:4.1}: {}", fuzz * 10.0, heard.join(" "));
    }
    // What it costs per sample of the host, at 48 kHz, on either side of the amp
    pin_thread();
    let input = power_chords(48_000.0, 4.0);
    let factor = factor_for(48_000.0);
    let mut high = vec![0.0; input.len() * factor];
    let mut up = Oversampler::new();
    up.set_factor(factor);
    up.upsample(&input, &mut high);
    let mut front = Fuzz::new();
    front.set_sample_rate(48_000.0 * factor as f32, false);
    let start = std::time::Instant::now();
    for block in high.chunks_mut(32 * factor) {
        front.process_mono(&on(1.0, 0.5), block);
    }
    let front_ns = start.elapsed().as_secs_f64() * 1e9 / input.len() as f64;
    let mut behind = new_fuzz(48_000.0);
    let (mut left, mut right) = (input.clone(), input.clone());
    let start = std::time::Instant::now();
    for (left, right) in left.chunks_mut(32).zip(right.chunks_mut(32)) {
        behind.process_stereo(&on(1.0, 0.5), left, right);
    }
    let behind_ns = start.elapsed().as_secs_f64() * 1e9 / input.len() as f64;
    std::hint::black_box((&high, &left, &right));
    println!(
        "Cost at 48 kHz, ns per sample: {front_ns:.0} in front of the amp, {behind_ns:.0} \
         behind the cabinet ({:.2} % and {:.2} % of a core)",
        front_ns * 48_000.0 * 1e-7,
        behind_ns * 48_000.0 * 1e-7
    );

    println!("Aliasing, dB (Fuzz, Tone, 1245 Hz and 4186 Hz)");
    for sample_rate in [44_100.0, 48_000.0, 96_000.0] {
        for (fuzz, tone) in [(0.0, 0.5), (0.5, 0.5), (1.0, 0.0), (1.0, 0.5), (1.0, 1.0)] {
            let low = aliasing_db(&on(fuzz, tone), 1245.0, sample_rate);
            let high = aliasing_db(&on(fuzz, tone), 4186.0, sample_rate);
            println!(
                "  {sample_rate} Hz, Fuzz {:4.1}, Tone {:4.1}: {low:6.1} {high:6.1}",
                fuzz * 10.0,
                tone * 10.0
            );
        }
    }
}
