//! The gate and a pickup squeal (#755): a loud pure tone high over the guitar, that the speaker
//! puts back into the pickup, shuts the gate instead of holding it open

use super::*;
use crate::dsp::filters::{Biquad, BiquadCoeffs};
use crate::dsp::oversample::factor_for;
use crate::gate::{Gate, ATTACK_MS};

/// The rates the gate runs at: the host's and the oversampled ones
const RATES: [f32; 6] = [44_100.0, 48_000.0, 96_000.0, 176_400.0, 192_000.0, 384_000.0];

/// The gate at `rate`, threshold -63 dBFS as in the measurements of the spec
fn gate_at(rate: f32) -> Gate {
    let mut gate = Gate::new();
    gate.set_sample_rate(rate);
    gate.set(true, -63.0, 100.0);
    gate
}

/// The gain of `gate` after each sample of `input`
fn gains(gate: &mut Gate, input: &[f32]) -> Vec<f32> {
    gain_trace(gate, input)
}

fn at(rate: f32, seconds: f32) -> usize {
    (seconds * rate) as usize
}

/// A squeal of `peak_db` dBFS at `hz`, `seconds` long
fn squeal(rate: f32, hz: f32, peak_db: f32, seconds: f32) -> Vec<f32> {
    sine(hz, 10.0f32.powf(peak_db / 20.0), rate, at(rate, seconds))
}

#[test]
fn test_a_squeal_shuts_the_gate_within_80_ms_and_keeps_it_shut() {
    for rate in RATES {
        let mut input = vec![0.0; at(rate, 0.1)];
        let start = input.len();
        input.extend(squeal(rate, 2500.0, -40.0, 2.0));
        let trace = gains(&mut gate_at(rate), &input);
        let shut = trace[start..].iter().rposition(|&gain| gain > 0.0).unwrap() + 1;
        assert!(shut < at(rate, 0.08), "{rate} Hz: shut after {} s", shut as f32 / rate);
        assert!(trace[start + shut..].iter().all(|&gain| gain == 0.0), "{rate} Hz: opened again");
    }
}

#[test]
fn test_a_note_louder_than_the_squeal_opens_the_gate_once_the_squeal_has_stopped() {
    for rate in RATES {
        let mut input = squeal(rate, 2500.0, -40.0, 0.5);
        input.extend(vec![0.0; at(rate, 0.03)]);
        let note = input.len();
        input.extend(sine(440.0, 10.0f32.powf(-28.0 / 20.0), rate, at(rate, 0.2)));
        let trace = gains(&mut gate_at(rate), &input);
        assert_eq!(trace[note - 1], 0.0, "{rate} Hz: shut before the note");
        let opened = trace[note..].iter().position(|&gain| gain == 1.0).unwrap();
        // The attack, and the quarter millisecond the note takes to climb over the reopening level
        let attack = ((ATTACK_MS + 0.25) * 0.001 * rate).ceil() as usize + 2;
        assert!(opened <= attack, "{rate} Hz: opened after {opened} samples, {attack} allowed");
    }
}

#[test]
fn test_a_decaying_high_note_and_a_harmonic_with_its_fundamental_do_not_shut_the_gate() {
    for rate in [44_100.0, 48_000.0, 192_000.0] {
        // The 24th fret of the high string, near 1.32 kHz
        let mut note = pluck(1318.5, Pluck::OPEN, 3, rate, at(rate, 3.0));
        let top = peak(&note);
        note.iter_mut().for_each(|sample| *sample *= 0.05 / top);
        let with = gains(&mut gate_at(rate), &note);
        let without = gains(&mut gate_at(rate).without_squeal(), &note);
        assert_eq!(with, without, "{rate} Hz: 24th fret");
        // A harmonic and its fundamental, the same level
        let both: Vec<f32> = sine(1500.0, 0.01, rate, at(rate, 2.0))
            .iter()
            .zip(sine(3000.0, 0.01, rate, at(rate, 2.0)))
            .map(|(a, b)| a + b)
            .collect();
        let with = gains(&mut gate_at(rate), &both);
        let without = gains(&mut gate_at(rate).without_squeal(), &both);
        assert_eq!(with, without, "{rate} Hz: harmonic");
        assert_eq!(*with.last().unwrap(), 1.0);
    }
}

#[test]
fn test_notes_and_chords_come_out_to_the_bit_as_without_the_detector() {
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let mut input = Vec::new();
        // A chord, a single note and a pure tone under the lowest squeal, each with a rest
        let mut chord = vec![0.0; at(rate, 1.5)];
        for (hz, seed) in [(82.4, 1), (123.5, 2), (164.8, 3), (207.7, 4), (246.9, 5), (329.6, 6)] {
            let string = pluck(hz, Pluck::OPEN, seed, rate, chord.len());
            for (sum, one) in chord.iter_mut().zip(string) {
                *sum += 0.08 * one;
            }
        }
        input.extend(chord);
        input.extend(vec![0.0; at(rate, 0.3)]);
        input.extend(pluck(659.3, Pluck::OPEN, 7, rate, at(rate, 1.0)));
        input.extend(vec![0.0; at(rate, 0.3)]);
        input.extend(squeal(rate, 1350.0, -30.0, 1.0));
        input.extend(vec![0.0; at(rate, 0.3)]);
        let with = gains(&mut gate_at(rate), &input);
        let without = gains(&mut gate_at(rate).without_squeal(), &input);
        assert_eq!(with, without, "{rate} Hz");
    }
}

/// A squeal with noise on it, as a real one has: every 20 ms look of it is at least 95 % pure
/// (measured here, not assumed), and the regularity test of the zero crossings in `Squeal::look`
/// must not turn it away, so the gate shuts
#[test]
fn test_a_squeal_with_noise_on_it_that_is_still_95_percent_pure_shuts_the_gate() {
    for rate in [44_100.0f32, 48_000.0] {
        let hz = 2500.0;
        let tone = squeal(rate, hz, -40.0, 1.0);
        let amplitude = 10.0f32.powf(-40.0 / 20.0);
        // Uniform noise from a fixed generator, rms 0.17 of the tone's rms
        let mut state = 12345u32;
        let noise = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        let mut noise = noise;
        let size = amplitude * 0.707 * 0.17 * 3.0f32.sqrt();
        let input: Vec<f32> = tone.iter().map(|&x| x + size * noise()).collect();

        // The purity of each 20 ms window at the squeal's own frequency, as `look` measures it
        let window = at(rate, 0.02);
        for chunk in input.chunks_exact(window) {
            let (mut re, mut im, mut energy) = (0.0f64, 0.0f64, 0.0f64);
            for (n, &x) in chunk.iter().enumerate() {
                let angle = std::f64::consts::TAU * hz as f64 * n as f64 / rate as f64;
                re += x as f64 * angle.cos();
                im += x as f64 * angle.sin();
                energy += (x as f64) * (x as f64);
            }
            let pure = 2.0 * (re * re + im * im) / (window as f64 * energy);
            assert!(pure >= 0.95, "{rate} Hz: the window is only {pure} pure");
        }

        let mut padded = vec![0.0; at(rate, 0.1)];
        let start = padded.len();
        padded.extend(input);
        let trace = gains(&mut gate_at(rate), &padded);
        let shut = trace[start..].iter().rposition(|&gain| gain > 0.0).unwrap() + 1;
        assert!(shut < at(rate, 0.08), "{rate} Hz: shut after {} s", shut as f32 / rate);
        assert!(trace[start + shut..].iter().all(|&gain| gain == 0.0), "{rate} Hz: opened again");
    }
}

#[test]
fn test_a_quiet_squeal_under_minus_66_dbfs_is_left_alone() {
    let rate = 48_000.0;
    let input = squeal(rate, 2500.0, -70.0, 1.0);
    let with = gains(&mut gate_at(rate), &input);
    let without = gains(&mut gate_at(rate).without_squeal(), &input);
    assert_eq!(with, without);
}

#[test]
fn test_switching_the_gate_off_lifts_the_hold() {
    let rate = 48_000.0;
    let mut gate = gate_at(rate);
    let input = squeal(rate, 2500.0, -40.0, 0.5);
    assert_eq!(*gains(&mut gate, &input).last().unwrap(), 0.0);
    gate.set(false, -63.0, 100.0);
    gate.snap();
    let more = gains(&mut gate, &input[..4800]);
    assert_eq!(*more.last().unwrap(), 1.0);
}

/// A guitar played at the amp in blocks, with the speaker's sound coming back into the pickup
/// after `DELAY_S` through a resonance at 2.7 kHz: a rest between every two notes. What the amp
/// plays in the rests, in dBFS RMS
fn rests_with_feedback(squeal_detector: bool, feedback: f32) -> f32 {
    const BLOCK: usize = 32;
    const DELAY_S: f32 = 0.008;
    let rate = SAMPLE_RATE;
    let settings =
        AmpSettings { gate_on: true, gate_thresh_db: -63.0, ..with_amp(Amp::Thunder, 0.7) };
    let mut chain = new_chain(rate);
    if !squeal_detector {
        chain.gate = Gate::new().without_squeal();
        chain.gate.set_sample_rate(rate * factor_for(rate) as f32);
    }

    // Four notes, each 0.4 s, with 1.2 s of rest after each
    let len = at(rate, 6.4);
    let mut playing = vec![0.0; len];
    for note in 0..4 {
        let start = at(rate, 0.2 + 1.6 * note as f32);
        let pick =
            pluck(110.0 * (1 + note) as f32, Pluck::OPEN, 11 + note as u32, rate, at(rate, 0.4));
        for (sample, one) in playing[start..].iter_mut().zip(&pick) {
            *sample = 0.02 * one / peak(&pick);
        }
    }

    let delay = at(rate, DELAY_S);
    let mut resonance = Biquad::new();
    resonance.set(BiquadCoeffs::bandpass(2700.0, 25.0, rate));
    let mut output = vec![0.0f32; len];
    let mut block = [0.0f32; BLOCK];
    for start in (0..len - BLOCK).step_by(BLOCK) {
        for (index, sample) in block.iter_mut().enumerate() {
            let now = start + index;
            let back = if now >= delay + BLOCK { output[now - delay - BLOCK] } else { 0.0 };
            *sample = playing[now] + feedback * resonance.process(back as f64) as f32;
        }
        chain.process(&settings, &mut block, None);
        output[start..start + BLOCK].copy_from_slice(&block);
    }

    // The rests: from 0.3 s after a note ends to the next one
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for note in 0..4 {
        let from = at(rate, 0.2 + 1.6 * note as f32 + 0.7);
        let to = at(rate, 0.2 + 1.6 * (note + 1) as f32).min(len - BLOCK);
        for &sample in &output[from..to] {
            sum += (sample as f64) * (sample as f64);
            count += 1;
        }
    }
    (10.0 * (sum / count as f64).max(1e-20).log10()) as f32
}

#[test]
fn test_the_amp_goes_quiet_in_the_rests_with_the_detector_and_does_not_without_it() {
    let feedback = 40.0;
    let with = rests_with_feedback(true, feedback);
    let without = rests_with_feedback(false, feedback);
    println!("rests: {with:.1} dB with the detector, {without:.1} dB without");
    assert!(without > -40.0, "the loop does not squeal without the detector: {without} dB");
    assert!(with < without - 30.0, "{with} dB against {without} dB");
}
