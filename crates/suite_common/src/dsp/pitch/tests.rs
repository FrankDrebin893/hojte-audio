use super::*;
use std::f64::consts::PI as PI64;

const SAMPLE_RATE: f32 = 44100.0;

// Test signals are one second long. Measurements skip the first third, so the shifter
// has settled on the note.
const NUM_SAMPLES: usize = 44100;
const SETTLE: usize = 14700;

// A tone that does not fade is measured for half a second after it has rung for two: until then
// the engine changes its tone for its age (`age`), and the level goes after that
const STEADY_SAMPLES: usize = 110250;
const STEADY: usize = 88200;

// What a measurement has to stay under, in dB of artifacts
const SINE_CLEAN: f64 = -45.0;
const TONE_CLEAN: f64 = -40.0;
const STRING_CLEAN: f64 = -40.0;
const CHORD_CLEAN: f64 = -18.0;

fn new_shifter(semitones: i32) -> PitchShifter {
    let mut shifter = PitchShifter::new();
    shifter.set_sample_rate(SAMPLE_RATE);
    shifter.set_semitones(semitones);
    shifter
}

fn shift_ratio(semitones: i32) -> f64 {
    2.0_f64.powf(semitones as f64 / 12.0)
}

fn generate_sine_wave(frequency: f64, sample_rate: f32, num_samples: usize) -> Vec<f32> {
    (0..num_samples)
        .map(|i| (2.0 * PI64 * frequency * i as f64 / sample_rate as f64).sin() as f32)
        .collect()
}

/// Steady tone with harmonics falling off as 1/n
fn generate_harmonic_tone(frequency: f64, harmonics: usize, num_samples: usize) -> Vec<f32> {
    let scale: f64 = (1..=harmonics).map(|h| 1.0 / h as f64).sum();
    (0..num_samples)
        .map(|i| {
            let phase = 2.0 * PI64 * frequency * i as f64 / SAMPLE_RATE as f64;
            let sum: f64 = (1..=harmonics).map(|h| (phase * h as f64).sin() / h as f64).sum();
            (sum / scale) as f32
        })
        .collect()
}

fn generate_chord(notes: &[f64], harmonics: usize, num_samples: usize) -> Vec<f32> {
    let mut chord = vec![0.0; num_samples];
    for &note in notes {
        for (sum, sample) in
            chord.iter_mut().zip(generate_harmonic_tone(note, harmonics, num_samples))
        {
            *sum += sample / notes.len() as f32;
        }
    }
    chord
}

fn generate_noise(num_samples: usize) -> Vec<f32> {
    let mut seed = 987654321_u32;
    (0..num_samples)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 9) as f32 / (1 << 22) as f32 - 1.0
        })
        .collect()
}

fn process_buffer(shifter: &mut PitchShifter, input: &[f32]) -> Vec<f32> {
    input.iter().map(|&s| shifter.process_sample(s)).collect()
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

/// The partials a shifted tone should consist of
fn shifted_partials(notes: &[f64], harmonics: usize, semitones: i32, sample_rate: f32) -> Vec<f64> {
    let mut partials: Vec<f64> = notes
        .iter()
        .flat_map(|&note| (1..=harmonics).map(move |h| note * h as f64))
        .map(|frequency| frequency * shift_ratio(semitones))
        .filter(|&frequency| frequency < sample_rate as f64 * 0.45)
        .collect();
    partials.sort_by(|a, b| a.partial_cmp(b).unwrap());
    partials.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    partials
}

/// Energy that is not at any of the expected frequencies, relative to the total, in dB.
/// Lower is cleaner. Each expected partial is fitted by least squares and removed; what
/// remains is the sidebands, clicks and noise the shifter added.
fn artifact_ratio_db(signal: &[f32], sample_rate: f32, partials: &[f64]) -> f64 {
    let len = signal.len();
    let window: Vec<f64> =
        (0..len).map(|i| 0.5 - 0.5 * (2.0 * PI64 * i as f64 / len as f64).cos()).collect();
    let mut residual: Vec<f64> = signal.iter().map(|&s| s as f64).collect();
    let energy =
        |samples: &[f64]| -> f64 { samples.iter().zip(&window).map(|(s, w)| w * s * s).sum() };
    let total = energy(&residual);

    for _ in 0..2 {
        for &frequency in partials {
            let omega = 2.0 * PI64 * frequency / sample_rate as f64;
            let (mut cc, mut ss, mut cs, mut yc, mut ys) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for i in 0..len {
                let (sin, cos) = (omega * i as f64).sin_cos();
                cc += window[i] * cos * cos;
                ss += window[i] * sin * sin;
                cs += window[i] * cos * sin;
                yc += window[i] * residual[i] * cos;
                ys += window[i] * residual[i] * sin;
            }
            let det = cc * ss - cs * cs;
            let a = (yc * ss - ys * cs) / det;
            let b = (ys * cc - yc * cs) / det;
            for i in 0..len {
                let (sin, cos) = (omega * i as f64).sin_cos();
                residual[i] -= a * cos + b * sin;
            }
        }
    }

    10.0 * (energy(&residual) / total).max(1e-20).log10()
}

/// Shifts a steady tone and measures how much of the output is not the shifted tone
fn measure_artifacts(notes: &[f64], harmonics: usize, semitones: i32, latency_ms: f32) -> f64 {
    let mut shifter = new_shifter(semitones);
    shifter.set_latency_ms(latency_ms);
    let output = process_buffer(&mut shifter, &generate_chord(notes, harmonics, STEADY_SAMPLES));
    let partials = shifted_partials(notes, harmonics, semitones, SAMPLE_RATE);
    artifact_ratio_db(&output[STEADY..], SAMPLE_RATE, &partials)
}

/// The notes of chords as a guitar plays them: equal temperament, so no two notes share
/// a period
const E_POWER: [f64; 3] = [82.41, 123.47, 164.81];
const E_MAJOR: [f64; 6] = [82.41, 123.47, 164.81, 207.65, 246.94, 329.63];
const A_MINOR_HIGH: [f64; 3] = [220.0, 261.63, 329.63];

/// Stiffness of a string: its partials lie a little above whole multiples
const STIFFNESS: f64 = 1.2e-4;

/// The partials of a plucked string up to 6 kHz: (frequency, level, decay time in s)
fn string_partials(note: f64) -> Vec<(f64, f64, f64)> {
    (1..)
        .map(|n| n as f64)
        .map(|n| {
            let frequency = n * note * (1.0 + STIFFNESS * n * n).sqrt();
            let level = (n * PI64 * 0.18).sin().abs() / n;
            (frequency, level, 2.2 / (1.0 + 0.012 * n * n))
        })
        .take_while(|&(frequency, _, _)| frequency < 6000.0)
        .collect()
}

/// Plucked strings ringing together, each partial with its own decay, played `ratio`
/// times higher: at a ratio other than 1 this is what a perfect shifter would put out
fn generate_strings(notes: &[f64], ratio: f64, sample_rate: f32, num_samples: usize) -> Vec<f32> {
    let mut signal = vec![0.0_f64; num_samples];
    let mut seed = 2463534242_u32;
    for &note in notes {
        for (frequency, level, decay) in string_partials(note) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let phase = 2.0 * PI64 * (seed >> 8) as f64 / (1 << 24) as f64;
            let frequency = frequency * ratio;
            if frequency > 0.45 * sample_rate as f64 {
                continue;
            }
            for (i, sample) in signal.iter_mut().enumerate() {
                let t = i as f64 / sample_rate as f64;
                *sample += level * (-t / decay).exp() * (2.0 * PI64 * frequency * t + phase).sin();
            }
        }
    }
    let scale = 0.25 / (notes.len() as f64).sqrt();
    signal
        .iter()
        .enumerate()
        .map(|(i, sample)| {
            // A pick's attack: 3 ms
            let attack = (i as f64 / (0.003 * sample_rate as f64)).min(1.0);
            (scale * attack * sample) as f32
        })
        .collect()
}

/// The frequencies strings shifted by `semitones` should consist of
fn shifted_string_partials(notes: &[f64], semitones: i32, sample_rate: f32) -> Vec<f64> {
    let mut partials: Vec<f64> = notes
        .iter()
        .flat_map(|&note| string_partials(note))
        .map(|(frequency, _, _)| frequency * shift_ratio(semitones))
        .filter(|&frequency| frequency < sample_rate as f64 * 0.45)
        .collect();
    partials.sort_by(|a, b| a.partial_cmp(b).unwrap());
    partials.dedup_by(|a, b| (*a - *b).abs() < 2.0);
    partials
}

/// Like `artifact_ratio_db` for partials that fade: each is fitted with a level that may
/// rise or fall in a straight line over the span, so a decay is not taken for an artifact
fn fading_artifact_ratio_db(signal: &[f32], sample_rate: f32, partials: &[f64]) -> f64 {
    let len = signal.len();
    let window: Vec<f64> =
        (0..len).map(|i| 0.5 - 0.5 * (2.0 * PI64 * i as f64 / len as f64).cos()).collect();
    let mut residual: Vec<f64> = signal.iter().map(|&s| s as f64).collect();
    let energy =
        |samples: &[f64]| -> f64 { samples.iter().zip(&window).map(|(s, w)| w * s * s).sum() };
    let total = energy(&residual);
    let mut fitted = vec![[0.0_f64; 4]; partials.len()];

    for _ in 0..4 {
        for (partial, &frequency) in partials.iter().enumerate() {
            let omega = 2.0 * PI64 * frequency / sample_rate as f64;
            let basis = |i: usize| {
                let (sin, cos) = (omega * i as f64).sin_cos();
                let slope = 2.0 * i as f64 / len as f64 - 1.0;
                [cos, sin, slope * cos, slope * sin]
            };
            // Put this partial back, then fit it again to what the others have left
            let mut normal = [[0.0_f64; 5]; 4];
            for i in 0..len {
                let basis = basis(i);
                let was: f64 = (0..4).map(|k| fitted[partial][k] * basis[k]).sum();
                residual[i] += was;
                for row in 0..4 {
                    for column in 0..4 {
                        normal[row][column] += window[i] * basis[row] * basis[column];
                    }
                    normal[row][4] += window[i] * basis[row] * residual[i];
                }
            }
            // Four equations, by elimination
            for pivot in 0..4 {
                let scale = normal[pivot][pivot];
                for column in pivot..5 {
                    normal[pivot][column] /= scale;
                }
                for row in 0..4 {
                    if row != pivot {
                        let factor = normal[row][pivot];
                        for column in pivot..5 {
                            normal[row][column] -= factor * normal[pivot][column];
                        }
                    }
                }
            }
            for k in 0..4 {
                fitted[partial][k] = normal[k][4];
            }
            for (i, sample) in residual.iter_mut().enumerate() {
                let basis = basis(i);
                *sample -= (0..4).map(|k| fitted[partial][k] * basis[k]).sum::<f64>();
            }
        }
    }

    10.0 * (energy(&residual) / total).max(1e-20).log10()
}

/// Span the string measurements are taken over: 186 ms, from a quarter second in
const STRING_SPAN: std::ops::Range<usize> = 11025..11025 + 8192;

/// Shifts ringing strings and measures how much of the output is not the shifted strings
fn measure_string_artifacts(notes: &[f64], semitones: i32, latency_ms: f32) -> f64 {
    let mut shifter = new_shifter(semitones);
    shifter.set_latency_ms(latency_ms);
    let input = generate_strings(notes, 1.0, SAMPLE_RATE, 22050);
    let output = process_buffer(&mut shifter, &input);
    let partials = shifted_string_partials(notes, semitones, SAMPLE_RATE);
    fading_artifact_ratio_db(&output[STRING_SPAN], SAMPLE_RATE, &partials)
}

/// Samples the shifter takes to be back at the dry input after a shift ends
fn fade_len(shifter: &PitchShifter) -> usize {
    (1.0 / shifter.fade_step).ceil() as usize + 1
}

#[test]
fn test_passthrough_is_exact_at_zero_semitones() {
    let mut shifter = new_shifter(0);

    let input = generate_harmonic_tone(110.0, 10, 4000);
    let output = process_buffer(&mut shifter, &input);

    for i in MIN_DELAY..input.len() {
        assert_eq!(output[i], input[i - MIN_DELAY], "Sample {} was altered", i);
    }
}

#[test]
fn test_returns_to_passthrough_after_shifting() {
    let mut shifter = new_shifter(-3);

    let input = generate_harmonic_tone(110.0, 10, 30000);
    let mut output = process_buffer(&mut shifter, &input[..20000]);
    shifter.set_semitones(0);
    output.extend(process_buffer(&mut shifter, &input[20000..]));

    // One crossfade back to the dry input, then untouched again
    for i in 20000 + fade_len(&shifter)..input.len() {
        assert_eq!(output[i], input[i - MIN_DELAY], "Sample {} was altered", i);
    }
}

/// Level of one frequency in a signal, in dB (Hann-windowed single-bin transform)
fn level_at_db(signal: &[f32], sample_rate: f32, frequency: f64) -> f64 {
    let len = signal.len();
    let omega = 2.0 * PI64 * frequency / sample_rate as f64;
    let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
    for (i, &sample) in signal.iter().enumerate() {
        let w = 0.5 - 0.5 * (2.0 * PI64 * i as f64 / len as f64).cos();
        let (sin, cos) = (omega * i as f64).sin_cos();
        re += w * sample as f64 * cos;
        im += w * sample as f64 * sin;
        weight += w;
    }
    20.0 * (2.0 * (re * re + im * im).sqrt() / weight).max(1e-12).log10()
}

/// Runs a shifter with the blend set every sample, as the plugin does
fn process_blended(shifter: &mut PitchShifter, input: &[f32], blend: f32) -> Vec<f32> {
    input
        .iter()
        .map(|&s| {
            shifter.set_blend(blend);
            shifter.process_sample(s)
        })
        .collect()
}

#[test]
fn test_full_blend_is_the_shifted_output_unchanged() {
    // 100 % is the default and the sound without the knob, bit for bit
    let input = generate_harmonic_tone(110.0, 10, NUM_SAMPLES);
    for semitones in [-12, -5, 7, 12] {
        let without_knob = process_buffer(&mut new_shifter(semitones), &input);
        let at_full = process_blended(&mut new_shifter(semitones), &input, 1.0);
        for (i, (a, b)) in without_knob.iter().zip(&at_full).enumerate() {
            assert_eq!(a.to_bits(), b.to_bits(), "Semitones={}: sample {} changed", semitones, i);
        }
    }
}

#[test]
fn test_no_blend_is_the_dry_input_at_every_shift() {
    let input = generate_harmonic_tone(110.0, 10, 20000);
    for semitones in -12..=12 {
        let output = process_blended(&mut new_shifter(semitones), &input, 0.0);
        assert!(output[..MIN_DELAY].iter().all(|&s| s == 0.0));
        for i in MIN_DELAY..input.len() {
            assert_eq!(
                output[i].to_bits(),
                input[i - MIN_DELAY].to_bits(),
                "Semitones={}: sample {} is not the dry input",
                semitones,
                i
            );
        }
    }
}

#[test]
fn test_no_shift_passes_through_at_any_blend() {
    let input = generate_harmonic_tone(110.0, 10, 4000);
    for blend in [0.0, 0.3, 0.5, 1.0] {
        let output = process_blended(&mut new_shifter(0), &input, blend);
        for i in MIN_DELAY..input.len() {
            assert_eq!(
                output[i],
                input[i - MIN_DELAY],
                "Blend={}: sample {} was altered",
                blend,
                i
            );
        }
    }
}

#[test]
fn test_bypass_returns_to_passthrough_at_any_blend() {
    // Bypass is a shift of 0: after one crossfade back it is bit-exact whatever the blend
    let input = generate_harmonic_tone(110.0, 10, 30000);
    for blend in [0.0, 0.3, 0.5, 1.0] {
        let mut shifter = new_shifter(-12);
        let mut output = process_blended(&mut shifter, &input[..20000], blend);
        shifter.set_semitones(0);
        output.extend(process_blended(&mut shifter, &input[20000..], blend));
        for i in 20000 + fade_len(&shifter)..input.len() {
            assert_eq!(
                output[i],
                input[i - MIN_DELAY],
                "Blend={}: sample {} was altered",
                blend,
                i
            );
        }
    }
}

#[test]
fn test_half_blend_is_a_two_note_harmony() {
    // A fifth up on a 110 Hz sine: both notes at the same level, and nothing else
    let input = generate_sine_wave(110.0, SAMPLE_RATE, NUM_SAMPLES);
    let shifted = 110.0 * shift_ratio(7);
    let mixed = process_blended(&mut new_shifter(7), &input, 0.5);

    let dry_db = level_at_db(&mixed[SETTLE..], SAMPLE_RATE, 110.0);
    let wet_db = level_at_db(&mixed[SETTLE..], SAMPLE_RATE, shifted);
    assert!(
        (dry_db - wet_db).abs() < 1.0,
        "110 Hz at {:.2} dB, {:.1} Hz at {:.2} dB",
        dry_db,
        shifted,
        wet_db
    );

    let artifacts = artifact_ratio_db(&mixed[SETTLE..], SAMPLE_RATE, &[110.0, shifted]);
    assert!(artifacts < -40.0, "Artifacts at {:.1} dB", artifacts);
}

#[test]
fn test_no_clicks_when_turning_blend() {
    // Blend swept 0 to 100 % and back over 50 ms while shifting an octave down
    let mut shifter = new_shifter(-12);
    let input = generate_sine_wave(220.0, SAMPLE_RATE, 60000);
    let sweep = (SAMPLE_RATE * 0.05) as usize;
    let mut previous = 0.0;
    for (i, &sample) in input.iter().enumerate() {
        let phase = (i % (2 * sweep)) as f32 / sweep as f32;
        shifter.set_blend(if phase < 1.0 { phase } else { 2.0 - phase });

        let output = shifter.process_sample(sample);
        assert!(output.is_finite() && output.abs() < 1.5, "Sample {}: output {}", i, output);

        // The same measure as test_no_clicks_on_parameter_changes
        let step = (output - previous).abs();
        assert!(step < 0.25, "Sample {}: jumped by {}", i, step);
        previous = output;
    }
}

#[test]
fn test_sine_stays_clean_at_all_semitones() {
    for semitones in -12..=12 {
        for note in [82.41, 196.0, 659.26] {
            let artifacts = measure_artifacts(&[note], 1, semitones, 15.0);
            assert!(
                artifacts < SINE_CLEAN,
                "Semitones={}, {} Hz: artifacts at {:.1} dB",
                semitones,
                note,
                artifacts
            );
        }
    }
}

#[test]
fn test_harmonic_tone_stays_clean() {
    for semitones in [-12, -7, -5, -2, -1, 1, 2, 5, 7, 12] {
        let artifacts = measure_artifacts(&[110.0], 10, semitones, 15.0);
        assert!(
            artifacts < TONE_CLEAN,
            "Semitones={}: artifacts at {:.1} dB",
            semitones,
            artifacts
        );
    }
}

#[test]
fn test_a_ringing_string_stays_clean() {
    // What the splicing shifter before this one buzzed on: a string's partials are not
    // whole multiples, so no period repeats exactly
    for note in [82.41, 196.0, 659.26] {
        for semitones in [-12, -5, 7, 12] {
            let artifacts = measure_string_artifacts(&[note], semitones, 15.0);
            assert!(
                artifacts < STRING_CLEAN,
                "{} Hz, semitones={}: artifacts at {:.1} dB",
                note,
                semitones,
                artifacts
            );
        }
    }
}

#[test]
fn test_chords_stay_clean_at_the_default_latency() {
    // Equal-tempered chords, whose notes share no period short enough to splice on
    for (name, chord) in [("E5", &E_POWER[..]), ("E", &E_MAJOR[..]), ("Am", &A_MINOR_HIGH[..])] {
        for semitones in [-12, -5, -2, 2, 7, 12] {
            let artifacts = measure_string_artifacts(chord, semitones, 15.0);
            assert!(
                artifacts < CHORD_CLEAN,
                "{}, semitones={}: artifacts at {:.1} dB",
                name,
                semitones,
                artifacts
            );
        }
    }
}

#[test]
fn test_stays_clean_at_other_sample_rates() {
    // 96 and 192 kHz go through the step down to the engine's rate and back
    for sample_rate in [48000.0_f32, 96000.0, 192000.0] {
        for semitones in [-2, 7] {
            let mut shifter = PitchShifter::new();
            shifter.set_sample_rate(sample_rate);
            shifter.set_semitones(semitones);

            let num_samples = (2.5 * sample_rate) as usize;
            let steady = 2 * sample_rate as usize;
            let input = generate_sine_wave(110.0, sample_rate, num_samples);
            let output = process_buffer(&mut shifter, &input);

            let partials = shifted_partials(&[110.0], 1, semitones, sample_rate);
            let artifacts = artifact_ratio_db(&output[steady..], sample_rate, &partials);
            assert!(
                artifacts < SINE_CLEAN,
                "{} Hz, semitones={}: artifacts at {:.1} dB",
                sample_rate,
                semitones,
                artifacts
            );
            let ratio = rms(&output[steady..]) / rms(&input[steady..]);
            assert!((ratio - 1.0).abs() < 0.02, "{} Hz: level times {}", sample_rate, ratio);
        }
    }
}

#[test]
fn test_level_is_preserved() {
    for semitones in [-12, -2, 2, 12] {
        let mut shifter = new_shifter(semitones);

        let input = generate_sine_wave(196.0, SAMPLE_RATE, STEADY_SAMPLES);
        let output = process_buffer(&mut shifter, &input);

        let ratio = rms(&output[STEADY..]) / rms(&input[STEADY..]);
        assert!(
            (ratio - 1.0).abs() < 0.02,
            "Semitones={}: level changed by a factor of {}",
            semitones,
            ratio
        );
    }
}

#[test]
fn test_a_chord_keeps_its_level() {
    // Against the same chord played that much higher or lower. Partials of two strings
    // that nearly meet beat at another rate once shifted, which moves the level a little
    for semitones in [-12, -5, 7, 12] {
        let input = generate_strings(&E_MAJOR, 1.0, SAMPLE_RATE, NUM_SAMPLES);
        let wanted = generate_strings(&E_MAJOR, shift_ratio(semitones), SAMPLE_RATE, NUM_SAMPLES);
        let output = process_buffer(&mut new_shifter(semitones), &input);
        let ratio = rms(&output[SETTLE..]) / rms(&wanted[SETTLE..]);
        assert!(
            (20.0 * ratio.log10()).abs() < 1.0,
            "Semitones={}: level changed by {:.2} dB",
            semitones,
            20.0 * ratio.log10()
        );
    }
}

/// An electric guitar's note: a string's partials (1/n) through a pickup, whose treble
/// peak (3 kHz) and fall above it stay where they are in Hz whatever note is played, as does
/// the fall towards the bottom of a string picked near the bridge and heard near it (6 dB an
/// octave each)
fn guitar_partials(note: f64) -> Vec<(f64, f64)> {
    (1..)
        .map(|n| (n as f64 * note, 1.0 / n as f64))
        .take_while(|&(frequency, _)| frequency < 8000.0)
        .map(|(frequency, level)| {
            let x = frequency / 3000.0;
            let pickup = 1.0 / ((1.0 - x * x).powi(2) + (x / 2.0).powi(2)).sqrt();
            let near_the_bridge = 1.0 / (1.0 + (200.0 / frequency).powi(2));
            (frequency, level * pickup * near_the_bridge)
        })
        .collect()
}

fn generate_guitar_note(note: f64) -> Vec<f32> {
    let partials = guitar_partials(note);
    (0..NUM_SAMPLES)
        .map(|i| {
            let t = i as f64 / SAMPLE_RATE as f64;
            let sum: f64 = partials
                .iter()
                .enumerate()
                .map(|(k, &(frequency, level))| {
                    level * (2.0 * PI64 * frequency * t + k as f64).sin()
                })
                .sum();
            (0.1 * sum) as f32
        })
        .collect()
}

#[test]
fn test_a_shifted_note_keeps_the_tone_of_the_guitar() {
    // Against the same guitar played that much lower or higher: the note moves, the
    // pickup's treble peak does not. Moving the whole spectrum with the note puts the
    // partials over 2.5 kHz 5 to 9 dB off, 4 to 5 dB on average. This is from 150 to 300 ms
    // after the note starts, when it is not new any more. For ringing it has up to 1 dB by then,
    // which this guitar, whose strings lose nothing, does not ask for (`age`)
    let heard = 6615..13230;
    let note = 196.0;
    for semitones in [-6, -4, 5] {
        let wanted_note = note * shift_ratio(semitones);
        let wanted = generate_guitar_note(wanted_note);
        let input = generate_guitar_note(note);
        let output = process_buffer(&mut new_shifter(semitones), &input);
        let errors: Vec<f64> = guitar_partials(wanted_note)
            .iter()
            .filter(|&&(frequency, _)| frequency < 5500.0)
            .map(|&(frequency, _)| {
                level_at_db(&output[heard.clone()], SAMPLE_RATE, frequency)
                    - level_at_db(&wanted[heard.clone()], SAMPLE_RATE, frequency)
            })
            .collect();
        let mean = errors.iter().map(|error| error.abs()).sum::<f64>() / errors.len() as f64;
        assert!(
            mean < 3.0,
            "Semitones={}: partials {:.1} dB off the guitar played there, on average",
            semitones,
            mean
        );
        // The balance changes, the level does not
        let level = rms(&output[SETTLE..]) / rms(&input[SETTLE..]);
        assert!(
            (20.0 * level.log10()).abs() < 1.0,
            "Semitones={}: level changed by {:.2} dB",
            semitones,
            20.0 * level.log10()
        );
    }
}

/// A string picked 9 cm and heard 5.5 cm from the bridge, both places fixed in Hz on one string
/// whatever fret is played (this one is a low E, 82.4 Hz over 64.8 cm). What it has of a
/// partial falls towards the bottom, so a lower note has a weaker fundamental
fn picked_string_partials(note: f64) -> Vec<(f64, f64)> {
    let wave_speed = 2.0 * 0.648 * 82.41;
    (1..)
        .map(|n| (n as f64 * note, n as f64))
        .take_while(|&(frequency, _)| frequency < 1000.0)
        .map(|(frequency, n)| {
            let heard = |metres: f64| (2.0 * PI64 * frequency * metres / wave_speed).sin();
            (frequency, heard(0.09) * heard(0.055) / n)
        })
        .collect()
}

#[test]
fn test_a_shifted_note_keeps_the_low_end_of_the_guitar() {
    // Against the same string at the fret the note is moved to. Without the engine's low
    // end the fundamental is 3.5 dB too strong moved down, and 2.3 and 3.8 dB too weak moved
    // up. At 48 kHz, where each of these is over the limit without it
    let sample_rate = 48000.0;
    let play = |note: f64| -> Vec<f32> {
        let partials = picked_string_partials(note);
        (0..NUM_SAMPLES)
            .map(|i| {
                let t = i as f64 / sample_rate as f64;
                let sum: f64 = partials
                    .iter()
                    .map(|&(frequency, level)| level * (2.0 * PI64 * frequency * t).sin())
                    .sum();
                (0.3 * sum) as f32
            })
            .collect()
    };
    for (note, semitones) in [(116.54, -6), (103.83, -4), (82.41, 4), (82.41, 6)] {
        let wanted_note = note * shift_ratio(semitones);
        let wanted = play(wanted_note);
        let mut shifter = new_shifter(semitones);
        shifter.set_sample_rate(sample_rate);
        let output = process_buffer(&mut shifter, &play(note));
        let error = level_at_db(&output[SETTLE..], sample_rate, wanted_note)
            - level_at_db(&wanted[SETTLE..], sample_rate, wanted_note);
        assert!(
            error.abs() < 2.2,
            "Semitones={}: the fundamental is {:.1} dB off the string played there",
            semitones,
            error
        );
    }
}

#[test]
fn test_a_shifted_note_sounds_picked_where_it_was() {
    // Where a string is picked and heard takes out some of its overtones, the same in Hz at
    // every fret. Gains that only know the tone in broad strokes move those dips with the
    // note, which then sounds as if it was picked nearer the neck or the bridge: 6.7 and
    // 6.3 dB off on average, where these are 5.5 going down and 4.2 going up
    // Measured from 150 to 300 ms after the note starts, as the tone of the guitar is
    let heard = 7200..14400;
    let sample_rate = 48000.0;
    let wave_speed = 2.0 * 0.648 * 82.41;
    let level = |frequency: f64, n: f64| {
        let heard = |metres: f64| (2.0 * PI64 * frequency * metres / wave_speed).sin().abs();
        // The string's wound core is never quite silent at a place
        (heard(0.09) + 0.3) * (heard(0.055) + 0.3) / n
    };
    let play = |note: f64| -> Vec<f32> {
        (0..NUM_SAMPLES)
            .map(|i| {
                let t = i as f64 / sample_rate as f64;
                let sum: f64 = (1..=(4000.0 / note) as usize)
                    .map(|n| {
                        let frequency = n as f64 * note;
                        let phase = (n * n) as f64;
                        level(frequency, n as f64) * (2.0 * PI64 * frequency * t + phase).sin()
                    })
                    .sum();
                (0.2 * sum) as f32
            })
            .collect()
    };
    for (note, semitones) in [(110.0, -5), (98.0, 5)] {
        let wanted_note = note * shift_ratio(semitones);
        let mut shifter = new_shifter(semitones);
        shifter.set_sample_rate(sample_rate);
        let output = process_buffer(&mut shifter, &play(note));
        let wanted = play(wanted_note);
        let errors: Vec<f64> = (1..)
            .map(|n| n as f64 * wanted_note)
            .take_while(|&frequency| frequency < 2500.0)
            .map(|frequency| {
                level_at_db(&output[heard.clone()], sample_rate, frequency)
                    - level_at_db(&wanted[heard.clone()], sample_rate, frequency)
            })
            .collect();
        let mean = errors.iter().map(|error| error.abs()).sum::<f64>() / errors.len() as f64;
        assert!(
            mean < 5.6,
            "Semitones={}: partials {:.1} dB off the string played there, on average",
            semitones,
            mean
        );
    }
}

#[test]
fn test_the_partials_get_the_tilt() {
    // Two tones too far apart to be one curve keep their levels, but for two things. Going
    // down, the lower one lands under the lowest partial, where the tone falls by 6 dB an
    // octave: 2.5 dB here. And the tilt, 1.3 dB an octave at 5 semitones down and 0.8 at 5
    // up, is 3.2 and -1.3 dB over the 2.4 and 1.6 octaves to where it ends at 800 Hz. They have
    // rung for longer than a second, and for that they get 3.0 and -3.8 dB more (`age`)
    let sample_rate = 48000.0;
    let input: Vec<f32> = (0..STEADY_SAMPLES)
        .map(|i| {
            let t = i as f64 / sample_rate as f64;
            let tone = |frequency: f64| (2.0 * PI64 * frequency * t).sin();
            (0.2 * tone(200.0) + 0.2 * tone(3000.0)) as f32
        })
        .collect();
    for (semitones, expected) in [(-5, 8.7), (5, -5.1)] {
        let mut shifter = new_shifter(semitones);
        shifter.set_sample_rate(sample_rate);
        let output = process_buffer(&mut shifter, &input);
        let ratio = shift_ratio(semitones);
        let level = |hz: f64| level_at_db(&output[STEADY..], sample_rate, hz * ratio);
        let change = level(3000.0) - level(200.0);
        assert!(
            (change - expected).abs() < 0.3,
            "Semitones={semitones}: the treble changed by {change:.2} dB against the bass"
        );
    }
}

#[test]
fn test_the_tone_follows_the_age_of_a_note() {
    // Two chords that do not fade, the second strummed while the first rings. What changes in
    // them is the engine's doing: down, the treble starts lower and comes up, and up it starts
    // higher and goes down. The second starts over in the same way, and the first goes on
    let sample_rate = 48000.0;
    let second = sample_rate as usize;
    let (one, other) = ([400.0, 1000.0, 2000.0], [560.0, 1400.0, 2800.0]);
    let input: Vec<f32> = (0..7 * second / 2)
        .map(|i| {
            let t = i as f64 / sample_rate as f64;
            let chord = |start: f64, partials: [f64; 3]| -> f64 {
                let rise = ((t - start) / 0.003).clamp(0.0, 1.0);
                rise * partials.map(|hz| 0.1 * (2.0 * PI64 * hz * t).sin()).iter().sum::<f64>()
            };
            (chord(0.5, one) + chord(2.0, other)) as f32
        })
        .collect();
    for (semitones, change) in [(-4, 4.8), (4, -2.0)] {
        let mut shifter = new_shifter(semitones);
        shifter.set_sample_rate(sample_rate);
        let output = process_buffer(&mut shifter, &input);
        // The treble of a chord against its bass, from a moment on
        let treble = |partials: [f64; 3], from: f64| {
            let from = (from * sample_rate as f64) as usize + shifter.latency_samples();
            let level = |hz: f64| {
                let part = &output[from..from + second / 20];
                level_at_db(part, sample_rate, hz * shift_ratio(semitones))
            };
            level(partials[2]) - level(partials[0])
        };
        let (new, rung) = (treble(one, 0.51), treble(one, 1.89));
        assert!(
            (rung - new - change).abs() < 0.5,
            "Semitones={semitones}: the treble changes by {:.1} dB as it rings",
            rung - new
        );
        let (new, rung) = (treble(other, 2.06), treble(other, 3.3));
        assert!(
            (rung - new) / change > 0.15,
            "Semitones={semitones}: the treble of the second chord changes by {:.1} dB",
            rung - new
        );
        for from in [2.01, 2.06, 2.2] {
            let moved = treble(one, from) - treble(one, 1.89);
            assert!(
                moved.abs() < 0.3,
                "Semitones={semitones}: the first chord's treble moves by {moved:.1} dB at the second"
            );
        }
    }
}

#[test]
fn test_a_bend_keeps_the_tone_of_what_rings() {
    // A note that has rung for a second is bent up two semitones in 150 ms. While it moves most of
    // it is no steady partial, and it has to keep the gains of one that rings
    let second = SAMPLE_RATE as usize;
    let mut turn = 0.0;
    let input: Vec<f32> = (0..5 * second / 2)
        .map(|i| {
            let bent = ((i as f64 / SAMPLE_RATE as f64 - 1.5) / 0.15).clamp(0.0, 1.0);
            turn += 147.0 * shift_ratio(2).powf(bent) / SAMPLE_RATE as f64;
            (1..=25).map(|n| (2.0 * PI64 * n as f64 * turn).sin() / n as f64).sum::<f64>() as f32
        })
        .map(|sample| 0.1 * sample)
        .collect();
    // What is over about 1 kHz against all of it, in dB: a step from sample to sample is the signal
    // with its highs raised
    let treble = |part: &[f32]| {
        let steps: Vec<f32> = part.windows(2).map(|pair| pair[1] - pair[0]).collect();
        let steps: Vec<f32> = steps.windows(2).map(|pair| pair[1] - pair[0]).collect();
        20.0 * (rms(&steps) / rms(part)).log10()
    };
    for latency_ms in [6.0, 15.0, 50.0] {
        for semitones in [-4, 4] {
            let mut shifter = new_shifter(semitones);
            shifter.set_latency_ms(latency_ms);
            let output = process_buffer(&mut shifter, &input);
            let change = |from: f32| {
                let from = (from * SAMPLE_RATE) as usize;
                let late = from + shifter.latency_samples();
                treble(&output[late..late + second / 20]) - treble(&input[from..from + second / 20])
            };
            let moved = [1.52, 1.56, 1.6, 1.65, 1.8].map(|from| change(from) - change(1.4));
            // What is no steady partial has no tilt and the envelope's wider tone, and is up to
            // 4 dB duller for it while the note moves. It is never brighter, and then as it was
            assert!(
                moved.iter().all(|&change| change < 0.7) && moved[4] > -0.7,
                "{latency_ms} ms, semitones={semitones}: the treble moves by {moved:.1?} dB"
            );
        }
    }
}

#[test]
fn test_a_stopped_note_is_stopped() {
    // A frame is longer than the end of a muted note, which then rings on in the gap: 32 to
    // 36 dB under the note without the guard. What a hand leaves of it, 74 dB under it here,
    // does not open the guard
    for semitones in [-5, -2, 2, 5] {
        let mut input: Vec<f32> = generate_guitar_note(146.83);
        let stop = input.len() / 2;
        for (i, sample) in input[stop..].iter_mut().enumerate() {
            *sample *= (1.0 - i as f32 / (0.005 * SAMPLE_RATE)).max(0.0002);
        }
        let mut shifter = new_shifter(semitones);
        let output = process_buffer(&mut shifter, &input);
        let stopped = stop + shifter.latency_samples();
        let note = rms(&output[stopped - 8820..stopped]);
        // From 16 to 46 ms after it. The guard looks 10 ms to either side of the 5 the end takes,
        // and works in blocks
        let gap = rms(&output[stopped + 706..stopped + 2029]);
        assert!(
            gap < 0.003 * note,
            "Semitones={}: the gap is at {:.1} dB under the note",
            semitones,
            20.0 * (gap / note).log10()
        );
    }
}

/// A plucked string that fades, its overtones first. All of them leave the pick in step, and
/// they have the dips of a place for the pick and one for the pickup
fn generate_pluck(note: f64, num_samples: usize) -> Vec<f32> {
    let place = |n: f64, share: f64| (PI64 * n * share).sin().abs() + 0.03;
    let signal: Vec<f64> = (0..num_samples)
        .map(|i| {
            let t = i as f64 / SAMPLE_RATE as f64;
            (1..=(6000.0 / note) as usize)
                .map(|n| {
                    let n = n as f64;
                    let fade = (-t * (1.2 + 0.0016 * n * note)).exp();
                    let level = place(n, 0.13) * place(n, 0.07) / n;
                    level * fade * (2.0 * PI64 * n * note * t).sin()
                })
                .sum()
        })
        .collect();
    let peak = signal.iter().fold(0.0_f64, |most, sample| most.max(sample.abs()));
    signal.iter().map(|sample| (0.3 * sample / peak) as f32).collect()
}

#[test]
fn test_a_pick_is_as_sharp_as_it_was() {
    // Its first pulse: what is in the 1 ms before and 2 ms after the pick, of the 6 ms to either
    // side. With rotations that do not know of the pick it came out 4 to 20 dB under that in
    // places, spread over the chunk
    let half = SAMPLE_RATE as usize / 2;
    let pulse = |signal: &[f32], at: usize| {
        let power = |part: &[f32]| part.iter().map(|sample| sample * sample).sum::<f32>();
        10.0 * (power(&signal[at - 40..at + 90]) / power(&signal[at - 264..at + 264])).log10()
    };
    for latency_ms in [6.0, 15.0, 25.0, 50.0] {
        for semitones in [-5, -2, 2, 5] {
            for note in [110.0, 164.8, 246.9] {
                let input = [vec![0.0; half], generate_pluck(note, half)].concat();
                let mut shifter = new_shifter(semitones);
                shifter.set_latency_ms(latency_ms);
                let output = process_buffer(&mut shifter, &input);
                let change = pulse(&output, half + shifter.latency_samples()) - pulse(&input, half);
                assert!(
                    change.abs() < 3.0,
                    "{latency_ms} ms, {note} Hz, semitones={semitones}: {change:.1} dB"
                );
            }
        }
    }
}

#[test]
fn test_a_string_rings_on_through_another_ones_pick() {
    // The pick starts the rotations of its own note over, and a string that rang before it goes
    // on as it was. With all of them started over its chunks do not join, and it dips by 5 dB
    // at 5 semitones. Where in the wave of the ringing string the pick falls says how well it can
    // be told from what is new, so a single moment may be a little worse than the mean
    let half = SAMPLE_RATE as usize / 2;
    let around = SAMPLE_RATE as usize / 50;
    let moments = [0, 61, 122, 183];
    for latency_ms in [6.0, 15.0, 50.0] {
        for semitones in [-5, -2, 2, 5] {
            let changes = moments.map(|moment| {
                let mut input = generate_sine_wave(147.0, SAMPLE_RATE, 2 * half);
                for sample in &mut input {
                    *sample *= 0.1;
                }
                let picked = generate_pluck(330.0, half - moment);
                for (sample, picked) in input[half + moment..].iter_mut().zip(picked) {
                    *sample += picked;
                }
                let mut shifter = new_shifter(semitones);
                shifter.set_latency_ms(latency_ms);
                let output = process_buffer(&mut shifter, &input);
                let pick = half + moment + shifter.latency_samples();
                let level = |at: usize| {
                    let ringing = 147.0 * shift_ratio(semitones);
                    level_at_db(&output[at - around..at + around], SAMPLE_RATE, ringing)
                };
                level(pick) - level(pick - 2 * around)
            });
            let mean = changes.iter().sum::<f64>() / moments.len() as f64;
            let most = changes.iter().fold(0.0, |most: f64, change| most.max(change.abs()));
            assert!(
                mean.abs() < 1.0 && most < 3.0,
                "{latency_ms} ms, semitones={semitones}: the ringing string moves by {changes:.1?} dB"
            );
        }
    }
}

#[test]
fn test_a_note_right_after_another_starts_at_its_own_level() {
    // A high string right after a low one, against the same note alone. The low one is still in
    // the frame, and with its gains the next one's pick was 4 dB too loud here, and up to 5 dB
    // with real notes. Only notes with a place for the pick and the pickup show it
    let half = SAMPLE_RATE as usize / 2;
    let pluck = |note: f64| generate_pluck(note, half);
    for (low, high) in [(110.0, 440.0), (123.5, 493.9)] {
        let start = |before: Vec<f32>| -> f32 {
            let mut shifter = new_shifter(-5);
            let output = process_buffer(&mut shifter, &[before, pluck(high)].concat());
            let at = half + shifter.latency_samples();
            rms(&output[at..at + SAMPLE_RATE as usize * 30 / 1000])
        };
        let louder = 20.0 * (start(pluck(low)) / start(vec![0.0; half])).log10();
        assert!(louder.abs() < 1.0, "{high} Hz after {low} Hz: {louder:.1} dB");
    }
}

#[test]
fn test_a_beat_does_not_move_the_rest_of_a_chord() {
    // Two strings nearly in tune beat. Only they may: a scale that keeps the power of every
    // frame would take a steady low note 1.2 to 1.6 dB up and down with them, and a gain read
    // off every frame would do 4 to 8 dB to a note that lands where they are
    let sample_rate = 48000.0;
    let near = 296.5;
    for (steady, semitones, allowed) in [
        (98.0, -5, 0.5),
        (98.0, 5, 0.5),
        (near / shift_ratio(-5), -5, 2.5),
        (near / shift_ratio(5), 5, 2.5),
    ] {
        let input: Vec<f32> = (0..STEADY_SAMPLES)
            .map(|i| {
                let t = i as f64 / sample_rate as f64;
                [steady, 294.0, 299.0]
                    .iter()
                    .map(|frequency| (0.1 * (2.0 * PI64 * frequency * t).sin()) as f32)
                    .sum()
            })
            .collect();
        let mut shifter = new_shifter(semitones);
        shifter.set_sample_rate(sample_rate);
        let output = process_buffer(&mut shifter, &input);
        // In parts of 50 ms, a quarter of a beat
        let levels: Vec<f64> = output[STEADY..]
            .as_chunks::<2400>()
            .0
            .iter()
            .map(|part| level_at_db(part, sample_rate, steady * shift_ratio(semitones)))
            .collect();
        let most = levels.iter().copied().fold(f64::MIN, f64::max);
        let least = levels.iter().copied().fold(f64::MAX, f64::min);
        assert!(
            most - least < allowed,
            "Semitones={semitones}: the note at {steady:.0} Hz moves by {:.2} dB",
            most - least
        );
    }
}

/// First sample over a tenth of the signal's peak
fn onset(signal: &[f32]) -> usize {
    let top = signal.iter().fold(0.0_f32, |top, sample| top.max(sample.abs()));
    signal.iter().position(|sample| sample.abs() > 0.1 * top).unwrap()
}

#[test]
fn test_a_note_starts_one_latency_late() {
    // The lag does not depend on the note, as it did when it was a period of it
    for (latency_ms, note) in [(6.0, 82.41), (15.0, 82.41), (15.0, 659.26), (30.0, 196.0)] {
        for semitones in [-12, 7] {
            let mut shifter = new_shifter(semitones);
            shifter.set_latency_ms(latency_ms);
            // The shifter is running before the note comes
            let mut input = vec![0.0; 8000];
            input.extend(generate_strings(&[note], 1.0, SAMPLE_RATE, 12000));
            let output = process_buffer(&mut shifter, &input);

            let lag = onset(&output) as f32 - onset(&input) as f32;
            let stated = shifter.latency_samples() as f32;
            assert!(stated <= latency_ms * 0.001 * SAMPLE_RATE);
            // The start of a note is spread over the chunk it falls in: it is heard
            // between half a chunk early and a quarter late
            assert!(
                lag > 0.4 * stated && lag < 1.3 * stated,
                "{} ms, {} Hz, semitones={}: starts {} samples late, latency {}",
                latency_ms,
                note,
                semitones,
                lag,
                stated
            );
        }
    }
}

#[test]
fn test_latency_stays_within_a_setting_of_6_ms_or_more() {
    for sample_rate in [44100.0_f32, 48000.0, 96000.0, 192000.0] {
        let mut shifter = PitchShifter::new();
        shifter.set_sample_rate(sample_rate);
        let mut last = 0;
        for latency_ms in [6.0, 10.0, 12.0, 15.0, 22.0, 30.0, 50.0] {
            shifter.set_latency_ms(latency_ms);
            let lag = shifter.latency_samples();
            assert!(
                lag as f32 <= latency_ms * 0.001 * sample_rate,
                "{} Hz, {} ms: lags {} samples",
                sample_rate,
                latency_ms,
                lag
            );
            assert!(lag >= last);
            last = lag;
        }
        // Under the shortest chunk there is, the shortest is what it gets
        shifter.set_latency_ms(2.0);
        assert!(shifter.latency_samples() as f32 <= 0.0062 * sample_rate);
    }
}

#[test]
fn test_noise_comes_through_at_its_level() {
    let input = generate_noise(40000);
    for semitones in [-12, -5, 7, 12] {
        let output = process_buffer(&mut new_shifter(semitones), &input);
        assert!(output.iter().all(|sample| sample.is_finite()));
        // Shifted up, the top of the noise leaves the band
        let ratio = rms(&output[SETTLE..]) / rms(&input[SETTLE..]);
        let least = if semitones > 0 { 0.5 } else { 0.8 };
        assert!(ratio > least && ratio < 1.2, "Semitones={}: level times {}", semitones, ratio);
    }
}

#[test]
fn test_a_bad_sample_does_not_stay() {
    // Not a number, infinite, or far over full scale: the shifter is itself again once
    // the sample has left its frame
    let input = generate_sine_wave(196.0, SAMPLE_RATE, 30000);
    for bad in [f32::NAN, f32::INFINITY, 1.0e30] {
        let mut shifter = new_shifter(7);
        let mut spoilt = input.clone();
        spoilt[5000] = bad;
        let output = process_buffer(&mut shifter, &spoilt);
        assert!(output.iter().all(|sample| sample.is_finite()), "{}: output not finite", bad);
        let ratio = rms(&output[20000..]) / rms(&input[20000..]);
        assert!((ratio - 1.0).abs() < 0.05, "{}: level times {} afterwards", bad, ratio);
    }
}

#[test]
fn test_silence_stays_silent() {
    let mut shifter = new_shifter(-5);
    for _ in 0..20000 {
        assert_eq!(shifter.process_sample(0.0), 0.0);
    }
}

#[test]
fn test_stereo_channels_are_shifted_alike() {
    let mut shifter = new_shifter(5);

    let input = generate_harmonic_tone(110.0, 10, 20000);
    for &sample in &input {
        let (left, right) = shifter.process_stereo(sample, 0.5 * sample);
        assert!(
            (right - 0.5 * left).abs() < 1e-4,
            "Channels drifted apart: left={}, right={}",
            left,
            right
        );
    }
}

#[test]
fn test_no_clicks_on_parameter_changes() {
    let mut shifter = new_shifter(0);

    let input = generate_sine_wave(220.0, SAMPLE_RATE, 60000);
    let mut previous = 0.0;

    for (i, &sample) in input.iter().enumerate() {
        if i % 1500 == 0 {
            shifter.set_semitones(((i / 1500 * 7) % 25) as i32 - 12);
        }
        if i % 2300 == 0 {
            shifter.set_latency_ms(((i / 2300 * 11) % 48) as f32 + 2.0);
        }
        if i % 3100 == 0 {
            shifter.set_smoothness_ms(((i / 3100 * 3) % 9) as f32 + 1.0);
        }

        let output = shifter.process_sample(sample);
        assert!(output.is_finite() && output.abs() < 1.5, "Sample {}: output {}", i, output);

        // A clean 440 Hz sine moves at most 0.063 per sample; a click is several times that
        let step = (output - previous).abs();
        assert!(step < 0.25, "Sample {}: jumped by {}", i, step);
        previous = output;
    }
}

#[test]
fn test_reset_clears_state() {
    let mut shifter = new_shifter(5);

    let input = generate_sine_wave(440.0, SAMPLE_RATE, 20000);
    let first = process_buffer(&mut shifter, &input);

    shifter.reset();
    for _ in 0..2000 {
        assert_eq!(shifter.process_sample(0.0), 0.0);
    }

    // And it plays again as it did the first time
    shifter.reset();
    assert!(process_buffer(&mut shifter, &input) == first);
}

#[test]
fn test_the_rate_is_stepped_down_to_the_engines() {
    let mut shifter = PitchShifter::new();
    for (sample_rate, factor) in
        [(44100.0, 1), (48000.0, 1), (88200.0, 2), (96000.0, 2), (176400.0, 4), (192000.0, 4)]
    {
        shifter.set_sample_rate(sample_rate);
        assert_eq!(shifter.factor, factor, "{} Hz", sample_rate);
    }
}

/// Prints artifact levels, latency and cost for a range of notes and shifts. Use it to
/// compare before and after changing the engine or its constants:
///   cargo test -p suite_common --release quality_report -- --ignored --nocapture
#[test]
#[ignore]
fn quality_report() {
    let shifts = [-12, -7, -5, -2, -1, 0, 1, 2, 5, 7, 12];
    let notes = [82.41, 110.0, 196.0, 329.63, 659.26];

    println!("Artifacts in dB (lower is cleaner), sines and a 110 Hz harmonic tone, at 15 ms");
    println!("{:>4}{:>8}{:>8}{:>8}{:>8}{:>8}{:>10}", "st", 82, 110, 196, 330, 659, "harmonic");
    for semitones in shifts {
        print!("{:>4}", semitones);
        for note in notes {
            print!("{:>8.1}", measure_artifacts(&[note], 1, semitones, 15.0));
        }
        println!("{:>10.1}", measure_artifacts(&[110.0], 10, semitones, 15.0));
    }

    println!();
    println!("Artifacts in dB, ringing strings (stiff, each partial with its own decay) and");
    println!("equal-tempered chords of them, at 15 ms");
    println!(
        "{:>4}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}",
        "st", 82, 110, 196, 330, 659, "E5", "E", "Am"
    );
    for semitones in shifts {
        print!("{:>4}", semitones);
        for note in notes {
            print!("{:>8.1}", measure_string_artifacts(&[note], semitones, 15.0));
        }
        for chord in [&E_POWER[..], &E_MAJOR[..], &A_MINOR_HIGH[..]] {
            print!("{:>8.1}", measure_string_artifacts(chord, semitones, 15.0));
        }
        println!();
    }

    println!();
    println!("The same per latency setting: a low E string, and an E major chord");
    println!("{:>4}{:>16}{:>16}{:>16}{:>16}", "st", "5.5 ms", "15 ms", "30 ms", "50 ms");
    for semitones in [-12, -5, -2, 2, 7, 12] {
        print!("{:>4}", semitones);
        for latency_ms in [5.5, 15.0, 30.0, 50.0] {
            print!(
                "{:>8.1}{:>8.1}",
                measure_string_artifacts(&[82.41], semitones, latency_ms),
                measure_string_artifacts(&E_MAJOR, semitones, latency_ms)
            );
        }
        println!();
    }

    println!();
    println!("Level of a shifted E major chord against the chord played there, in dB");
    for semitones in [-12, -5, -2, 2, 7, 12] {
        let input = generate_strings(&E_MAJOR, 1.0, SAMPLE_RATE, NUM_SAMPLES);
        let wanted = generate_strings(&E_MAJOR, shift_ratio(semitones), SAMPLE_RATE, NUM_SAMPLES);
        let output = process_buffer(&mut new_shifter(semitones), &input);
        let ratio = rms(&output[SETTLE..]) / rms(&wanted[SETTLE..]);
        println!("{:>4}{:>8.2}", semitones, 20.0 * ratio.log10());
    }

    println!();
    println!("Latency in ms per setting and sample rate");
    println!("{:>10}{:>8}{:>8}{:>8}{:>8}", "rate", "5.5 ms", "15 ms", "30 ms", "50 ms");
    for sample_rate in [44100.0_f32, 48000.0, 96000.0, 192000.0] {
        let mut shifter = PitchShifter::new();
        shifter.set_sample_rate(sample_rate);
        print!("{:>10}", sample_rate);
        for latency_ms in [5.5, 15.0, 30.0, 50.0] {
            shifter.set_latency_ms(latency_ms);
            print!("{:>8.2}", shifter.latency_samples() as f32 / sample_rate * 1000.0);
        }
        println!();
    }

    println!();
    println!("Cost of an E major chord in blocks of 64 at 48 kHz, as a share of the time a");
    println!("block lasts: over all blocks, and the 99th percentile block");
    for sample_rate in [48000.0_f32, 192000.0] {
        for latency_ms in [5.5, 15.0, 30.0, 50.0] {
            let block = 64 * (sample_rate / 48000.0) as usize;
            let input = generate_strings(&E_MAJOR, 1.0, sample_rate, 4 * sample_rate as usize);
            let mut shifter = PitchShifter::new();
            shifter.set_sample_rate(sample_rate);
            shifter.set_latency_ms(latency_ms);
            shifter.set_semitones(-5);
            let mut times: Vec<f64> = input
                .chunks(block)
                .map(|block| {
                    let start = std::time::Instant::now();
                    for &sample in block {
                        std::hint::black_box(shifter.process_sample(sample));
                    }
                    start.elapsed().as_secs_f64()
                })
                .collect();
            let total: f64 = times.iter().sum();
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let lasts = block as f64 / sample_rate as f64;
            println!(
                "{:>8} Hz {:>5} ms: {:>5.1} % / {:>5.1} %",
                sample_rate,
                latency_ms,
                100.0 * total / 4.0,
                100.0 * times[times.len() * 99 / 100] / lasts
            );
        }
    }
}

/// Writes before/after WAV files to target/renders for listening:
///   cargo test -p suite_common --release render_wavs -- --ignored
///
/// Set PITCH_SHIFTER_INPUT_WAV to the path of a recording to render that as well, and
/// PITCH_SHIFTER_LATENCY_MS to try another max latency.
#[test]
#[ignore]
fn render_wavs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();

    let latency_ms: Option<f32> = std::env::var("PITCH_SHIFTER_LATENCY_MS")
        .ok()
        .map(|value| value.parse().expect("PITCH_SHIFTER_LATENCY_MS must be a number"));

    // A phrase of single notes across the strings, a strummed E major chord left to
    // ring, and power chords
    let rate = SAMPLE_RATE;
    let note_len = (rate * 0.5) as usize;
    let mut phrase = vec![0.0; note_len * 7];
    for (i, note) in [82.41, 110.0, 146.83, 196.0, 246.94, 329.63].iter().enumerate() {
        for (j, sample) in generate_strings(&[*note], 1.0, rate, note_len).iter().enumerate() {
            phrase[i * note_len + j] += sample;
        }
    }
    let strum_gap = (rate * 0.015) as usize;
    let mut chord = vec![0.0; note_len * 6];
    for (i, note) in E_MAJOR.iter().enumerate() {
        let start = i * strum_gap;
        let string = generate_strings(&[*note], 1.0, rate, chord.len() - start);
        for (j, sample) in string.iter().enumerate() {
            chord[start + j] += 0.5 * sample;
        }
    }
    let mut riff = vec![0.0; note_len * 6];
    for (i, root) in [82.41, 82.41, 98.0, 110.0, 82.41, 73.42].iter().enumerate() {
        let notes = [*root, root * 1.4983, root * 2.0];
        for (j, sample) in generate_strings(&notes, 1.0, rate, note_len).iter().enumerate() {
            riff[i * note_len + j] += sample;
        }
    }
    let sustain = generate_strings(&[196.0], 1.0, rate, note_len * 6);

    let mut sources = vec![
        ("notes".to_string(), phrase, rate as u32),
        ("chord".to_string(), chord, rate as u32),
        ("power_chords".to_string(), riff, rate as u32),
        ("long_note".to_string(), sustain, rate as u32),
    ];
    if let Ok(path) = std::env::var("PITCH_SHIFTER_INPUT_WAV") {
        let (samples, sample_rate) = read_wav_mono(&path);
        sources.push(("input".to_string(), samples, sample_rate));
    }

    for (name, input, sample_rate) in &sources {
        write_wav(&dir.join(format!("{}_original.wav", name)), input, *sample_rate);
        for semitones in [-12, -5, -2, -1, 0, 2, 7, 12] {
            let mut shifter = PitchShifter::new();
            shifter.set_sample_rate(*sample_rate as f32);
            shifter.set_semitones(semitones);
            if let Some(latency_ms) = latency_ms {
                shifter.set_latency_ms(latency_ms);
            }
            let output = process_buffer(&mut shifter, input);
            write_wav(&dir.join(format!("{}_{:+}.wav", name, semitones)), &output, *sample_rate);
        }
    }
    println!("Wrote renders to {}", dir.display());
}

fn write_wav(path: &std::path::Path, samples: &[f32], sample_rate: u32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for &sample in samples {
        writer.write_sample((sample.clamp(-1.0, 1.0) * 32767.0) as i16).unwrap();
    }
    writer.finalize().unwrap();
}

/// Reads a WAV file and mixes it down to mono
fn read_wav_mono(path: &str) -> (Vec<f32>, u32) {
    let mut reader = hound::WavReader::open(path).expect("Could not open PITCH_SHIFTER_INPUT_WAV");
    let spec = reader.spec();
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().map(|s| s.unwrap()).collect(),
        hound::SampleFormat::Int => {
            let scale = (1_i64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.unwrap() as f32 / scale).collect()
        }
    };
    let channels = spec.channels as usize;
    let mono = interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect();
    (mono, spec.sample_rate)
}
