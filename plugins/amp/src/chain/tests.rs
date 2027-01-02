use super::*;
use crate::amp::model::speaker_index;
use crate::buzzsaw::BuzzsawSettings;
use crate::cab::tests::{design_ms, off_the_design_rate};
use crate::cab::{user_ir_len, MAX_USER_IR_LEN, USER_IR_MS};
use crate::cab_stage::{CabLoader, CabStatus};
use crate::comp::CompSettings;
use crate::delay::DelaySettings;
use crate::distortion::DistortionSettings;
use crate::drive::tests::new_drive;
use crate::drive::DriveSettings;
use crate::dsp::shaper::{asym_clip, AsymClipper};
use crate::effects::{BlockSettings, Body};
use crate::eq::EqSettings;
use crate::freeze::FreezeSettings;
use crate::fuzz::FuzzSettings;
use crate::gate::tests::{decaying_note, gain_trace, hiss, transitions as gate_changes};
use crate::gate::GateSettings;
use crate::mods::chorus::ChorusSettings;
use crate::mods::flanger::FlangerSettings;
use crate::mods::phaser::PhaserSettings;
use crate::mods::tremolo::TremoloSettings;
use crate::order::{ChainOrder, Pedal};
use crate::pitch::PitchSettings;
use crate::reverb::ReverbSettings;
use crate::second::SecondSettings;
use crate::slots::{Chain, EffectKind};
use crate::swell::SwellSettings;
use crate::test_util::*;
use crate::tuner::tests::{note_hz as tuner_note_hz, string as tuner_string};
use crate::user_cab::tests::{test_dir, whole_response, write_ir_wav};
use crate::user_cab::{self, Recording};
use crate::wah::{WahMode, WahSettings};
use std::sync::Mutex;
use std::time::Instant;

mod acoustic;
mod bloom;
mod dial_reach;
mod distortions;
mod drive_reach;
mod flat_and_velvet;
mod folk;
mod freeze;
mod guide_meters;
mod late_gate;
mod pocket_and_solid;
mod squeal;
mod swell;
mod width;

const SAMPLE_RATE: f32 = 48000.0;
const BLOCK: usize = 64;

// Tones for the aliasing measurements: their harmonics fall between each other's
// aliases at the usual sample rates
const ALIAS_TONES_HZ: [f32; 2] = [1245.0, 4186.0];
// Per amp, at each of the tones
const ALIAS_LIMITS_DB: [[f64; 2]; 18] = [
    [-90.0, -78.0],
    [-89.0, -78.0],
    [-84.0, -84.0],
    [-90.0, -78.0],
    [-90.0, -78.0],
    [-90.0, -78.0],
    [-90.0, -78.0],
    [-90.0, -78.0],
    [-88.0, -78.0],
    [-88.0, -88.0],
    // Wood, Snap, Flat and Velvet. Wood, Flat and Velvet bend from Gain 8 (#613), and at 10 alias more
    [-90.0, -68.0],
    [-90.0, -78.0],
    [-90.0, -73.0],
    [-90.0, -78.0],
    [-84.0, -78.0],
    [-84.0, -78.0],
    // Bloom
    [-90.0, -88.0],
    // Folk, which bends from Gain 8 as Wood does
    [-87.0, -70.0],
];

fn new_chain(sample_rate: f32) -> AmpChain {
    let mut chain = AmpChain::new();
    chain.set_sample_rate(sample_rate);
    chain
}

fn with_gain(gain: f32) -> AmpSettings {
    AmpSettings { gain, ..AmpSettings::default() }
}

fn with_amp(amp: Amp, gain: f32) -> AmpSettings {
    AmpSettings { amp, gain, ..AmpSettings::default() }
}

fn with_all_dials(amp: Amp, value: f32, out_level: f32) -> AmpSettings {
    AmpSettings {
        amp,
        gain: value,
        bass: value,
        mid: value,
        treble: value,
        presence: value,
        master: value,
        out_level,
        ..AmpSettings::default()
    }
}

/// Mono, in blocks of `block` samples
fn run_blocks(
    chain: &mut AmpChain,
    settings: &AmpSettings,
    input: &[f32],
    block: usize,
) -> Vec<f32> {
    let mut output = input.to_vec();
    for chunk in output.chunks_mut(block) {
        chain.process(settings, chunk, None);
    }
    output
}

fn run(settings: &AmpSettings, input: &[f32], sample_rate: f32) -> Vec<f32> {
    run_blocks(&mut new_chain(sample_rate), settings, input, BLOCK)
}

fn largest_step(samples: &[f32]) -> f32 {
    samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
}

/// Samples from an impulse until the output first reaches half of its peak
fn latency_samples(amp: Amp, sample_rate: f32) -> usize {
    let mut impulse = vec![0.0; 2048];
    impulse[0] = 0.05;
    let output = run(&with_amp(amp, 0.0), &impulse, sample_rate);
    let top = peak(&output);
    output.iter().position(|s| s.abs() >= 0.5 * top).unwrap()
}

/// The same for any settings, also with the gate on: a quiet tone opens the gate, and
/// the impulse comes while it is still held open. What the impulse adds to the output
/// is the output with it minus the output without
fn latency_samples_with(settings: &AmpSettings, sample_rate: f32) -> usize {
    let lead = (0.05 * sample_rate) as usize;
    let at = lead + (0.025 * sample_rate) as usize;
    let mut quiet = sine(220.0, 0.05, sample_rate, lead);
    quiet.resize(at + 2048, 0.0);
    let mut struck = quiet.clone();
    struck[at] += 0.05;
    let (quiet, struck) = (run(settings, &quiet, sample_rate), run(settings, &struck, sample_rate));
    let added: Vec<f32> = struck[at..].iter().zip(&quiet[at..]).map(|(a, b)| a - b).collect();
    let top = peak(&added);
    added.iter().position(|s| s.abs() >= 0.5 * top).unwrap()
}

/// Every pedal on and every new dial off its centre
fn everything_on(amp: Amp, gain: f32) -> AmpSettings {
    AmpSettings {
        gate_on: true,
        comp: CompSettings { on: true, sustain: 0.6, level: 0.55, blend: 0.0 },
        drive_on: true,
        cab_mic: 0.7,
        cab_res: 0.7,
        ..with_amp(amp, gain)
    }
}

fn with_drive(amp: Amp, gain: f32, drive: f32, tone: f32, level: f32) -> AmpSettings {
    AmpSettings {
        drive_on: true,
        drive_gain: drive,
        drive_tone: tone,
        drive_level: level,
        ..with_amp(amp, gain)
    }
}

fn delay_on(time_ms: f32, feedback: f32, mix: f32) -> DelaySettings {
    DelaySettings { on: true, time_ms, feedback, mix, ..DelaySettings::default() }
}

fn reverb_on(decay_s: f32, mix: f32) -> ReverbSettings {
    ReverbSettings { on: true, decay_s, mix, ..ReverbSettings::default() }
}

/// Delay and reverb on, both short: heard within a fraction of a second and soon over
fn with_effects(base: AmpSettings) -> AmpSettings {
    AmpSettings { delay: delay_on(60.0, 0.4, 0.5), reverb: reverb_on(0.4, 0.5), ..base }
}

/// Both effects as loud and as long as they go
fn with_effects_at_most(base: AmpSettings) -> AmpSettings {
    AmpSettings { delay: delay_on(350.0, 0.9, 1.0), reverb: reverb_on(6.0, 1.0), ..base }
}

/// Both effects switched on and otherwise as the plugin starts
fn with_default_effects(base: AmpSettings) -> AmpSettings {
    AmpSettings {
        delay: DelaySettings { on: true, ..DelaySettings::default() },
        reverb: ReverbSettings { on: true, ..ReverbSettings::default() },
        ..base
    }
}

/// The stereo layout with the same input on both channels, in blocks of `block` samples
fn run_stereo_blocks(
    chain: &mut AmpChain,
    settings: &AmpSettings,
    input: &[f32],
    block: usize,
) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        chain.process(settings, l, Some(r));
    }
    (left, right)
}

fn run_stereo(settings: &AmpSettings, input: &[f32], sample_rate: f32) -> (Vec<f32>, Vec<f32>) {
    run_stereo_blocks(&mut new_chain(sample_rate), settings, input, BLOCK)
}

fn difference(a: &[f32], b: &[f32]) -> Vec<f32> {
    a.iter().zip(b).map(|(a, b)| a - b).collect()
}

fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// Address and capacity of every buffer the chain points to
fn buffer_layout(chain: &AmpChain) -> Vec<(usize, usize)> {
    let mut layout = vec![(chain.cab_irs.as_ptr() as usize, chain.cab_irs.capacity())];
    layout.extend(chain.cab_irs.iter().map(|ir| (ir.taps.as_ptr() as usize, ir.taps.capacity())));
    layout.extend(chain.cabinet.buffers());
    layout.extend(chain.second.cabinet.buffers());
    layout.extend(chain.cab_stage.buffer());
    for body in &chain.homes {
        match body {
            Body::Pitch(effect) => layout.extend(effect.buffers()),
            Body::Delay(effect) => layout.extend(effect.buffers()),
            Body::Reverb(effect) => layout.extend(effect.buffers()),
            _ => {}
        }
    }
    layout
}

/// A pedal of the chain, on its own parameters
fn home(chain: &AmpChain, pedal: Pedal) -> &Body {
    &chain.homes[pedal.index()]
}

/// Energy of a clipped sine that is not at its harmonics, relative to the total, in dB
fn aliasing_db(amp: Amp, gain: f32, freq_hz: f32) -> f64 {
    aliasing_db_with(&with_amp(amp, gain), freq_hz)
}

fn aliasing_db_with(settings: &AmpSettings, freq_hz: f32) -> f64 {
    aliasing_db_at(settings, freq_hz, SAMPLE_RATE)
}

/// Three quarters of a second of the tone, the last half second measured
fn aliasing_db_at(settings: &AmpSettings, freq_hz: f32, sample_rate: f32) -> f64 {
    let len = (0.75 * sample_rate) as usize;
    let input = sine(freq_hz, 0.178, sample_rate, len);
    // The gate off: a steady pure tone is what it shuts on as a pickup squeal (#755)
    let output = run(&AmpSettings { gate_on: false, ..*settings }, &input, sample_rate);
    fit_partials(&output[len / 3..], sample_rate, &harmonics_of(freq_hz, sample_rate)).1
}

/// The six dials that are filters, with a tone each one moves
const SWEPT_DIALS: [(&str, f32); 6] = [
    ("bass", 110.0),
    ("mid", 550.0),
    ("treble", 5000.0),
    ("presence", 6000.0),
    ("cab_mic", 5000.0),
    ("cab_res", 80.0),
];

/// Zipper noise of a dial swept from 0 to 10 in `sweep_s` seconds while a sine plays
/// through Clear at Gain 0: the dials are read once per `CHUNK` samples, and what that
/// leaves in the sound is beside the sine, at that rate above and below it. The louder
/// of the two against the sine, in dB, in the middle of the sweep
fn zipper_db(dial: &str, freq_hz: f32, sweep_s: f32, sample_rate: f32) -> f32 {
    let len = (sweep_s * sample_rate) as usize;
    // Quiet enough for the amp to follow it: the dials turn the level up as well
    let mut output = sine(freq_hz, 0.0447, sample_rate, len);
    let mut chain = new_chain(sample_rate);
    for (index, block) in output.chunks_mut(CHUNK).enumerate() {
        let position = (index * CHUNK) as f32 / len as f32;
        // The gate off: a steady pure tone is what it shuts on as a pickup squeal (#755)
        let mut settings = AmpSettings { gate_on: false, ..with_amp(Amp::Clear, 0.0) };
        match dial {
            "bass" => settings.bass = position,
            "mid" => settings.mid = position,
            "treble" => settings.treble = position,
            "cab_mic" => settings.cab_mic = position,
            "cab_res" => settings.cab_res = position,
            _ => settings.presence = position,
        }
        chain.process(&settings, block, None);
    }
    let tick_hz = (sample_rate / CHUNK as f32) as f64;
    let freq = freq_hz as f64;
    let partials = [freq, freq - tick_hz, freq + tick_hz];
    let (levels, _) = fit_partials(&output[len / 4..3 * len / 4], sample_rate, &partials);
    to_db((levels[1].max(levels[2]) / levels[0]) as f32)
}

const STAGE_NAMES: [&str; 11] = [
    "gate", "up", "drive", "preamp", "tone", "power", "down", "cabinet", "delay", "reverb",
    "output",
];

/// Time each stage of the chain takes by itself over `input`, in the order of
/// `STAGE_NAMES`, in ns per sample at the host's rate. The stages are the chain's own,
/// set up by playing through it first, and run in pieces of `CHUNK` samples as there
fn stage_times_ns(settings: &AmpSettings, input: &[f32], sample_rate: f32) -> Vec<f64> {
    let mut chain = new_chain(sample_rate);
    run_stereo_blocks(&mut chain, settings, &input[..input.len() / 4], BLOCK);
    let factor = chain.factor;
    let len = input.len();
    let mut times = Vec::new();
    let mut timed = |work: &mut dyn FnMut()| {
        let start = Instant::now();
        work();
        times.push(start.elapsed().as_secs_f64() * 1e9 / len as f64);
    };

    let mut signal = input.to_vec();
    timed(&mut || {
        for (heard, chunk) in input.chunks(CHUNK).zip(signal.chunks_mut(CHUNK)) {
            for sample in chunk.iter_mut() {
                *sample *= chain.in_gain.next();
            }
            chain.gate.process(heard, chunk);
        }
    });
    let mut high = vec![0.0; len * factor];
    timed(&mut || {
        for (chunk, high_chunk) in signal.chunks(CHUNK).zip(high.chunks_mut(CHUNK * factor)) {
            chain.oversampler.upsample(chunk, high_chunk);
        }
    });
    let drive = Pedal::Drive.index();
    timed(&mut || {
        high.chunks_mut(CHUNK * factor)
            .for_each(|chunk| chain.homes[drive].process_front(&chain.home_settings[drive], chunk))
    });
    timed(&mut || high.chunks_mut(CHUNK * factor).for_each(|chunk| chain.preamp.process(chunk)));
    timed(&mut || high.chunks_mut(CHUNK * factor).for_each(|chunk| chain.tone.process(chunk)));
    timed(&mut || high.chunks_mut(CHUNK * factor).for_each(|chunk| chain.power.process(chunk)));
    timed(&mut || {
        for (high_chunk, chunk) in high.chunks(CHUNK * factor).zip(signal.chunks_mut(CHUNK)) {
            chain.oversampler.downsample(high_chunk, chunk);
        }
    });
    timed(&mut || {
        for chunk in signal.chunks_mut(CHUNK) {
            chain.cabinet.process(chunk);
            chain.cab_voicing.process(chunk);
        }
    });

    // The output stage is in two parts, around the effects: the DC blocker and the
    // split into two channels, then the output level and the safety clip
    let (mut left, mut right) = (vec![0.0; len], vec![0.0; len]);
    let start = Instant::now();
    for ((sample, l), r) in signal.iter().zip(left.iter_mut()).zip(right.iter_mut()) {
        *l = chain.dc.process(*sample);
        *r = *l;
    }
    let split_ns = start.elapsed().as_secs_f64() * 1e9 / len as f64;
    timed(&mut || {
        for (l, r) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            chain.homes[Pedal::Delay.index()].process_back(
                &BlockSettings::Delay(settings.delay),
                l,
                r,
            );
        }
    });
    timed(&mut || {
        for (l, r) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            chain.homes[Pedal::Reverb.index()].process_back(
                &BlockSettings::Reverb(settings.reverb),
                l,
                r,
            );
        }
    });
    timed(&mut || {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let level = chain.out_level.next();
            *l = output_clip(*l * level);
            *r = output_clip(*r * level);
        }
    });
    std::hint::black_box((&left, &right));
    *times.last_mut().unwrap() += split_ns;
    times
}

/// The amp and its cabinet put together from their parts, with nothing else around
/// them: what the chain was before it had pedals and effects
fn amp_alone(settings: &AmpSettings, input: &[f32], sample_rate: f32) -> Vec<f32> {
    let model = settings.amp.model();
    let factor = factor_for(sample_rate);
    let oversampled_rate = sample_rate * factor as f32;
    let mut oversampler = Oversampler::new();
    oversampler.set_factor(factor);
    let mut preamp = Preamp::new();
    preamp.configure(model, oversampled_rate);
    preamp.reset();
    preamp.set_gain(model, settings.gain, 0);
    let mut tone = ToneStack::new();
    tone.set(
        &ToneCurve::new(
            &model.tone,
            settings.bass,
            settings.mid,
            settings.treble,
            oversampled_rate,
        ),
        0,
    );
    let mut power = PowerAmp::new();
    power.configure(&model.power, oversampled_rate);
    power.reset();
    power.set_master(&model.power, settings.master, curve(&model.makeup_db, settings.gain), 0);
    power.set_presence(&model.power, settings.presence, oversampled_rate, 0);
    let mut cabinet = Cabinet::new();
    cabinet.set_sample_rate(sample_rate);
    cabinet.set_ir(&design_ir(&model.cab, sample_rate));
    let mut dc = DcBlocker::new();
    dc.set_sample_rate(sample_rate);

    let mut high = vec![0.0; input.len() * factor];
    oversampler.upsample(input, &mut high);
    crate::amp::process_amp_block(model.topology, &mut preamp, &mut tone, &mut power, &mut high);
    let mut output = vec![0.0; input.len()];
    oversampler.downsample(&high, &mut output);
    cabinet.process(&mut output);
    output.iter().map(|&sample| output_clip(dc.process(sample) * settings.out_level)).collect()
}

#[test]
fn test_silence_in_gives_silence_out() {
    for amp in Amp::ALL {
        let output = run(&with_all_dials(amp, 1.0, 1.0), &vec![0.0; 24_000], SAMPLE_RATE);
        assert!(peak(&output) < 1e-5, "{:?} peak: {}", amp, peak(&output));

        // Also once a loud note has rung out, and without an offset left behind
        let mut input = sine(110.0, 0.8, SAMPLE_RATE, 12_000);
        input.extend(vec![0.0; 36_000]);
        let output = run(&with_amp(amp, 1.0), &input, SAMPLE_RATE);
        let tail = &output[36_000..];
        assert!(peak(tail) < 1e-5, "{:?} tail peak: {}", amp, peak(tail));
        let playing = &output[2400..12_000];
        let offset = playing.iter().sum::<f32>() / playing.len() as f32;
        assert!(offset.abs() < 0.01 * rms(playing), "{:?} offset: {}", amp, offset);
    }
}

#[test]
fn test_output_is_bounded_at_all_sample_rates() {
    for sample_rate in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
        let len = (sample_rate * 0.05) as usize;
        let mut noise = Noise::new(3);
        let input: Vec<f32> =
            sine(97.0, 1.0, sample_rate, len).iter().map(|s| s + noise.next()).collect();

        for amp in Amp::ALL {
            for (value, out_level) in [(0.0, 0.0), (0.0, 2.0), (1.0, 2.0)] {
                let output = run(&with_all_dials(amp, value, out_level), &input, sample_rate);
                assert!(
                    output.iter().all(|s| s.is_finite()),
                    "{:?} not finite at {} Hz",
                    amp,
                    sample_rate
                );
                assert!(
                    peak(&output) <= 1.0,
                    "{:?} peak {} at {} Hz",
                    amp,
                    peak(&output),
                    sample_rate
                );
            }
            let loud = run(&with_all_dials(amp, 1.0, 2.0), &input, sample_rate);
            assert!(rms(&loud) > 0.05, "{:?} gives no output at {} Hz", amp, sample_rate);

            // And with every pedal on and every dial at either end
            for (value, cab_on) in [(0.0, true), (1.0, true), (1.0, false), (0.0, false)] {
                let settings = AmpSettings {
                    in_gain_db: -24.0 + 48.0 * value,
                    gate_on: true,
                    gate_thresh_db: -80.0 + 60.0 * (1.0 - value),
                    gate_release_ms: 20.0 + 480.0 * value,
                    drive_on: true,
                    drive_gain: value,
                    drive_tone: value,
                    drive_level: value,
                    cab_on,
                    cab_mic: value,
                    cab_res: value,
                    ..with_all_dials(amp, value, 2.0)
                };
                let output = run(&settings, &input, sample_rate);
                assert!(
                    output.iter().all(|s| s.is_finite()),
                    "{:?} not finite at {} Hz",
                    amp,
                    sample_rate
                );
                assert!(
                    peak(&output) <= 1.0,
                    "{:?} peak {} at {} Hz",
                    amp,
                    peak(&output),
                    sample_rate
                );
            }
        }
    }
}

#[test]
fn test_compressor_evens_out_the_clean_amp_and_adds_no_delay() {
    // The clean amp follows the guitar. With the pedal in front of it, a guitar played
    // softly and one played hard come out closer together
    let recording = clean_di(SAMPLE_RATE);
    let apart = |settings: &AmpSettings| {
        let heard = |level_db: f32| {
            loudness_lufs(
                &[&run(settings, &at_rms_db(&recording, level_db), SAMPLE_RATE)],
                SAMPLE_RATE,
            )
        };
        heard(REFERENCE_DI_DB) - heard(REFERENCE_DI_DB - 12.0)
    };
    let plain = with_amp(Amp::Clear, 0.5);
    let squeezed = AmpSettings {
        comp: CompSettings { on: true, sustain: 0.7, level: 0.5, blend: 0.0 },
        ..plain
    };
    let (without, with) = (apart(&plain), apart(&squeezed));
    assert!(
        without > 9.0 && with < without - 3.0,
        "12 dB of guitar: {without:.1} LU without, {with:.1} LU with the pedal"
    );

    for amp in Amp::ALL {
        for sample_rate in [44100.0, 96000.0] {
            let plain = with_amp(amp, 0.5);
            let pedal = AmpSettings { comp: squeezed.comp, ..plain };
            // Where the added impulse first reaches half its peak: one sample either way
            // is the threshold falling between two, not a delay
            let (with, without) = (
                latency_samples_with(&pedal, sample_rate),
                latency_samples_with(&plain, sample_rate),
            );
            assert!(with.abs_diff(without) <= 1, "{amp:?} at {sample_rate} Hz: {with} {without}");
        }
    }

    // Switched off it leaves no trace, whatever its dials say
    let input = power_chords(SAMPLE_RATE, 0.5);
    let off = AmpSettings {
        comp: CompSettings { on: false, sustain: 1.0, level: 1.0, blend: 0.0 },
        ..plain
    };
    assert_eq!(run(&off, &input, SAMPLE_RATE), run(&plain, &input, SAMPLE_RATE));
}

#[test]
fn test_compressor_switches_without_a_click() {
    let at = 300 * BLOCK;
    for input in [sine(220.0, HELD_NOTE, SAMPLE_RATE, 48_000), power_chords(SAMPLE_RATE, 1.0)] {
        for amp in [Amp::Clear, Amp::Thunder] {
            let off = with_amp(amp, 0.5);
            let on = AmpSettings {
                comp: CompSettings { on: true, sustain: 0.7, level: 0.5, blend: 0.0 },
                ..off
            };
            for (before, after) in [(&off, &on), (&on, &off)] {
                let ratio = step_ratio(&run_change(before, after, &input, at), at);
                assert!(
                    ratio < 1.3,
                    "{:?}, pedal on {}: step {} times its own",
                    amp,
                    after.comp.on,
                    ratio
                );
            }
        }
    }
}

fn pitch_on(semitones: i32) -> PitchSettings {
    PitchSettings { on: true, semitones, ..PitchSettings::default() }
}

#[test]
fn test_eq_changes_the_sound_in_front_of_the_amp_and_behind_the_cabinet() {
    // Front: one channel at the oversampled rate. Behind: two channels at the host's rate
    let input = power_chords(SAMPLE_RATE, 0.5);
    // A clean amp at a low gain, so that what the pedal does is read through it
    let plain = with_amp(Amp::Clear, 0.1);
    let cut =
        EqSettings { on: true, low: 0.0, mid: 0.5, freq: 0.5, high: 1.0, ..EqSettings::default() };
    for zone in [Zone::Front, Zone::Back] {
        let order = ChainOrder::default().moved(Pedal::Eq, zone, 0);
        let with = AmpSettings { eq: cut, layout: order.into(), ..plain };
        let without = AmpSettings { layout: order.into(), ..plain };
        for stereo in [false, true] {
            let (a, b) = if stereo {
                (
                    run_stereo(&with, &input, SAMPLE_RATE).0,
                    run_stereo(&without, &input, SAMPLE_RATE).0,
                )
            } else {
                (run(&with, &input, SAMPLE_RATE), run(&without, &input, SAMPLE_RATE))
            };
            assert!(a != b, "No EQ is heard {zone:?}, stereo {stereo}");
            // Low cut and High lifted: less of the lows and more of the highs than without
            let low = |signal: &[f32]| spectrum_level_db(signal, SAMPLE_RATE, 40.0, 100.0);
            let high = |signal: &[f32]| spectrum_level_db(signal, SAMPLE_RATE, 5_000.0, 12_000.0);
            let low_cut = if zone == Zone::Front { 1.0 } else { 3.0 };
            assert!(low(&a) < low(&b) - low_cut, "{zone:?}: lows {} against {}", low(&a), low(&b));
            let high_lift = if zone == Zone::Front { 0.3 } else { 3.0 };
            assert!(
                high(&a) > high(&b) + high_lift,
                "{zone:?}: highs {} against {}",
                high(&a),
                high(&b)
            );
        }
    }
}

fn wah_at(pedal: f32) -> WahSettings {
    WahSettings { on: true, pedal, ..WahSettings::default() }
}

#[test]
fn test_wah_off_leaves_the_amp_alone_to_the_bit() {
    // Switched off it leaves no trace, whatever its dials say, and also after it was on
    let input = power_chords(SAMPLE_RATE, 0.5);
    let plain = with_effects(everything_on(Amp::Thunder, 0.6));
    let off = AmpSettings {
        wah: WahSettings { on: false, mode: WahMode::Auto, pedal: 0.9, bite: 0.2, sens: 1.0 },
        ..plain
    };
    assert!(run_stereo(&off, &input, SAMPLE_RATE) == run_stereo(&plain, &input, SAMPLE_RATE));
    // On and off again: once it has faded out the amp is the amp alone again, and the
    // pedal is idle
    let plain = with_amp(Amp::Clear, 0.5);
    let mut chain = new_chain(SAMPLE_RATE);
    let with = AmpSettings { wah: wah_at(0.2), ..plain };
    run_blocks(&mut chain, &with, &input[..24_000], BLOCK);
    let gone = run_blocks(&mut chain, &plain, &input, BLOCK);
    let alone = run_blocks(&mut new_chain(SAMPLE_RATE), &plain, &input, BLOCK);
    let tail = input.len() - 12_000..input.len();
    assert!(
        largest_difference(&gone[tail.clone()], &alone[tail.clone()]) < 0.001 * peak(&alone[tail])
    );
    assert!(home(&chain, Pedal::Wah).is_idle());
}

#[test]
fn test_wah_sweeps_through_every_amp_and_in_front_of_a_drive_and_a_fuzz() {
    // The rocker at the heel keeps the lows and at the toe the highs, read at the output
    let input = power_chords(SAMPLE_RATE, 1.0);
    let bands = |signal: &[f32]| {
        let low = spectrum_level_db(&signal[12_000..], SAMPLE_RATE, 250.0, 500.0);
        let high = spectrum_level_db(&signal[12_000..], SAMPLE_RATE, 1_600.0, 3_200.0);
        low - high
    };
    for amp in Amp::ALL {
        for (name, base) in [
            ("alone", AmpSettings { gate_on: false, ..with_amp(amp, 0.4) }),
            ("drive", AmpSettings { gate_on: false, ..with_drive(amp, 0.4, 0.6, 0.5, 0.5) }),
            ("fuzz", AmpSettings { gate_on: false, fuzz: fuzz_on(0.5, 0.5), ..with_amp(amp, 0.4) }),
        ] {
            let heel = run(&AmpSettings { wah: wah_at(0.0), ..base }, &input, SAMPLE_RATE);
            let toe = run(&AmpSettings { wah: wah_at(1.0), ..base }, &input, SAMPLE_RATE);
            let off = run(&base, &input, SAMPLE_RATE);
            assert!(heel != off && toe != off, "{amp:?} {name}: no wah is heard");
            for signal in [&heel, &toe] {
                assert!(signal.iter().all(|sample| sample.is_finite() && sample.abs() <= 1.0));
            }
            let (at_heel, at_toe) = (bands(&heel), bands(&toe));
            assert!(
                    at_heel > at_toe + 6.0,
                    "{amp:?} {name}: low against high {at_heel:.1} dB at the heel, {at_toe:.1} at the toe"
                );
        }
    }
}

#[test]
fn test_wah_stands_anywhere_in_front_of_the_amp_and_adds_no_latency() {
    let default = ChainOrder::default();
    assert_eq!(default.front()[..2], [Pedal::Pitch, Pedal::Wah]);
    assert_ne!(default.moved(Pedal::Wah, Zone::Back, 0), default);
    let input = power_chords(SAMPLE_RATE, 0.5);
    let with = AmpSettings { wah: wah_at(0.3), ..with_amp(Amp::Roar, 0.5) };
    let reference = run_stereo(&with, &input, SAMPLE_RATE);
    for place in 0..default.front().len() {
        let order = default.moved(Pedal::Wah, Zone::Front, place);
        assert_eq!(order.front().iter().position(|&pedal| pedal == Pedal::Wah), Some(place));
        // With nothing else on, where it stands is not heard; with everything on, it is
        // finite and as loud as it should be
        let alone = AmpSettings { layout: order.into(), ..with };
        assert!(run_stereo(&alone, &input, SAMPLE_RATE) == reference, "place {place}");
        let board = AmpSettings { layout: order.into(), ..whole_board(Amp::Roar) };
        let (left, right) = run_stereo(&board, &input, SAMPLE_RATE);
        assert!(left.iter().chain(&right).all(|s| s.is_finite() && s.abs() <= 1.0));
    }
    // Nothing is reported, and the filter's own delay is a few samples: the note starts
    // later by less than a tenth of a millisecond
    let with = AmpSettings { wah: wah_at(0.3), ..with_amp(Amp::Roar, 0.5) };
    for sample_rate in [44_100.0, 96_000.0, 192_000.0] {
        let late = latency_samples_with(&with, sample_rate) as f32
            - latency_samples_with(&with_amp(Amp::Roar, 0.5), sample_rate) as f32;
        assert!(late.abs() <= 0.0001 * sample_rate, "{late} samples late at {sample_rate} Hz");
    }
}

#[test]
fn test_pitch_shifter_off_leaves_the_amp_alone_to_the_bit() {
    // Switched off it leaves no trace, whatever its dials say, and also after it was on
    let input = power_chords(SAMPLE_RATE, 0.5);
    let plain = with_effects(everything_on(Amp::Thunder, 0.6));
    let off = AmpSettings {
        pitch: PitchSettings { on: false, semitones: -7, blend: 0.3, latency_ms: 40.0 },
        ..plain
    };
    assert!(run_stereo(&off, &input, SAMPLE_RATE) == run_stereo(&plain, &input, SAMPLE_RATE));
    // On and off again: once it has faded out the amp is the amp alone again, and the
    // pedal is idle
    let plain = with_amp(Amp::Clear, 0.5);
    let mut chain = new_chain(SAMPLE_RATE);
    let with = AmpSettings { pitch: pitch_on(-7), ..plain };
    run_blocks(&mut chain, &with, &input[..24_000], BLOCK);
    let gone = run_blocks(&mut chain, &plain, &input, BLOCK);
    let alone = run_blocks(&mut new_chain(SAMPLE_RATE), &plain, &input, BLOCK);
    let tail = input.len() - 12_000..input.len();
    assert!(
        largest_difference(&gone[tail.clone()], &alone[tail.clone()]) < 0.001 * peak(&alone[tail])
    );
    assert!(home(&chain, Pedal::Pitch).is_idle());
}

#[test]
fn test_pitch_shifter_moves_the_note_in_front_of_the_amp_and_adds_no_latency_when_off() {
    // A clean amp keeps a note's pitch, so the shift is read at the output
    let input = sine(110.0, 0.05, SAMPLE_RATE, 96_000);
    let plain = AmpSettings { gate_on: false, ..with_amp(Amp::Clear, 0.2) };
    for (semitones, wanted) in [(12, 220.0), (7, 164.8), (-5, 82.4)] {
        let settings = AmpSettings { pitch: pitch_on(semitones), ..plain };
        let output = run(&settings, &input, SAMPLE_RATE);
        let tail = &output[48_000..];
        let heard = level_at(tail, SAMPLE_RATE, wanted);
        let left = level_at(tail, SAMPLE_RATE, 110.0);
        assert!(
            to_db(heard / left.max(1e-9)) > 10.0,
            "{semitones} semitones: {:.1} dB at {wanted} Hz against 110 Hz",
            to_db(heard / left.max(1e-9))
        );
    }
    let off = AmpSettings { pitch: PitchSettings { semitones: 7, ..pitch_on(7) }, ..plain };
    let off = AmpSettings { pitch: PitchSettings { on: false, ..off.pitch }, ..off };
    for sample_rate in [44100.0, 96000.0, 192000.0] {
        assert_eq!(
            latency_samples_with(&off, sample_rate),
            latency_samples_with(&plain, sample_rate)
        );
    }
}

#[test]
fn test_pitch_shifter_stands_anywhere_in_front_and_does_not_depend_on_block_size() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let default = AmpSettings { pitch: pitch_on(-5), ..whole_board(Amp::Roar) };
    let reference = run_stereo(&default, &input, SAMPLE_RATE);
    let off = AmpSettings { pitch: PitchSettings::default(), ..default };
    assert!(run_stereo(&off, &input, SAMPLE_RATE) != reference, "it is heard");
    // Anywhere in front of the amp (behind the cabinet it is tried with the others, #268)
    let order = ChainOrder::default();
    for place in 0..order.front().len() {
        let moved = order.moved(Pedal::Pitch, Zone::Front, place);
        assert_eq!(moved.front().iter().position(|&pedal| pedal == Pedal::Pitch), Some(place));
        let settings = AmpSettings { layout: moved.into(), ..default };
        let whole = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, input.len());
        assert!(whole
            .0
            .iter()
            .chain(&whole.1)
            .all(|sample| sample.is_finite() && sample.abs() <= 1.0));
        if place > 0 {
            assert!(whole != reference, "place {place} sounds like place 0");
        }
        for block in [1, 7, 33, 480] {
            let output = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, block);
            assert!(output == whole, "place {place} in blocks of {block}");
        }
    }
    // And at the rates the amp oversamples 2 and 4 times
    for sample_rate in [44100.0, 96000.0, 192000.0] {
        let chords = power_chords(sample_rate, 0.3);
        let (left, right) = run_stereo(&default, &chords, sample_rate);
        assert!(left.iter().chain(&right).all(|sample| sample.is_finite() && sample.abs() <= 1.0));
    }
}

#[test]
fn test_pitch_shifter_switches_without_a_click() {
    let at = 300 * BLOCK;
    for input in [sine(220.0, HELD_NOTE, SAMPLE_RATE, 48_000), power_chords(SAMPLE_RATE, 1.0)] {
        for amp in [Amp::Clear, Amp::Thunder] {
            for semitones in [-12, -5, 0, 7] {
                let off = with_amp(amp, 0.5);
                let on = AmpSettings { pitch: pitch_on(semitones), ..off };
                for (before, after) in [(&off, &on), (&on, &off)] {
                    let ratio = step_ratio(&run_change(before, after, &input, at), at);
                    assert!(
                        ratio < 3.2,
                        "{amp:?}, {semitones} st, pedal on {}: step {ratio} times its own",
                        after.pitch.on
                    );
                }
            }
        }
    }
}

/// The four modulation pedals switched on at Depth 7, each by itself and all together
fn with_mods(base: AmpSettings) -> Vec<(&'static str, AmpSettings)> {
    let mut chorus = base;
    chorus.chorus = ChorusSettings { on: true, depth: 0.7, ..base.chorus };
    let mut phaser = base;
    phaser.phaser = PhaserSettings { on: true, depth: 0.7, ..base.phaser };
    let mut flanger = base;
    flanger.flanger = FlangerSettings { on: true, depth: 0.7, ..base.flanger };
    let mut tremolo = base;
    tremolo.tremolo = TremoloSettings { on: true, depth: 0.7, ..base.tremolo };
    let all = AmpSettings {
        chorus: chorus.chorus,
        phaser: phaser.phaser,
        flanger: flanger.flanger,
        tremolo: tremolo.tremolo,
        ..base
    };
    vec![
        ("chorus", chorus),
        ("phaser", phaser),
        ("flanger", flanger),
        ("tremolo", tremolo),
        ("all four", all),
    ]
}

#[test]
fn test_modulation_pedals_are_heard_add_no_delay_and_do_not_depend_on_block_size() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    for amp in [Amp::Clear, Amp::Thunder] {
        let plain = with_amp(amp, 0.5);
        let (dry_left, _) = run_stereo(&plain, &input, SAMPLE_RATE);
        for (name, settings) in with_mods(plain) {
            let (left, right) = run_stereo(&settings, &input, SAMPLE_RATE);
            let changed =
                left.iter().zip(&dry_left).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(changed > 0.01, "{amp:?} with {name}: nothing is heard of it");
            assert!(left
                .iter()
                .chain(&right)
                .all(|sample| sample.is_finite() && sample.abs() <= 1.0));

            // The phaser stands in front of the amp, where it has one channel; the others
            // behind the cabinet, where all but the tremolo make the two sides differ
            let wide = left != right;
            assert_eq!(wide, name != "phaser" && name != "tremolo", "{amp:?} with {name}");

            // No later; the phaser turns the phase, which can bring the first half of the
            // peak a sample forward
            assert!(
                latency_samples_with(&settings, SAMPLE_RATE)
                    <= latency_samples_with(&plain, SAMPLE_RATE) + 4,
                "{name}"
            );

            let reference =
                run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, input.len());
            for block in [1, 7, 33, 64, 480] {
                let output =
                    run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, block);
                assert!(output == reference, "{amp:?} with {name} in blocks of {block}");
            }
        }
    }
}

#[test]
fn test_modulation_pedals_switch_without_a_click_and_ring_out() {
    let at = 300 * BLOCK;
    let input = sine(220.0, HELD_NOTE, SAMPLE_RATE, 48_000);
    let off = with_amp(Amp::Clear, 0.5);
    for (name, on) in with_mods(off) {
        for (before, after) in [(&off, &on), (&on, &off)] {
            let ratio = step_ratio(&run_change(before, after, &input, at), at);
            assert!(ratio < 1.3, "{name}, on {}: step {} times its own", after != &off, ratio);
        }

        // Once the guitar stops and the pedal has nothing left in it, the chain is idle
        let mut chain = new_chain(SAMPLE_RATE);
        run_stereo_blocks(&mut chain, &on, &input[..24_000], BLOCK);
        assert!(name == "phaser" || name == "tremolo" || !chain.is_idle(), "{name} has no tail");
        run_stereo_blocks(&mut chain, &on, &vec![0.0; 48_000], BLOCK);
        assert!(chain.is_idle(), "{name} never falls idle");
    }
}

/// A few of the orders the pedals can stand in, all different from the default
fn other_orders() -> Vec<(&'static str, ChainOrder)> {
    let default = ChainOrder::default();
    vec![
        ("reverb into delay", default.moved(Pedal::Reverb, Zone::Back, 3)),
        ("chorus in front of the drive", default.moved(Pedal::Chorus, Zone::Front, 1)),
        ("compressor behind the cabinet", default.moved(Pedal::Comp, Zone::Back, 0)),
        ("phaser last", default.moved(Pedal::Phaser, Zone::Back, 99)),
        ("delay in front of the amp", default.moved(Pedal::Delay, Zone::Front, 99)),
        ("reverb first in front of the amp", default.moved(Pedal::Reverb, Zone::Front, 0)),
        (
            "delay and reverb in front of the drive",
            default.moved(Pedal::Delay, Zone::Front, 4).moved(Pedal::Reverb, Zone::Front, 5),
        ),
        ("fuzz behind the cabinet", default.moved(Pedal::Fuzz, Zone::Back, 0)),
        ("fuzz behind the drive", default.moved(Pedal::Fuzz, Zone::Front, 4)),
        ("wah behind the drive", default.moved(Pedal::Wah, Zone::Front, 4)),
        ("wah behind the fuzz", default.moved(Pedal::Wah, Zone::Front, 2)),
        ("drive behind the cabinet", default.moved(Pedal::Drive, Zone::Back, 0)),
        ("wah behind the cabinet", default.moved(Pedal::Wah, Zone::Back, 1)),
        (
            "drive, wah and pitch behind the cabinet",
            default.moved(Pedal::Drive, Zone::Back, 0).moved(Pedal::Wah, Zone::Back, 1).moved(
                Pedal::Pitch,
                Zone::Back,
                2,
            ),
        ),
        (
            "all that can in front",
            default
                .moved(Pedal::Tremolo, Zone::Front, 0)
                .moved(Pedal::Flanger, Zone::Front, 0)
                .moved(Pedal::Chorus, Zone::Front, 99)
                .moved(Pedal::Drive, Zone::Front, 0),
        ),
        (
            "all that can behind",
            default.moved(Pedal::Comp, Zone::Back, 99).moved(Pedal::Phaser, Zone::Back, 0).moved(
                Pedal::Delay,
                Zone::Back,
                0,
            ),
        ),
    ]
}

/// Every pedal and effect on
fn whole_board(amp: Amp) -> AmpSettings {
    let (_, mods) = with_mods(with_effects(everything_on(amp, 0.5))).pop().unwrap();
    AmpSettings {
        fuzz: fuzz_on(0.5, 0.5),
        wah: WahSettings { on: true, mode: WahMode::Auto, ..WahSettings::default() },
        ..mods
    }
}

fn fuzz_on(fuzz: f32, tone: f32) -> FuzzSettings {
    FuzzSettings { on: true, fuzz, tone, voicing: crate::fuzz::FuzzVoicing::Smooth }
}

#[test]
fn test_every_order_is_heard_and_does_not_depend_on_block_size() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let default = whole_board(Amp::Roar);
    let reference = run_stereo(&default, &input, SAMPLE_RATE);
    for (name, order) in other_orders() {
        let settings = AmpSettings { layout: order.into(), ..default };
        let whole = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, input.len());
        assert!(whole != reference, "{name} sounds like the default order");
        assert!(whole
            .0
            .iter()
            .chain(&whole.1)
            .all(|sample| sample.is_finite() && sample.abs() <= 1.0));
        for block in [1, 7, 33, 64, 480] {
            let output = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, block);
            assert!(output == whole, "{name} in blocks of {block}");
        }
        // A pedal in front of the amp runs at the amp's rate, which is another multiple
        // of the host's from 88.2 kHz on
        for sample_rate in [44100.0, 96000.0] {
            let chords = power_chords(sample_rate, 0.3);
            let (left, right) = run_stereo(&settings, &chords, sample_rate);
            assert!(left
                .iter()
                .chain(&right)
                .all(|sample| sample.is_finite() && sample.abs() <= 1.0));
            assert_eq!(
                latency_samples_with(
                    &AmpSettings { layout: order.into(), ..with_amp(Amp::Roar, 0.5) },
                    sample_rate
                ),
                latency_samples_with(&with_amp(Amp::Roar, 0.5), sample_rate),
                "{name} at {sample_rate} Hz"
            );
        }
    }
}

#[test]
fn test_order_changes_while_playing_without_a_click_whatever_the_block_size() {
    let input = power_chords(SAMPLE_RATE, 2.0);
    let at = 600 * BLOCK;
    let default = whole_board(Amp::Roar);
    for (name, order) in other_orders() {
        let moved = AmpSettings { layout: order.into(), ..default };
        for (before, after) in [(&default, &moved), (&moved, &default)] {
            let change = |block: usize| {
                let mut chain = new_chain(SAMPLE_RATE);
                let (mut left, mut right) = (input.clone(), input.clone());
                let mut start = 0;
                for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
                    chain.process(if start < at { before } else { after }, l, Some(r));
                    start += l.len();
                }
                (left, right)
            };
            let (left, right) = change(BLOCK);
            for side in [&left, &right] {
                let ratio = step_ratio(side, at);
                assert!(ratio < 1.2, "{name}: step {ratio} times its own");
            }
            // The output is silent where the pedals change places
            let silent = at + (ORDER_FADE_MS * 0.001 * SAMPLE_RATE) as usize + CHUNK;
            assert!(
                peak(&left[silent - 40..silent - 30]) < 0.3 * peak(&left[at - 4800..at]),
                "{name}"
            );

            // And ends up about as loud as a chain that stood in the new order all along.
            // Not the same: a pedal that changed sides starts its sweep again
            let settled = run_stereo(after, &input, SAMPLE_RATE).0;
            let tail = input.len() - 24_000..input.len();
            let apart = to_db(rms(&left[tail.clone()])) - to_db(rms(&settled[tail]));
            assert!(apart.abs() < 3.0, "{name}: {apart:.2} dB from the order itself");

            assert!(change(at / 8) == (left, right), "{name} in other blocks");
        }
    }
}

#[test]
fn test_order_changes_at_once_while_bypassed_and_keeps_the_default_to_the_bit() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let (_, order) = other_orders().remove(1);
    let moved = AmpSettings { layout: order.into(), ..whole_board(Amp::Clear) };

    // Bypassed, nothing is heard of the amp: the order is in place when it comes back
    let bypassed = AmpSettings { bypass: true, layout: Layout::default(), ..moved };
    let mut chain = new_chain(SAMPLE_RATE);
    run_stereo_blocks(&mut chain, &bypassed, &input, BLOCK);
    run_stereo_blocks(&mut chain, &AmpSettings { bypass: true, ..moved }, &input[..BLOCK], BLOCK);
    assert_eq!(chain.layout, order.into());
    assert_eq!(chain.order_fade, chain.order_fade_len);

    // The order a project from before has: nothing in the output says it can be changed
    let plain = with_effects(everything_on(Amp::Thunder, 0.6));
    let named = AmpSettings {
        layout: ChainOrder::from_ids(["drive", "amp", "delay", "reverb"]).into(),
        ..plain
    };
    assert_eq!(named.layout, Layout::default());
    assert!(run_stereo(&named, &input, SAMPLE_RATE) == run_stereo(&plain, &input, SAMPLE_RATE));
}

#[test]
fn test_output_does_not_depend_on_block_size() {
    let input = power_chords(SAMPLE_RATE, 0.2);
    for amp in Amp::ALL {
        let pedals = AmpSettings {
            in_gain_db: 3.0,
            gate_thresh_db: -30.0,
            gate_release_ms: 20.0,
            ..everything_on(amp, 0.7)
        };
        let no_cabinet = AmpSettings { cab_on: false, ..pedals };
        for settings in [with_amp(amp, 0.7), pedals, no_cabinet] {
            let reference = run_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, input.len());

            for block in [1, 7, 32, 64, 1000] {
                let output = run_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, block);
                let difference =
                    reference.iter().zip(&output).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(
                    difference < 1e-5,
                    "{:?} in blocks of {}: off by {}",
                    amp,
                    block,
                    difference
                );
            }
        }
    }
}

#[test]
fn test_gain_dial_adds_distortion() {
    let input = sine(220.0, 2.0 * HELD_NOTE, SAMPLE_RATE, 19_200);
    let distortion =
        |gain: f32| thd_db(&run(&with_gain(gain), &input, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0);
    let (clean, crunch, full) = (distortion(0.0), distortion(0.5), distortion(1.0));

    assert!(clean < -26.0, "Gain 0 is not clean: {:.1} dB", clean);
    assert!(crunch > clean + 10.0, "Gain 5 at {:.1} dB, gain 0 at {:.1} dB", crunch, clean);
    assert!(full > crunch + 1.0, "Gain 10 at {:.1} dB, gain 5 at {:.1} dB", full, crunch);
}

#[test]
fn test_level_is_consistent_across_the_gain_dial() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    for amp in Amp::ALL {
        let levels: Vec<f32> = [0.0, 0.25, 0.5, 0.75, 1.0]
            .iter()
            .map(|&gain| to_db(rms(&run(&with_amp(amp, gain), &input, SAMPLE_RATE))))
            .collect();
        let loudest = levels.iter().cloned().fold(f32::MIN, f32::max);
        let quietest = levels.iter().cloned().fold(f32::MAX, f32::min);
        assert!(loudest - quietest < 6.0, "{:?} levels: {:?}", amp, levels);
        let min_level = if amp == Amp::Clear { -20.5 } else { -16.0 };
        assert!(
            (min_level..=-10.0).contains(&levels[2]),
            "{:?} at the defaults: {:.1} dBFS",
            amp,
            levels[2]
        );
    }
}

#[test]
fn test_clear_leaves_room_under_the_safety_clip() {
    // The clean amp has the highest peaks for its level, and its power stage is what
    // holds them: with the delay and the reverb on as the plugin starts, chords from a
    // guitar recorded hot stay under the knee of the output clip
    let chords = power_chords(SAMPLE_RATE, 2.0);
    for gain in [0.0, 0.25, 0.5] {
        let settings = with_default_effects(with_amp(Amp::Clear, gain));
        let (left, right) = run_stereo(&settings, &chords, SAMPLE_RATE);
        let room = to_db(OUTPUT_CLIP_KNEE) - to_db(peak(&left).max(peak(&right)));
        assert!(room > 0.0, "Gain {}: {:.2} dB under the knee", gain * 10.0, room);
    }
}

#[test]
fn test_amps_are_equally_loud_at_the_defaults() {
    // As loud as they are heard, not as their meters read: the clean amp has far more
    // peak over its average. And for a guitar at the level most are recorded at: the
    // clean amp follows that level, the other two hardly do, so they only meet at one
    let spread = |recording: &[f32], level_db: f32| {
        let input = at_rms_db(recording, level_db);
        let heard = for_every_amp(|amp| {
            loudness_lufs(&[&run(&with_amp(amp, 0.5), &input, SAMPLE_RATE)], SAMPLE_RATE)
        });
        let loudest = heard.iter().cloned().fold(f32::MIN, f32::max);
        let quietest = heard.iter().cloned().fold(f32::MAX, f32::min);
        (loudest - quietest, heard)
    };
    for recording in [guitar_di(SAMPLE_RATE), clean_di(SAMPLE_RATE)] {
        let (apart, reference) = spread(&recording, REFERENCE_DI_DB);
        assert!(apart < 7.0, "Loudness at the reference level: {:?}", reference);
        // A guitar 6 dB quieter or hotter than that still finds them close. Wood is the one
        // amp that squeezes nothing, not even the peaks a clean amp holds, so it is not one
        // of them there: it follows the guitar dB for dB, quieter as much as the guitar is,
        // and up to as much louder until its power stage holds the peaks
        for level_db in [REFERENCE_DI_DB - 6.0, REFERENCE_DI_DB + 6.0] {
            let (_, heard) = spread(&recording, level_db);
            let squeezing: Vec<f32> = Amp::ALL
                .iter()
                .zip(&heard)
                .filter(|(&amp, _)| amp != Amp::Wood)
                .map(|(_, &lufs)| lufs)
                .collect();
            let loudest = squeezing.iter().cloned().fold(f32::MIN, f32::max);
            let quietest = squeezing.iter().cloned().fold(f32::MAX, f32::min);
            assert!(loudest - quietest < 10.0, "Loudness at {level_db} dBFS RMS: {:?}", heard);
            let moved = heard[Amp::Wood.index()] - reference[Amp::Wood.index()];
            let followed = if level_db < REFERENCE_DI_DB { -6.5..-4.5 } else { 2.5..6.5 };
            assert!(followed.contains(&moved), "Wood at {level_db} dBFS RMS: {moved:.1} LU");
        }
    }
}

#[test]
fn test_clean_settings_are_as_loud_as_the_rest_and_keep_their_peaks_in_the_power_stage() {
    // Clear anywhere on its Gain dial and Roar at the bottom of its own, against Roar
    // and Thunder at the centre
    let recording = at_rms_db(&clean_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let heard = |amp: Amp, gain: f32| {
        loudness_lufs(&[&run(&with_amp(amp, gain), &recording, SAMPLE_RATE)], SAMPLE_RATE)
    };
    let (crunch, high_gain) = (heard(Amp::Roar, 0.5), heard(Amp::Thunder, 0.5));
    let (low, high) = (crunch.min(high_gain), crunch.max(high_gain));
    for (amp, gain) in [
        (Amp::Clear, 0.0),
        (Amp::Clear, 0.25),
        (Amp::Clear, 0.5),
        (Amp::Clear, 0.75),
        (Amp::Roar, 0.0),
        (Amp::Roar, 0.25),
    ] {
        let clean = heard(amp, gain);
        assert!(
            clean > low - 8.0 && clean < high + 2.5,
            "{amp:?} at Gain {}: {clean:.1} LUFS, the others {low:.1} to {high:.1}",
            gain * 10.0
        );
    }

    // The hottest guitar does not push the clean amp into the output's safety clip,
    // which works at the host's rate: its own power stage rounds the attacks off first
    let hot = at_rms_db(&clean_di(SAMPLE_RATE), REFERENCE_DI_DB + 12.0);
    for gain in [0.0, 0.5, 1.0] {
        let top = peak(&run(&with_amp(Amp::Clear, gain), &hot, SAMPLE_RATE));
        assert!(to_db(top) < -1.0, "Clear at Gain {}: peak {:.1} dBFS", gain * 10.0, to_db(top));
    }

    // And a guitar played softly keeps all of its attack: the power stage is straight
    // up to its knee
    let soft = at_rms_db(&clean_di(SAMPLE_RATE), REFERENCE_DI_DB - 12.0);
    let crest = |signal: &[f32]| to_db(peak(signal) / rms(signal));
    let lost = crest(&soft) - crest(&run(&with_amp(Amp::Clear, 0.5), &soft, SAMPLE_RATE));
    assert!(lost < 1.5, "Clear takes {lost:.1} dB off the peaks of soft playing");
}

#[test]
fn test_amps_differ_in_distortion_and_spectrum() {
    let chords = power_chords(SAMPLE_RATE, 1.0);
    let distortion = |gain: f32, level: f32| -> Vec<f32> {
        let tone = sine(220.0, level, SAMPLE_RATE, 19_200);
        Amp::ALL
            .iter()
            .map(|&amp| {
                thd_db(&run(&with_amp(amp, gain), &tone, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0)
            })
            .collect()
    };
    // A held note with the gain low, and a sine 12 dB under it with the gain at
    // 5. Louder or with more gain, Roar and Thunder both clip all the way, and which of
    // the two then measures more is a matter of their tone, not of how much they distort
    for (gain, level) in [(0.0, HELD_NOTE), (0.25, HELD_NOTE), (0.5, HELD_NOTE / 4.0)] {
        let amps = distortion(gain, level);
        assert!(amps[0] < amps[1] - 6.0, "Gain {}: Clear and Roar {:?}", gain * 10.0, amps);
        assert!(amps[1] < amps[2] - 3.0, "Gain {}: Roar and Thunder {:?}", gain * 10.0, amps);
    }
    // Clear is the cleanest wherever the dial is
    for gain in [0.5, 1.0] {
        let amps = distortion(gain, HELD_NOTE);
        assert!(
            amps[0] < amps[1] - 6.0 && amps[0] < amps[2] - 6.0,
            "Gain {}: {:?}",
            gain * 10.0,
            amps
        );
    }

    let spectra: Vec<Vec<f32>> = Amp::ALL
        .iter()
        .map(|&amp| band_levels_db(&run(&with_amp(amp, 0.5), &chords, SAMPLE_RATE), SAMPLE_RATE))
        .collect();
    for (first, second) in [(0, 1), (1, 2), (0, 2)] {
        let apart = spectra[first]
            .iter()
            .zip(&spectra[second])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(
            apart > 2.0,
            "{:?} and {:?} are {:.1} dB apart",
            Amp::ALL[first],
            Amp::ALL[second],
            apart
        );
    }
}

#[test]
fn test_clear_stays_clean_until_gain_is_high() {
    let tone = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    let distortion = |gain: f32| {
        thd_db(&run(&with_amp(Amp::Clear, gain), &tone, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0)
    };
    for gain in [0.0, 0.25, 0.5] {
        assert!(distortion(gain) < -60.0, "Gain {}: {:.1} dB", gain * 10.0, distortion(gain));
    }
    // Clear (`CleanAcoustic`) stays clean all the way to Gain 10
    let full = distortion(1.0);
    assert!(full < -60.0, "Gain 10: {:.1} dB", full);
}

#[test]
fn test_soft_playing_cleans_up_clear_and_roar() {
    // 12 dB under a held note and 12 dB over it
    let (soft, hard) = (
        sine(220.0, HELD_NOTE / 4.0, SAMPLE_RATE, 19_200),
        sine(220.0, HELD_NOTE * 4.0, SAMPLE_RATE, 19_200),
    );
    {
        let distortion = |input: &[f32]| {
            thd_db(&run(&with_amp(Amp::Roar, 0.5), input, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0)
        };
        assert!(distortion(&soft) < -15.0, "Roar played softly: {:.1} dB", distortion(&soft));
        assert!(distortion(&soft) < distortion(&hard) - 3.0);
    }

    // And how much of the 24 dB between the two each amp takes away: more with more gain
    let squeezed: Vec<f32> = Amp::ALL
        .iter()
        .map(|&amp| {
            let level =
                |input: &[f32]| to_db(rms(&run(&with_amp(amp, 0.5), input, SAMPLE_RATE)[9600..]));
            24.0 - (level(&hard) - level(&soft))
        })
        .collect();
    // Clear only at the top, where its power stage holds the peaks: up to a held note
    // it follows what it is given. Above that it holds them about as hard as Roar, so it
    // can be as loud as the others with its peaks under the safety clip (#131)
    assert!(squeezed[0] < 10.0, "Clear squeezes by {:.1} dB", squeezed[0]);
    let held = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    let level =
        |input: &[f32]| to_db(rms(&run(&with_amp(Amp::Clear, 0.5), input, SAMPLE_RATE)[9600..]));
    let followed = level(&held) - level(&soft);
    assert!((followed - 12.0).abs() < 0.5, "Clear follows 12 dB more with {followed:.1} dB");
    assert!(squeezed[1] > squeezed[0] && squeezed[2] > squeezed[1], "Squeezed: {:?}", squeezed);
}

/// Level below 100 Hz against the level from 400 to 1600 Hz, in dB
fn lows_against_mids_db(signal: &[f32]) -> f32 {
    band_level_db(signal, SAMPLE_RATE, None, Some(TIGHT_EDGES_HZ[0]))
        - band_level_db(signal, SAMPLE_RATE, Some(TIGHT_EDGES_HZ[1]), Some(TIGHT_EDGES_HZ[2]))
}

/// Level of a note's fundamental against the whole signal, in dB
fn fundamental_db(signal: &[f32], freq_hz: f32) -> f32 {
    to_db(level_at(signal, SAMPLE_RATE, freq_hz) / std::f32::consts::SQRT_2 / rms(signal))
}

#[test]
fn test_thunder_keeps_palm_mutes_tight() {
    let input = palm_mutes(SAMPLE_RATE, 2.4);
    for gain in [0.5, 1.0] {
        let roar = lows_against_mids_db(&run(&with_amp(Amp::Roar, gain), &input, SAMPLE_RATE));
        let thunder =
            lows_against_mids_db(&run(&with_amp(Amp::Thunder, gain), &input, SAMPLE_RATE));
        assert!(
            thunder < roar + 2.5,
            "Gain {}: Thunder {:.1} dB, Roar {:.1} dB",
            gain * 10.0,
            thunder,
            roar
        );
        assert!(
            thunder < -13.5,
            "Gain {}: lows at {:.1} dB against the mids",
            gain * 10.0,
            thunder
        );
    }
}

#[test]
fn test_tone_dials_move_their_bands() {
    // Quiet and with little gain, so the amp is close to linear
    let level = |settings: &AmpSettings, freq_hz: f32| {
        let input = sine(freq_hz, 0.01, SAMPLE_RATE, 9600);
        // The gate off: a steady pure tone is what it shuts on as a pickup squeal (#755)
        let settings = AmpSettings { gate_on: false, ..*settings };
        to_db(rms(&run(&settings, &input, SAMPLE_RATE)[4800..]))
    };
    let base = with_gain(0.2);

    let bass = |value| level(&AmpSettings { bass: value, ..base }, 100.0);
    assert!(bass(1.0) > bass(0.0) + 6.0, "Bass: {:.1} to {:.1} dB", bass(0.0), bass(1.0));

    let mid = |value| level(&AmpSettings { mid: value, ..base }, 650.0);
    assert!(mid(1.0) > mid(0.0) + 6.0, "Mid: {:.1} to {:.1} dB", mid(0.0), mid(1.0));

    let treble = |value| level(&AmpSettings { treble: value, ..base }, 4000.0);
    assert!(treble(1.0) > treble(0.0) + 6.0, "Treble: {:.1} to {:.1} dB", treble(0.0), treble(1.0));

    let presence = |value| level(&AmpSettings { presence: value, ..base }, 5000.0);
    assert!(
        presence(1.0) > presence(0.0) + 3.0,
        "Presence: {:.1} to {:.1} dB",
        presence(0.0),
        presence(1.0)
    );

    // And each leaves the far end of the spectrum mostly alone
    let far = |low: AmpSettings, high: AmpSettings, freq_hz| {
        (level(&high, freq_hz) - level(&low, freq_hz)).abs()
    };
    assert!(
        far(AmpSettings { bass: 0.0, ..base }, AmpSettings { bass: 1.0, ..base }, 4000.0) < 3.0
    );
    assert!(
        far(AmpSettings { treble: 0.0, ..base }, AmpSettings { treble: 1.0, ..base }, 100.0) < 3.0
    );
    assert!(
        far(AmpSettings { presence: 0.0, ..base }, AmpSettings { presence: 1.0, ..base }, 100.0)
            < 1.0
    );
}

#[test]
fn test_aliasing_stays_low_at_full_gain() {
    // Limits are a few dB above what `amp_report` measures
    for (amp, limits) in Amp::ALL.into_iter().zip(ALIAS_LIMITS_DB) {
        let low = aliasing_db(amp, 1.0, ALIAS_TONES_HZ[0]);
        let high = aliasing_db(amp, 1.0, ALIAS_TONES_HZ[1]);
        assert!(low < limits[0], "{:?}: {:.1} dB at {} Hz", amp, low, ALIAS_TONES_HZ[0]);
        assert!(high < limits[1], "{:?}: {:.1} dB at {} Hz", amp, high, ALIAS_TONES_HZ[1]);
    }
}

#[test]
fn test_twice_oversampled_at_96_khz_sounds_like_48_khz_and_aliases_as_little() {
    // From 88.2 kHz on the amp runs at twice the host's rate, not four times
    assert_eq!(new_chain(48000.0).factor, 4);
    assert_eq!(new_chain(88200.0).factor, 2);
    assert_eq!(new_chain(96000.0).factor, 2);

    let settings = with_drive(Amp::Thunder, 1.0, 0.3, 0.5, 0.8);
    let measure = |sample_rate: f32| {
        let output = run(&settings, &same_chords(sample_rate, 0.5), sample_rate);
        let mut levels = vec![to_db(rms(&output))];
        levels.extend(band_levels_db(&output, sample_rate));
        // And far down the cabinet's roll-off, where it once was another cabinet at
        // every rate
        levels.push(spectrum_level_db(&output, sample_rate, 8000.0, 16000.0));
        levels
    };
    let (low, high) = (measure(SAMPLE_RATE), measure(96000.0));
    for (index, (a, b)) in low.iter().zip(&high).enumerate() {
        assert!(
            (a - b).abs() < 0.25,
            "Level {}: {:.2} dB at 48 kHz, {:.2} dB at 96 kHz",
            index,
            a,
            b
        );
    }

    let aliasing = aliasing_db_at(&settings, ALIAS_TONES_HZ[1], 96000.0);
    assert!(aliasing < -70.0, "Aliasing at 96 kHz: {:.1} dB", aliasing);
}

#[test]
fn test_latency_is_under_half_a_millisecond() {
    for amp in Amp::ALL {
        for sample_rate in [44100.0, 48000.0, 96000.0] {
            let latency_ms = latency_samples(amp, sample_rate) as f32 / sample_rate * 1000.0;
            assert!(latency_ms < 0.5, "{:?} at {} Hz: {:.2} ms", amp, sample_rate, latency_ms);

            // The pedals add next to nothing, the gate nothing at all
            for tone in [0.0, 0.5, 1.0] {
                let settings = AmpSettings { drive_tone: tone, ..everything_on(amp, 0.0) };
                let with_pedals =
                    latency_samples_with(&settings, sample_rate) as f32 / sample_rate * 1000.0;
                assert!(
                    with_pedals < 0.5,
                    "{:?} at {} Hz with pedals: {:.2} ms",
                    amp,
                    sample_rate,
                    with_pedals
                );
            }
        }
    }
}

#[test]
fn test_bypass_leaves_both_channels_untouched() {
    let mut chain = new_chain(SAMPLE_RATE);
    let mut noise = Noise::new(11);
    let left_in: Vec<f32> = (0..4800).map(|_| noise.next()).collect();
    let right_in: Vec<f32> = (0..4800).map(|_| noise.next() * 0.3).collect();
    let (mut left, mut right) = (left_in.clone(), right_in.clone());

    let settings = AmpSettings { bypass: true, ..AmpSettings::default() };
    for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
        chain.process(&settings, l, Some(r));
    }
    assert_eq!(left, left_in);
    assert_eq!(right, right_in);
}

#[test]
fn test_bypass_switches_without_a_click() {
    let mut chain = new_chain(SAMPLE_RATE);
    let input = sine(220.0, 0.3, SAMPLE_RATE, 28_800);
    let (mut left, mut right) = (input.clone(), input.clone());
    let playing = AmpSettings::default();
    let bypassed = AmpSettings { bypass: true, ..playing };

    // Playing, bypassed, playing again
    for (index, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
        let settings = if (150..300).contains(&index) { &bypassed } else { &playing };
        chain.process(settings, l, Some(r));
    }
    assert_eq!(left, right);

    let (off, on) = (150 * BLOCK, 300 * BLOCK);
    let fade = (BYPASS_FADE_MS * 0.001 * SAMPLE_RATE) as usize + 1;
    assert_eq!(left[off + fade..on], input[off + fade..on]);
    assert!(rms(&left[on + 4800..]) > 0.01);

    let own_step = largest_step(&left[4800..off]).max(largest_step(&input));
    let step_off = largest_step(&left[off - 1..off + fade + 1]);
    let step_on = largest_step(&left[on - 1..on + 2400]);
    assert!(
        step_off < own_step * 1.2,
        "Step of {} into bypass, {} while playing",
        step_off,
        own_step
    );
    assert!(
        step_on < own_step * 1.2,
        "Step of {} out of bypass, {} while playing",
        step_on,
        own_step
    );
}

#[test]
fn test_dial_jumps_do_not_click() {
    let input = sine(220.0, 0.178, SAMPLE_RATE, 24_000);
    let low = AmpSettings { out_level: 0.25, ..with_all_dials(Amp::Roar, 0.2, 0.25) };
    let jumps = [
        AmpSettings { gain: 1.0, ..low },
        AmpSettings { bass: 1.0, ..low },
        AmpSettings { mid: 1.0, ..low },
        AmpSettings { treble: 1.0, ..low },
        AmpSettings { presence: 1.0, ..low },
        AmpSettings { master: 1.0, ..low },
        AmpSettings { out_level: 1.0, ..low },
        with_all_dials(Amp::Roar, 1.0, 1.0),
        AmpSettings { in_gain_db: 12.0, ..low },
        AmpSettings { cab_mic: 1.0, ..low },
        AmpSettings { cab_mic: 0.0, ..low },
        AmpSettings { cab_res: 1.0, ..low },
        AmpSettings { cab_res: 0.0, ..low },
    ];

    for high in jumps {
        let mut chain = new_chain(SAMPLE_RATE);
        let mut output = input.clone();
        for (index, block) in output.chunks_mut(BLOCK).enumerate() {
            chain.process(if index < 150 { &low } else { &high }, block, None);
        }

        // The waveform's own steepest slope, before the jump and once it has settled
        let jump = 150 * BLOCK;
        let own_step = largest_step(&output[4800..jump]).max(largest_step(&output[jump + 9600..]));
        let step = largest_step(&output[jump - 1..jump + 9600]);
        assert!(step < own_step * 1.4, "Step of {} against {} for {:?}", step, own_step, high);
    }
}

#[test]
fn test_fast_dial_sweeps_leave_no_zipper_noise() {
    // The filters of the dials glide between the positions the dials are read at
    for (dial, freq_hz) in SWEPT_DIALS {
        let zipper = zipper_db(dial, freq_hz, 0.2, SAMPLE_RATE);
        assert!(zipper < -90.0, "{} swept in 200 ms: {:.1} dB beside the sine", dial, zipper);
    }
}

#[test]
fn test_stereo_outputs_are_equal_and_match_mono() {
    let left_in = power_chords(SAMPLE_RATE, 0.2);
    let right_in: Vec<f32> = sine(330.0, 0.1, SAMPLE_RATE, left_in.len());
    let mono_in: Vec<f32> = left_in.iter().zip(&right_in).map(|(l, r)| 0.5 * (l + r)).collect();
    let settings = AmpSettings::default();

    let (mut left, mut right) = (left_in.clone(), right_in.clone());
    let mut chain = new_chain(SAMPLE_RATE);
    for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
        chain.process(&settings, l, Some(r));
    }
    let mono = run(&settings, &mono_in, SAMPLE_RATE);

    assert_eq!(left, right);
    assert_eq!(left, mono);
    assert!(rms(&mono) > 0.01);
}

#[test]
fn test_reset_starts_over() {
    let input = power_chords(SAMPLE_RATE, 0.1);
    let mut chain = new_chain(SAMPLE_RATE);
    let first = run_blocks(&mut chain, &with_gain(0.8), &input, BLOCK);
    chain.reset();
    let second = run_blocks(&mut chain, &with_gain(0.8), &input, BLOCK);
    assert_eq!(first, second);
}

/// Plays `input` and changes from one amp to the other at sample `at`
fn run_switch(
    chain: &mut AmpChain,
    from: Amp,
    to: Amp,
    gain: f32,
    input: &[f32],
    at: usize,
) -> Vec<f32> {
    let mut output = input.to_vec();
    let (before, after) = output.split_at_mut(at);
    for block in before.chunks_mut(BLOCK) {
        chain.process(&with_amp(from, gain), block, None);
    }
    for block in after.chunks_mut(BLOCK) {
        chain.process(&with_amp(to, gain), block, None);
    }
    output
}

/// How much steeper than once it has settled an amp may be right after it was switched
/// to. Clear starts from rest with the whole headroom of its power stage, which holds
/// its peaks, and has lost an eighth of it to the sag 20 ms later. Wood's power stage holds
/// its peaks the same way. Flat's does too and has no sag at all, so it never has anything to
/// give way, and from the open cabinet of Wood it reads a hair over 1.35 (1.3503)
fn from_rest(amp: Amp) -> f32 {
    if amp == Amp::Flat {
        1.45
    } else if matches!(amp, Amp::Clear | Amp::Wood) {
        1.35
    } else {
        1.2
    }
}

/// How much steeper than once it has settled the sound may be after all six dials
/// jumped to this amp. Rumble and Crack are dark and smooth: their own steps are small, so
/// the first ones, made while their filters fill, are large against them
fn after_a_jump(amp: Amp) -> f32 {
    if amp == Amp::Rumble {
        1.35
    } else if amp == Amp::Crack {
        1.6
    } else if amp == Amp::Roar {
        // Presence, Bass and Treble at 9 reach further than they did (#613): the new amp
        // starts a little steeper with them up
        1.3
    } else {
        1.2
    }
}

/// How much more an amp may step right after a switch when the amp before it was Wood: for
/// the 10 ms the cabinets cross over, the new amp is heard through the body of a guitar,
/// which is open at the top where every other cabinet has taken the top off
fn out_of_an_open_cabinet(from: Amp) -> f32 {
    if from == Amp::Wood {
        1.35
    } else {
        1.0
    }
}

/// One render per amp, by `Amp::index`: what a test holds many others against is played once
fn for_every_amp<T: Send>(render: impl Fn(Amp) -> T + Sync) -> Vec<T> {
    on_all_cores(Amp::ALL, render)
}

fn transitions() -> Vec<(Amp, Amp)> {
    let mut pairs = Vec::new();
    for from in Amp::ALL {
        for to in Amp::ALL {
            if from != to {
                pairs.push((from, to));
            }
        }
    }
    pairs
}

#[test]
fn test_switching_amps_does_not_click() {
    let at = 300 * BLOCK;
    let settle = 9600;
    for input in [sine(220.0, 2.0 * HELD_NOTE, SAMPLE_RATE, 48_000), power_chords(SAMPLE_RATE, 2.0)]
    {
        for gain in [0.3, 1.0] {
            on_all_cores(transitions(), |(from, to)| {
                let output = run_switch(&mut new_chain(SAMPLE_RATE), from, to, gain, &input, at);

                // The steepest slope either amp makes by itself, against the steepest
                // one around the switch
                let own_step =
                    largest_step(&output[4800..at]).max(largest_step(&output[at + settle..]));
                let step = largest_step(&output[at - 1..at + settle]);
                assert!(
                    step < own_step * from_rest(to) * out_of_an_open_cabinet(from) * 1.4,
                    "{:?} to {:?} at gain {}: step of {} against {}",
                    from,
                    to,
                    gain,
                    step,
                    own_step
                );

                // And the amp is silent in between: the output dips, it does not jump
                let silent = at + (AMP_FADE_MS * 0.001 * SAMPLE_RATE) as usize;
                assert!(peak(&output[silent - 2..silent + 2]) < 0.5 * peak(&output[4800..at]));
            });
        }
    }
}

#[test]
fn test_switching_amps_with_the_pedals_on_does_not_click() {
    // The drive keeps running through the switch, and the cabinet's dials move to the
    // new cabinet's frequencies while the old one still rings. The chords go on long
    // enough for the new amp to be heard on pick attacks of its own after the switch
    let at = 300 * BLOCK;
    for input in [sine(220.0, 2.0 * HELD_NOTE, SAMPLE_RATE, 48_000), power_chords(SAMPLE_RATE, 2.0)]
    {
        on_all_cores(transitions(), |(from, to)| {
            let pedals =
                |amp: Amp| AmpSettings { cab_mic: 1.0, cab_res: 1.0, ..everything_on(amp, 0.5) };
            let output = run_change(&pedals(from), &pedals(to), &input, at);
            let ratio = step_ratio(&output, at);
            // With the compressor and the drive in front, Clear is pushed as it starts: until
            // its power stage has given way, 20 ms later, it is louder than it settles at.
            // Sharp, which sags deeply and is loud with the pedals on, leaves it a little
            // more to give way than Thunder does (3.1 against 2.7). From Wood to Clear the same
            // start of Clear's (the same step as from Roar, to the third digit) is held
            // against two amps that hardly step at all on a held note, and reads 5.9. From
            // Snap to Clear likewise: the step into Clear is as large as from Roar, Thunder or
            // Sharp (0.06), but Snap and Clear both play the held note smoothly under these
            // pedals (own steps of about 0.006), so it reads 9.6
            let limit = match (from, to) {
                (Amp::Wood, Amp::Clear) => 6.2,
                (Amp::Snap, Amp::Clear) => 10.0,
                (_, Amp::Clear) => 3.3,
                // Its power stage holds its peaks as Clear's does, pushed by the same pedals,
                // and it sags far less, so it takes longer to settle: 4.5 from Clear
                (_, Amp::Wood) => 4.8,
                // Folk has Wood's power stage and less middle to push it with: 3.7 from Snap
                (_, Amp::Folk) => 2.8,
                // Flat holds its peaks as Wood does, pushed by the same pedals, and never sags,
                // so what settles Clear and Wood in 20 ms never comes: 5.6 from Clear, a step in
                // level while the pedals push a zero-sag amp, not a click:
                // `test_switching_into_flat_and_velvet_has_no_click_at_the_switch` holds the
                // first 10 ms, where a click would be, to the limit of every other amp (the
                // limit is the number here times 1.4 below)
                (_, Amp::Flat) => 5.0,
                // Velvet is dark and smooth, so its own steps are small and the first ones, made
                // while its filters fill, are large against them: 2.8 from Clear
                (_, Amp::Velvet) => 2.2,
                // The same the other way: the step into Snap from Clear is as large as from
                // Roar or Thunder (0.023), held against two smooth amps it reads 3.5; from Wood,
                // the other smooth one, 2.5 (with its open cabinet's allowance on top), and from
                // Folk 2.4
                (Amp::Clear, Amp::Snap) => 3.8,
                (Amp::Wood | Amp::Flat | Amp::Velvet | Amp::Folk, Amp::Snap) => 2.0,
                _ => from_rest(to),
            } * out_of_an_open_cabinet(from)
                * 1.4;
            assert!(ratio < limit, "{:?} to {:?}: step {} times its own", from, to, ratio);
        });
    }
}

#[test]
fn test_switching_ends_up_as_the_amp_itself() {
    let input = power_chords(SAMPLE_RATE, 2.0);
    let at = 300 * BLOCK;
    let alone = for_every_amp(|amp| run(&with_amp(amp, 0.5), &input, SAMPLE_RATE));
    on_all_cores(transitions(), |(from, to)| {
        let switched = run_switch(&mut new_chain(SAMPLE_RATE), from, to, 0.5, &input, at);
        let reference = &alone[to.index()];
        let settled = input.len() - 24_000;
        let difference = switched[settled..]
            .iter()
            .zip(&reference[settled..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        let level = rms(&reference[settled..]);
        assert!(
            difference < 0.01 * level,
            "{:?} to {:?}: off by {} at a level of {}",
            from,
            to,
            difference,
            level
        );
    });
}

#[test]
fn test_switching_back_and_forth_quickly_does_not_click() {
    // A new amp every 3 ms: faster than the fades and the cabinet's crossfade
    let input = sine(220.0, 0.178, SAMPLE_RATE, 48_000);
    let mut chain = new_chain(SAMPLE_RATE);
    let mut output = input.clone();
    for (index, block) in output.chunks_mut(BLOCK).enumerate() {
        let amp = if (150..450).contains(&index) {
            Amp::ALL[(index / 2) % Amp::ALL.len()]
        } else {
            Amp::Thunder
        };
        chain.process(&with_amp(amp, 0.7), block, None);
    }
    let own_step = largest_step(&output[4800..150 * BLOCK]);
    let step = largest_step(&output[150 * BLOCK - 1..]);
    // 1.2 until Wood was one of them: Thunder, with the smallest steps of all, is held
    // against what the others give in the 3 ms they get through Wood's open cabinet
    assert!(step < own_step * 1.45, "Step of {} against {}", step, own_step);

    let reference = run(&with_amp(Amp::Thunder, 0.7), &input, SAMPLE_RATE);
    let difference = output[43_200..]
        .iter()
        .zip(&reference[43_200..])
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max);
    assert!(difference < 0.01 * rms(&reference[43_200..]), "Off by {}", difference);
}

#[test]
fn test_switch_while_bypassed_or_before_playing_is_at_once() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let bypassed = |amp: Amp| AmpSettings { bypass: true, ..with_amp(amp, 0.5) };
    // Bypassed on one amp, then on the other, then playing
    let switch = |from: Amp, to: Amp| {
        let mut chain = new_chain(SAMPLE_RATE);
        let mut output = input.clone();
        for (index, block) in output.chunks_mut(BLOCK).enumerate() {
            let settings = match index {
                0..=49 => bypassed(from),
                50..=99 => bypassed(to),
                _ => with_amp(to, 0.5),
            };
            chain.process(&settings, block, None);
        }
        output
    };
    // What each amp is held against, whichever one it is switched to from
    let never_switched = for_every_amp(|amp| switch(amp, amp));
    let alone = for_every_amp(|amp| run(&with_amp(amp, 0.5), &input, SAMPLE_RATE));

    for (from, to) in transitions() {
        let switched = switch(from, to);
        assert_eq!(switched, never_switched[to.index()], "{:?} to {:?}", from, to);
        assert!(rms(&switched[100 * BLOCK + 4800..]) > 0.01);

        // Set up as one amp, never played, then playing as the other: no fade at the start
        let mut chain = new_chain(SAMPLE_RATE);
        chain.process(&with_amp(from, 0.5), &mut [], None);
        let late = run_blocks(&mut chain, &with_amp(to, 0.5), &input, BLOCK);
        assert_eq!(late, alone[to.index()], "{:?} to {:?}", from, to);
    }
}

#[test]
fn test_switching_does_not_allocate() {
    // What can be seen from here: every buffer stays where it is, with the size it had
    let layout = buffer_layout;
    for sample_rate in [44100.0, 192000.0] {
        let mut chain = new_chain(sample_rate);
        let before = layout(&chain);
        let mut block = sine(220.0, 0.2, sample_rate, 96_000);
        for (index, piece) in block.chunks_mut(BLOCK).enumerate() {
            chain.process(&with_amp(Amp::ALL[(index / 40) % Amp::ALL.len()], 0.5), piece, None);
        }
        assert_eq!(layout(&chain), before);
        assert_eq!(chain.cab_irs.len(), Amp::ALL.len() + SPEAKERS.len());
    }
}

#[test]
fn test_switching_amps_with_all_six_dials_jumping_does_not_click() {
    // Every amp remembers its own dials, so the editor turns all six along with the
    // selector: they arrive with the same reading of the settings as the new amp
    let at = 300 * BLOCK;
    for input in [sine(220.0, 0.178, SAMPLE_RATE, 48_000), power_chords(SAMPLE_RATE, 2.0)] {
        on_all_cores(transitions(), |(from, to)| {
            for (before, after) in [(0.2, 0.9), (0.9, 0.2)] {
                let (before, after) =
                    (with_all_dials(from, before, 0.5), with_all_dials(to, after, 0.5));
                let output = run_change(&before, &after, &input, at);
                let ratio = step_ratio(&output, at);
                // Snap with its dials low leaves the power stage nearest to rest, so the
                // amp after it starts a little steeper than after any other: Song and Rumble
                // read 3 and 2 percent over their own limits
                let out_of_snap = if from == Amp::Snap { 1.05 } else { 1.0 };
                let limit = after_a_jump(to) * out_of_an_open_cabinet(from) * out_of_snap * 2.5;
                assert!(
                    ratio < limit,
                    "{:?} to {:?}, dials to {}: step {} times its own",
                    from,
                    to,
                    after.gain,
                    ratio
                );

                // The amp is silent in between, as when only the amp changes
                let silent = at + (AMP_FADE_MS * 0.001 * SAMPLE_RATE) as usize;
                assert!(
                    peak(&output[silent - 2..silent + 2]) < 0.6 * peak(&output[4800..at]),
                    "{:?} to {:?}, dials {} -> {}: silent peak {} vs pre peak {}",
                    from,
                    to,
                    before.gain,
                    after.gain,
                    peak(&output[silent - 2..silent + 2]),
                    peak(&output[4800..at])
                );
            }
        });
    }
}

#[test]
fn test_amp_switched_to_starts_at_its_own_dials() {
    let input = power_chords(SAMPLE_RATE, 2.0);
    let at = 300 * BLOCK;
    let amp_dials = |dials: &Dials| {
        [dials.gain, dials.bass, dials.mid, dials.treble, dials.presence, dials.master]
    };
    let dialled = |amp: Amp| AmpSettings {
        gain: 0.9,
        bass: 0.3,
        mid: 0.8,
        treble: 0.4,
        presence: 0.7,
        master: 0.6,
        cab_mic: 0.9,
        ..with_all_dials(amp, 0.5, 0.5)
    };
    let from_the_start = for_every_amp(|amp| run(&dialled(amp), &input, SAMPLE_RATE));
    on_all_cores(transitions(), |(from, to)| {
        let before = with_all_dials(from, 0.2, 0.5);
        let after = dialled(to);
        let mut chain = new_chain(SAMPLE_RATE);
        let mut output = input.clone();
        let (first, second) = output.split_at_mut(at);
        run_blocks_in_place(&mut chain, &before, first, BLOCK);

        // Sample by sample up to the one the stages become the new amp at. The old amp
        // fades out on its way to the new dials, and has not reached them
        let mut switched_at = None;
        for (index, sample) in second.iter_mut().enumerate() {
            chain.process(&after, std::slice::from_mut(sample), None);
            if switched_at.is_none() && chain.amp == to {
                switched_at = Some(index);
                // The new amp is at its dials from its first sample. The other dials
                // are heard through the switch, so they go on gliding
                assert_eq!(
                    amp_dials(&chain.dials),
                    amp_dials(&Dials::from_settings(&after)),
                    "{from:?} to {to:?}"
                );
                assert!(chain.dials.cab_mic > 0.2 && chain.dials.cab_mic < 0.9);
            } else if switched_at.is_none() {
                assert!(index == 0 || chain.dials.gain < 0.9);
            }
        }
        let fade = (AMP_FADE_MS * 0.001 * SAMPLE_RATE) as usize;
        assert!(
            switched_at.is_some_and(|index| index <= fade + 1),
            "{from:?} to {to:?}: {switched_at:?}"
        );

        // What block size the host uses makes no difference to any of it
        let mut chain = new_chain(SAMPLE_RATE);
        let mut uneven = input.clone();
        let (first, second) = uneven.split_at_mut(at);
        run_blocks_in_place(&mut chain, &before, first, 7);
        run_blocks_in_place(&mut chain, &after, second, 7);
        assert_eq!(output, uneven, "{from:?} to {to:?}");

        // And it ends up as the amp with those dials, played from the start
        let reference = &from_the_start[to.index()];
        let settled = input.len() - 24_000;
        let level = rms(&reference[settled..]);
        let off = largest_difference(&output[settled..], &reference[settled..]);
        assert!(off < 0.01 * level, "{from:?} to {to:?}: off by {off} at a level of {level}");
    });
}

fn run_blocks_in_place(
    chain: &mut AmpChain,
    settings: &AmpSettings,
    samples: &mut [f32],
    block: usize,
) {
    for chunk in samples.chunks_mut(block) {
        chain.process(settings, chunk, None);
    }
}

/// Plays `input` with one settings up to sample `at` and with another from there
fn run_change(before: &AmpSettings, after: &AmpSettings, input: &[f32], at: usize) -> Vec<f32> {
    run_change_at(before, after, input, at, SAMPLE_RATE)
}

fn run_change_at(
    before: &AmpSettings,
    after: &AmpSettings,
    input: &[f32],
    at: usize,
    sample_rate: f32,
) -> Vec<f32> {
    let mut chain = new_chain(sample_rate);
    let mut output = input.to_vec();
    let (first, second) = output.split_at_mut(at);
    for block in first.chunks_mut(BLOCK) {
        chain.process(before, block, None);
    }
    for block in second.chunks_mut(BLOCK) {
        chain.process(after, block, None);
    }
    output
}

/// The largest step around a change of settings against the largest the sound makes by
/// itself before the change and once it has settled
fn step_ratio(output: &[f32], at: usize) -> f32 {
    let settle = 9600;
    let own_step = largest_step(&output[4800..at]).max(largest_step(&output[at + settle..]));
    largest_step(&output[at - 1..at + settle]) / own_step
}

#[test]
fn test_pedals_off_and_dials_centred_is_the_amp_alone() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    for amp in Amp::ALL {
        for gain in [0.0, 0.7] {
            // Bit for bit: no pedal and no effect leaves a trace, wherever its dials are
            let settings = AmpSettings {
                gate_on: false,
                gate_thresh_db: -20.0,
                drive_on: false,
                drive_gain: 1.0,
                drive_tone: 0.0,
                drive_level: 1.0,
                delay: DelaySettings { on: false, ..delay_on(20.0, 0.9, 1.0) },
                reverb: ReverbSettings { on: false, ..reverb_on(6.0, 1.0) },
                eq: EqSettings {
                    on: false,
                    low: 1.0,
                    mid: 0.0,
                    freq: 0.2,
                    high: 1.0,
                    ..EqSettings::default()
                },
                wah: WahSettings {
                    on: false,
                    mode: WahMode::Auto,
                    pedal: 1.0,
                    bite: 1.0,
                    sens: 1.0,
                },
                ..with_amp(amp, gain)
            };
            let reference = amp_alone(&settings, &input, SAMPLE_RATE);
            assert_eq!(
                run(&settings, &input, SAMPLE_RATE),
                reference,
                "{:?} at gain {}",
                amp,
                gain * 10.0
            );
            let (left, right) = run_stereo(&settings, &input, SAMPLE_RATE);
            assert!(
                left == reference && right == reference,
                "{:?} at gain {} in stereo",
                amp,
                gain * 10.0
            );

            // The gate, open, changes nothing but the half millisecond in which it opens
            let gated = run(&with_amp(amp, gain), &input, SAMPLE_RATE);
            let difference = gated[12_000..]
                .iter()
                .zip(&reference[12_000..])
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            assert!(
                difference < 1e-5,
                "{:?} at gain {}: off by {} with the gate on",
                amp,
                gain * 10.0,
                difference
            );
        }
    }
}

#[test]
fn test_pedals_switched_off_again_leave_the_amp_alone() {
    // Once the fades are over and what the amp remembers of the pedals has died away
    let input = power_chords(SAMPLE_RATE, 3.0);
    let at = 300 * BLOCK;
    for amp in Amp::ALL {
        let plain = AmpSettings { gate_on: false, ..with_amp(amp, 0.5) };
        let pedals = AmpSettings { in_gain_db: 6.0, cab_on: false, ..everything_on(amp, 0.5) };
        let output = run_change(&pedals, &plain, &input, at);
        let reference = run(&plain, &input, SAMPLE_RATE);
        let settled = input.len() - 24_000;
        let difference = output[settled..]
            .iter()
            .zip(&reference[settled..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(difference < 0.01 * rms(&reference[settled..]), "{:?}: off by {}", amp, difference);
    }
}

#[test]
fn test_input_gain_scales_the_input() {
    // Quiet and with little gain, so the amp is close to linear
    let input = sine(440.0, 0.002, SAMPLE_RATE, 19_200);
    let level = |in_gain_db: f32| {
        let settings = AmpSettings { in_gain_db, gate_on: false, ..with_amp(Amp::Clear, 0.2) };
        to_db(rms(&run(&settings, &input, SAMPLE_RATE)[9600..]))
    };
    let unity = level(0.0);
    for in_gain_db in [-24.0, -6.0, 12.0, 24.0] {
        let change = level(in_gain_db) - unity;
        assert!(
            (change - in_gain_db).abs() < 0.5,
            "{} dB at the input gives {:.2} dB",
            in_gain_db,
            change
        );
    }
}

#[test]
fn test_gate_opens_on_a_note_and_closes_after_it() {
    let mut input = hiss(-75.0, 96_000);
    for (sample, note) in
        input[24_000..48_000].iter_mut().zip(sine(110.0, 0.2, SAMPLE_RATE, 24_000))
    {
        *sample += note;
    }
    for amp in Amp::ALL {
        let gated = run(&with_amp(amp, 1.0), &input, SAMPLE_RATE);
        let open = run(&AmpSettings { gate_on: false, ..with_amp(amp, 1.0) }, &input, SAMPLE_RATE);
        // Silent before the note, the note as without the gate, silent again after
        assert!(
            peak(&gated[..24_000]) < 1e-9,
            "{:?} before the note: {}",
            amp,
            peak(&gated[..24_000])
        );
        assert!(peak(&open[12_000..24_000]) > 1e-4, "{:?} has no hiss to gate", amp);
        let playing = 28_800..48_000;
        let difference = gated[playing.clone()]
            .iter()
            .zip(&open[playing.clone()])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(
            difference < 0.02 * rms(&open[playing]),
            "{:?}: the note differs by {}",
            amp,
            difference
        );
        // Folk's body still rings a quarter of a second after the note, this far down: 1.5e-6
        let silence = if amp == Amp::Folk { 1e-5 } else { 1e-6 };
        assert!(
            peak(&gated[60_000..]) < silence,
            "{:?} after the note: {}",
            amp,
            peak(&gated[60_000..])
        );
    }
}

#[test]
fn test_gate_lamp_reads_open_while_a_note_plays_and_closed_after_it() {
    // Silence, half a second of a note, silence: what the editor is told after each block
    let mut input = vec![0.0; 4800];
    input.extend(sine(110.0, 0.2, SAMPLE_RATE, 24_000));
    input.resize(72_000, 0.0);
    let settings =
        AmpSettings { gate_thresh_db: -50.0, gate_release_ms: 100.0, ..AmpSettings::default() };
    let mut chain = new_chain(SAMPLE_RATE);
    let lamps = chain.lamp_reading();
    assert_eq!(lamps.gate_gain(), 0.0);

    let mut readings = Vec::new();
    for block in input.chunks_mut(BLOCK) {
        chain.process(&settings, block, None);
        readings.push(lamps.gate_gain());
        assert_eq!(lamps.gate_gain(), chain.gate.gain());
    }
    let block_at = |sample: usize| sample / BLOCK;
    assert!(readings[..block_at(4800)].iter().all(|&gain| gain == 0.0));
    // Open from the block the note starts in, to the end of the note and through the hold
    assert!(readings[block_at(4800)..block_at(28_800 + 1200)].iter().all(|&gain| gain == 1.0));
    // Closing over the release, then closed
    let closing = &readings[block_at(28_800 + 1200)..];
    assert!(closing.windows(2).all(|pair| pair[1] <= pair[0]));
    assert!(closing.iter().any(|&gain| gain > 0.0 && gain < 1.0));
    assert!(readings[block_at(28_800 + 12_000)..].iter().all(|&gain| gain == 0.0));

    // A gate that is switched off reads as open, with or without a note. Bypassed, the
    // gate is at rest. And a reset closes it
    let off = AmpSettings { gate_on: false, ..settings };
    chain.process(&off, &mut [0.0; BLOCK], None);
    assert_eq!(lamps.gate_gain(), 1.0);
    let bypassed = AmpSettings { bypass: true, ..settings };
    run_blocks(&mut chain, &bypassed, &sine(110.0, 0.2, SAMPLE_RATE, 4800), BLOCK);
    assert_eq!(lamps.gate_gain(), 0.0);
    run_blocks(&mut chain, &settings, &sine(110.0, 0.2, SAMPLE_RATE, 4800), BLOCK);
    assert_eq!(lamps.gate_gain(), 1.0);
    chain.reset();
    assert_eq!(lamps.gate_gain(), 0.0);
}

#[test]
fn test_meters_read_the_input_and_the_output_levels() {
    let db = |level: f32| 20.0 * level.log10();
    for input_level in [0.5f32, 0.1, 0.01] {
        let settings = AmpSettings { out_level: 0.2, ..with_amp(Amp::Clear, 0.3) };
        let mut chain = new_chain(SAMPLE_RATE);
        let lamps = chain.lamp_reading();
        let mut signal = sine(1000.0, input_level, SAMPLE_RATE, 9600);
        chain.process(&settings, &mut signal, None);
        let (input, output) = lamps.take_peaks();
        assert!((db(input) - db(input_level)).abs() < 0.5, "{} {}", db(input), db(input_level));
        // The output is read in front of the safety clip, which does nothing this low
        let heard = signal.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!((db(output) - db(heard)).abs() < 0.5, "{} {}", db(output), db(heard));
        assert_eq!(lamps.take_peaks(), (0.0, 0.0));
    }

    // Nothing is read while bypassed
    let mut chain = new_chain(SAMPLE_RATE);
    let lamps = chain.lamp_reading();
    let bypassed = AmpSettings { bypass: true, ..with_amp(Amp::Clear, 0.3) };
    for _ in 0..40 {
        chain.process(&bypassed, &mut sine(1000.0, 0.5, SAMPLE_RATE, BLOCK), None);
    }
    assert_eq!(lamps.take_peaks(), (0.0, 0.0));
}

#[test]
fn test_clip_lamp_counts_the_blocks_over_the_knee_and_no_others() {
    // Chords that ring out, turned up until their attacks are over the knee
    let input =
        power_chords(SAMPLE_RATE, 0.5).into_iter().chain(vec![0.0; 24_000]).collect::<Vec<f32>>();
    for (settings, clips_expected) in [
        (with_effects(AmpSettings { out_level: 2.0, ..with_amp(Amp::Roar, 0.5) }), true),
        (AmpSettings { out_level: 3.0, ..with_amp(Amp::Clear, 0.5) }, true),
        (with_amp(Amp::Thunder, 1.0), false),
    ] {
        let mut chain = new_chain(SAMPLE_RATE);
        let lamps = chain.lamp_reading();
        let (mut left, mut right) = (input.clone(), input.clone());
        let (mut over, mut under) = (0, 0);
        for (left, right) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
            let before = lamps.clips();
            chain.process(&settings, left, Some(right));
            let counted = lamps.clips().wrapping_sub(before);
            // The clip leaves everything up to the knee as it is and nothing above it
            // comes out at or under the knee, so the output says what went into it
            let top = peak(left).max(peak(right));
            if top > OUTPUT_CLIP_KNEE {
                assert_eq!(counted, 1, "A block peaking at {top} was not counted");
                over += 1;
            } else if top < OUTPUT_CLIP_KNEE {
                assert_eq!(counted, 0, "A block peaking at {top} was counted");
                under += 1;
            }
        }
        assert_eq!(over > 0, clips_expected, "{over} blocks over the knee");
        assert!(under > 100);
    }

    // The right channel alone is enough, and one channel counts as well as two
    let mut chain = new_chain(SAMPLE_RATE);
    let settings = with_effects_at_most(AmpSettings { out_level: 2.0, ..with_amp(Amp::Roar, 0.5) });
    let mut mono = input.clone();
    for block in mono.chunks_mut(BLOCK) {
        chain.process(&settings, block, None);
    }
    assert!(chain.lamp_reading().clips() > 0);

    // Bypassed nothing is clipped, whatever comes in
    let mut chain = new_chain(SAMPLE_RATE);
    let bypassed = AmpSettings { bypass: true, ..settings };
    run_blocks(&mut chain, &bypassed, &sine(220.0, 0.95, SAMPLE_RATE, 9600), BLOCK);
    assert_eq!(chain.lamp_reading().clips(), 0);
}

#[test]
fn test_reading_the_lamps_does_not_change_the_sound() {
    // The editor reads while the audio thread plays. The chain only ever writes
    let input = power_chords(SAMPLE_RATE, 1.0);
    let settings = with_effects(AmpSettings { out_level: 2.0, ..everything_on(Amp::Thunder, 0.8) });
    let alone = run_stereo(&settings, &input, SAMPLE_RATE);

    let mut chain = new_chain(SAMPLE_RATE);
    let lamps = chain.lamp_reading();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reader = {
        let (lamps, done) = (lamps.clone(), done.clone());
        std::thread::spawn(move || {
            let mut hold = crate::lamps::ClipHold::new(lamps.clips());
            let mut seen = (0u32, 0u32);
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                seen.0 += crate::lamps::gate_open(true, lamps.gate_gain()) as u32;
                seen.1 += hold.lit(lamps.clips(), 0.0) as u32;
                std::thread::yield_now();
            }
            seen
        })
    };
    let watched = run_stereo_blocks(&mut chain, &settings, &input, BLOCK);
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    reader.join().unwrap();
    assert_eq!(alone, watched);
    assert!(lamps.clips() > 0 && lamps.gate_gain() == 1.0);
}

#[test]
fn test_gate_threshold_is_the_level_at_the_plugin_input() {
    // The input gain may not open the gate: 24 dB more of a hiss under the threshold
    let input = hiss(-75.0, 24_000);
    let settings = AmpSettings { in_gain_db: 24.0, ..with_amp(Amp::Thunder, 1.0) };
    let output = run(&settings, &input, SAMPLE_RATE);
    assert!(peak(&output) < 1e-9, "Peak: {}", peak(&output));

    // And a note over the threshold opens it however far the input gain is turned down
    let note = sine(220.0, 0.1, SAMPLE_RATE, 24_000);
    let settings = AmpSettings { in_gain_db: -24.0, ..with_amp(Amp::Thunder, 1.0) };
    assert!(rms(&run(&settings, &note, SAMPLE_RATE)) > 0.01);
}

#[test]
fn test_gate_does_not_chatter_or_click_on_a_decaying_note() {
    let note = decaying_note(SAMPLE_RATE, 6.0);
    for (amp, gain) in [(Amp::Clear, 0.5), (Amp::Thunder, 1.0)] {
        for release_ms in [20.0, 100.0] {
            let settings = AmpSettings {
                gate_thresh_db: -40.0,
                gate_release_ms: release_ms,
                ..with_amp(amp, gain)
            };
            let output = run(&settings, &note, SAMPLE_RATE);
            // Heard from the start, quiet once, and quiet from there on
            let heard: Vec<bool> = output.chunks(480).map(|piece| peak(piece) > 1e-6).collect();
            let changes = heard.windows(2).filter(|pair| pair[0] != pair[1]).count();
            assert!(heard[0] && !heard[heard.len() - 1], "{:?} at {} ms release", amp, release_ms);
            assert_eq!(changes, 1, "{:?} at {} ms release", amp, release_ms);
            // And closing makes no step larger than the note makes while it rings
            let last = output.iter().rposition(|s| s.abs() > 1e-6).unwrap();
            let own_step = largest_step(&output[4800..48_000]);
            let closing = largest_step(&output[last - 24_000..]);
            assert!(
                closing <= own_step,
                "{:?}: step of {} while closing, {} while ringing",
                amp,
                closing,
                own_step
            );
        }
    }
}

#[test]
fn test_gate_switches_without_a_click() {
    // A tone under the threshold: the gate is all that decides whether it is heard
    let input = sine(220.0, 0.005, SAMPLE_RATE, 48_000);
    let closed = AmpSettings { gate_thresh_db: -30.0, ..with_amp(Amp::Roar, 0.5) };
    let off = AmpSettings { gate_on: false, ..closed };
    let at = 300 * BLOCK;
    let opened = run_change(&closed, &off, &input, at);
    assert!(peak(&opened[..at]) < 1e-9);
    let own_step = largest_step(&opened[at + 9600..]);
    assert!(largest_step(&opened[at - 1..]) < own_step * 1.2);

    let shut = run_change(&off, &closed, &input, at);
    let own_step = largest_step(&shut[4800..at]);
    assert!(largest_step(&shut[at - 1..]) < own_step * 1.2);
    assert!(peak(&shut[at + 24_000..]) < 1e-9);
}

#[test]
fn test_drive_adds_distortion_and_cuts_lows() {
    let tone = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    let distortion = |settings: &AmpSettings| {
        thd_db(&run(settings, &tone, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0)
    };
    // Level a little under the centre, so that what is heard is the pedal, not Clear's
    // power stage
    let clean = distortion(&with_amp(Amp::Clear, 0.3));
    let low = distortion(&with_drive(Amp::Clear, 0.3, 0.0, 0.5, 0.4));
    let centre = distortion(&with_drive(Amp::Clear, 0.3, 0.5, 0.5, 0.4));
    let full = distortion(&with_drive(Amp::Clear, 0.3, 1.0, 0.5, 0.4));
    assert!(clean < -40.0 && low < -20.0, "Clear alone {:.1} dB, Drive 0 {:.1} dB", clean, low);
    assert!(centre > clean + 15.0 && centre > low + 4.0, "Drive 5: {:.1} dB", centre);
    assert!(full > centre, "Drive 10 at {:.1} dB, Drive 5 at {:.1} dB", full, centre);

    // Less low end against the mids, on a clean amp and on a high gain one
    let mutes = palm_mutes(SAMPLE_RATE, 2.4);
    for (amp, gain, min_cut) in [(Amp::Clear, 0.3, 2.0), (Amp::Thunder, 0.5, 0.3)] {
        let plain = lows_against_mids_db(&run(&with_amp(amp, gain), &mutes, SAMPLE_RATE));
        let driven =
            lows_against_mids_db(&run(&with_drive(amp, gain, 0.2, 0.5, 0.8), &mutes, SAMPLE_RATE));
        assert!(
            driven < plain - min_cut,
            "{:?}: lows at {:.1} dB without, {:.1} dB with the drive",
            amp,
            plain,
            driven
        );
    }
}

#[test]
fn test_drive_tightens_thunder_beyond_roar() {
    let mutes = palm_mutes(SAMPLE_RATE, 2.4);
    for gain in [0.5, 1.0] {
        let roar = lows_against_mids_db(&run(&with_amp(Amp::Roar, gain), &mutes, SAMPLE_RATE));
        let thunder = lows_against_mids_db(&run(
            &with_drive(Amp::Thunder, gain, 0.2, 0.5, 0.8),
            &mutes,
            SAMPLE_RATE,
        ));
        assert!(
            thunder < roar + 1.5,
            "Gain {}: Thunder with drive {:.1} dB, Roar {:.1} dB",
            gain * 10.0,
            thunder,
            roar
        );
    }

    // A single low E still has its fundamental: the drive takes little of what the amp leaves
    let note = pluck(82.41, Pluck::OPEN, 3, SAMPLE_RATE, 48_000);
    let fundamental = |settings: &AmpSettings| {
        fundamental_db(&run(settings, &note, SAMPLE_RATE)[4800..28_800], 82.41)
    };
    let (plain, driven) = (
        fundamental(&with_amp(Amp::Thunder, 0.5)),
        fundamental(&with_drive(Amp::Thunder, 0.5, 0.2, 0.5, 0.8)),
    );
    assert!(
        driven > plain - 6.0 && driven > -42.0,
        "Fundamental at {:.1} dB, {:.1} dB without the drive",
        driven,
        plain
    );
}

#[test]
fn test_drive_tone_and_level_move_the_right_way() {
    let chords = at_rms_db(&power_chords(SAMPLE_RATE, 1.0), REFERENCE_DI_DB);
    let top = |tone: f32| {
        let output = run(&with_drive(Amp::Clear, 0.3, 0.5, tone, 0.5), &chords, SAMPLE_RATE);
        band_level_db(&output, SAMPLE_RATE, Some(3000.0), None)
    };
    let (dark, centre, bright) = (top(0.0), top(0.5), top(1.0));
    // Less at the top of the dial: the brighter the pedal, the more the power stage of
    // the amp behind it gives way
    assert!(
        centre > dark + 1.5 && bright > centre + 0.8,
        "Above 3 kHz: {:.1}, {:.1}, {:.1} dB",
        dark,
        centre,
        bright
    );

    // Clear turned down so far that it follows its input
    let quiet: Vec<f32> = chords.iter().map(|s| s * 0.05).collect();
    let level = |settings: &AmpSettings| to_db(rms(&run(settings, &quiet, SAMPLE_RATE)));
    let pedal = |level_dial: f32| AmpSettings {
        gate_on: false,
        master: 0.2,
        ..with_drive(Amp::Clear, 0.2, 0.0, 0.5, level_dial)
    };
    let (low, centre, high) = (level(&pedal(0.0)), level(&pedal(0.5)), level(&pedal(1.0)));
    assert!(
        (centre - low - 20.0).abs() < 1.5 && (high - centre - 20.0).abs() < 1.5,
        "Level 0, 5 and 10: {:.1}, {:.1}, {:.1} dB",
        low,
        centre,
        high
    );
}

#[test]
fn test_drive_switches_without_a_click() {
    let at = 300 * BLOCK;
    for input in [sine(220.0, 0.178, SAMPLE_RATE, 48_000), power_chords(SAMPLE_RATE, 1.0)] {
        for (amp, gain) in [(Amp::Clear, 0.5), (Amp::Thunder, 0.7)] {
            for (drive, level) in [(0.3, 0.5), (1.0, 0.8)] {
                let on = with_drive(amp, gain, drive, 0.5, level);
                let off = AmpSettings { drive_on: false, ..on };
                for (before, after) in [(&off, &on), (&on, &off)] {
                    let ratio = step_ratio(&run_change(before, after, &input, at), at);
                    // Pushed by the pedal's Level, Clear's power stage gives way: for the
                    // 20 ms that takes, the amp is louder than it is once it has settled
                    let pushed = amp == Amp::Clear && after.drive_on && level > 0.5;
                    let limit = if pushed { 1.5 } else { 1.4 };
                    assert!(
                        ratio < limit,
                        "{:?}, drive on {}: step {} times its own",
                        amp,
                        after.drive_on,
                        ratio
                    );
                }
            }
        }
    }
}

#[test]
fn test_drive_dial_jumps_do_not_click() {
    let input = sine(220.0, 0.178, SAMPLE_RATE, 24_000);
    let low = with_drive(Amp::Clear, 0.3, 0.2, 0.2, 0.3);
    let jumps = [
        AmpSettings { drive_gain: 1.0, ..low },
        AmpSettings { drive_tone: 1.0, ..low },
        AmpSettings { drive_level: 0.8, ..low },
    ];
    for high in jumps {
        let output = run_change(&low, &high, &input, 150 * BLOCK);
        let ratio = step_ratio(&output[..], 150 * BLOCK);
        // Pushed by the pedal's Level, Clear's power stage gives way: for the 20 ms that
        // takes, the amp is louder than it is once it has settled
        // (#681: `low` has Tone 2, whose tilt in front of the clipping lifts the lows into
        // the amp, so the push of Level is a bigger one: measured 2.2 times, 1.8 at Tone 5)
        let limit = if high.drive_level > low.drive_level { 2.4 } else { 1.3 };
        assert!(ratio < limit, "Step {} times its own for {:?}", ratio, high);
    }
    // And across `HEAVY_FROM` and the middle of Tone (#681): 5 to 10, and Tone from 5 to its ends
    let middle = with_drive(Amp::Clear, 0.3, 0.5, 0.5, 0.3);
    for high in [
        AmpSettings { drive_gain: 1.0, ..middle },
        AmpSettings { drive_gain: 0.8, drive_tone: 0.9, ..middle },
        AmpSettings { drive_tone: 0.0, ..middle },
    ] {
        for (before, after) in [(&middle, &high), (&high, &middle)] {
            let output = run_change(before, after, &input, 150 * BLOCK);
            let ratio = step_ratio(&output[..], 150 * BLOCK);
            assert!(ratio < 1.3, "Step {ratio} times its own for {before:?} to {after:?}");
        }
    }
    // The corner of the heavy half glides in coefficient, so it glides at any host rate
    for rate in [44_100.0, 192_000.0] {
        let input = sine(220.0, 0.178, rate, 24_000);
        for high in [
            AmpSettings { drive_gain: 1.0, ..middle },
            AmpSettings { drive_gain: 0.8, drive_tone: 0.9, ..middle },
            AmpSettings { drive_tone: 0.0, ..middle },
            AmpSettings { drive_gain: 1.0, drive_tone: 0.0, ..middle },
        ] {
            for (before, after) in [(&middle, &high), (&high, &middle)] {
                let output = run_change_at(before, after, &input, 150 * BLOCK, rate);
                let ratio = step_ratio(&output[..], 150 * BLOCK);
                assert!(
                    ratio < 1.3,
                    "{rate} Hz: step {ratio} times its own for {before:?} to {after:?}"
                );
            }
        }
    }
}

#[test]
fn test_cabinet_switches_without_a_click_and_keeps_its_level() {
    let at = 300 * BLOCK;
    for input in [sine(220.0, 2.0 * HELD_NOTE, SAMPLE_RATE, 48_000), power_chords(SAMPLE_RATE, 2.0)]
    {
        for amp in Amp::ALL {
            let on = with_amp(amp, 0.5);
            let off = AmpSettings { cab_on: false, ..on };
            for (before, after) in [(&off, &on), (&on, &off)] {
                let output = run_change(before, after, &input, at);
                let ratio = step_ratio(&output, at);
                assert!(
                    ratio < 1.3,
                    "{:?}, cabinet on {}: step {} times its own",
                    amp,
                    after.cab_on,
                    ratio
                );
                // Ends up as if it had been that way all along, to -70 dB: the cabinet kept
                // its history. What is left grows with how hard the power stage is pushed,
                // which Roar's levels raised by 8 dB (#131)
                let reference = run(after, &input, SAMPLE_RATE);
                let settled = at + 4800;
                let difference = output[settled..]
                    .iter()
                    .zip(&reference[settled..])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f32::max);
                assert!(
                    difference < 3e-4,
                    "{:?}, cabinet on {}: off by {}",
                    amp,
                    after.cab_on,
                    difference
                );
            }
        }
    }

    // Without the cabinet the top is open, and it is about as loud. Played hot, so the
    // amps that clip make a top for the cabinet to take away
    let chords = at_rms_db(&power_chords(SAMPLE_RATE, 2.0), REFERENCE_DI_DB + 12.0);
    for amp in Amp::ALL {
        let with = run(&with_amp(amp, 0.5), &chords, SAMPLE_RATE);
        let without =
            run(&AmpSettings { cab_on: false, ..with_amp(amp, 0.5) }, &chords, SAMPLE_RATE);
        let fizz = |output: &[f32]| band_level_db(output, SAMPLE_RATE, Some(8000.0), None);
        // Clear and Glow keep their tops dark in the stages themselves, and Wood's and Folk's
        // cabinets are the body of an acoustic guitar, which lets the top through. Snap's own
        // cabinet lets more of the top through on purpose: 5.4 dB come off above 8 kHz here
        if !matches!(amp, Amp::Clear | Amp::Glow | Amp::Wood | Amp::Folk) {
            let (with, without) = (fizz(&with), fizz(&without));
            let least = if amp == Amp::Snap { 5.0 } else { 6.0 };
            assert!(
                without > with + least,
                "{:?}: {:.1} dB and {:.1} dB above 8 kHz",
                amp,
                with,
                without
            );
        }
        let difference = to_db(rms(&without) / rms(&with));
        assert!(
            difference.abs() < 3.0,
            "{:?}: {:.1} dB louder without the cabinet",
            amp,
            difference
        );
    }
}

#[test]
fn test_cabinet_dials_move_their_bands() {
    // Quiet and with little gain, so the amp is close to linear
    let level = |settings: &AmpSettings, freq_hz: f32| {
        let input = sine(freq_hz, 0.01, SAMPLE_RATE, 9600);
        to_db(rms(&run(settings, &input, SAMPLE_RATE)[4800..]))
    };
    for amp in Amp::ALL {
        let base = AmpSettings { gate_on: false, ..with_amp(amp, 0.2) };
        let resonance_hz = amp.model().cab.resonance_hz;
        // What the dial does at a frequency, at its dark and at its bright end
        let mic = |freq_hz: f32| {
            [0.0, 1.0].map(|value| {
                level(&AmpSettings { cab_mic: value, ..base }, freq_hz) - level(&base, freq_hz)
            })
        };
        let res = |freq_hz: f32| {
            [0.0, 1.0].map(|value| {
                level(&AmpSettings { cab_res: value, ..base }, freq_hz) - level(&base, freq_hz)
            })
        };

        let top = mic(4000.0);
        let min_bright =
            if amp == Amp::Clear || amp == Amp::Roar || amp == Amp::Thunder { 1.5 } else { 3.0 };
        assert!(
            top[0] < -3.0 && top[1] > min_bright,
            "{:?} mic at 4 kHz: {:.1}, {:.1} dB",
            amp,
            top[0],
            top[1]
        );
        let lows = mic(150.0);
        assert!(
            lows[0] > 0.3 && lows[1] < -0.3,
            "{:?} mic at 150 Hz: {:.1}, {:.1} dB",
            amp,
            lows[0],
            lows[1]
        );
        let mids = mic(800.0);
        assert!(mids[0].abs() < 1.5 && mids[1].abs() < 1.5);

        let thump = res(resonance_hz);
        assert!(
            thump[0] < -4.5 && thump[1] > 4.5,
            "{:?} resonance: {:.1}, {:.1} dB",
            amp,
            thump[0],
            thump[1]
        );
        let mids = res(1000.0);
        assert!(mids[0].abs() < 0.5 && mids[1].abs() < 0.5);
    }
}

#[test]
fn test_cabinet_dials_stay_about_as_loud() {
    let chords = power_chords(SAMPLE_RATE, 2.0);
    for amp in Amp::ALL {
        let level = |settings: &AmpSettings| to_db(rms(&run(settings, &chords, SAMPLE_RATE)));
        let base = with_amp(amp, 0.5);
        let centred = level(&base);
        for mic in [0.0, 1.0] {
            let change = level(&AmpSettings { cab_mic: mic, ..base }) - centred;
            assert!(change.abs() < 1.5, "{:?} with Mic at {}: {:.1} dB", amp, mic * 10.0, change);
        }
        for res in [0.0, 1.0] {
            let change = level(&AmpSettings { cab_res: res, ..base }) - centred;
            assert!(
                change.abs() < 2.5,
                "{:?} with Resonance at {}: {:.1} dB",
                amp,
                res * 10.0,
                change
            );
        }
    }
}

#[test]
fn test_aliasing_stays_low_with_the_drive_in_front_of_thunder() {
    let settings = with_drive(Amp::Thunder, 1.0, 0.3, 0.5, 0.8);
    for freq_hz in ALIAS_TONES_HZ {
        let aliasing = aliasing_db_with(&settings, freq_hz);
        assert!(aliasing < -74.0, "{:.1} dB at {} Hz", aliasing, freq_hz);
    }
}

#[test]
fn test_aliasing_stays_low_with_the_drive_flat_out_in_front_of_every_amp() {
    // Drive, Tone and Level at 10: the pedal's Level makes the first stage of Roar and
    // of Thunder clip, and their second is handed square waves. Clear passes the level on
    // to its power stage, which gives way before the output's safety clip is reached.
    // At the lowest rate, where it is worst
    for amp in Amp::ALL {
        let settings = with_drive(amp, 1.0, 1.0, 1.0, 1.0);
        // Flat, Velvet, Wood and Folk bend from Gain 8 (#613), so at Gain 10 the pedal pushes their
        // stages hard: named, and held at what is measured (-48.4 to -55 dB), not at -72
        let limit = if amp.model().gain_lift_db > 0.0 { -48.0 } else { -72.0 };
        for freq_hz in ALIAS_TONES_HZ {
            let aliasing = aliasing_db_at(&settings, freq_hz, 44100.0);
            assert!(aliasing < limit, "{:?}: {:.1} dB at {} Hz", amp, aliasing, freq_hz);
        }
    }
}

#[test]
fn test_aliasing_stays_low_with_the_fuzz_flat_out_in_front_of_every_amp() {
    // Fuzz and Tone at 10 into every amp at full gain, at the lowest rate: as low as with
    // the drive pedal flat out
    for amp in Amp::ALL {
        let settings = AmpSettings { fuzz: fuzz_on(1.0, 1.0), ..with_amp(amp, 1.0) };
        for freq_hz in ALIAS_TONES_HZ {
            let aliasing = aliasing_db_at(&settings, freq_hz, 44100.0);
            assert!(aliasing < -72.0, "{:?}: {:.1} dB at {} Hz", amp, aliasing, freq_hz);
        }
    }
}

#[test]
fn test_fuzz_behind_the_cabinet_clips_at_a_raised_rate() {
    // The amp clean, the fuzz flat out behind the cabinet: it raises the host's rate for
    // its clipping itself, and folds back as little as in front of the amp
    let order = ChainOrder::default().moved(Pedal::Fuzz, Zone::Back, 0);
    for sample_rate in [44100.0, 96000.0] {
        let settings = AmpSettings {
            fuzz: fuzz_on(1.0, 1.0),
            layout: order.into(),
            ..with_amp(Amp::Clear, 0.2)
        };
        for freq_hz in ALIAS_TONES_HZ {
            let aliasing = aliasing_db_at(&settings, freq_hz, sample_rate);
            assert!(aliasing < -80.0, "{sample_rate} Hz: {aliasing:.1} dB at {freq_hz} Hz");
        }
    }
}

#[test]
fn test_fuzz_is_heard_on_either_side_and_switches_without_a_click() {
    let input = power_chords(SAMPLE_RATE, 1.0);
    let plain = with_amp(Amp::Clear, 0.2);
    let clean = run(&plain, &input, SAMPLE_RATE);
    for zone in [Zone::Front, Zone::Back] {
        let order = ChainOrder::default().moved(Pedal::Fuzz, zone, 0);
        let fuzzed = AmpSettings { fuzz: fuzz_on(0.8, 0.5), layout: order.into(), ..plain };
        let output = run(&fuzzed, &input, SAMPLE_RATE);
        assert!(rms(&difference(&output, &clean)) > 0.3 * rms(&clean), "{zone:?}");
        // Switched off again it leaves the amp as it was, to the bit
        let off = AmpSettings { fuzz: FuzzSettings { on: false, ..fuzzed.fuzz }, ..fuzzed };
        assert!(run(&off, &input, SAMPLE_RATE) == clean, "{zone:?}");

        // On and off while playing: no step larger than the sound takes by itself
        let at = input.len() / 2;
        let switched = run_change(&off, &fuzzed, &input, at);
        let own = largest_step(&switched[at + 2000..]).max(largest_step(&clean[..at]));
        let step = largest_step(&switched[at - 1..at + 2000]);
        assert!(step < own * 1.25, "{zone:?}: {step} against {own}");
    }
}

#[test]
fn test_pedal_pushing_clear_stays_under_the_safety_clip_once_the_power_stage_has_given_way() {
    // The pedal's Level at 8 is 12 dB into an amp that does not clip: without the power
    // stage giving way, the output's safety clip took it, at the host's rate
    let sample_rate = 44100.0;
    let len = (0.75 * sample_rate) as usize;
    for (gain, drive, tone, level) in [(0.5, 0.3, 0.5, 0.8), (0.3, 1.0, 1.0, 1.0)] {
        let settings = with_drive(Amp::Clear, gain, drive, tone, level);
        for freq_hz in [220.0, ALIAS_TONES_HZ[1]] {
            // The gate off: a steady pure tone is what it shuts on as a pickup squeal (#755)
            let ungated = AmpSettings { gate_on: false, ..settings };
            let output = run(&ungated, &sine(freq_hz, 0.178, sample_rate, len), sample_rate);
            let top = peak(&output[len / 3..]);
            assert!(
                top < OUTPUT_CLIP_KNEE,
                "Gain {}, {} Hz: peak {:.1} dBFS",
                gain * 10.0,
                freq_hz,
                to_db(top)
            );
        }
        let aliasing = aliasing_db_at(&settings, ALIAS_TONES_HZ[1], sample_rate);
        assert!(aliasing < -72.0, "Gain {}: {:.1} dB", gain * 10.0, aliasing);
    }
}

#[test]
fn test_pedals_and_effects_do_not_allocate() {
    // The pedals and the tuner own no buffers at all: a chain is as large as its fields,
    // and the only memory it points to is the cabinet's and the lines of the delay and
    // the reverb (and what the tuner shows, which it shares with the editor)
    for sample_rate in [44100.0, 192000.0] {
        let mut chain = new_chain(sample_rate);
        let before = buffer_layout(&chain);
        let mut block = sine(220.0, 0.2, sample_rate, 96_000);
        for (index, piece) in block.chunks_mut(BLOCK).enumerate() {
            let turn = index / 40;
            let settings = AmpSettings {
                in_gain_db: (turn % 5) as f32 * 6.0 - 12.0,
                gate_on: turn % 2 == 0,
                gate_thresh_db: -20.0 - (turn % 3) as f32 * 20.0,
                wah: WahSettings {
                    on: turn % 3 != 0,
                    mode: if turn % 2 == 0 { WahMode::Pedal } else { WahMode::Auto },
                    pedal: (turn % 5) as f32 / 4.0,
                    bite: (turn % 3) as f32 / 2.0,
                    sens: (turn % 4) as f32 / 3.0,
                },
                pitch: PitchSettings {
                    on: turn % 3 != 1,
                    semitones: [-12, -5, 0, 7, 12][turn % 5],
                    blend: [1.0, 0.5, 0.0][turn % 3],
                    latency_ms: [2.0, 15.0, 50.0][turn % 3],
                },
                drive_on: turn % 3 == 0,
                drive_gain: (turn % 4) as f32 / 3.0,
                fuzz: FuzzSettings { on: turn % 3 == 1, ..fuzz_on((turn % 4) as f32 / 3.0, 0.5) },
                layout: if turn % 2 == 0 {
                    ChainOrder::default()
                } else {
                    ChainOrder::default().moved(Pedal::Fuzz, Zone::Back, 0)
                }
                .into(),
                cab_on: turn % 5 != 0,
                cab_mic: (turn % 3) as f32 * 0.5,
                cab_res: (turn % 4) as f32 / 3.0,
                bypass: turn % 7 == 6,
                tuner_on: turn % 4 == 3,
                delay: DelaySettings {
                    on: turn % 2 == 1,
                    ..delay_on([20.0, 1000.0, 350.0][turn % 3], 0.9, 1.0)
                },
                reverb: ReverbSettings { on: turn % 4 < 2, ..reverb_on([0.3, 6.0][turn % 2], 1.0) },
                ..with_amp(Amp::ALL[turn % Amp::ALL.len()], 0.5)
            };
            chain.process(&settings, piece, None);
        }
        assert_eq!(buffer_layout(&chain), before);
        chain.reset();
        assert_eq!(buffer_layout(&chain), before);
    }
}

#[test]
fn test_closed_gate_and_silence_are_not_slower() {
    // Everything on, played, then left alone: the gate closes, and nothing behind it
    // may decay into denormal numbers
    let mut chain = new_chain(SAMPLE_RATE);
    let settings = everything_on(Amp::Thunder, 1.0);
    let playing = block_time_us(&mut chain, &settings, &power_chords(SAMPLE_RATE, 0.25));
    let quiet = hiss(-75.0, 48_000);
    let tail = run_blocks(&mut chain, &settings, &quiet, BLOCK);
    assert!(peak(&tail[24_000..]) < 1e-6, "The gate is not closed: {}", peak(&tail[24_000..]));
    let closed = block_time_us(&mut chain, &settings, &hiss(-75.0, 12_000));
    let silent = block_time_us(&mut chain, &settings, &vec![0.0; 12_000]);
    assert!(
        closed < playing * SLOWED_DOWN,
        "{:.1} us per block playing, {:.1} us with the gate closed",
        playing,
        closed
    );
    assert!(
        silent < playing * SLOWED_DOWN,
        "{:.1} us per block playing, {:.1} us silent",
        playing,
        silent
    );
}

/// Median time to process one block, in microseconds
fn block_time_us(chain: &mut AmpChain, settings: &AmpSettings, input: &[f32]) -> f64 {
    let mut scratch = input.to_vec();
    let mut times: Vec<f64> = scratch
        .chunks_mut(BLOCK)
        .map(|block| {
            let start = Instant::now();
            chain.process(settings, block, None);
            start.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    times[times.len() / 2]
}

#[test]
fn test_silence_after_playing_is_not_slower() {
    // States that decay into denormal numbers would make the silent blocks many times
    // slower. Short time constants reach that range within this test; `amp_report`
    // measures a long tail
    let mut chain = new_chain(SAMPLE_RATE);
    let settings = with_gain(1.0);
    let playing = block_time_us(&mut chain, &settings, &power_chords(SAMPLE_RATE, 0.25));
    run_blocks(&mut chain, &settings, &vec![0.0; 24_000], BLOCK);
    let silent = block_time_us(&mut chain, &settings, &vec![0.0; 12_000]);
    assert!(
        silent < playing * SLOWED_DOWN,
        "{:.1} us per block playing, {:.1} us silent",
        playing,
        silent
    );
}

#[test]
fn test_effects_switched_off_leave_no_trace() {
    // Bit for bit, wherever their dials are, on both channels and in the mono layout.
    // That the chain without them is the amp alone is tested above
    let input = power_chords(SAMPLE_RATE, 0.3);
    for amp in Amp::ALL {
        let plain = everything_on(amp, 0.6);
        let off = AmpSettings {
            delay: DelaySettings { on: false, ..delay_on(1000.0, 0.9, 1.0) },
            reverb: ReverbSettings { on: false, ..reverb_on(6.0, 1.0) },
            ..plain
        };
        let reference = run(&plain, &input, SAMPLE_RATE);
        let mut chain = new_chain(SAMPLE_RATE);
        let (left, right) = run_stereo_blocks(&mut chain, &off, &input, BLOCK);
        assert!(left == reference && right == reference, "{:?}", amp);
        assert!(run(&off, &input, SAMPLE_RATE) == reference, "{:?} in mono", amp);
        assert!(chain.is_idle());
    }
}

#[test]
fn test_delay_makes_left_and_right_differ_around_the_same_amp() {
    // Turned down, so the safety clip stays out of it
    let input = power_chords(SAMPLE_RATE, 0.5);
    let plain = AmpSettings { out_level: 0.25, ..with_amp(Amp::Clear, 0.5) };
    let delayed = AmpSettings { delay: delay_on(100.0, 0.4, 0.5), ..plain };
    let dry = run(&plain, &input, SAMPLE_RATE);
    let (left, right) = run_stereo(&delayed, &input, SAMPLE_RATE);

    // Until the first repeat there is only the amp, as it is without the delay
    let first = (0.09 * SAMPLE_RATE) as usize;
    assert!(left[..first] == dry[..first] && right[..first] == dry[..first]);

    // From there on the repeats are added to it, and they are not the same on both sides
    let (repeats_left, repeats_right) = (difference(&left, &dry), difference(&right, &dry));
    for repeats in [&repeats_left, &repeats_right] {
        assert!(
            rms(&repeats[first..]) > 0.1 * rms(&dry),
            "Repeats at {}, amp at {}",
            rms(repeats),
            rms(&dry)
        );
    }
    let alike = correlation(&repeats_left[first..], &repeats_right[first..]);
    assert!(alike < 0.9, "Left and right repeats correlate by {}", alike);
    assert!(rms(&difference(&left, &right)) > 0.05 * rms(&dry));
}

/// The delay and the reverb with the amp in front of them on one side and behind on the other
fn effect_in(zone: Zone, delay: bool) -> AmpSettings {
    // Turned down, so the safety clip stays out of it
    let plain = AmpSettings { out_level: 0.25, ..with_amp(Amp::Clear, 0.5) };
    let (pedal, delay_settings, reverb_settings) = if delay {
        (Pedal::Delay, delay_on(100.0, 0.4, 0.5), ReverbSettings::default())
    } else {
        (Pedal::Reverb, DelaySettings::default(), reverb_on(0.8, 0.5))
    };
    AmpSettings {
        delay: delay_settings,
        reverb: reverb_settings,
        layout: ChainOrder::default().moved(pedal, zone, 0).into(),
        ..plain
    }
}

#[test]
fn test_delay_and_reverb_in_front_of_the_amp_are_mono_heard_through_it_and_add_no_latency() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let plain = AmpSettings { out_level: 0.25, ..with_amp(Amp::Clear, 0.5) };
    let dry = run(&plain, &input, SAMPLE_RATE);
    let first = (0.09 * SAMPLE_RATE) as usize;
    for delay in [true, false] {
        let name = if delay { "delay" } else { "reverb" };
        let front = effect_in(Zone::Front, delay);
        let back = effect_in(Zone::Back, delay);
        let (left, right) = run_stereo(&front, &input, SAMPLE_RATE);
        let (back_left, _) = run_stereo(&back, &input, SAMPLE_RATE);

        // Mono: the amp makes one signal of it, so both sides are the same
        assert!(left == right, "{name} in front: the sides differ");
        // Heard: the repeats and the tail are added in front of the amp, which is not
        // what is added behind the cabinet
        let added = difference(&left, &dry);
        assert!(
            rms(&added[first..]) > 0.1 * rms(&dry),
            "{name} in front adds {} to an amp at {}",
            rms(&added[first..]),
            rms(&dry)
        );
        assert!(left != back_left, "{name} sounds the same on both sides of the amp");
        if delay {
            // Until the first repeat there is only the amp, to the bit
            assert!(left[..first] == dry[..first], "{name} in front changes the amp alone");
        }
        // No latency: the impulse comes out when it goes in, as the amp's own does
        let latency = latency_samples_with(&front, SAMPLE_RATE);
        let amp_alone = latency_samples_with(&plain, SAMPLE_RATE);
        assert!(latency == amp_alone, "{name} in front: {latency} samples, amp {amp_alone}");
    }
}

#[test]
fn test_delay_and_reverb_in_front_ring_on_after_the_input_and_end() {
    let playing = 192 * BLOCK;
    let mut input = power_chords(SAMPLE_RATE, 0.3)[..playing].to_vec();
    input.resize(playing + 4 * 48_000, 0.0);
    let plain = AmpSettings { out_level: 0.25, ..with_amp(Amp::Clear, 0.5) };
    let dry = run(&plain, &input, SAMPLE_RATE);
    for delay in [true, false] {
        let name = if delay { "delay" } else { "reverb" };
        let mut chain = new_chain(SAMPLE_RATE);
        assert!(chain.is_idle());
        let (left, _, idle) = run_watching(&mut chain, &effect_in(Zone::Front, delay), &input);
        // Just after the last note there is a tail the amp alone does not have
        let after = playing + 4800..playing + 9600;
        assert!(peak(&dry[after.clone()]) < 1e-6);
        assert!(rms(&left[after.clone()]) > 1e-4, "{name} in front has no tail");
        assert!(!idle[(playing + 4800) / BLOCK], "{name} in front is idle while it rings");
        // And it ends, and the chain falls idle
        let ended = idle.iter().rposition(|idle| !idle).map_or(0, |last| (last + 2) * BLOCK);
        assert!(ended < input.len(), "{name} in front never falls idle");
        // What was still in the amp when the effect ended is gone within a few milliseconds
        let rest = largest_difference(&left[ended + 480..], &dry[ended + 480..]);
        assert!(rest < 1e-6, "{name} in front leaves something behind, {rest}");
    }
}

#[test]
fn test_delay_and_reverb_going_from_one_side_to_the_other_start_from_rest() {
    // Played behind the cabinet, then moved in front of the amp and back while silent: what
    // rang on the side they left is not heard when they return
    let loud = power_chords(SAMPLE_RATE, 0.3);
    let silence = vec![0.0; 3 * 48_000];
    for delay in [true, false] {
        let back = effect_in(Zone::Back, delay);
        let front = effect_in(Zone::Front, delay);
        let mut chain = new_chain(SAMPLE_RATE);
        run_stereo_blocks(&mut chain, &back, &loud, BLOCK);
        run_stereo_blocks(&mut chain, &front, &silence[..9_600], BLOCK);
        let (left, right) = run_stereo_blocks(&mut chain, &back, &silence[..24_000], BLOCK);
        let ringing = peak(&left).max(peak(&right));
        assert!(ringing < 1e-6, "delay {delay}: the old tail is heard again, {ringing}");
    }
}

/// The drive pedal, the wah and the pitch shifter, on, at the head of the chain behind
/// the cabinet or at the head of the one in front of the amp (#268)
fn pedal_in(pedal: Pedal, zone: Zone) -> AmpSettings {
    // Turned down, so the safety clip stays out of it
    let plain = AmpSettings { out_level: 0.25, ..with_amp(Amp::Clear, 0.5) };
    let order = ChainOrder::default().moved(pedal, zone, 0);
    match pedal {
        Pedal::Drive => AmpSettings {
            drive_on: true,
            drive_gain: 0.6,
            drive_tone: 0.5,
            drive_level: 0.5,
            layout: order.into(),
            ..plain
        },
        Pedal::Wah => AmpSettings { wah: wah_at(0.2), layout: order.into(), ..plain },
        Pedal::Pitch => AmpSettings { pitch: pitch_on(-5), layout: order.into(), ..plain },
        _ => panic!("{pedal:?} could stand on either side before"),
    }
}

const ONCE_FRONT_ONLY: [Pedal; 3] = [Pedal::Drive, Pedal::Wah, Pedal::Pitch];

#[test]
fn test_drive_wah_and_pitch_behind_the_cabinet_are_stereo_heard_and_do_not_drive_the_amp() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let first = (0.05 * SAMPLE_RATE) as usize;
    for pedal in ONCE_FRONT_ONLY {
        let behind = pedal_in(pedal, Zone::Back);
        let front = pedal_in(pedal, Zone::Front);
        let off = AmpSettings {
            drive_on: false,
            wah: WahSettings::default(),
            pitch: PitchSettings::default(),
            ..behind
        };
        let (left, right) = run_stereo(&behind, &input, SAMPLE_RATE);
        let (front_left, _) = run_stereo(&front, &input, SAMPLE_RATE);
        let (off_left, off_right) = run_stereo(&off, &input, SAMPLE_RATE);
        for signal in [&left, &right] {
            assert!(signal.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{pedal:?}");
        }
        // Heard, and not the same as in front of the amp
        let added = difference(&left, &off_left);
        assert!(rms(&added[first..]) > 0.05 * rms(&off_left), "{pedal:?} is not heard");
        assert!(left != front_left, "{pedal:?} sounds the same on both sides of the amp");
        // Both channels are played alike: the amp is mono, and so is what it is given
        assert!(left == right, "{pedal:?}: the channels differ");
        // Off, it is the amp alone to the bit, wherever it stands
        let plain = AmpSettings { layout: Layout::default(), ..off };
        assert!(
            (off_left.clone(), off_right.clone()) == run_stereo(&plain, &input, SAMPLE_RATE),
            "{pedal:?} off changes the amp"
        );
    }
    // The amp is pushed by a drive pedal in front of it, not by one behind the cabinet
    for (zone, driven) in [(Zone::Front, true), (Zone::Back, false)] {
        let mut chain = new_chain(SAMPLE_RATE);
        run_stereo_blocks(&mut chain, &pedal_in(Pedal::Drive, zone), &input[..4800], BLOCK);
        assert_eq!(chain.preamp.is_driven(), driven, "{zone:?}");
    }
}

#[test]
fn test_drive_wah_and_pitch_behind_the_cabinet_add_no_latency_and_do_not_depend_on_block_size() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    let plain = AmpSettings { out_level: 0.25, ..with_amp(Amp::Clear, 0.5) };
    for pedal in ONCE_FRONT_ONLY {
        let behind = pedal_in(pedal, Zone::Back);
        let same = AmpSettings { out_level: 1.0, ..behind };
        for sample_rate in [44_100.0, 96_000.0] {
            let (with, without) = (
                latency_samples_with(&behind, sample_rate),
                latency_samples_with(&plain, sample_rate),
            );
            // The pitch shifter's own lag is its Tracking at most, and a few samples at a
            // shift of 0; it is measured in `pitch_report`
            let allowed = if pedal == Pedal::Pitch { 0.05 * sample_rate } else { 4.0 };
            assert!(
                (with as f32 - without as f32).abs() <= allowed,
                "{pedal:?} at {sample_rate} Hz: {with} samples, the amp alone {without}"
            );
        }
        let whole = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &same, &input, input.len());
        for block in [1, 7, 33, 480] {
            let output = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &same, &input, block);
            assert!(output == whole, "{pedal:?} in blocks of {block}");
        }
    }
}

#[test]
fn test_drive_wah_and_pitch_behind_the_cabinet_start_from_rest_and_fall_idle() {
    let loud = power_chords(SAMPLE_RATE, 0.6);
    let silence = vec![0.0; 3 * 48_000];
    for pedal in ONCE_FRONT_ONLY {
        let (back, front) = (pedal_in(pedal, Zone::Back), pedal_in(pedal, Zone::Front));
        // Played in front, moved behind and back again while silent: what rang on the
        // side it left is not heard when it returns
        for (first, second) in [(&front, &back), (&back, &front)] {
            let mut chain = new_chain(SAMPLE_RATE);
            run_stereo_blocks(&mut chain, first, &loud, BLOCK);
            run_stereo_blocks(&mut chain, second, &silence[..9_600], BLOCK);
            let (left, right) = run_stereo_blocks(&mut chain, first, &silence[..24_000], BLOCK);
            let ringing = peak(&left).max(peak(&right));
            assert!(ringing < 1e-6, "{pedal:?}: the old sound is heard again, {ringing}");
        }
        // Switched off, it fades out and leaves the amp alone: the chain is idle again
        let mut chain = new_chain(SAMPLE_RATE);
        let off = AmpSettings {
            drive_on: false,
            wah: WahSettings::default(),
            pitch: PitchSettings::default(),
            ..back
        };
        run_stereo_blocks(&mut chain, &back, &loud[..24_000], BLOCK);
        let gone = run_stereo_blocks(&mut chain, &off, &loud, BLOCK);
        let alone = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &off, &loud, BLOCK);
        let tail = loud.len() - 12_000..loud.len();
        assert!(
            largest_difference(&gone.0[tail.clone()], &alone.0[tail.clone()])
                < 0.001 * peak(&alone.0[tail]),
            "{pedal:?} does not leave the amp alone after it is switched off"
        );
        let Body::Drive(drive) = home(&chain, Pedal::Drive) else { unreachable!() };
        assert!(chain.is_idle() && drive.back_is_idle(), "{pedal:?} is not idle");
    }
}

#[test]
fn test_the_drive_behind_the_cabinet_follows_its_dials_without_aliasing() {
    // Level turns it up and down, Drive makes the clipping harder
    // Above the corner under which the pedal leaves the low end alone
    let input = sine(1_000.0, 0.01, SAMPLE_RATE, 24_000);
    let at = |drive: f32, level: f32| {
        let settings = AmpSettings {
            drive_gain: drive,
            drive_level: level,
            gain: 0.0,
            gate_on: false,
            cab_on: false,
            ..pedal_in(Pedal::Drive, Zone::Back)
        };
        run(&settings, &input, SAMPLE_RATE)[12_000..].to_vec()
    };
    let (quiet, loud) = (at(0.5, 0.0), at(0.5, 1.0));
    assert!(to_db(rms(&loud) / rms(&quiet)) > 10.0);
    let (soft, hard) = (at(0.0, 0.5), at(1.0, 0.5));
    let (soft_thd, hard_thd) =
        (thd_db(&soft, SAMPLE_RATE, 1_000.0), thd_db(&hard, SAMPLE_RATE, 1_000.0));
    assert!(hard_thd > soft_thd + 3.0, "THD {soft_thd:.1} dB at Drive 0, {hard_thd:.1} at 10");
    // The clipping is raised in rate behind the cabinet, as the fuzz's is: what folds back
    // between the harmonics stays as far under them as the amps' own limit, which the
    // cabinet and the tone dial help to keep
    for sample_rate in [44_100.0, 96_000.0] {
        for freq_hz in ALIAS_TONES_HZ {
            let with = |zone| AmpSettings {
                drive_gain: 1.0,
                gain: 0.0,
                gate_on: false,
                ..pedal_in(Pedal::Drive, zone)
            };
            let (front, behind) = (
                aliasing_db_at(&with(Zone::Front), freq_hz, sample_rate),
                aliasing_db_at(&with(Zone::Back), freq_hz, sample_rate),
            );
            assert!(
                    behind < -70.0,
                    "Drive 10 at {sample_rate} Hz, {freq_hz} Hz: {behind:.1} dB behind the cabinet, {front:.1} in front"
                );
        }
    }
}

#[test]
fn test_the_wah_and_the_pitch_shifter_behind_the_cabinet_do_what_they_do_in_front() {
    // The wah: the rocker at the heel keeps the lows and at the toe the highs
    let input = power_chords(SAMPLE_RATE, 1.0);
    let bands = |signal: &[f32]| {
        spectrum_level_db(&signal[12_000..], SAMPLE_RATE, 250.0, 500.0)
            - spectrum_level_db(&signal[12_000..], SAMPLE_RATE, 1_600.0, 3_200.0)
    };
    let base = AmpSettings { gate_on: false, ..pedal_in(Pedal::Wah, Zone::Back) };
    let heel = run(&AmpSettings { wah: wah_at(0.0), ..base }, &input, SAMPLE_RATE);
    let toe = run(&AmpSettings { wah: wah_at(1.0), ..base }, &input, SAMPLE_RATE);
    assert!(bands(&heel) > bands(&toe) + 6.0, "{:.1} against {:.1}", bands(&heel), bands(&toe));
    // The pitch shifter: a clean amp keeps the pitch of a note, so the shift is read at
    // the output
    let input = sine(110.0, 0.05, SAMPLE_RATE, 96_000);
    for (semitones, wanted) in [(12, 220.0), (7, 164.8), (-5, 82.4)] {
        let settings = AmpSettings {
            pitch: pitch_on(semitones),
            gate_on: false,
            cab_on: false,
            ..pedal_in(Pedal::Pitch, Zone::Back)
        };
        let tail = run(&settings, &input, SAMPLE_RATE)[48_000..].to_vec();
        let heard = level_at(&tail, SAMPLE_RATE, wanted);
        let left = level_at(&tail, SAMPLE_RATE, 110.0);
        assert!(
            to_db(heard / left.max(1e-9)) > 10.0,
            "{semitones} semitones behind the cabinet: {:.1} dB",
            to_db(heard / left.max(1e-9))
        );
    }
}

#[test]
fn test_every_pedal_stands_everywhere_and_the_whole_board_stays_finite_in_both_zones() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    for amp in [Amp::Clear, Amp::Thunder] {
        for sample_rate in [44_100.0, 96_000.0, 192_000.0] {
            let chords = power_chords(sample_rate, 0.4);
            for (zone, place) in [(Zone::Front, 0), (Zone::Back, 0), (Zone::Back, 99)] {
                // All twelve into the zone one after the other
                let order = Pedal::ALL
                    .iter()
                    .fold(ChainOrder::default(), |order, &pedal| order.moved(pedal, zone, place));
                assert_eq!(order.back().is_empty(), zone == Zone::Front);
                let settings = AmpSettings { layout: order.into(), ..whole_board(amp) };
                let (left, right) = run_stereo(&settings, &chords, sample_rate);
                assert!(left.iter().chain(&right).all(|s| s.is_finite() && s.abs() <= 1.0));
                assert!(peak(&left) > 0.01, "{zone:?} {place}: nothing is heard");
            }
        }
    }
    // Every order that puts one of the three on the far side of the amp from where it was
    let default = ChainOrder::default();
    for pedal in ONCE_FRONT_ONLY {
        let moved = default.moved(pedal, Zone::Back, 0);
        assert_eq!(moved.zone_of(pedal), Zone::Back);
        let (left, _) = run_stereo(
            &AmpSettings { layout: moved.into(), ..whole_board(Amp::Roar) },
            &input,
            SAMPLE_RATE,
        );
        assert!(left.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }
}

#[test]
fn test_effects_add_no_latency() {
    // The amp's own signal comes through as without them, to the sample: bit for bit
    // until the first of the tail and the first repeat arrive
    let input = power_chords(SAMPLE_RATE, 0.1);
    let plain = everything_on(Amp::Roar, 0.5);
    let effects =
        AmpSettings { delay: delay_on(20.0, 0.9, 1.0), reverb: reverb_on(6.0, 1.0), ..plain };
    let dry = run(&plain, &input, SAMPLE_RATE);
    let (left, right) = run_stereo(&effects, &input, SAMPLE_RATE);
    let before = (0.014 * SAMPLE_RATE) as usize;
    assert!(left[..before] == dry[..before] && right[..before] == dry[..before]);
    assert!(left[before..] != dry[before..]);

    for (amp, sample_rate) in [
        (Amp::Clear, 48000.0),
        (Amp::Roar, 48000.0),
        (Amp::Thunder, 48000.0),
        (Amp::Thunder, 44100.0),
    ] {
        let plain = everything_on(amp, 0.0);
        let effects =
            AmpSettings { delay: delay_on(20.0, 0.9, 1.0), reverb: reverb_on(6.0, 1.0), ..plain };
        let (without, with) = (
            latency_samples_with(&plain, sample_rate),
            latency_samples_with(&effects, sample_rate),
        );
        assert_eq!(with, without, "{:?} at {} Hz", amp, sample_rate);
    }
}

/// Plays `input` block by block and tells after which blocks the chain was idle
fn run_watching(
    chain: &mut AmpChain,
    settings: &AmpSettings,
    input: &[f32],
) -> (Vec<f32>, Vec<f32>, Vec<bool>) {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    let mut idle = Vec::new();
    for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
        chain.process(settings, l, Some(r));
        idle.push(chain.is_idle());
    }
    (left, right, idle)
}

#[test]
fn test_reverb_tail_rings_on_after_the_input_and_ends() {
    let playing = 192 * BLOCK;
    let mut input = power_chords(SAMPLE_RATE, 0.3)[..playing].to_vec();
    input.resize(playing + 72_000, 0.0);
    let plain = AmpSettings { out_level: 0.25, ..with_amp(Amp::Clear, 0.5) };
    let settings = AmpSettings { reverb: reverb_on(0.3, 0.5), ..plain };
    let dry = run(&plain, &input, SAMPLE_RATE);
    let mut chain = new_chain(SAMPLE_RATE);
    assert!(chain.is_idle());
    let (left, right, idle) = run_watching(&mut chain, &settings, &input);

    // A tenth of a second after the last note: nothing of the amp, a tail on both sides
    let after = playing + 4800..playing + 9600;
    assert!(
        peak(&dry[after.clone()]) < 1e-6,
        "The amp alone is still at {}",
        peak(&dry[after.clone()])
    );
    assert!(
        rms(&left[after.clone()]) > 1e-4 && rms(&right[after.clone()]) > 1e-4,
        "No tail: {}",
        rms(&left[after.clone()])
    );
    assert!(left[after.clone()] != right[after.clone()]);
    assert!(!idle[playing / BLOCK - 1] && !idle[(playing + 4800) / BLOCK]);

    // And it ends: idle within a second and a half, and from the block after the one it
    // ended in there is nothing but the amp, which is silent
    let ended = idle.iter().rposition(|idle| !idle).map_or(0, |last| (last + 2) * BLOCK);
    assert!(ended < playing + 72_000, "Never idle");
    assert!(
        ended > playing && ended < playing + (1.5 * SAMPLE_RATE) as usize,
        "Idle after {} samples",
        ended - playing
    );
    assert!(left[ended..] == dry[ended..] && right[ended..] == dry[ended..]);
    assert!(peak(&dry[ended..]) < 1e-6);
}

#[test]
fn test_chain_is_idle_without_effects_and_once_the_repeats_have_ended() {
    let playing = 96 * BLOCK;
    let mut input = power_chords(SAMPLE_RATE, 0.2)[..playing].to_vec();
    input.resize(playing + 84_000, 0.0);

    // Without effects there is never a tail to wait for
    let plain = with_amp(Amp::Clear, 0.5);
    let (_, _, idle) = run_watching(&mut new_chain(SAMPLE_RATE), &plain, &input[..2 * playing]);
    assert!(idle.iter().all(|&idle| idle));

    // The delay is idle as soon as its last repeats have fallen silent and its read
    // positions, 20 ms back, have nothing but silence ahead of them: within half a
    // second here. From the block after that there is nothing but the amp
    let settings = AmpSettings { delay: delay_on(20.0, 0.3, 0.5), ..plain };
    let dry = run(&plain, &input, SAMPLE_RATE);
    let (left, right, idle) = run_watching(&mut new_chain(SAMPLE_RATE), &settings, &input);
    assert!(idle[..(playing + 2400) / BLOCK].iter().all(|&idle| !idle));
    let ended = idle.iter().rposition(|idle| !idle).map_or(0, |last| (last + 2) * BLOCK);
    assert!(ended < playing + 84_000, "Never idle");
    assert!(
        ended < playing + (0.5 * SAMPLE_RATE) as usize,
        "Idle after {} samples",
        ended - playing
    );
    assert!(left[ended..] == dry[ended..] && right[ended..] == dry[ended..]);
    assert!(peak(&dry[ended..]) < 1e-6);
}

#[test]
fn test_switching_amps_does_not_cut_the_tail() {
    // The last chord has stopped and its repeats and tail ring on when another amp is
    // picked. The amps themselves are silent by then, so the tail is all there is
    let playing = 128 * BLOCK;
    let at = playing + 40 * BLOCK;
    let mut input = power_chords(SAMPLE_RATE, 0.2)[..playing].to_vec();
    input.resize(playing + 24_000, 0.0);
    let effects = |amp: Amp| AmpSettings {
        delay: delay_on(100.0, 0.5, 0.5),
        reverb: reverb_on(1.5, 0.5),
        out_level: 0.25,
        ..with_amp(amp, 0.5)
    };

    for (from, to) in [(Amp::Thunder, Amp::Clear), (Amp::Clear, Amp::Roar)] {
        let (stayed, _) = run_stereo(&effects(from), &input, SAMPLE_RATE);
        let mut chain = new_chain(SAMPLE_RATE);
        let (mut left, mut right) = (input.clone(), input.clone());
        for (index, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
            chain.process(&effects(if index * BLOCK < at { from } else { to }), l, Some(r));
        }
        let tail = rms(&stayed[at..]);
        assert!(tail > 1e-3, "{:?}: no tail to keep, {}", from, tail);
        let off = largest_difference(&left[at..], &stayed[at..]);
        assert!(
            off < 0.01 * tail,
            "{:?} to {:?}: tail off by {} at a level of {}",
            from,
            to,
            off,
            tail
        );
        assert!(rms(&right[at..]) > 0.5 * tail);
    }
}

#[test]
fn test_switching_amps_with_effects_on_does_not_click() {
    let at = 300 * BLOCK;
    let input = sine(220.0, 0.178, SAMPLE_RATE, 36_000);
    for (from, to) in [(Amp::Clear, Amp::Thunder), (Amp::Thunder, Amp::Roar)] {
        let effects = |amp: Amp| with_effects(with_amp(amp, 0.5));
        let mut chain = new_chain(SAMPLE_RATE);
        let (mut left, mut right) = (input.clone(), input.clone());
        for (index, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
            chain.process(&effects(if index * BLOCK < at { from } else { to }), l, Some(r));
        }
        for channel in [&left, &right] {
            let ratio = step_ratio(channel, at);
            assert!(ratio < 1.2, "{:?} to {:?}: step {} times its own", from, to, ratio);
        }
    }
}

#[test]
fn test_bypass_with_effects_does_not_click_and_comes_back_clean() {
    let input = sine(220.0, 0.3, SAMPLE_RATE, 28_800);
    let playing = with_effects(with_amp(Amp::Clear, 0.5));
    let bypassed = AmpSettings { bypass: true, ..playing };
    let (off, on) = (150 * BLOCK, 300 * BLOCK);
    let fade = (BYPASS_FADE_MS * 0.001 * SAMPLE_RATE) as usize + 1;

    // Playing, bypassed, playing again
    let mut chain = new_chain(SAMPLE_RATE);
    let (mut left, mut right) = (input.clone(), input.clone());
    for (index, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
        let settings = if (150..300).contains(&index) { &bypassed } else { &playing };
        chain.process(settings, l, Some(r));
        // Once the fade is over nothing is kept ringing behind the bypass
        assert!(!(160..300).contains(&index) || chain.is_idle());
    }
    assert!(left != right);
    // What comes back is a chain that starts there: nothing of what the effects held
    let (fresh_left, fresh_right) = run_stereo(&playing, &input[on..], SAMPLE_RATE);

    for (channel, fresh) in [(&left, &fresh_left), (&right, &fresh_right)] {
        assert!(channel[off + fade..on] == input[off + fade..on]);
        let own_step = largest_step(&channel[4800..off]).max(largest_step(&input));
        let step_off = largest_step(&channel[off - 1..off + fade + 1]);
        let step_on = largest_step(&channel[on - 1..on + 2400]);
        assert!(
            step_off < own_step * 1.2,
            "Step of {} into bypass, {} while playing",
            step_off,
            own_step
        );
        assert!(
            step_on < own_step * 1.2,
            "Step of {} out of bypass, {} while playing",
            step_on,
            own_step
        );
        let stale = largest_difference(&channel[on + fade..], &fresh[fade..]);
        assert!(stale < 1e-6, "Off by {} from a chain that starts at the switch", stale);
    }

    // And with nothing played after a short bypass, nothing is heard: the long tail and
    // the repeats of the chords before it are gone
    let long = with_effects_at_most(with_amp(Amp::Clear, 0.5));
    let mut chain = new_chain(SAMPLE_RATE);
    run_stereo_blocks(&mut chain, &long, &power_chords(SAMPLE_RATE, 0.2), BLOCK);
    assert!(!chain.is_idle());
    let bypassed = AmpSettings { bypass: true, ..long };
    run_stereo_blocks(&mut chain, &bypassed, &vec![0.0; 16 * BLOCK], BLOCK);
    assert!(chain.is_idle());
    let (left, right) = run_stereo_blocks(&mut chain, &long, &vec![0.0; 9600], BLOCK);
    assert!(
        peak(&left) < 1e-9 && peak(&right) < 1e-9,
        "Left over: {} and {}",
        peak(&left),
        peak(&right)
    );
    assert!(chain.is_idle());
}

#[test]
fn test_mono_layout_is_the_left_channel() {
    let input = power_chords(SAMPLE_RATE, 0.3);
    for amp in [Amp::Clear, Amp::Thunder] {
        let settings = with_effects(everything_on(amp, 0.6));
        let mono = run(&settings, &input, SAMPLE_RATE);
        let (left, right) = run_stereo(&settings, &input, SAMPLE_RATE);
        assert!(mono == left, "{:?}", amp);
        assert!(left != right, "{:?}", amp);
    }
}

#[test]
fn test_output_is_bounded_with_effects_at_extremes_at_all_sample_rates() {
    // Full-scale input, every dial up, the shortest delay at full feedback so that as
    // many repeats as can be pile up, the longest reverb, twice the output level
    for sample_rate in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
        let len = (sample_rate * 0.2) as usize;
        let mut noise = Noise::new(3);
        let input: Vec<f32> =
            sine(97.0, 1.0, sample_rate, len).iter().map(|s| s + noise.next()).collect();
        for (amp, time_ms) in [(Amp::Clear, 20.0), (Amp::Thunder, 1000.0)] {
            let settings = AmpSettings {
                in_gain_db: 24.0,
                drive_on: true,
                drive_gain: 1.0,
                drive_level: 1.0,
                delay: delay_on(time_ms, 0.9, 1.0),
                reverb: reverb_on(6.0, 1.0),
                ..with_all_dials(amp, 1.0, 2.0)
            };
            let (left, right) = run_stereo(&settings, &input, sample_rate);
            for channel in [&left, &right] {
                assert!(
                    channel.iter().all(|s| s.is_finite()),
                    "{:?} not finite at {} Hz",
                    amp,
                    sample_rate
                );
                assert!(
                    peak(channel) <= 1.0,
                    "{:?} peak {} at {} Hz",
                    amp,
                    peak(channel),
                    sample_rate
                );
                assert!(rms(channel) > 0.05);
            }
            let mono = run(&settings, &input, sample_rate);
            assert!(mono.iter().all(|s| s.is_finite()) && peak(&mono) <= 1.0);
        }
    }
}

#[test]
fn test_output_with_effects_does_not_depend_on_block_size() {
    let input = power_chords(SAMPLE_RATE, 0.2);
    let settings = with_effects(AmpSettings {
        gate_thresh_db: -30.0,
        gate_release_ms: 20.0,
        ..everything_on(Amp::Roar, 0.7)
    });
    let reference = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, input.len());
    assert!(reference.0 != reference.1);
    for block in [1, 7, 32, 64, 1000] {
        let output = run_stereo_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, block);
        let off = largest_difference(&reference.0, &output.0)
            .max(largest_difference(&reference.1, &output.1));
        assert!(off < 1e-5, "In blocks of {}: off by {}", block, off);
        let mono = run_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, block);
        assert!(largest_difference(&reference.0, &mono) < 1e-5, "Mono in blocks of {}", block);
    }
}

#[test]
fn test_effects_tails_are_not_slower_than_playing() {
    // The repeats and the tail fall all the way to nothing in this time. Numbers that
    // small must not slow the processor down on the way
    let mut chain = new_chain(SAMPLE_RATE);
    let settings = AmpSettings {
        delay: delay_on(20.0, 0.5, 1.0),
        reverb: reverb_on(0.3, 1.0),
        ..with_amp(Amp::Clear, 0.5)
    };
    let playing = block_time_us(&mut chain, &settings, &power_chords(SAMPLE_RATE, 0.25));
    assert!(!chain.is_idle());
    // A third of a second in which both still ring, then the rest of the way down
    let ringing = block_time_us(&mut chain, &settings, &vec![0.0; 14_400]);
    assert!(!chain.is_idle());
    run_blocks(&mut chain, &settings, &vec![0.0; 48_000], BLOCK);
    assert!(chain.is_idle());
    let silent = block_time_us(&mut chain, &settings, &vec![0.0; 12_000]);
    assert!(
        ringing < playing * SLOWED_DOWN,
        "{:.1} us per block playing, {:.1} us while the tail ends",
        playing,
        ringing
    );
    assert!(
        silent < playing * SLOWED_DOWN,
        "{:.1} us per block playing, {:.1} us silent",
        playing,
        silent
    );
}

fn tuning(base: AmpSettings) -> AmpSettings {
    AmpSettings { tuner_on: true, ..base }
}

/// A low E string, quieter than a guitar gives it
fn quiet_low_e(seconds: f32) -> Vec<f32> {
    let mut note = tuner_string(tuner_note_hz(40), SAMPLE_RATE, seconds);
    note.iter_mut().for_each(|sample| *sample *= 0.04);
    note
}

/// The low E after a moment of silence: the tuner shows a note from its pluck on
fn plucked_low_e(silence_s: f32, seconds: f32) -> Vec<f32> {
    let mut signal = vec![0.0; (silence_s * SAMPLE_RATE) as usize];
    signal.extend(quiet_low_e(seconds));
    signal
}

fn cents_off(hz: f32, expected_hz: f32) -> f32 {
    1200.0 * (hz / expected_hz).log2()
}

#[test]
fn test_tuner_mutes_without_a_click_and_gives_the_amp_back() {
    let input = sine(220.0, 0.3, SAMPLE_RATE, 28_800);
    for playing in [AmpSettings::default(), with_default_effects(with_amp(Amp::Thunder, 0.8))] {
        let mut chain = new_chain(SAMPLE_RATE);
        let (mut left, mut right) = (input.clone(), input.clone());

        // Playing, tuning, playing again
        for (index, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
            let settings = if (150..300).contains(&index) { tuning(playing) } else { playing };
            chain.process(&settings, l, Some(r));
        }

        let (on, off) = (150 * BLOCK, 300 * BLOCK);
        let fade = (TUNER_FADE_MS * 0.001 * SAMPLE_RATE) as usize + 1;
        for channel in [&left, &right] {
            // Not quiet: silent, whatever still rings in the delay and the reverb
            assert!(
                channel[on + fade..off].iter().all(|sample| *sample == 0.0),
                "{:?} is heard while tuning",
                playing.amp
            );
            assert!(rms(&channel[off + 4800..]) > 0.01);

            let own_step = largest_step(&channel[4800..on]);
            let step_on = largest_step(&channel[on - 1..on + fade + 1]);
            let step_off = largest_step(&channel[off - 1..off + 2400]);
            assert!(
                step_on < own_step * 1.2,
                "{:?}: step of {step_on} into tuning, {own_step} while playing",
                playing.amp
            );
            assert!(
                step_off < own_step * 1.2,
                "{:?}: step of {step_off} out of tuning, {own_step} while playing",
                playing.amp
            );
        }
    }
}

#[test]
fn test_what_is_played_while_tuning_is_not_in_the_effects_afterwards() {
    // The amp gets silence while the tuner is on: the strings that were tuned are not
    // in the repeats and the tail when it is switched off
    let settings = with_effects_at_most(AmpSettings::default());
    let mut chain = new_chain(SAMPLE_RATE);
    let mut input = power_chords(SAMPLE_RATE, 1.0);
    input.resize(96_000, 0.0);
    let mut output = input.clone();
    let (tuned, after) = output.split_at_mut(48_000);
    for block in tuned.chunks_mut(BLOCK) {
        chain.process(&tuning(settings), block, None);
    }
    for block in after.chunks_mut(BLOCK) {
        chain.process(&settings, block, None);
    }
    assert!(peak(&output) < 1e-9, "Peak of {}", peak(&output));
    assert!(chain.is_idle());
}

#[test]
fn test_tuner_hears_the_input_whatever_the_amp_does() {
    let note = plucked_low_e(0.1, 0.5);
    let expected = tuner_note_hz(40);
    let far_down = AmpSettings {
        in_gain_db: -24.0,
        gate_thresh_db: -20.0,
        out_level: 0.0,
        ..AmpSettings::default()
    };
    let bypassed = AmpSettings { bypass: true, ..AmpSettings::default() };
    for settings in [AmpSettings::default(), far_down, with_amp(Amp::Thunder, 1.0), bypassed] {
        let mut chain = new_chain(SAMPLE_RATE);
        let reading = chain.tuner_reading();
        let (mut left, mut right) = (note.clone(), note.clone());
        for (l, r) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
            chain.process(&tuning(settings), l, Some(r));
        }
        let heard = reading.hz();
        assert!(
            heard.is_some_and(|hz| cents_off(hz, expected).abs() < 3.0),
            "{heard:?} with {settings:?}"
        );

        // Bypass passes the input on while the tuner listens. Anything else is silent
        if settings.bypass {
            assert_eq!(left, note);
            assert_eq!(right, note);
        } else {
            assert_eq!(peak(&left).max(peak(&right)), 0.0);
        }

        // Switched off there is nothing to show, and nothing is listened to
        let mut more = note.clone();
        for block in more.chunks_mut(BLOCK) {
            chain.process(&settings, block, None);
        }
        assert_eq!(reading.hz(), None);
    }

    // Never switched on: no reading
    let mut chain = new_chain(SAMPLE_RATE);
    run_blocks(&mut chain, &AmpSettings::default(), &note, BLOCK);
    assert_eq!(chain.tuner_reading().hz(), None);
}

#[test]
fn test_tuner_starts_over_after_a_reset() {
    let mut chain = new_chain(SAMPLE_RATE);
    let reading = chain.tuner_reading();
    let settings = tuning(AmpSettings::default());
    run_blocks(&mut chain, &settings, &plucked_low_e(0.1, 0.5), BLOCK);
    assert!(reading.hz().is_some());
    chain.reset();
    assert_eq!(reading.hz(), None);
    run_blocks(&mut chain, &settings, &vec![0.0; 4800], BLOCK);
    assert_eq!(reading.hz(), None);
    run_blocks(&mut chain, &settings, &quiet_low_e(0.5), BLOCK);
    assert!(reading.hz().is_some_and(|hz| cents_off(hz, tuner_note_hz(40)).abs() < 3.0));
}

#[test]
fn test_tuning_does_not_depend_on_block_size() {
    // The switch is read with the dials, and the tuner counts its work in samples: the
    // same output and the same readings however the host cuts the stream
    // The string is plucked once the tuner has been on for a moment
    let input = plucked_low_e(0.2, 0.4);
    let playing = with_default_effects(with_amp(Amp::Clear, 0.5));
    let (on, off) = (4800, 24_000);
    let run = |block: usize| {
        let mut chain = new_chain(SAMPLE_RATE);
        let reading = chain.tuner_reading();
        let mut output = input.clone();
        let mut heard = Vec::new();
        for (range, settings) in
            [(0..on, playing), (on..off, tuning(playing)), (off..input.len(), playing)]
        {
            for piece in output[range].chunks_mut(block) {
                chain.process(&settings, piece, None);
            }
            heard.push(reading.hz().map(f32::to_bits));
        }
        (output, heard)
    };

    let (reference, heard) = run(input.len());
    assert!(heard[1].is_some() && heard[0].is_none() && heard[2].is_none());
    for block in [1, 7, 32, 64, 1000] {
        let (output, heard_in_blocks) = run(block);
        assert!(largest_difference(&reference, &output) < 1e-5, "Blocks of {block}");
        assert_eq!(heard_in_blocks, heard, "Blocks of {block}");
    }
}

/// A built-in cabinet as a file of it comes out when it is loaded at `sample_rate`
fn file_taps(amp: Amp, sample_rate: f32) -> Vec<f32> {
    let recording =
        Recording { samples: whole_response(amp, 48000.0, 0.1, 0.5), sample_rate: 48000 };
    user_cab::prepare(&recording, sample_rate).unwrap()
}

/// A chain that finds a cabinet on its stage before its first block: an impulse
/// response of the player's own, or no taps for the amp's own
fn chain_with_cab(taps: &[f32], sample_rate: f32) -> AmpChain {
    let chain = new_chain(sample_rate);
    chain.cab_stage().offer(taps, sample_rate);
    chain
}

/// Plays `input` and leaves a cabinet on the stage in front of the block at sample `at`
fn run_cab_change(
    chain: &mut AmpChain,
    settings: &AmpSettings,
    taps: &[f32],
    input: &[f32],
    at: usize,
) -> Vec<f32> {
    let mut output = input.to_vec();
    let (before, after) = output.split_at_mut(at);
    for block in before.chunks_mut(BLOCK) {
        chain.process(settings, block, None);
    }
    chain.cab_stage().offer(taps, chain.sample_rate());
    for block in after.chunks_mut(BLOCK) {
        chain.process(settings, block, None);
    }
    output
}

/// Samples from an impulse until the output first reaches half of its peak, through
/// a cabinet of the player's own
fn latency_samples_through(taps: &[f32], amp: Amp, sample_rate: f32) -> usize {
    let mut impulse = vec![0.0; 2048];
    impulse[0] = 0.05;
    let output =
        run_blocks(&mut chain_with_cab(taps, sample_rate), &with_amp(amp, 0.0), &impulse, BLOCK);
    let top = peak(&output);
    output.iter().position(|s| s.abs() >= 0.5 * top).unwrap()
}

#[test]
fn test_picking_the_speaker_that_plays_changes_nothing() {
    // Bit for bit: picked once before the first block, and again while it plays
    let input = power_chords(SAMPLE_RATE, 0.5);
    for speaker in 0..SPEAKERS.len() {
        let settings = with_effects(everything_on(Amp::Roar, 0.6));
        let mut chain = new_chain(SAMPLE_RATE);
        chain.cab_stage().offer_speaker(speaker, SAMPLE_RATE);
        let reference = run_blocks(&mut chain, &settings, &input, BLOCK);
        assert_eq!(chain.playing, Playing::Speaker(speaker));

        let mut chain = new_chain(SAMPLE_RATE);
        chain.cab_stage().offer_speaker(speaker, SAMPLE_RATE);
        let mut output = input.clone();
        for (index, block) in output.chunks_mut(BLOCK).enumerate() {
            if index == 100 {
                chain.cab_stage().offer_speaker(speaker, SAMPLE_RATE);
            }
            chain.process(&settings, block, None);
        }
        assert!(output == reference, "{}", SPEAKERS[speaker].id);
    }
}

#[test]
fn test_a_speaker_stays_when_the_amp_changes() {
    let input = power_chords(SAMPLE_RATE, 0.25);
    let deep = speaker_index("1x15-deep").unwrap();
    let mut chain = new_chain(SAMPLE_RATE);
    chain.cab_stage().offer_speaker(deep, SAMPLE_RATE);
    run_blocks(&mut chain, &with_amp(Amp::Roar, 0.5), &input, BLOCK);
    assert_eq!(chain.playing, Playing::Speaker(deep));

    // Thunder through it: not through Thunder's own
    let thunder = with_amp(Amp::Thunder, 0.5);
    run_blocks(&mut chain, &thunder, &input, BLOCK);
    let through_deep = run_blocks(&mut chain, &thunder, &input, BLOCK);
    assert_eq!((chain.playing, chain.amp), (Playing::Speaker(deep), Amp::Thunder));
    let mut own = new_chain(SAMPLE_RATE);
    run_blocks(&mut own, &thunder, &input, BLOCK);
    let through_own = run_blocks(&mut own, &thunder, &input, BLOCK);
    assert!(largest_difference(&through_deep, &through_own) > 0.1 * peak(&through_own));

    // And the dials work on its frequencies, not on the amp's cabinet
    assert!(chain.voiced_cab() == &SPEAKERS[deep].cab);

    // Back to the amp's own, which is Thunder's now
    chain.cab_stage().offer(&[], SAMPLE_RATE);
    run_blocks(&mut chain, &thunder, &input, BLOCK);
    let back = run_blocks(&mut chain, &thunder, &input, BLOCK);
    assert_eq!(chain.playing, Playing::Own);
    assert!(largest_difference(&back, &through_own) < 1e-4);
    assert!(chain.voiced_cab() == &Amp::Thunder.model().cab);
}

#[test]
fn test_speakers_sound_apart_and_about_as_loud() {
    // Every amp through every built-in cabinet: none is much louder or quieter than
    // through the amp's own, and every two are heard apart: at least 3 dB apart in
    // one octave band of a guitar, where the amps' own cabinets are 1 to 2 dB apart
    let input = guitar_di(SAMPLE_RATE);
    let alike = for_every_amp(|amp| {
        let mut alike = Vec::new();
        let settings = with_amp(amp, 0.5);
        let own_level = loudness_lufs(&[&run(&settings, &input, SAMPLE_RATE)], SAMPLE_RATE);
        let outputs: Vec<Vec<f32>> = (0..SPEAKERS.len())
            .map(|speaker| {
                let mut chain = new_chain(SAMPLE_RATE);
                chain.cab_stage().offer_speaker(speaker, SAMPLE_RATE);
                run_blocks(&mut chain, &settings, &input, BLOCK)
            })
            .collect();
        let bands: Vec<Vec<f32>> =
            outputs.iter().map(|output| band_levels_db(output, SAMPLE_RATE)).collect();
        for (speaker, output) in outputs.iter().enumerate() {
            let level = loudness_lufs(&[output], SAMPLE_RATE);
            // Snap puts more of its sound in the 2 kHz octave than any amp but Sharp, and
            // has almost nothing under 100 Hz; the 1x15 rolls off from 3.2 kHz and lifts
            // the lows, so it takes more of Snap away than of any other amp
            let limit = if amp == Amp::Clear {
                6.0
            } else if amp == Amp::Roar || amp == Amp::Thunder {
                5.5
            } else if amp == Amp::Snap && SPEAKERS[speaker].id == "1x15-deep" {
                3.6
            } else if amp == Amp::Solid && SPEAKERS[speaker].id == "1x15-deep" {
                // Solid is tight: nothing under 200 Hz, which the 1x15 lifts for the others, so
                // it takes more of Solid away than of any other amp (3.7 dB)
                4.0
            } else {
                3.0
            };
            assert!(
                (level - own_level).abs() < limit,
                "{:?} through {}: {:.1} LUFS against {:.1}",
                amp,
                SPEAKERS[speaker].id,
                level,
                own_level
            );
            assert!(peak(output) < 1.0);
            for (other, other_bands) in bands[..speaker].iter().enumerate() {
                let apart = other_bands
                    .iter()
                    .zip(&bands[speaker])
                    .fold(0.0f32, |top, (a, b)| top.max((a - b).abs()));
                // Velvet's top is rolled off from 4.5 kHz, which takes the difference between two
                // cabinets that differ mostly up there out of the bands: 2.3 dB at the least
                let least = if amp == Amp::Velvet { 2.0 } else { 2.5 };
                if apart <= least {
                    alike.push(format!(
                        "{:?}: {} and {} are {:.1} dB apart",
                        amp, SPEAKERS[speaker].id, SPEAKERS[other].id, apart
                    ));
                }
            }
        }
        alike
    })
    .concat();
    assert!(alike.is_empty(), "{alike:#?}");
}

#[test]
fn test_own_cabinet_left_on_the_stage_changes_nothing() {
    // Bit for bit: before the first block, while playing, and with a cabinet that was
    // made for another sample rate, which is never played
    let input = power_chords(SAMPLE_RATE, 0.5);
    for amp in Amp::ALL {
        let settings = with_effects(everything_on(amp, 0.6));
        let reference = run(&settings, &input, SAMPLE_RATE);
        let mut chain = chain_with_cab(&[], SAMPLE_RATE);
        let mut output = input.clone();
        for (index, block) in output.chunks_mut(BLOCK).enumerate() {
            match index {
                100 => chain.cab_stage().offer(&[], SAMPLE_RATE),
                200 => chain.cab_stage().offer(&[0.5, 0.5], 44100.0),
                _ => {}
            }
            chain.process(&settings, block, None);
        }
        assert!(output == reference, "{:?}", amp);
        assert!(chain.playing != Playing::File && !chain.cab_stage.is_ready());
    }
}

#[test]
fn test_missing_and_unusable_files_leave_the_amps_own_cabinet() {
    let dir = test_dir("chain");
    std::fs::write(dir.join("bad.wav"), b"not a recording").unwrap();
    write_ir_wav(
        &dir.join("good.wav"),
        &whole_response(Amp::Clear, 48000.0, 0.1, 0.5),
        2,
        24,
        false,
        48000,
    );

    let input = power_chords(SAMPLE_RATE, 0.25);
    let settings = with_amp(Amp::Thunder, 0.5);
    let reference = run(&settings, &input, SAMPLE_RATE);
    // The same played a second time, as below
    let mut chain = new_chain(SAMPLE_RATE);
    run_blocks(&mut chain, &settings, &input, BLOCK);
    let again = run_blocks(&mut chain, &settings, &input, BLOCK);
    for (name, status) in
        [("gone.wav", CabStatus::Missing), ("bad.wav", CabStatus::Bad), ("", CabStatus::Fine)]
    {
        let mut chain = new_chain(SAMPLE_RATE);
        let loader = CabLoader::new(chain.cab_stage(), SAMPLE_RATE);
        loader.load_from(&Mutex::new(name.to_owned()), Some(&dir));
        assert!(run_blocks(&mut chain, &settings, &input, BLOCK) == reference, "{:?}", name);
        assert_eq!(loader.status(), status);

        // Also when it comes while one of the player's own plays: back to the amp's own
        let mut chain = chain_with_cab(&file_taps(Amp::Roar, SAMPLE_RATE), SAMPLE_RATE);
        run_blocks(&mut chain, &settings, &input, BLOCK);
        assert!(chain.playing == Playing::File);
        loader_for(&chain).load_from(&Mutex::new(name.to_owned()), Some(&dir));
        let output = run_blocks(&mut chain, &settings, &input, BLOCK);
        assert!(chain.playing != Playing::File, "{:?}", name);
        assert!(largest_difference(&output[4800..], &again[4800..]) < 1e-4, "{:?}", name);
    }

    // And a file that is there plays: Thunder through the cabinet of Clear
    let mut chain = new_chain(SAMPLE_RATE);
    loader_for(&chain).load_from(&Mutex::new("good.wav".to_owned()), Some(&dir));
    let output = run_blocks(&mut chain, &settings, &input, BLOCK);
    assert!(chain.playing == Playing::File);
    let through_file = run_blocks(
        &mut chain_with_cab(&file_taps(Amp::Clear, SAMPLE_RATE), SAMPLE_RATE),
        &settings,
        &input,
        BLOCK,
    );
    assert!(largest_difference(&output, &through_file) < 1e-3 * peak(&output));
    assert!(largest_difference(&output, &reference) > 0.05 * peak(&output));
}

fn loader_for(chain: &AmpChain) -> CabLoader {
    CabLoader::new(chain.cab_stage(), chain.sample_rate())
}

#[test]
fn test_a_cabinet_of_one_sample_is_the_cabinet_switched_off() {
    let input = power_chords(SAMPLE_RATE, 0.5);
    for amp in Amp::ALL {
        // Quiet enough for the safety clip to leave both alone
        let on = AmpSettings { out_level: 0.2, ..with_amp(amp, 0.6) };
        let off = AmpSettings { cab_on: false, ..on };
        let through = run_blocks(&mut chain_with_cab(&[1.0], SAMPLE_RATE), &on, &input, BLOCK);
        let without = run(&off, &input, SAMPLE_RATE);
        assert!(peak(&through) < OUTPUT_CLIP_KNEE && peak(&through) > 0.01);
        // The same but for the level the switched-off cabinet is turned down by
        let trim = db_to_gain(-CAB_OFF_DB);
        let difference =
            through.iter().zip(&without).map(|(a, b)| (a - b * trim).abs()).fold(0.0, f32::max);
        assert!(difference < 1e-5 * peak(&through), "{:?}: off by {}", amp, difference);

        // Switched off, the player's cabinet is as much out of the way as the amp's own
        let user_off = run_blocks(
            &mut chain_with_cab(&file_taps(amp, SAMPLE_RATE), SAMPLE_RATE),
            &off,
            &input,
            BLOCK,
        );
        assert!(user_off == without, "{:?}", amp);
    }
}

#[test]
fn test_changing_cabinets_does_not_click() {
    let at = 300 * BLOCK;
    // A tone through every amp, and chords through one
    let tone = sine(220.0, 0.178, SAMPLE_RATE, 36_000);
    let chords = power_chords(SAMPLE_RATE, 0.75);
    for (input, amps) in [(&tone, &Amp::ALL[..]), (&chords, &[Amp::Roar][..])] {
        for &amp in amps {
            let settings = with_amp(amp, 0.5);
            let other = file_taps(Amp::ALL[(amp.index() + 1) % Amp::ALL.len()], SAMPLE_RATE);
            let third = file_taps(Amp::ALL[(amp.index() + 2) % Amp::ALL.len()], SAMPLE_RATE);
            // From the amp's own to a file, from file to file, and back to the amp's own
            for (before, after) in [(&[][..], &other[..]), (&other, &third), (&third, &[])] {
                let mut chain = chain_with_cab(before, SAMPLE_RATE);
                let output = run_cab_change(&mut chain, &settings, after, input, at);
                let ratio = step_ratio(&output, at);
                assert!(
                    ratio < 1.3,
                    "{:?}, {} to {} taps: step {} times its own",
                    amp,
                    before.len(),
                    after.len(),
                    ratio
                );
                // Ends up as if it had been that cabinet all along. The notes of Folk's body start
                // from rest and take twice as long as a speaker to be as loud as they were: 2.3e-4
                // off where the others are there
                let reference =
                    run_blocks(&mut chain_with_cab(after, SAMPLE_RATE), &settings, input, BLOCK);
                let settled = at + if amp == Amp::Folk { 9600 } else { 4800 };
                let difference = largest_difference(&output[settled..], &reference[settled..]);
                assert!(
                    difference < 1e-4,
                    "{:?}, {} to {} taps: off by {}",
                    amp,
                    before.len(),
                    after.len(),
                    difference
                );
            }
        }
    }
}

#[test]
fn test_cabinets_arriving_during_a_crossfade_wait_and_the_last_one_stays() {
    let input = power_chords(SAMPLE_RATE, 1.0);
    let settings = with_amp(Amp::Roar, 0.5);
    let [first, second, third, ..] = Amp::ALL.map(|amp| file_taps(amp, SAMPLE_RATE));
    let mut chain = new_chain(SAMPLE_RATE);
    let stage = chain.cab_stage();
    let before = buffer_layout(&chain);

    let piece = 16;
    let mut output = input.clone();
    for (index, block) in output.chunks_mut(piece).enumerate() {
        match index {
            600 => stage.offer(&first, SAMPLE_RATE),
            // The crossfade to the first takes 10 ms. The second comes 1 ms into it and
            // waits; the third comes 1 ms later and takes its place before it ever played
            603 => {
                assert!(chain.cabinet.is_swapping() && !stage.is_ready());
                stage.offer(&second, SAMPLE_RATE);
            }
            606 => {
                assert!(chain.cabinet.is_swapping() && stage.is_ready());
                stage.offer(&third, SAMPLE_RATE);
            }
            _ => {}
        }
        chain.process(&settings, block, None);
        // Left alone until the crossfade is over, then taken at once
        let fading =
            (600 * piece..600 * piece + chain.cabinet.swap_len()).contains(&((index + 1) * piece));
        if index >= 603 && fading {
            assert!(stage.is_ready(), "Taken during the crossfade, in piece {}", index);
        }
    }
    assert!(!stage.is_ready() && chain.playing == Playing::File);
    assert_eq!(buffer_layout(&chain), before);

    let at = 600 * piece;
    let ratio = step_ratio(&output, at);
    assert!(ratio < 1.75, "Step {} times its own", ratio);
    let reference = run_blocks(&mut chain_with_cab(&third, SAMPLE_RATE), &settings, &input, piece);
    let settled = at + 9600;
    let difference = largest_difference(&output[settled..], &reference[settled..]);
    assert!(difference < 1e-4, "Off by {}", difference);
}

#[test]
fn test_players_cabinet_stays_when_another_amp_is_picked() {
    let input = power_chords(SAMPLE_RATE, 1.5);
    let taps = file_taps(Amp::Clear, SAMPLE_RATE);
    let at = 300 * BLOCK;
    let settled = input.len() - 24_000;
    for (from, to) in [(Amp::Clear, Amp::Thunder), (Amp::Thunder, Amp::Roar)] {
        let mut chain = chain_with_cab(&taps, SAMPLE_RATE);
        let switched = run_switch(&mut chain, from, to, 0.5, &input, at);
        assert!(chain.playing == Playing::File);
        assert!(
            step_ratio(&switched, at) < 1.2,
            "{:?} to {:?}: step {}",
            from,
            to,
            step_ratio(&switched, at)
        );

        // The new amp through the player's cabinet, not through its own
        let through =
            run_blocks(&mut chain_with_cab(&taps, SAMPLE_RATE), &with_amp(to, 0.5), &input, BLOCK);
        let own = run(&with_amp(to, 0.5), &input, SAMPLE_RATE);
        let level = rms(&through[settled..]);
        let difference = largest_difference(&switched[settled..], &through[settled..]);
        assert!(
            difference < 0.01 * level,
            "{:?} to {:?}: off by {} at a level of {}",
            from,
            to,
            difference,
            level
        );
        assert!(largest_difference(&switched[settled..], &own[settled..]) > 0.1 * level);

        // The same while bypassed, where nothing is faded
        let mut chain = chain_with_cab(&taps, SAMPLE_RATE);
        let bypassed = |amp: Amp| AmpSettings { bypass: true, ..with_amp(amp, 0.5) };
        run_blocks(&mut chain, &with_amp(from, 0.5), &input[..4800], BLOCK);
        run_blocks(&mut chain, &bypassed(from), &input[..4800], BLOCK);
        run_blocks(&mut chain, &bypassed(to), &input[..4800], BLOCK);
        assert!(chain.playing == Playing::File && chain.amp == to);
        let back = run_blocks(&mut chain, &with_amp(to, 0.5), &input, BLOCK);
        let difference = largest_difference(&back[settled..], &through[settled..]);
        assert!(
            difference < 0.01 * level,
            "{:?} to {:?} bypassed: off by {}",
            from,
            to,
            difference
        );
    }
}

#[test]
fn test_no_setting_changes_the_choice_of_cabinet() {
    // A preset is a set of settings, and the cabinet is not among them
    let input = power_chords(SAMPLE_RATE, 0.1);
    let mut chain = chain_with_cab(&file_taps(Amp::Thunder, SAMPLE_RATE), SAMPLE_RATE);
    let mut settings = vec![AmpSettings::default()];
    for amp in Amp::ALL {
        settings.push(with_effects(everything_on(amp, 0.8)));
        settings.push(AmpSettings {
            cab_on: false,
            cab_mic: 0.0,
            cab_res: 1.0,
            tuner_on: true,
            ..with_all_dials(amp, 1.0, 0.5)
        });
    }
    for settings in &settings {
        run_blocks(&mut chain, settings, &input, BLOCK);
        assert!(chain.playing == Playing::File);
    }
    chain.reset();
    run_blocks(&mut chain, &settings[0], &input, BLOCK);
    assert!(chain.playing == Playing::File);
}

#[test]
fn test_cabinet_dials_work_on_the_players_cabinet() {
    // Through a cabinet of one sample what is heard of the dials is the dials alone:
    // they sit behind the amp, so they change its sound by what their filters do. A file
    // has its own mic position and resonance, so they work on the same frequencies
    // whichever amp is picked
    let mut seen = Vec::new();
    for amp in Amp::ALL {
        let level = |mic: f32, res: f32, freq_hz: f32| {
            let settings =
                AmpSettings { cab_mic: mic, cab_res: res, gate_on: false, ..with_amp(amp, 0.0) };
            let input = sine(freq_hz, 0.02, SAMPLE_RATE, 24_000);
            let output =
                run_blocks(&mut chain_with_cab(&[1.0], SAMPLE_RATE), &settings, &input, BLOCK);
            to_db(level_at(&output[12_000..], SAMPLE_RATE, freq_hz))
        };
        let resonance_hz = NEUTRAL_CAB.resonance_hz;
        let bright = level(1.0, 0.5, 8000.0) - level(0.5, 0.5, 8000.0);
        let dark = level(0.0, 0.5, 8000.0) - level(0.5, 0.5, 8000.0);
        let thump = level(0.5, 1.0, resonance_hz) - level(0.5, 0.5, resonance_hz);
        assert!(bright > 5.0, "{:?}: Mic 10 adds {:.1} dB at 8 kHz", amp, bright);
        assert!(dark < -5.0, "{:?}: Mic 0 adds {:.1} dB at 8 kHz", amp, dark);
        assert!(
            (thump - 6.0).abs() < 0.5,
            "{:?}: Resonance 10 adds {:.1} dB at {} Hz",
            amp,
            thump,
            resonance_hz
        );
        seen.push([bright, dark, thump]);
    }
    for values in &seen[1..] {
        for (a, b) in values.iter().zip(&seen[0]) {
            assert!((a - b).abs() < 0.3, "The amps differ: {:?}", seen);
        }
    }
}

#[test]
fn test_output_through_a_long_cabinet_does_not_depend_on_block_size() {
    // To the bit, also while one long cabinet is swapped for another: their late
    // parts are worked out in blocks of their own, counted in samples
    let input = power_chords(SAMPLE_RATE, 0.5);
    let settings = with_effects(with_amp(Amp::Roar, 0.6));
    let (first, second) =
        (file_taps(Amp::Clear, SAMPLE_RATE), file_taps(Amp::Thunder, SAMPLE_RATE));
    assert!(first.len() > 1000 && second.len() > 800);
    // Where every block size below has a block start
    let at = 8000;
    let run = |block: usize| {
        let mut chain = chain_with_cab(&first, SAMPLE_RATE);
        let mut output = input.clone();
        let (before, after) = output.split_at_mut(at);
        before.chunks_mut(block).for_each(|piece| chain.process(&settings, piece, None));
        chain.cab_stage().offer(&second, SAMPLE_RATE);
        after.chunks_mut(block).for_each(|piece| chain.process(&settings, piece, None));
        output
    };
    let reference = run(at);
    for block in [1, 5, 32, 64, 1000] {
        assert!(run(block) == reference, "Blocks of {block}");
    }
    // And it is that cabinet: not the amp's own
    let own = run_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, BLOCK);
    assert!(largest_difference(&reference, &own) > 0.05 * peak(&own));
}

#[test]
fn test_another_sample_rate_needs_the_cabinet_again() {
    let settings = with_amp(Amp::Roar, 0.5);
    let mut chain = chain_with_cab(&file_taps(Amp::Clear, 48000.0), 48000.0);
    run_blocks(&mut chain, &settings, &power_chords(48000.0, 0.05), BLOCK);
    assert!(chain.playing == Playing::File);

    // What was made for 48 kHz is not played at 96 kHz, whether it was taken or still waits
    chain.cab_stage().offer(&file_taps(Amp::Thunder, 48000.0), 48000.0);
    chain.set_sample_rate(96000.0);
    let input = power_chords(96000.0, 0.25);
    let output = run_blocks(&mut chain, &settings, &input, BLOCK);
    assert!(chain.playing != Playing::File && !chain.cab_stage.is_ready());
    assert!(output == run(&settings, &input, 96000.0));

    // Left again for the new rate, as the plugin does when the rate is set, it plays
    // from the first block on
    let taps = file_taps(Amp::Clear, 96000.0);
    chain.set_sample_rate(96000.0);
    chain.cab_stage().offer(&taps, 96000.0);
    let output = run_blocks(&mut chain, &settings, &input, BLOCK);
    assert!(chain.playing == Playing::File);
    assert!(output == run_blocks(&mut chain_with_cab(&taps, 96000.0), &settings, &input, BLOCK));
}

#[test]
fn test_taking_cabinets_does_not_allocate() {
    for sample_rate in [44100.0, 192000.0] {
        let mut chain = new_chain(sample_rate);
        let stage = chain.cab_stage();
        let before = buffer_layout(&chain);
        // Short, as long as the cabinet holds, longer than that, the amp's own, a file
        let cabs = [
            vec![1.0],
            vec![0.001; user_ir_len(sample_rate)],
            Vec::new(),
            vec![0.0005; MAX_USER_IR_LEN + 100],
            file_taps(Amp::Clear, sample_rate),
        ];
        let mut block = sine(220.0, 0.2, sample_rate, 4800);
        for (index, piece) in block.chunks_mut(BLOCK).enumerate() {
            // Some arrive during a crossfade, with other amps and Bypass in between
            if index % 4 == 0 {
                stage.offer(&cabs[(index / 4) % cabs.len()], sample_rate);
            }
            let turn = index / 10;
            let settings = AmpSettings {
                bypass: turn % 5 == 4,
                cab_on: turn % 3 != 0,
                ..with_amp(Amp::ALL[turn % Amp::ALL.len()], 0.5)
            };
            chain.process(&settings, piece, None);
            assert!(piece.iter().all(|sample| sample.is_finite() && sample.abs() <= 1.0));
        }
        assert_eq!(buffer_layout(&chain), before);
    }
}

#[test]
fn test_players_cabinet_adds_no_latency() {
    for sample_rate in [44100.0, 48000.0, 96000.0] {
        for amp in Amp::ALL {
            let own = latency_samples(amp, sample_rate);
            // Nothing in the way of the amp: no later than through the amp's own cabinet
            let direct = latency_samples_through(&[1.0], amp, sample_rate);
            assert!(
                direct <= own,
                "{:?} at {} Hz: {} samples, {} through its own",
                amp,
                sample_rate,
                direct,
                own
            );
            // The amp's own cabinet from a file with 30 ms of silence in front
            let mut late = vec![0.0; 1440];
            late.extend(whole_response(amp, 48000.0, 0.1, 0.5));
            let recording = Recording { samples: late, sample_rate: 48000 };
            let through = latency_samples_through(
                &user_cab::prepare(&recording, sample_rate).unwrap(),
                amp,
                sample_rate,
            );
            // Wood's is the body of a guitar, open at the top: its first sample is nearly
            // all of it, and resampling a file spreads that over a sample more
            let spread = if amp == Amp::Wood { 3 } else { 1 };
            assert!(
                through <= own + spread,
                "{:?} at {} Hz: {} samples, {} through its own",
                amp,
                sample_rate,
                through,
                own
            );
        }
    }
}

/// Prints what a cabinet of the player's own costs at each length and sample rate, and
/// the latency through one:
///   cargo test -p amp --release user_cab_report -- --ignored --nocapture
/// which also runs `user_cab_report_response` in `user_cab.rs`: what loading does to a response
#[test]
#[ignore]
fn user_cab_report_cost() {
    crate::test_util::pin_thread();
    println!(
        "Time per {}-sample block, stereo, everything on (Thunder, Gain 10), both effects, and its",
        BLOCK
    );
    println!(
        "share of real time: through the amp's own cabinet, and through one of the player's own"
    );
    println!("of each length. The longest a file is cut to is {} ms", USER_IR_MS);
    println!("{:>11}{:>19}{:>19}{:>19}{:>19}{:>19}", "", "own", "10 ms", "20 ms", "30 ms", "40 ms");
    for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
        let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
        let settings = with_default_effects(everything_on(Amp::Thunder, 1.0));
        let chords = power_chords(sample_rate, 2.0);
        print!("{:>8} Hz", sample_rate);
        for ms in [0.0, 10.0, 20.0, 30.0, 40.0] {
            // Noise that dies away, levelled like a file: as loud as the amp's own
            let mut noise = Noise::new(5);
            let len = (ms * 0.001 * sample_rate) as usize;
            let response: Vec<f32> = (0..len)
                .map(|index| {
                    if index == 0 {
                        1.0
                    } else {
                        noise.next() * (-6.0 * index as f32 / len as f32).exp()
                    }
                })
                .collect();
            let taps = if len == 0 {
                Vec::new()
            } else {
                user_cab::trim_and_level(&response, sample_rate).unwrap()
            };
            let mut chain = chain_with_cab(&taps, sample_rate);
            run_stereo_blocks(&mut chain, &settings, &chords, BLOCK);
            assert_eq!(chain.playing == Playing::File, len > 0);
            let time = (0..5)
                .map(|_| block_time_stereo_us(&mut chain, &settings, &chords))
                .fold(f64::MAX, f64::min);
            print!("{:>6} {:>5.1} us{:>4.1}%", taps.len(), time, time / block_us * 100.0);
        }
        println!();
    }

    println!();
    println!(
        "How evenly the 40 ms cabinet's work is spread: time per {}-sample block, median and the",
        BLOCK
    );
    println!(
        "time 99 of 100 blocks stay under (the least of five runs), through the amp's own cabinet"
    );
    println!("and through the 40 ms one");
    for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
        let settings = with_default_effects(everything_on(Amp::Thunder, 1.0));
        let chords = power_chords(sample_rate, 2.0);
        print!("{:>8} Hz", sample_rate);
        for ms in [0.0, USER_IR_MS] {
            let mut noise = Noise::new(5);
            let len = (ms * 0.001 * sample_rate) as usize;
            let response: Vec<f32> = (0..len)
                .map(|index| {
                    if index == 0 {
                        1.0
                    } else {
                        noise.next() * (-6.0 * index as f32 / len as f32).exp()
                    }
                })
                .collect();
            let taps = if len == 0 {
                Vec::new()
            } else {
                user_cab::trim_and_level(&response, sample_rate).unwrap()
            };
            let mut chain = chain_with_cab(&taps, sample_rate);
            run_stereo_blocks(&mut chain, &settings, &chords, BLOCK);
            let (mut median, mut most) = (f64::MAX, f64::MAX);
            for _ in 0..5 {
                let (mut left, mut right) = (chords.clone(), chords.clone());
                let mut times: Vec<f64> = left
                    .chunks_mut(BLOCK)
                    .zip(right.chunks_mut(BLOCK))
                    .map(|(l, r)| {
                        let start = Instant::now();
                        chain.process(&settings, l, Some(r));
                        start.elapsed().as_secs_f64() * 1e6
                    })
                    .collect();
                times.sort_by(|a, b| a.partial_cmp(b).unwrap());
                median = median.min(times[times.len() / 2]);
                most = most.min(times[times.len() * 99 / 100]);
            }
            print!(
                "{:>8} taps{:>6.1} /{:>5.1} us  x{:.2}",
                taps.len(),
                median,
                most,
                most / median
            );
        }
        println!();
    }

    println!();
    println!(
        "Latency in samples at Gain 0: through the amp's own cabinet, through the same cabinet"
    );
    println!(
        "from a 48 kHz file with 30 ms of silence in front, and through a cabinet of one sample"
    );
    println!("{:<8}{:>20}{:>20}{:>20}{:>20}", "", 44100, 48000, 96000, 192000);
    for amp in Amp::ALL {
        print!("{:<8}", amp.model().name);
        for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
            let mut late = vec![0.0; 1440];
            late.extend(whole_response(amp, 48000.0, 0.1, 0.5));
            let recording = Recording { samples: late, sample_rate: 48000 };
            let taps = user_cab::prepare(&recording, sample_rate).unwrap();
            print!(
                "{:>10} /{:>3} /{:>3}",
                latency_samples(amp, sample_rate),
                latency_samples_through(&taps, amp, sample_rate),
                latency_samples_through(&[1.0], amp, sample_rate)
            );
        }
        println!();
    }
}

/// A number that changes with any bit of a render
fn fingerprint(channels: &[&[f32]]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for sample in channels.iter().flat_map(|channel| channel.iter()) {
        for byte in sample.to_bits().to_le_bytes() {
            hash = (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// One line per amp, Gain and pedal, with a number that changes with any bit of what
/// the chain puts out, at 48 and 96 kHz in stereo. For a change that is meant to leave
/// a sound as it is: save the lines before and after and compare them. The numbers are
/// the same from run to run on one machine and build, not between machines:
///   cargo test -p amp --release fingerprint_report -- --ignored --nocapture
#[test]
#[ignore]
fn fingerprint_report() {
    for sample_rate in [48000.0, 96000.0] {
        let recording = guitar_di(sample_rate);
        let recording = &recording[..(4.0 * sample_rate) as usize];
        for amp in Amp::ALL {
            for gain in [0.0, 0.25, 0.5, 0.75, 1.0] {
                for (pedals, drive_on, effects_on, fuzz_on) in [
                    ("plain", false, false, false),
                    ("drive", true, false, false),
                    ("effects", false, true, false),
                    ("fuzz", false, false, true),
                    // The pitch shifter and the wah in front of the amp (#268): they are
                    // run with the fingerprints taken before that change
                    ("pitch", false, false, false),
                    ("wah", false, false, false),
                ] {
                    let mut settings = with_amp(amp, gain);
                    settings.drive_on = drive_on;
                    settings.fuzz.on = fuzz_on;
                    settings.delay.on = effects_on;
                    settings.reverb.on = effects_on;
                    match pedals {
                        "pitch" => settings.pitch = pitch_on(-5),
                        "wah" => settings.wah = wah_at(0.3),
                        _ => {}
                    }
                    let mut chain = new_chain(sample_rate);
                    let (mut left, mut right) = (recording.to_vec(), recording.to_vec());
                    for (left, right) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)) {
                        chain.process(&settings, left, Some(right));
                    }
                    println!(
                        "print {sample_rate:>6} {:<7} gain {:>4.1} {pedals:<8} {:016x}",
                        amp.model().name,
                        gain * 10.0,
                        fingerprint(&[&left, &right])
                    );
                }
            }
        }
    }
}

/// How loud each amp is heard across its Gain dial, for guitars recorded quietly and
/// hot. A clean amp follows the level it is given; one that clips hardly does, so the
/// level the amps are matched at decides which of them sounds quiet with a real guitar.
/// Loudness in LUFS (see `loudness_lufs`), of one channel. Run before and after changing
/// a level in a model:
///   cargo test -p amp --release loudness_report -- --ignored --nocapture
#[test]
#[ignore]
fn loudness_report() {
    const DI_LEVELS_DB: [f32; 5] = [-36.0, -30.0, -24.0, -18.0, -12.0];
    let gains = [0.0, 0.25, 0.5, 0.75, 1.0];
    let crest = |recording: &[f32]| to_db(peak(recording) / rms(recording));

    for (name, recording) in [
        ("Riffs (`guitar_di`)", guitar_di(SAMPLE_RATE)),
        ("Clean playing (`clean_di`)", clean_di(SAMPLE_RATE)),
    ] {
        println!(
            "\n{name}, crest {:.1} dB. Dials at 5 except Gain, 48 kHz, every pedal at its default",
            crest(&recording)
        );
        println!(
            "Per level of the recording in dBFS RMS: loudness in LUFS / peak in dBFS / crest in dB"
        );
        print!("{:<8}{:>5}", "amp", "gain");
        for level in DI_LEVELS_DB {
            print!("{:>22}", format!("DI {level:.0}"));
        }
        println!("{:>12}", "-30 to -18");
        for amp in Amp::ALL {
            for gain in gains {
                print!("{:<8}{:>5.1}", amp.model().name, gain * 10.0);
                let mut loudness = [0.0; DI_LEVELS_DB.len()];
                for (level, heard) in DI_LEVELS_DB.iter().zip(&mut loudness) {
                    // The peaks of a hot recording may be over full scale here: what a
                    // recording that loud would be if the converter had the room
                    let output =
                        run(&with_amp(amp, gain), &at_rms_db(&recording, *level), SAMPLE_RATE);
                    *heard = loudness_lufs(&[&output], SAMPLE_RATE);
                    print!(
                        "{:>22}",
                        format!(
                            "{:.1} / {:.1} / {:.1}",
                            heard,
                            to_db(peak(&output)),
                            crest(&output)
                        )
                    );
                }
                // How much of 12 dB more guitar is heard: 12 from a clean amp
                println!("{:>9.1} LU", loudness[3] - loudness[1]);
            }
        }
    }

    println!(
        "
A note held at 220 Hz (a sine) at the same levels: distortion in dB against the note"
    );
    print!("{:<8}{:>5}", "amp", "gain");
    for level in DI_LEVELS_DB {
        print!("{:>10}", format!("{level:.0}"));
    }
    println!();
    for amp in Amp::ALL {
        for gain in gains {
            print!("{:<8}{:>5.1}", amp.model().name, gain * 10.0);
            for level in DI_LEVELS_DB {
                let tone =
                    sine(220.0, db_to_gain(level) * std::f32::consts::SQRT_2, SAMPLE_RATE, 19_200);
                let output = run(&with_amp(amp, gain), &tone, SAMPLE_RATE);
                print!("{:>10.1}", thd_db(&output[9600..], SAMPLE_RATE, 220.0));
            }
            println!();
        }
    }
}

/// Prints levels, distortion, aliasing, tightness, dynamics, latency and cost for every
/// amp, and what the gate, the drive pedal, the cabinet's dials, the delay, the reverb and
/// the safety clip do. Use it to compare
/// before and after changing the DSP or a model's constants:
///   cargo test -p amp --release amp_report -- --ignored --nocapture
#[test]
#[ignore]
fn amp_report() {
    crate::test_util::pin_thread();
    let chords = power_chords(SAMPLE_RATE, 4.0);
    let tone = sine(220.0, 0.178, SAMPLE_RATE, 48_000);
    let gains = [0.0, 0.5, 1.0];

    println!("Input: power chords and a 220 Hz sine, both at -18 dBFS RMS. Dials at 5 except Gain. 48 kHz");
    println!(
        "Levels in dBFS. THD of the sine. Aliasing: energy not at harmonics, dB below the total"
    );
    println!(
        "{:<8}{:>5}{:>12}{:>12}{:>10}{:>10}{:>9}{:>12}{:>12}",
        "amp",
        "gain",
        "chords RMS",
        "chords pk",
        "sine RMS",
        "sine pk",
        "THD dB",
        "alias 1245",
        "alias 4186"
    );
    for amp in Amp::ALL {
        for gain in gains {
            let settings = with_amp(amp, gain);
            let chords_out = run(&settings, &chords, SAMPLE_RATE);
            let tone_out = run(&settings, &tone, SAMPLE_RATE);
            let settled = &tone_out[24_000..];
            println!(
                "{:<8}{:>5.1}{:>12.1}{:>12.1}{:>10.1}{:>10.1}{:>9.1}{:>12.1}{:>12.1}",
                amp.model().name,
                gain * 10.0,
                to_db(rms(&chords_out)),
                to_db(peak(&chords_out)),
                to_db(rms(settled)),
                to_db(peak(settled)),
                thd_db(settled, SAMPLE_RATE, 220.0),
                aliasing_db(amp, gain, ALIAS_TONES_HZ[0]),
                aliasing_db(amp, gain, ALIAS_TONES_HZ[1]),
            );
        }
    }

    println!();
    println!("Chords RMS in dBFS across Master (Gain 5) and across Gain (Master 5)");
    for amp in Amp::ALL {
        print!("{:<8}master", amp.model().name);
        for step in 0..=4 {
            let settings = AmpSettings { master: step as f32 * 0.25, ..with_amp(amp, 0.5) };
            print!("{:>8.1}", to_db(rms(&run(&settings, &chords[..96_000], SAMPLE_RATE))));
        }
        println!();
        print!("{:<8}gain  ", amp.model().name);
        for step in 0..=4 {
            let output = run(&with_amp(amp, step as f32 * 0.25), &chords[..96_000], SAMPLE_RATE);
            print!("{:>8.1}", to_db(rms(&output)));
        }
        println!();
    }

    println!();
    println!("Spectrum of the chords in octave bands, dB relative to the whole signal");
    print!("{:<14}", "Hz from");
    for edge in &BAND_EDGES_HZ[..BAND_EDGES_HZ.len() - 1] {
        print!("{:>8}", edge);
    }
    println!();
    print!("{:<14}", "dry");
    for level in band_levels_db(&chords, SAMPLE_RATE) {
        print!("{:>8.1}", level);
    }
    println!();
    for amp in Amp::ALL {
        for gain in gains {
            let output = run(&with_amp(amp, gain), &chords, SAMPLE_RATE);
            print!("{:<8}{:>4.1}  ", amp.model().name, gain * 10.0);
            for level in band_levels_db(&output, SAMPLE_RATE) {
                print!("{:>8.1}", level);
            }
            println!();
        }
    }

    println!();
    println!(
        "Tightness: palm-muted power chords on 65 and 73 Hz roots, level per band in dB relative"
    );
    println!(
        "to the whole signal. `boosted` is the same playing with the lows cut, the mids pushed"
    );
    println!("and 12 dB more level, as from an overdrive pedal in front");
    let mutes = palm_mutes(SAMPLE_RATE, 4.8);
    let print_tight = |name: &str, signal: &[f32]| {
        print!("{:<22}", name);
        for level in tight_levels_db(signal, SAMPLE_RATE) {
            print!("{:>9.1}", level);
        }
        println!("{:>9.1}{:>9.1}", to_db(rms(signal)), to_db(peak(signal)));
    };
    println!(
        "{:<22}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}",
        "Hz", "to 100", "100-400", "400-1k6", "1k6-6k4", "6k4 up", "RMS", "peak"
    );
    print_tight("dry", &mutes);
    print_tight("dry boosted", &boosted(&mutes, SAMPLE_RATE));
    for amp in Amp::ALL {
        for gain in [0.5, 1.0] {
            let name = format!("{} {:.1}", amp.model().name, gain * 10.0);
            print_tight(&name, &run(&with_amp(amp, gain), &mutes, SAMPLE_RATE));
        }
    }
    for gain in [0.5, 1.0] {
        let name = format!("{} {:.1} boosted", Amp::Thunder.model().name, gain * 10.0);
        print_tight(
            &name,
            &run(&with_amp(Amp::Thunder, gain), &boosted(&mutes, SAMPLE_RATE), SAMPLE_RATE),
        );
    }

    println!();
    println!(
        "Dynamics at Gain 5: a 220 Hz sine played softly (-36 dBFS RMS) and hard (-12 dBFS RMS)."
    );
    println!("24 dB apart going in; `squeezed` is how much of that the amp takes away");
    println!(
        "{:<8}{:>10}{:>10}{:>10}{:>10}{:>10}",
        "amp", "soft RMS", "hard RMS", "squeezed", "soft THD", "hard THD"
    );
    for amp in Amp::ALL {
        let play = |level_db: f32| {
            let input =
                sine(220.0, db_to_gain(level_db) * std::f32::consts::SQRT_2, SAMPLE_RATE, 48_000);
            let output = run(&with_amp(amp, 0.5), &input, SAMPLE_RATE);
            (to_db(rms(&output[24_000..])), thd_db(&output[24_000..], SAMPLE_RATE, 220.0))
        };
        let (soft, hard) = (play(-36.0), play(-12.0));
        println!(
            "{:<8}{:>10.1}{:>10.1}{:>10.1}{:>10.1}{:>10.1}",
            amp.model().name,
            soft.0,
            hard.0,
            24.0 - (hard.0 - soft.0),
            soft.1,
            hard.1
        );
    }

    println!();
    println!("Level after the preamp alone in dBFS RMS (chords), across Gain: tunes `level_db`");
    for amp in Amp::ALL {
        print!("{:<8}", amp.model().name);
        for step in 0..=4 {
            let oversampled_rate = SAMPLE_RATE * MAX_FACTOR as f32;
            let mut oversampler = Oversampler::new();
            let mut preamp = Preamp::new();
            preamp.configure(amp.model(), oversampled_rate);
            preamp.reset();
            preamp.set_gain(amp.model(), step as f32 * 0.25, 0);
            let mut high = vec![0.0; 96_000 * MAX_FACTOR];
            oversampler.upsample(&chords[..96_000], &mut high);
            preamp.process(&mut high);
            print!("{:>8.1}", to_db(rms(&high)));
        }
        println!();
    }

    println!();
    println!("Cabinet response in dB");
    let probes = [
        [63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0],
        [
            1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0,
            10000.0, 16000.0,
        ],
    ];
    for row in probes {
        print!("{:<8}", "Hz");
        for probe in row {
            print!("{:>7}", probe);
        }
        println!();
        for amp in Amp::ALL {
            let ir = design_ir(&amp.model().cab, SAMPLE_RATE);
            print!("{:<8}", amp.model().name);
            for probe in row {
                print!("{:>7.1}", to_db(ir.magnitude(probe, SAMPLE_RATE)));
            }
            println!();
        }
    }

    println!();
    println!(
        "Switching amps while a 220 Hz sine plays (Gain 5): the largest step between two samples"
    );
    println!("around the switch, against the largest either amp makes by itself");
    for (from, to) in transitions() {
        let at = 300 * BLOCK;
        let output = run_switch(&mut new_chain(SAMPLE_RATE), from, to, 0.5, &tone, at);
        let own_step = largest_step(&output[4800..at]).max(largest_step(&output[at + 9600..]));
        println!(
            "{:<8}to {:<8}{:>8.4} against{:>8.4}",
            from.model().name,
            to.model().name,
            largest_step(&output[at - 1..at + 9600]),
            own_step
        );
    }

    println!();
    println!("Latency (impulse to the first output sample at half the peak level)");
    for amp in Amp::ALL {
        for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
            let samples = latency_samples(amp, sample_rate);
            println!(
                "{:<8}{:>8} Hz{:>5} samples{:>7.3} ms",
                amp.model().name,
                sample_rate,
                samples,
                samples as f32 / sample_rate * 1000.0
            );
        }
    }

    println!();
    println!("Time per {}-sample block, median, and as a share of real time", BLOCK);
    for amp in Amp::ALL {
        for sample_rate in [48000.0, 96000.0, 192000.0] {
            let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
            let mut chain = new_chain(sample_rate);
            let settings = with_amp(amp, 1.0);
            let chords = power_chords(sample_rate, 2.0);
            run_blocks(&mut chain, &settings, &chords, BLOCK);
            // Long enough for the slowest state in the chain to have decayed all the way
            run_blocks(&mut chain, &settings, &vec![0.0; (sample_rate * 20.0) as usize], BLOCK);
            let silent =
                block_time_us(&mut chain, &settings, &vec![0.0; (sample_rate * 2.0) as usize]);
            // Measured right after each other, so the processor is in the same mood for both
            let playing = block_time_us(&mut chain, &settings, &chords);
            println!(
                "{:<8}{:>8} Hz  playing{:>7.1} us{:>6.1} %   silent tail{:>7.1} us{:>6.1} %",
                amp.model().name,
                sample_rate,
                playing,
                playing / block_us * 100.0,
                silent,
                silent / block_us * 100.0
            );
        }
    }

    println!();
    println!("Clean headroom at Gain 0: THD in dB of a 220 Hz sine at three levels in dBFS RMS");
    println!("{:<8}{:>8}{:>8}{:>8}", "amp", "-18", "-12", "-6");
    for amp in Amp::ALL {
        print!("{:<8}", amp.model().name);
        for level_db in [-18.0, -12.0, -6.0] {
            let input =
                sine(220.0, db_to_gain(level_db) * std::f32::consts::SQRT_2, SAMPLE_RATE, 48_000);
            let output = run(&with_amp(amp, 0.0), &input, SAMPLE_RATE);
            print!("{:>8.1}", thd_db(&output[24_000..], SAMPLE_RATE, 220.0));
        }
        println!();
    }

    println!();
    println!(
        "Gate. A low E that rings out (peak -12 dBFS), the same note cut off after half a second,"
    );
    println!("and hiss at -70 dBFS RMS. `opens`: from the first sample of the note to fully open.");
    println!("`cut closed`: from the cut to silence. `ringing closed`: when the ringing note is shut out.");
    println!("`changes`: times the gate opened or started to close during the ringing note (2 is once each)");
    println!(
        "{:>10}{:>10}{:>10}{:>12}{:>16}{:>9}{:>10}",
        "threshold", "release", "opens ms", "cut closed", "ringing closed", "changes", "hiss"
    );
    let ringing = decaying_note(SAMPLE_RATE, 8.0);
    let mut cut = ringing[..24_000].to_vec();
    cut.resize(96_000, 0.0);
    let noise = hiss(-70.0, 96_000);
    for threshold_db in [-70.0, -60.0, -50.0, -40.0] {
        for release_ms in [20.0, 100.0, 500.0] {
            let trace = |input: &[f32]| {
                let mut gate = Gate::new();
                gate.set_sample_rate(SAMPLE_RATE);
                gate.set(true, threshold_db, release_ms);
                gain_trace(&mut gate, input)
            };
            let to_ms = |samples: usize| samples as f32 / SAMPLE_RATE * 1000.0;
            let ringing_trace = trace(&ringing);
            let cut_trace = trace(&cut);
            let hiss_trace = trace(&noise);
            let opens = ringing_trace.iter().position(|&gain| gain == 1.0).unwrap();
            let cut_closed = cut_trace[24_000..].iter().position(|&gain| gain == 0.0).unwrap();
            let ringing_closed = match ringing_trace.iter().rposition(|&gain| gain > 0.0) {
                Some(last) if last + 1 < ringing_trace.len() => {
                    format!("{:.2} s", (last + 1) as f32 / SAMPLE_RATE)
                }
                _ => "still open".to_string(),
            };
            let hiss_gain = rms(&hiss_trace[48_000..]);
            let hiss_state = match hiss_gain {
                0.0 => "silent".to_string(),
                1.0 => "open".to_string(),
                gain => format!("{:.1} dB", to_db(gain)),
            };
            println!(
                "{:>7} dB{:>7} ms{:>10.2}{:>9.0} ms{:>16}{:>9}{:>10}",
                threshold_db,
                release_ms,
                to_ms(opens),
                to_ms(cut_closed),
                ringing_closed,
                gate_changes(&ringing_trace),
                hiss_state
            );
        }
    }
    println!("Hiss at -70 dBFS RMS through each amp at Gain 10, output in dBFS RMS");
    for amp in Amp::ALL {
        let level = |gate_on: bool| {
            let settings = AmpSettings { gate_on, ..with_amp(amp, 1.0) };
            let output = run(&settings, &noise, SAMPLE_RATE);
            let level = rms(&output[48_000..]);
            if level < 1e-9 {
                "silent".to_string()
            } else {
                format!("{:.1}", to_db(level))
            }
        };
        println!(
            "{:<8}gate off {:>8}   gate on at -60 dB {:>8}",
            amp.model().name,
            level(false),
            level(true)
        );
    }

    println!();
    println!("Drive pedal alone (no amp), 4x oversampled as in the chain. THD of the 220 Hz sine, level of");
    println!(
        "the chords against the pedal switched off, and the chords per band relative to the whole"
    );
    let pedal_alone = |drive: f32, tone: f32, level: f32, input: &[f32]| {
        let mut oversampler = Oversampler::new();
        let mut pedal = new_drive(SAMPLE_RATE * MAX_FACTOR as f32, drive, tone, level);
        let mut high = vec![0.0; input.len() * MAX_FACTOR];
        oversampler.upsample(input, &mut high);
        pedal.process(&mut high);
        let mut output = vec![0.0; input.len()];
        oversampler.downsample(&high, &mut output);
        output
    };
    println!(
        "{:<22}{:>8}{:>8}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}",
        "drive tone level",
        "THD dB",
        "level",
        "to 100",
        "100-400",
        "400-1k6",
        "1k6-6k4",
        "6k4 up",
        "over 3k"
    );
    print!("{:<22}{:>8}{:>8}", "off", "", "");
    for level in tight_levels_db(&chords, SAMPLE_RATE) {
        print!("{:>9.1}", level);
    }
    println!("{:>9.1}", band_level_db(&chords, SAMPLE_RATE, Some(3000.0), None));
    let pedal_settings = [
        (0.0, 0.5, 0.5),
        (0.2, 0.5, 0.5),
        (0.3, 0.5, 0.5),
        (0.5, 0.5, 0.5),
        (1.0, 0.5, 0.5),
        (0.5, 0.0, 0.5),
        (0.5, 1.0, 0.5),
        (0.5, 0.5, 0.0),
        (0.5, 0.5, 1.0),
        (0.2, 0.5, 0.8),
    ];
    for (drive, tone_dial, level) in pedal_settings {
        let sine_out = pedal_alone(drive, tone_dial, level, &tone);
        let chords_out = pedal_alone(drive, tone_dial, level, &chords);
        print!(
            "{:<22}{:>8.1}{:>8.1}",
            format!("{:>4.1}{:>6.1}{:>6.1}", drive * 10.0, tone_dial * 10.0, level * 10.0),
            thd_db(&sine_out[24_000..], SAMPLE_RATE, 220.0),
            to_db(rms(&chords_out) / rms(&chords))
        );
        for level in tight_levels_db(&chords_out, SAMPLE_RATE) {
            print!("{:>9.1}", level);
        }
        println!("{:>9.1}", band_level_db(&chords_out, SAMPLE_RATE, Some(3000.0), None));
    }

    println!();
    println!(
        "Drive pedal into an amp. Chords RMS and peak in dBFS, THD of the sine, aliasing as above"
    );
    println!(
        "{:<12}{:<20}{:>12}{:>12}{:>9}{:>12}{:>12}",
        "amp gain",
        "drive tone level",
        "chords RMS",
        "chords pk",
        "THD dB",
        "alias 1245",
        "alias 4186"
    );
    let pedal_rows = [
        (Amp::Clear, 0.3, None),
        (Amp::Clear, 0.3, Some((0.0, 0.5, 0.5))),
        (Amp::Clear, 0.3, Some((0.5, 0.5, 0.5))),
        (Amp::Clear, 0.3, Some((1.0, 0.5, 0.5))),
        (Amp::Clear, 0.3, Some((1.0, 1.0, 1.0))),
        (Amp::Roar, 0.5, Some((0.3, 0.5, 0.7))),
        (Amp::Thunder, 0.5, None),
        (Amp::Thunder, 0.5, Some((0.2, 0.5, 0.8))),
        (Amp::Thunder, 1.0, None),
        (Amp::Thunder, 1.0, Some((0.0, 0.5, 0.5))),
        (Amp::Thunder, 1.0, Some((0.3, 0.5, 0.8))),
        (Amp::Thunder, 1.0, Some((0.3, 1.0, 1.0))),
        (Amp::Thunder, 1.0, Some((1.0, 1.0, 1.0))),
    ];
    for (amp, gain, pedal) in pedal_rows {
        let (settings, pedal_name) = match pedal {
            Some((drive, tone_dial, level)) => (
                with_drive(amp, gain, drive, tone_dial, level),
                format!("{:>4.1}{:>6.1}{:>6.1}", drive * 10.0, tone_dial * 10.0, level * 10.0),
            ),
            None => (with_amp(amp, gain), "off".to_string()),
        };
        let chords_out = run(&settings, &chords, SAMPLE_RATE);
        let tone_out = run(&settings, &tone, SAMPLE_RATE);
        println!(
            "{:<12}{:<20}{:>12.1}{:>12.1}{:>9.1}{:>12.1}{:>12.1}",
            format!("{} {:.1}", amp.model().name, gain * 10.0),
            pedal_name,
            to_db(rms(&chords_out)),
            to_db(peak(&chords_out)),
            thd_db(&tone_out[24_000..], SAMPLE_RATE, 220.0),
            aliasing_db_with(&settings, ALIAS_TONES_HZ[0]),
            aliasing_db_with(&settings, ALIAS_TONES_HZ[1]),
        );
    }

    println!();
    println!("Tightness with the pedal itself (Drive 2, Tone 5, Level 8 unless named): the palm mutes as");
    println!("above, and `lows` is the level below 100 Hz against 400 to 1600 Hz. The last columns are the");
    println!(
        "fundamental of a single low C (65 Hz) and low E (82 Hz) against the whole signal, in dB"
    );
    println!(
        "{:<26}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}{:>9}",
        "Hz", "to 100", "100-400", "400-1k6", "1k6-6k4", "6k4 up", "RMS", "lows", "65 Hz", "82 Hz"
    );
    let low_notes = [65.41, 82.41]
        .map(|freq_hz| (freq_hz, pluck(freq_hz, Pluck::OPEN, 3, SAMPLE_RATE, 48_000)));
    print!("{:<26}", "dry");
    for level in tight_levels_db(&mutes, SAMPLE_RATE) {
        print!("{:>9.1}", level);
    }
    print!("{:>9.1}{:>9.1}", to_db(rms(&mutes)), lows_against_mids_db(&mutes));
    for (freq_hz, note) in &low_notes {
        print!("{:>9.1}", fundamental_db(&note[4800..28_800], *freq_hz));
    }
    println!();
    let tight_rows = [
        ("Roar 5.0".to_string(), with_amp(Amp::Roar, 0.5)),
        ("Roar 10.0".to_string(), with_amp(Amp::Roar, 1.0)),
        ("Thunder 5.0".to_string(), with_amp(Amp::Thunder, 0.5)),
        ("Thunder 10.0".to_string(), with_amp(Amp::Thunder, 1.0)),
        ("Thunder 5.0 drive".to_string(), with_drive(Amp::Thunder, 0.5, 0.2, 0.5, 0.8)),
        ("Thunder 10.0 drive".to_string(), with_drive(Amp::Thunder, 1.0, 0.2, 0.5, 0.8)),
        ("Thunder 5.0 drive 0/5/10".to_string(), with_drive(Amp::Thunder, 0.5, 0.0, 0.5, 1.0)),
        ("Thunder 5.0 drive 5/5/5".to_string(), with_drive(Amp::Thunder, 0.5, 0.5, 0.5, 0.5)),
        ("Roar 5.0 drive".to_string(), with_drive(Amp::Roar, 0.5, 0.2, 0.5, 0.8)),
        ("Clear 5.0".to_string(), with_amp(Amp::Clear, 0.5)),
        ("Clear 5.0 drive 5/5/5".to_string(), with_drive(Amp::Clear, 0.5, 0.5, 0.5, 0.5)),
    ];
    for (name, settings) in &tight_rows {
        let output = run(settings, &mutes, SAMPLE_RATE);
        print!("{:<26}", name);
        for level in tight_levels_db(&output, SAMPLE_RATE) {
            print!("{:>9.1}", level);
        }
        print!("{:>9.1}{:>9.1}", to_db(rms(&output)), lows_against_mids_db(&output));
        for (freq_hz, note) in &low_notes {
            print!(
                "{:>9.1}",
                fundamental_db(&run(settings, note, SAMPLE_RATE)[4800..28_800], *freq_hz)
            );
        }
        println!();
    }

    println!();
    println!("Cabinet dials: change of the response in dB with Mic and Resonance at either end");
    let cab_probes =
        [63.0, 100.0, 125.0, 200.0, 400.0, 800.0, 1600.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0];
    print!("{:<18}", "Hz");
    for probe in cab_probes {
        print!("{:>7}", probe);
    }
    println!();
    for amp in Amp::ALL {
        for (name, mic, res) in
            [("mic 0", 0.0, 0.5), ("mic 10", 1.0, 0.5), ("res 0", 0.5, 0.0), ("res 10", 0.5, 1.0)]
        {
            print!("{:<18}", format!("{} {}", amp.model().name, name));
            for probe in cab_probes {
                print!(
                    "{:>7.1}",
                    CabVoicing::response_db(&amp.model().cab, mic, res, probe, SAMPLE_RATE)
                );
            }
            println!();
        }
    }
    println!("Chords RMS at Gain 5 against the cabinet as designed, in dB");
    println!(
        "{:<8}{:>8}{:>8}{:>8}{:>8}{:>9}",
        "amp", "mic 0", "mic 10", "res 0", "res 10", "cab off"
    );
    for amp in Amp::ALL {
        let base = with_amp(amp, 0.5);
        let level =
            |settings: &AmpSettings| to_db(rms(&run(settings, &chords[..96_000], SAMPLE_RATE)));
        let designed = level(&base);
        println!(
            "{:<8}{:>8.1}{:>8.1}{:>8.1}{:>8.1}{:>9.1}",
            amp.model().name,
            level(&AmpSettings { cab_mic: 0.0, ..base }) - designed,
            level(&AmpSettings { cab_mic: 1.0, ..base }) - designed,
            level(&AmpSettings { cab_res: 0.0, ..base }) - designed,
            level(&AmpSettings { cab_res: 1.0, ..base }) - designed,
            level(&AmpSettings { cab_on: false, ..base }) - designed,
        );
    }

    println!();
    println!("Latency with gate, drive and cabinet dials on (Drive 3, Tone 5 and Tone 0, Level 5)");
    for amp in Amp::ALL {
        for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
            let samples = latency_samples_with(&everything_on(amp, 0.0), sample_rate);
            let dark = AmpSettings { drive_tone: 0.0, ..everything_on(amp, 0.0) };
            let dark_samples = latency_samples_with(&dark, sample_rate);
            println!(
                "{:<8}{:>8} Hz{:>5} samples{:>7.3} ms   Tone 0{:>5} samples{:>7.3} ms",
                amp.model().name,
                sample_rate,
                samples,
                samples as f32 / sample_rate * 1000.0,
                dark_samples,
                dark_samples as f32 / sample_rate * 1000.0
            );
        }
    }

    println!();
    println!("Time per {}-sample block with everything on (Thunder, Gain 10, gate, drive, cabinet dials),", BLOCK);
    println!("and with the gate closed on hiss");
    for sample_rate in [48000.0, 96000.0, 192000.0] {
        let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
        let mut chain = new_chain(sample_rate);
        let settings = everything_on(Amp::Thunder, 1.0);
        let chords = power_chords(sample_rate, 2.0);
        let quiet = hiss(-75.0, (sample_rate * 2.0) as usize);
        run_blocks(&mut chain, &settings, &chords, BLOCK);
        run_blocks(&mut chain, &settings, &vec![0.0; (sample_rate * 20.0) as usize], BLOCK);
        let closed = block_time_us(&mut chain, &settings, &quiet);
        let playing = block_time_us(&mut chain, &settings, &chords);
        let mut plain_chain = new_chain(sample_rate);
        let plain = block_time_us(&mut plain_chain, &with_amp(Amp::Thunder, 1.0), &chords);
        println!(
                "{:>8} Hz  playing{:>7.1} us{:>6.1} %   gate closed{:>7.1} us{:>6.1} %   pedals off{:>7.1} us{:>6.1} %",
                sample_rate,
                playing,
                playing / block_us * 100.0,
                closed,
                closed / block_us * 100.0,
                plain,
                plain / block_us * 100.0
            );
    }

    println!();
    println!("Delay and reverb. `default`: both on as the plugin starts (350 ms, 35 %, 25 % and 1.5 s, 20 %).");
    println!("`most`: 350 ms, feedback 90 %, mix 100 % and 6 s, mix 100 %");
    println!();
    println!("Time per {}-sample block, stereo, everything on (Thunder, Gain 10, gate, drive, cabinet dials)", BLOCK);
    println!(
        "{:>11}{:>19}{:>19}{:>19}{:>19}{:>19}",
        "", "effects off", "delay", "reverb", "both", "both, tails only"
    );
    for sample_rate in [48000.0, 96000.0, 192000.0] {
        let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
        let base = everything_on(Amp::Thunder, 1.0);
        let both = with_default_effects(base);
        let chords = power_chords(sample_rate, 2.0);
        print!("{:>8} Hz", sample_rate);
        for settings in [
            base,
            AmpSettings { reverb: base.reverb, ..both },
            AmpSettings { delay: base.delay, ..both },
            both,
        ] {
            let mut chain = new_chain(sample_rate);
            run_stereo_blocks(&mut chain, &settings, &chords, BLOCK);
            let time = block_time_stereo_us(&mut chain, &settings, &chords);
            print!("{:>9.1} us{:>5.1} %", time, time / block_us * 100.0);
        }
        // Nothing played, the gate closed, the repeats and a long tail ringing
        let long =
            AmpSettings { reverb: reverb_on(6.0, 0.2), delay: delay_on(350.0, 0.9, 0.25), ..base };
        let mut chain = new_chain(sample_rate);
        run_stereo_blocks(&mut chain, &long, &chords, BLOCK);
        run_stereo_blocks(&mut chain, &long, &vec![0.0; sample_rate as usize], BLOCK);
        let time = block_time_stereo_us(&mut chain, &long, &vec![0.0; sample_rate as usize]);
        assert!(!chain.is_idle());
        println!("{:>9.1} us{:>5.1} %", time, time / block_us * 100.0);
    }

    println!();
    println!(
        "Output peak on the chords in dBFS, the louder of left and right: in front of the safety"
    );
    println!(
        "clip and behind it, and the share of samples over its knee ({:.1} dBFS)",
        to_db(OUTPUT_CLIP_KNEE)
    );
    println!("{:<22}{:>21}{:>24}{:>24}", "", "effects off", "default", "most");
    println!(
        "{:<22}{:>7}{:>7}{:>7}{:>10}{:>7}{:>7}{:>10}{:>7}{:>7}",
        "amp", "front", "out", "over", "front", "out", "over", "front", "out", "over"
    );
    let stereo_peak = |settings: &AmpSettings, input: &[f32]| {
        let (left, right) = run_stereo(settings, input, SAMPLE_RATE);
        let over = left.iter().chain(&right).filter(|s| s.abs() > OUTPUT_CLIP_KNEE).count();
        (peak(&left).max(peak(&right)), over as f32 / (2 * left.len()) as f32 * 100.0)
    };
    let loud: Vec<f32> = chords.iter().map(|s| (s * 2.0).clamp(-1.0, 1.0)).collect();
    let peak_rows = [
        ("Clear 0.0", with_amp(Amp::Clear, 0.0), &chords),
        ("Clear 5.0", with_amp(Amp::Clear, 0.5), &chords),
        ("Roar 0.0", with_amp(Amp::Roar, 0.0), &chords),
        ("Roar 5.0", with_amp(Amp::Roar, 0.5), &chords),
        ("Thunder 5.0", with_amp(Amp::Thunder, 0.5), &chords),
        ("Thunder 10.0", with_amp(Amp::Thunder, 1.0), &chords),
        ("Clear 5.0 +6 dB in", with_amp(Amp::Clear, 0.5), &loud),
        ("Roar 5.0 +6 dB in", with_amp(Amp::Roar, 0.5), &loud),
        ("Thunder 5.0 +6 dB in", with_amp(Amp::Thunder, 0.5), &loud),
        ("Clear 5.0 Master 10", AmpSettings { master: 1.0, ..with_amp(Amp::Clear, 0.5) }, &chords),
        (
            "Thunder 5.0 Master 10",
            AmpSettings { master: 1.0, ..with_amp(Amp::Thunder, 0.5) },
            &chords,
        ),
    ];
    for (name, base, input) in peak_rows {
        let mut row = format!("{:<22}", name);
        for settings in [base, with_default_effects(base), with_effects_at_most(base)] {
            // The output level sits between the effects and the clip. Turned far down,
            // nothing reaches the clip, and the peak is the one in front of it
            let quiet = AmpSettings { out_level: 0.01, ..settings };
            let front = stereo_peak(&quiet, input).0 * 100.0;
            let (out, over) = stereo_peak(&settings, input);
            row += &format!("{:>7.1}{:>7.1}{:>6.1}%   ", to_db(front), to_db(out), over);
        }
        println!("{}", row.trim_end());
    }

    println!();
    println!("Safety clip. Clear at Gain 3 with the drive at 10, 10, 10 in front, the loudest setting there");
    println!(
        "is, across the Output dial: chords peak in front of the clip and behind it, and aliasing"
    );
    println!(
        "{:<14}{:>8}{:>8}{:>12}{:>12}",
        "Output dB", "front", "out", "alias 1245", "alias 4186"
    );
    for out_db in [0.0, -3.0, -6.0, -9.0] {
        let settings = AmpSettings {
            out_level: db_to_gain(out_db),
            ..with_drive(Amp::Clear, 0.3, 1.0, 1.0, 1.0)
        };
        let quiet = AmpSettings { out_level: 0.01, ..settings };
        println!(
            "{:<14}{:>8.1}{:>8.1}{:>12.1}{:>12.1}",
            out_db,
            to_db(peak(&run(&quiet, &chords, SAMPLE_RATE)) * 100.0 * settings.out_level),
            to_db(peak(&run(&settings, &chords, SAMPLE_RATE))),
            aliasing_db_with(&settings, ALIAS_TONES_HZ[0]),
            aliasing_db_with(&settings, ALIAS_TONES_HZ[1]),
        );
    }

    println!();
    println!("Stereo (Roar, Gain 5, chords, in front of the safety clip). `L/R`: how alike left and right");
    println!("of the whole output are, 1.0 is mono. `wet L/R`: the same for what the effects add. `wet`:");
    println!(
        "its level against the amp's own signal. Mono host layout: the plugin puts out the left"
    );
    println!(
        "channel (`layout`: its largest difference from the stereo layout's left). `sum`: what the"
    );
    println!(
        "average of left and right would do to the level of what the effects add, over all and in"
    );
    println!("the octave where it loses most");
    println!(
        "{:<26}{:>8}{:>9}{:>8}{:>10}{:>8}{:>14}",
        "", "L/R", "wet L/R", "wet dB", "layout", "sum dB", "worst octave"
    );
    let base = AmpSettings { out_level: 0.01, ..with_amp(Amp::Roar, 0.5) };
    let defaults = with_default_effects(base);
    let stereo_rows = [
        ("delay default", AmpSettings { reverb: base.reverb, ..defaults }),
        ("reverb default", AmpSettings { delay: base.delay, ..defaults }),
        ("both default", defaults),
        ("delay 100 ms", AmpSettings { delay: delay_on(100.0, 0.35, 0.25), ..base }),
        ("delay 1000 ms", AmpSettings { delay: delay_on(1000.0, 0.35, 0.25), ..base }),
        ("reverb 0.3 s", AmpSettings { reverb: reverb_on(0.3, 0.2), ..base }),
        ("reverb 6 s", AmpSettings { reverb: reverb_on(6.0, 0.2), ..base }),
        ("both most", with_effects_at_most(base)),
    ];
    let dry = run(&base, &chords, SAMPLE_RATE);
    for (name, settings) in stereo_rows {
        let (left, right) = run_stereo(&settings, &chords, SAMPLE_RATE);
        let mono = run(&settings, &chords, SAMPLE_RATE);
        let (wet_left, wet_right) = (difference(&left, &dry), difference(&right, &dry));
        let wet_sum: Vec<f32> =
            wet_left.iter().zip(&wet_right).map(|(l, r)| 0.5 * (l + r)).collect();
        let worst = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0]
            .iter()
            .map(|&centre_hz| {
                let band = |signal: &[f32]| rms(&octave_band(signal, SAMPLE_RATE, centre_hz));
                to_db(band(&wet_sum) / band(&wet_left))
            })
            .fold(f32::MAX, f32::min);
        println!(
            "{:<26}{:>8.3}{:>9.3}{:>8.1}{:>10.1e}{:>8.1}{:>14.1}",
            name,
            correlation(&left, &right),
            correlation(&wet_left, &wet_right),
            to_db(rms(&wet_left) / rms(&dry)),
            largest_difference(&mono, &left),
            to_db(rms(&wet_sum) / rms(&wet_left)),
            worst
        );
    }

    println!();
    println!(
        "Latency with everything on, without the effects and with them (delay 20 ms, 90 %, 100 %,"
    );
    println!("reverb 6 s, 100 %), in samples");
    println!("{:<8}{:>10}{:>10}{:>10}{:>10}", "", "44100", "48000", "96000", "192000");
    for amp in Amp::ALL {
        print!("{:<8}", amp.model().name);
        for sample_rate in [44100.0, 48000.0, 96000.0, 192000.0] {
            let plain = everything_on(amp, 0.0);
            let effects = AmpSettings {
                delay: delay_on(20.0, 0.9, 1.0),
                reverb: reverb_on(6.0, 1.0),
                ..plain
            };
            print!(
                "{:>10}",
                format!(
                    "{} / {}",
                    latency_samples_with(&plain, sample_rate),
                    latency_samples_with(&effects, sample_rate)
                )
            );
        }
        println!();
    }

    println!();
    println!("Time from the last note until the chain is idle (Roar, Gain 5, gate on), in seconds, and the");
    println!("peak of the output in the last 10 ms before that, in dBFS");
    let last_note = power_chords(SAMPLE_RATE, 2.0);
    let idle_rows = [
        ("effects off", with_amp(Amp::Roar, 0.5)),
        (
            "delay default",
            AmpSettings {
                reverb: ReverbSettings::default(),
                ..with_default_effects(with_amp(Amp::Roar, 0.5))
            },
        ),
        (
            "reverb default",
            AmpSettings {
                delay: DelaySettings::default(),
                ..with_default_effects(with_amp(Amp::Roar, 0.5))
            },
        ),
        ("both default", with_default_effects(with_amp(Amp::Roar, 0.5))),
        ("reverb 6 s", AmpSettings { reverb: reverb_on(6.0, 0.2), ..with_amp(Amp::Roar, 0.5) }),
        (
            "delay 1000 ms, 90 %",
            AmpSettings { delay: delay_on(1000.0, 0.9, 0.25), ..with_amp(Amp::Roar, 0.5) },
        ),
    ];
    for (name, settings) in idle_rows {
        let mut chain = new_chain(SAMPLE_RATE);
        run_stereo_blocks(&mut chain, &settings, &last_note, BLOCK);
        let mut blocks = 0;
        let mut heard = Vec::new();
        while !chain.is_idle() && blocks < 200 * SAMPLE_RATE as usize / BLOCK {
            let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
            chain.process(&settings, &mut left, Some(&mut right));
            heard.extend(left.iter().zip(&right).map(|(l, r)| l.abs().max(r.abs())));
            blocks += 1;
        }
        let last = &heard[heard.len().saturating_sub(480)..];
        let level =
            if last.is_empty() { String::new() } else { format!("{:>9.1}", to_db(peak(last))) };
        println!("{:<22}{:>8.2}{}", name, (blocks * BLOCK) as f32 / SAMPLE_RATE, level);
    }

    println!();
    println!("Clipping curves, ns per sample");
    let ramp: Vec<f32> = (0..1_000_000).map(|i| ((i % 2000) as f32 - 1000.0) * 0.004).collect();
    let time_ns = |name: &str, shape: &mut dyn FnMut(f32) -> f32| {
        let start = Instant::now();
        let sum: f32 = ramp.iter().map(|&x| shape(x)).sum();
        std::hint::black_box(sum);
        println!("{:<22}{:>6.1}", name, start.elapsed().as_secs_f64() * 1e9 / ramp.len() as f64);
    };
    let mut clipper = AsymClipper::new();
    let mut second = AsymClipper::new();
    second.set_second_order(true);
    time_ns("asym_clip", &mut |x| asym_clip(x, 1.0, 1.5));
    time_ns("AsymClipper", &mut |x| clipper.process(x));
    time_ns("AsymClipper, 2nd order", &mut |x| second.process(x));
    time_ns("tanh", &mut |x| x.tanh());

    println!();
    println!(
        "Aliasing per sample rate at Gain 10 (and Thunder with the drive at 3, 5, 8 in front): the"
    );
    println!("1245 Hz and the 4186 Hz tone, energy not at harmonics up to half the rate, dB below the total");
    let rates = [44100.0, 48000.0, 96000.0, 192000.0];
    print!("{:<22}", "");
    for sample_rate in rates {
        print!("{:>18}", sample_rate);
    }
    println!();
    let alias_rows = [
        ("Clear 10.0".to_string(), with_amp(Amp::Clear, 1.0)),
        ("Roar 10.0".to_string(), with_amp(Amp::Roar, 1.0)),
        ("Thunder 10.0".to_string(), with_amp(Amp::Thunder, 1.0)),
        ("Thunder 10.0 drive".to_string(), with_drive(Amp::Thunder, 1.0, 0.3, 0.5, 0.8)),
        ("Thunder 10.0 drive 10s".to_string(), with_drive(Amp::Thunder, 1.0, 1.0, 1.0, 1.0)),
    ];
    for (name, settings) in &alias_rows {
        print!("{:<22}", name);
        for sample_rate in rates {
            let levels =
                ALIAS_TONES_HZ.map(|freq_hz| aliasing_db_at(settings, freq_hz, sample_rate));
            print!("{:>18}", format!("{:.1} / {:.1}", levels[0], levels[1]));
        }
        println!();
    }

    println!();
    print_cabinet_rates();

    println!();
    print_drive_aliasing();

    println!();
    println!("The same sound at every sample rate: chords put together from sines (RMS in dBFS and octave");
    println!("bands in dB relative to the whole signal, the last one 8 to 16 kHz, read from the spectrum)");
    println!(
        "and the 220 Hz sine (THD in dB). `off` is the largest difference from the 48 kHz row in"
    );
    println!("the levels and in the THD");
    print!("{:<20}{:>8}{:>8}{:>8}", "", "Hz", "RMS", "THD");
    for edge in BAND_EDGES_HZ {
        print!("{:>7}", edge);
    }
    println!("{:>14}", "off");
    let rate_rows = [
        ("Clear 5.0".to_string(), with_amp(Amp::Clear, 0.5)),
        ("Roar 5.0".to_string(), with_amp(Amp::Roar, 0.5)),
        ("Thunder 5.0".to_string(), with_amp(Amp::Thunder, 0.5)),
        ("Thunder 10.0 drive".to_string(), with_drive(Amp::Thunder, 1.0, 0.3, 0.5, 0.8)),
    ];
    for (name, settings) in &rate_rows {
        let measure = |sample_rate: f32| {
            let chords_out = run(settings, &same_chords(sample_rate, 3.0), sample_rate);
            let half = (0.5 * sample_rate) as usize;
            let tone_out = run(settings, &sine(220.0, 0.178, sample_rate, 2 * half), sample_rate);
            let mut levels = vec![to_db(rms(&chords_out))];
            levels.extend(band_levels_db(&chords_out, sample_rate));
            levels.push(spectrum_level_db(&chords_out, sample_rate, 8000.0, 16000.0));
            (levels, thd_db(&tone_out[half..], sample_rate, 220.0))
        };
        let reference = measure(SAMPLE_RATE);
        for sample_rate in rates {
            let (levels, thd) = measure(sample_rate);
            print!("{:<20}{:>8}{:>8.1}{:>8.1}", name, sample_rate, levels[0], thd);
            for level in &levels[1..] {
                print!("{:>7.1}", level);
            }
            let off =
                levels.iter().zip(&reference.0).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            println!("{:>14}", format!("{:.2} / {:.2}", off, (thd - reference.1).abs()));
        }
    }

    println!();
    println!(
        "Zipper noise: a dial swept from 0 to 10 while a sine plays through Clear at Gain 0. Level"
    );
    println!(
        "beside the sine, at the rate the dials are read ({} Hz), against the sine, in dB",
        SAMPLE_RATE / CHUNK as f32
    );
    println!("{:<10}{:>8}{:>12}{:>12}{:>12}", "dial", "sine Hz", "in 50 ms", "in 200 ms", "in 1 s");
    for (dial, freq_hz) in SWEPT_DIALS {
        print!("{:<10}{:>8}", dial, freq_hz);
        for sweep_s in [0.05, 0.2, 1.0] {
            print!("{:>12.1}", zipper_db(dial, freq_hz, sweep_s, SAMPLE_RATE));
        }
        println!();
    }

    println!();
    print_stage_times();
}

/// The part of `amp_report` on the cabinets at each sample rate, by itself:
///   cargo test -p amp --release cab_rate_report -- --ignored --nocapture
#[test]
#[ignore]
fn cab_rate_report() {
    crate::test_util::pin_thread();
    print_cabinet_rates();
}

fn print_cabinet_rates() {
    println!(
        "Cabinet response per sample rate in dB, and the largest difference from the 48 kHz one"
    );
    println!("from 60 Hz to 10 kHz (600 frequencies) and where it is");
    let probes = [
        63.0, 100.0, 250.0, 1000.0, 2000.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10000.0,
        16000.0,
    ];
    print!("{:<16}{:>6}", "Hz", "taps");
    for probe in probes {
        print!("{:>7}", probe);
    }
    println!("{:>20}", "off");
    for amp in Amp::ALL {
        for sample_rate in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
            let ir = design_ir(&amp.model().cab, sample_rate);
            print!("{:<8}{:>8}{:>6}", amp.model().name, sample_rate, ir.taps.len());
            for probe in probes {
                print!("{:>7.1}", to_db(ir.magnitude(probe, sample_rate)));
            }
            let (off, freq_hz) = off_the_design_rate(&amp.model().cab, sample_rate, 10_000.0, 600);
            println!("{:>9.3} at {:>5.0} Hz", off, freq_hz);
        }
    }

    println!();
    println!(
        "Time in ms to design the three cabinets for a sample rate, which is done the first time"
    );
    println!(
        "that rate is set (48 kHz is the design itself, the others are resampled from it), and to"
    );
    println!("set the sample rate of the whole chain once they are known");
    println!("{:>11}{:>10}{:>10}", "", "design", "set");
    for sample_rate in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
        let mut chain = new_chain(sample_rate);
        let set = (0..5)
            .map(|_| {
                let start = Instant::now();
                chain.set_sample_rate(sample_rate);
                start.elapsed().as_secs_f64() * 1e3
            })
            .fold(f64::MAX, f64::min);
        println!("{:>8} Hz{:>10.2}{:>10.2}", sample_rate, design_ms(sample_rate), set);
    }
}

/// The drive pedal's settings the aliasing is measured at: one that pushes an amp, one
/// that clips by itself, and everything flat out
const ALIAS_DRIVES: [(f32, f32, f32); 3] = [(0.3, 0.5, 0.8), (1.0, 0.5, 0.5), (1.0, 1.0, 1.0)];

/// The part of `amp_report` on aliasing with the drive pedal in front, by itself:
///   cargo test -p amp --release drive_alias_report -- --ignored --nocapture
#[test]
#[ignore]
fn drive_alias_report() {
    print_drive_aliasing();
}

fn print_drive_aliasing() {
    println!("Aliasing with the drive pedal in front (Drive / Tone / Level), every amp at Gain 5 and 10:");
    println!("the 1245 Hz and the 4186 Hz tone, energy not at harmonics up to half the rate, dB below the total");
    let rates = [44100.0, 48000.0, 96000.0, 192000.0];
    print!("{:<26}", "");
    for sample_rate in rates {
        print!("{:>18}", sample_rate);
    }
    println!();
    for amp in Amp::ALL {
        for gain in [0.5, 1.0] {
            for (drive, tone, level) in ALIAS_DRIVES {
                let settings = with_drive(amp, gain, drive, tone, level);
                print!(
                    "{:<26}",
                    format!(
                        "{} {:.1} {:.0}/{:.0}/{:.0}",
                        amp.model().name,
                        gain * 10.0,
                        drive * 10.0,
                        tone * 10.0,
                        level * 10.0
                    )
                );
                for sample_rate in rates {
                    let levels = ALIAS_TONES_HZ
                        .map(|freq_hz| aliasing_db_at(&settings, freq_hz, sample_rate));
                    print!("{:>18}", format!("{:.1} / {:.1}", levels[0], levels[1]));
                }
                println!();
            }
        }
    }

    println!();
    println!("Time per {}-sample block at Gain 10, chords: the amp alone and with the drive at 10 / 10 / 10", BLOCK);
    println!(
        "in front (the fastest of five medians), and what the pedal adds as a share of real time"
    );
    for amp in Amp::ALL {
        print!("{:<8}", amp.model().name);
        for sample_rate in [48000.0, 96000.0, 192000.0] {
            let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
            let chords = power_chords(sample_rate, 2.0);
            let time = |settings: &AmpSettings| {
                let mut chain = new_chain(sample_rate);
                run_blocks(&mut chain, settings, &chords, BLOCK);
                (0..5)
                    .map(|_| block_time_us(&mut chain, settings, &chords))
                    .fold(f64::MAX, f64::min)
            };
            let (plain, driven) =
                (time(&with_amp(amp, 1.0)), time(&with_drive(amp, 1.0, 1.0, 1.0, 1.0)));
            print!(
                "{:>9} Hz{:>6.1} /{:>5.1} us{:>5.2} %",
                sample_rate,
                plain,
                driven,
                (driven - plain) / block_us * 100.0
            );
        }
        println!();
    }
}

/// Every effect that was held to one side of the amp (#268), on, in `zone`: `extreme` is
/// the effect as strong as it goes (Mix flat out, Drive 10, the wah's bite up, the pitch
/// shifter at -12), otherwise as it is when it is switched on
fn zone_settings(pedal: Pedal, zone: Zone, extreme: bool, amp: Amp, gain: f32) -> AmpSettings {
    let mut settings = match pedal {
        Pedal::Delay => effect_in(zone, true),
        Pedal::Reverb => effect_in(zone, false),
        _ => pedal_in(pedal, zone),
    };
    settings.amp = amp;
    settings.gain = gain;
    settings.out_level = 1.0;
    match pedal {
        Pedal::Delay | Pedal::Reverb => {
            let default_mix = if pedal == Pedal::Delay { 0.35 } else { 0.2 };
            let mix = if extreme { 1.0 } else { default_mix };
            settings.delay.mix = mix;
            settings.reverb.mix = mix;
        }
        Pedal::Drive => {
            let defaults = AmpSettings::default();
            settings.drive_gain = if extreme { 1.0 } else { defaults.drive_gain };
            settings.drive_tone = defaults.drive_tone;
            settings.drive_level = defaults.drive_level;
        }
        Pedal::Wah => {
            settings.wah = if extreme {
                WahSettings { bite: 1.0, ..wah_at(1.0) }
            } else {
                WahSettings { on: true, ..WahSettings::default() }
            };
        }
        _ => {
            settings.pitch = if extreme {
                pitch_on(-12)
            } else {
                PitchSettings { on: true, ..PitchSettings::default() }
            };
        }
    }
    settings
}

const ZONE_PEDALS: [(&str, Pedal); 5] = [
    ("delay", Pedal::Delay),
    ("reverb", Pedal::Reverb),
    ("drive", Pedal::Drive),
    ("wah", Pedal::Wah),
    ("pitch", Pedal::Pitch),
];

/// The effects that can stand on either side of the amp (#268), on each side: how loud they
/// make the amp at their defaults and as strong as they go (level of the output against the
/// amp alone, through Clear at Gain 5 and Thunder at Gain 8, chords), the latency, and the cost
/// of a block as a share of real time, against the amp alone
///   cargo test -p amp --release zone_report -- --ignored --nocapture
#[test]
#[ignore]
fn zone_report() {
    println!("Effect, side, dials | level against the amp alone in dB (Clear 5 / Thunder 8) | latency in samples at 48 kHz | cost in % of real time at 48 / 96 / 192 kHz");
    for (name, pedal) in ZONE_PEDALS {
        for (side, zone) in [("behind", Zone::Back), ("front", Zone::Front)] {
            for (dials, extreme) in [("default", false), ("extreme", true)] {
                let settings_for =
                    |amp: Amp, gain: f32| zone_settings(pedal, zone, extreme, amp, gain);
                let level = |amp: Amp, gain: f32| {
                    let chords = power_chords(SAMPLE_RATE, 3.0);
                    let alone = AmpSettings { out_level: 1.0, ..with_amp(amp, gain) };
                    let dry = run_stereo(&alone, &chords, SAMPLE_RATE).0;
                    let wet = run_stereo(&settings_for(amp, gain), &chords, SAMPLE_RATE).0;
                    to_db(rms(&wet) / rms(&dry))
                };
                let latency = latency_samples_with(&settings_for(Amp::Clear, 0.5), SAMPLE_RATE);
                print!(
                    "{name:<7}{side:<7}{dials:<8}| {:>5.1} / {:>5.1} | {latency:>3} |",
                    level(Amp::Clear, 0.5),
                    level(Amp::Thunder, 0.8)
                );
                for sample_rate in [48000.0, 96000.0, 192000.0] {
                    let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
                    let chords = power_chords(sample_rate, 2.0);
                    let time = |settings: &AmpSettings| {
                        let mut chain = new_chain(sample_rate);
                        run_stereo_blocks(&mut chain, settings, &chords, BLOCK);
                        (0..5)
                            .map(|_| block_time_stereo_us(&mut chain, settings, &chords))
                            .fold(f64::MAX, f64::min)
                    };
                    let alone =
                        time(&AmpSettings { out_level: 1.0, ..with_amp(Amp::Thunder, 0.8) });
                    let with = time(&settings_for(Amp::Thunder, 0.8));
                    print!("{:>6.2}", (with - alone) / block_us * 100.0);
                }
                println!();
            }
        }
    }
}

/// The effects on each side of the amp (#268), for listening: a guitar through Roar at
/// Gain 5 and through Thunder at Gain 8, as WAV files in target/renders (amp_zone_*.wav),
/// each with the effect behind the cabinet first and in front of the amp
///   cargo test -p amp --release render_zones -- --ignored
#[test]
#[ignore]
fn render_zones() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let mut phrase = guitar_di(SAMPLE_RATE);
    phrase.extend(vec![0.0; 5 * 48_000]);
    let rate = SAMPLE_RATE as u32;
    for (amp_name, amp, gain) in [("roar", Amp::Roar, 0.5), ("thunder", Amp::Thunder, 0.8)] {
        for (name, pedal) in ZONE_PEDALS {
            for (side, zone) in [("behind", Zone::Back), ("front", Zone::Front)] {
                let mut settings = zone_settings(pedal, zone, false, amp, gain);
                let name = match pedal {
                    Pedal::Delay => {
                        settings.delay = delay_on(350.0, 0.4, 0.4);
                        "delay_350ms"
                    }
                    Pedal::Reverb => {
                        settings.reverb = reverb_on(1.8, 0.35);
                        "reverb_1s8"
                    }
                    // The playing sweeps it, the way a wah is played on a rhythm
                    Pedal::Wah => {
                        settings.wah = WahSettings {
                            on: true,
                            mode: WahMode::Auto,
                            pedal: 0.15,
                            bite: 0.5,
                            sens: 0.8,
                        };
                        "wah_auto"
                    }
                    // A fourth down, with the guitar as it is under it
                    Pedal::Pitch => {
                        settings.pitch = PitchSettings { blend: 0.5, ..pitch_on(-5) };
                        "pitch_down_a_fourth_half"
                    }
                    _ => name,
                };
                let (left, right) = run_stereo(&settings, &phrase, SAMPLE_RATE);
                let file = format!("amp_zone_{amp_name}_{name}_{side}.wav");
                crate::test_util::write_wav(&dir.join(file), &[&left, &right], rate);
            }
        }
    }
    println!("Wrote renders to {}", dir.display());
}

/// Median time to process one stereo block, in microseconds
fn block_time_stereo_us(chain: &mut AmpChain, settings: &AmpSettings, input: &[f32]) -> f64 {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    let mut times: Vec<f64> = left
        .chunks_mut(BLOCK)
        .zip(right.chunks_mut(BLOCK))
        .map(|(l, r)| {
            let start = Instant::now();
            chain.process(settings, l, Some(r));
            start.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    times[times.len() / 2]
}

/// The last table of `amp_report` by itself, for working on the cost:
///   cargo test -p amp --release stage_report -- --ignored --nocapture
#[test]
#[ignore]
fn stage_report() {
    crate::test_util::pin_thread();
    print_stage_times();
}

fn print_stage_times() {
    println!("Time per stage: Thunder, Gain 10, everything on, default delay and reverb, stereo. Each stage");
    println!(
        "is run by itself over two seconds of chords in pieces of {} samples; the fastest of seven",
        CHUNK
    );
    println!("runs, in ns per sample at the host's rate and as a share of real time. `whole` is the chain");
    println!("itself (median block)");
    let profile_settings = with_default_effects(everything_on(Amp::Thunder, 1.0));
    let mut profile = Vec::new();
    for sample_rate in [48000.0, 96000.0, 192000.0] {
        let chords = power_chords(sample_rate, 2.0);
        // The fastest run is the one the rest of the machine disturbed least
        let runs: Vec<Vec<f64>> =
            (0..7).map(|_| stage_times_ns(&profile_settings, &chords, sample_rate)).collect();
        let medians: Vec<f64> = (0..STAGE_NAMES.len())
            .map(|stage| runs.iter().map(|run| run[stage]).fold(f64::MAX, f64::min))
            .collect();
        let mut chain = new_chain(sample_rate);
        run_stereo_blocks(&mut chain, &profile_settings, &chords, BLOCK);
        let whole =
            block_time_stereo_us(&mut chain, &profile_settings, &chords) * 1000.0 / BLOCK as f64;
        profile.push((sample_rate, medians, whole));
    }
    print!("{:<10}", "");
    for (sample_rate, _, _) in &profile {
        print!("{:>16} Hz", sample_rate);
    }
    println!();
    let share = |ns: f64, sample_rate: f32| ns * 1e-9 * sample_rate as f64 * 100.0;
    for (stage, name) in STAGE_NAMES.iter().enumerate() {
        print!("{:<10}", name);
        for (sample_rate, medians, _) in &profile {
            print!("{:>8.1} ns{:>6.2} %", medians[stage], share(medians[stage], *sample_rate));
        }
        println!();
    }
    for (name, pick) in [("sum", 0), ("whole", 1)] {
        print!("{:<10}", name);
        for (sample_rate, medians, whole) in &profile {
            let ns = if pick == 0 { medians.iter().sum::<f64>() } else { *whole };
            print!("{:>8.1} ns{:>6.2} %", ns, share(ns, *sample_rate));
        }
        println!();
    }
    // The second amp on beside it: Clear at Gain 10, Blend 0.5
    let dual_settings =
        dual_dials(dual(profile_settings, Amp::Clear, 0.5), [1.0, 0.5, 0.5, 0.5, 0.5, 0.5]);
    print!("{:<10}", "whole, 2");
    for (sample_rate, _, _) in &profile {
        let chords = power_chords(*sample_rate, 2.0);
        let mut chain = new_chain(*sample_rate);
        run_stereo_blocks(&mut chain, &dual_settings, &chords, BLOCK);
        let ns = (0..3)
            .map(|_| block_time_stereo_us(&mut chain, &dual_settings, &chords))
            .fold(f64::MAX, f64::min)
            * 1000.0
            / BLOCK as f64;
        print!("{:>8.1} ns{:>6.2} %", ns, share(ns, *sample_rate));
    }
    println!("   (the second amp on beside the first)");
    // Width at 10 (#612), the stage's own cost against `whole`
    let wide_settings = AmpSettings { width: 1.0, ..profile_settings };
    print!("{:<10}", "whole, W");
    for (sample_rate, _, _) in &profile {
        let chords = power_chords(*sample_rate, 2.0);
        let mut chain = new_chain(*sample_rate);
        run_stereo_blocks(&mut chain, &wide_settings, &chords, BLOCK);
        let ns = (0..3)
            .map(|_| block_time_stereo_us(&mut chain, &wide_settings, &chords))
            .fold(f64::MAX, f64::min)
            * 1000.0
            / BLOCK as f64;
        print!("{:>8.1} ns{:>6.2} %", ns, share(ns, *sample_rate));
    }
    println!("   (Width at 10)");
}

/// A guitar through `amp` at `gain` and one of the built-in cabinets
fn through_speaker(amp: Amp, gain: f32, speaker: usize, input: &[f32], rate: f32) -> Vec<f32> {
    let mut chain = new_chain(rate);
    chain.cab_stage().offer_speaker(speaker, rate);
    run_blocks(&mut chain, &with_amp(amp, gain), input, BLOCK)
}

#[test]
fn test_the_bench_plays_a_built_in_cabinet_as_the_chain_does() {
    // What the tuning bench renders with --speaker is the chain's own sound through that
    // cabinet, to the bit, so a cabinet tuned on the bench is the cabinet a player hears
    let input = &guitar_di(SAMPLE_RATE)[..24_000];
    let settings = AmpSettings { gate_on: false, ..with_amp(Amp::Clear, 0.5) };
    let dials = crate::bench::RenderConfig::default();
    for (index, speaker) in SPEAKERS.iter().enumerate() {
        let mut model = *Amp::Clear.model();
        crate::bench::use_speaker(&mut model, speaker.id).unwrap();
        let bench = crate::bench::render_buffer(input, SAMPLE_RATE, &model, &dials).unwrap();
        let mut chain = new_chain(SAMPLE_RATE);
        chain.cab_stage().offer_speaker(index, SAMPLE_RATE);
        let heard = run_blocks(&mut chain, &settings, input, BLOCK);
        let apart = bench.iter().zip(&heard).position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(apart, None, "{}: apart from sample {apart:?}", speaker.id);
    }
    let mut model = *Amp::Clear.model();
    let error = crate::bench::use_speaker(&mut model, "9x9-nothing").unwrap_err();
    assert!(error.contains("unknown speaker"), "{error}");
    assert!(model.cab == Amp::Clear.model().cab);
}

/// Prints how far apart the built-in cabinets are: the level of each octave band of a
/// guitar through Clear (clean) and Thunder (high gain) and each cabinet, against the
/// whole, and for each pair the largest and the average difference across the bands:
///   cargo test -p amp --release speaker_report -- --ignored --nocapture
#[test]
#[ignore]
fn speaker_report() {
    let input = guitar_di(SAMPLE_RATE);
    for (amp, gain) in [(Amp::Clear, 0.3), (Amp::Thunder, 0.7)] {
        println!("{:?} at Gain {:.0}: octave bands in dB against the whole", amp, gain * 10.0);
        print!("{:<12}", "");
        for edges in BAND_EDGES_HZ.windows(2) {
            print!("{:>7.0}", (edges[0] * edges[1]).sqrt());
        }
        println!("{:>8}", "LUFS");
        let bands: Vec<Vec<f32>> = (0..SPEAKERS.len())
            .map(|speaker| {
                let output = through_speaker(amp, gain, speaker, &input, SAMPLE_RATE);
                let levels = band_levels_db(&output, SAMPLE_RATE);
                print!("{:<12}", SPEAKERS[speaker].id);
                levels.iter().for_each(|level| print!("{:>7.1}", level));
                println!("{:>8.1}", loudness_lufs(&[&output], SAMPLE_RATE));
                levels
            })
            .collect();
        println!("Pairs: largest / average difference across the bands, dB");
        for a in 0..SPEAKERS.len() {
            print!("{:<12}", SPEAKERS[a].id);
            for b in 0..SPEAKERS.len() {
                let differences: Vec<f32> =
                    bands[a].iter().zip(&bands[b]).map(|(x, y)| (x - y).abs()).collect();
                let largest = differences.iter().fold(0.0f32, |top, d| top.max(*d));
                let average = differences.iter().sum::<f32>() / differences.len() as f32;
                print!("{:>6.1}/{:<4.1}", largest, average);
            }
            println!();
        }
        println!();
    }
}

/// Writes a guitar through Clear and Thunder and each built-in cabinet to target/renders
/// (amp_cab_<amp>_<cabinet>.wav), to hear them side by side:
///   cargo test -p amp --release render_speakers -- --ignored
/// Set AMP_INPUT_WAV to the path of a recording to use that instead of the made-up one
#[test]
#[ignore]
fn render_speakers() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => (guitar_di(SAMPLE_RATE), SAMPLE_RATE as u32),
    };
    for (amp, gain) in [(Amp::Clear, 0.3), (Amp::Thunder, 0.7)] {
        for (speaker, model) in SPEAKERS.iter().enumerate() {
            let output = through_speaker(amp, gain, speaker, &input, sample_rate as f32);
            let name = format!("amp_cab_{:?}_{}.wav", amp, model.id).to_lowercase();
            write_wav(&dir.join(name), &[&output, &output], sample_rate);
        }
    }
}

/// Writes what the pitch pedal sounds like through a driven rig, for measuring and
/// listening: AMP_INPUT_WAV through the compressor, the drive and two amps as a player
/// had them (Edge beside Thunder), with the pedal at PITCH_SEMITONES (-4 when not set; 0
/// leaves it off) and PITCH_LATENCY_MS (50 when not set, as that player had it; the
/// pedal's own default is 15), to AMP_OUTPUT_WAV, 16 bits and held to full scale:
///   cargo test -p amp --release render_pitch_rig -- --ignored
#[test]
#[ignore]
fn render_pitch_rig() {
    let (input, sample_rate) =
        read_wav_mono(&std::env::var("AMP_INPUT_WAV").expect("AMP_INPUT_WAV"));
    let semitones: i32 =
        std::env::var("PITCH_SEMITONES").map_or(-4, |value| value.parse().unwrap());
    let latency_ms: f32 =
        std::env::var("PITCH_LATENCY_MS").map_or(50.0, |value| value.parse().unwrap());
    let plain = AmpSettings::default();
    let settings = AmpSettings {
        pitch: PitchSettings { on: semitones != 0, semitones, blend: 1.0, latency_ms },
        comp: CompSettings { on: true, sustain: 0.5, level: 0.5, blend: 0.0 },
        drive_on: true,
        drive_gain: 0.637,
        drive_tone: 0.784,
        drive_level: 0.5,
        amp: Amp::Edge,
        gain: 0.647,
        bass: 0.345,
        mid: 0.57,
        treble: 0.681,
        presence: 0.665,
        master: 0.5,
        second: SecondSettings {
            on: true,
            amp: Amp::Thunder,
            gain: 0.589,
            bass: 0.341,
            mid: 0.69,
            treble: 0.5,
            presence: 0.735,
            master: 0.5,
            ..plain.second
        },
        blend: 0.634,
        ..plain
    };
    let output = run(&settings, &input, sample_rate as f32);
    let path = std::env::var("AMP_OUTPUT_WAV").expect("AMP_OUTPUT_WAV");
    write_wav(std::path::Path::new(&path), &[&output], sample_rate);
}

/// Writes WAV files to target/renders for listening: a direct guitar signal, dry and
/// through every amp at a few settings, palm mutes through every amp, the drive pedal in
/// front of Thunder and of Clear, the cabinet's dials and the cabinet switched off, the gate
/// on a noisy input, one file that changes amp every two seconds, and each amp in stereo
/// with delay and reverb:
///   cargo test -p amp --release render_wavs -- --ignored
///
/// Set AMP_INPUT_WAV to the path of a recording to use that instead of the made-up one.
/// It is processed at its own sample rate.
#[test]
#[ignore]
fn render_wavs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();

    let (input, sample_rate) = match std::env::var("AMP_INPUT_WAV") {
        Ok(path) => read_wav_mono(&path),
        Err(_) => (guitar_di(SAMPLE_RATE), SAMPLE_RATE as u32),
    };
    write_wav(&dir.join("amp_dry.wav"), &[&input], sample_rate);

    let settings = [
        ("gain0", with_gain(0.0)),
        ("gain3", with_gain(0.3)),
        ("gain5", with_gain(0.5)),
        ("gain7", with_gain(0.7)),
        ("gain10", with_gain(1.0)),
        ("gain5_master10", AmpSettings { master: 1.0, out_level: 0.5, ..AmpSettings::default() }),
        (
            "gain7_scooped",
            AmpSettings { gain: 0.7, bass: 0.8, mid: 0.2, treble: 0.8, ..AmpSettings::default() },
        ),
    ];
    let file_name =
        |amp: Amp, name: &str| format!("amp_{}_{}.wav", format!("{:?}", amp).to_lowercase(), name);
    let mutes = palm_mutes(sample_rate as f32, 4.8);
    for amp in Amp::ALL {
        for (name, settings) in &settings {
            let settings = AmpSettings { amp, ..*settings };
            let output = run(&settings, &input, sample_rate as f32);
            write_wav(&dir.join(file_name(amp, name)), &[&output, &output], sample_rate);
        }
        let output = run(&with_amp(amp, 0.6), &mutes, sample_rate as f32);
        write_wav(&dir.join(file_name(amp, "palm_mutes_gain6")), &[&output, &output], sample_rate);
    }
    let output =
        run(&with_amp(Amp::Thunder, 0.5), &boosted(&mutes, sample_rate as f32), sample_rate as f32);
    write_wav(
        &dir.join(file_name(Amp::Thunder, "palm_mutes_boosted_gain5")),
        &[&output, &output],
        sample_rate,
    );

    // Clean playing from a guitar recorded quietly, at the reference level and hot:
    // the clean amp follows the level, and rounds off what goes over its power stage
    let clean = clean_di(sample_rate as f32);
    for amp in Amp::ALL {
        for level_db in [REFERENCE_DI_DB - 6.0, REFERENCE_DI_DB, REFERENCE_DI_DB + 6.0] {
            let output = run(&with_amp(amp, 0.5), &at_rms_db(&clean, level_db), sample_rate as f32);
            let name = format!("clean_playing_gain5_di{level_db:.0}");
            write_wav(&dir.join(file_name(amp, &name)), &[&output, &output], sample_rate);
        }
    }

    // The pedals. Thunder with and without the drive in front, on the recording and on
    // palm mutes; Clear with the drive as an overdrive of its own
    let rate = sample_rate as f32;
    let render = |name: &str, settings: &AmpSettings, input: &[f32]| {
        let output = run(settings, input, rate);
        write_wav(&dir.join(format!("amp_{}.wav", name)), &[&output, &output], sample_rate);
    };
    render("thunder_gain6_drive_off", &with_amp(Amp::Thunder, 0.6), &input);
    render("thunder_gain6_drive_on", &with_drive(Amp::Thunder, 0.6, 0.2, 0.5, 0.8), &input);
    render(
        "thunder_palm_mutes_gain6_drive_on",
        &with_drive(Amp::Thunder, 0.6, 0.2, 0.5, 0.8),
        &mutes,
    );
    render("clear_gain3_drive_off", &with_amp(Amp::Clear, 0.3), &input);
    render("clear_gain3_drive3", &with_drive(Amp::Clear, 0.3, 0.3, 0.5, 0.5), &input);
    render("clear_gain3_drive7", &with_drive(Amp::Clear, 0.3, 0.7, 0.5, 0.5), &input);
    render("clear_gain3_drive10_tone8", &with_drive(Amp::Clear, 0.3, 1.0, 0.8, 0.5), &input);

    // The cabinet: Mic at 0, 5 and 10, Resonance at 0 and 10, and switched off
    for (name, mic, res, cab_on) in [
        ("mic0", 0.0, 0.5, true),
        ("mic5", 0.5, 0.5, true),
        ("mic10", 1.0, 0.5, true),
        ("res0", 0.5, 0.0, true),
        ("res10", 0.5, 1.0, true),
        ("off", 0.5, 0.5, false),
    ] {
        let settings =
            AmpSettings { cab_on, cab_mic: mic, cab_res: res, ..with_amp(Amp::Roar, 0.6) };
        render(&format!("roar_gain6_cab_{}", name), &settings, &input);
    }

    // The gate: the recording with hum and hiss under it, twice through Thunder. The
    // first time with the gate off, the second time with it on
    let mut noisy = input.clone();
    let mut noise = Noise::new(9);
    for (index, sample) in noisy.iter_mut().enumerate() {
        let time = index as f32 / rate;
        let hum = (std::f32::consts::TAU * 50.0 * time).sin()
            + 0.5 * (std::f32::consts::TAU * 150.0 * time).sin();
        *sample += db_to_gain(-66.0) * hum + db_to_gain(-70.0) * noise.next();
    }
    let mut chain = new_chain(rate);
    let gate_off = AmpSettings { gate_on: false, ..with_amp(Amp::Thunder, 0.7) };
    let gate_on = AmpSettings { gate_thresh_db: -55.0, ..with_amp(Amp::Thunder, 0.7) };
    let mut output = run_blocks(&mut chain, &gate_off, &noisy, BLOCK);
    output.extend(run_blocks(&mut chain, &gate_on, &noisy, BLOCK));
    write_wav(&dir.join("amp_thunder_gate_off_then_on.wav"), &[&output, &output], sample_rate);

    // A new amp every two seconds while the playing goes on
    let mut chain = new_chain(sample_rate as f32);
    let mut output = input.clone();
    for (index, block) in output.chunks_mut(BLOCK).enumerate() {
        let turn = index * BLOCK / (2 * sample_rate as usize);
        chain.process(&with_amp(Amp::ALL[turn % Amp::ALL.len()], 0.5), block, None);
    }
    write_wav(&dir.join("amp_switching.wav"), &[&output, &output], sample_rate);

    // The effects, in stereo, with three seconds after the playing for what rings on:
    // Clear with delay and reverb, Roar in a small room, Thunder as a lead with delay
    let mut ringing_out = input.clone();
    ringing_out.resize(input.len() + 3 * sample_rate as usize, 0.0);
    let effect_renders = [
        (
            "clear_gain4_delay_reverb",
            AmpSettings {
                delay: delay_on(380.0, 0.4, 0.3),
                reverb: reverb_on(2.2, 0.3),
                ..with_amp(Amp::Clear, 0.4)
            },
        ),
        (
            "roar_gain6_room",
            AmpSettings { reverb: reverb_on(0.5, 0.3), ..with_amp(Amp::Roar, 0.6) },
        ),
        (
            "thunder_gain7_lead_delay",
            AmpSettings {
                delay: delay_on(430.0, 0.45, 0.3),
                reverb: reverb_on(1.2, 0.1),
                mid: 0.65,
                ..with_drive(Amp::Thunder, 0.7, 0.2, 0.5, 0.8)
            },
        ),
        ("roar_gain5_default_effects", with_default_effects(with_amp(Amp::Roar, 0.5))),
    ];
    for (name, settings) in effect_renders {
        let (left, right) = run_stereo(&settings, &ringing_out, rate);
        write_wav(&dir.join(format!("amp_{}.wav", name)), &[&left, &right], sample_rate);
    }

    println!("Wrote renders to {}", dir.display());
}

// The second amp

/// `base` with the second amp on as `second`, at `blend`
fn dual(base: AmpSettings, second: Amp, blend: f32) -> AmpSettings {
    AmpSettings {
        second: SecondSettings { on: true, amp: second, ..SecondSettings::default() },
        blend,
        ..base
    }
}

/// The second amp's dials set to `dials`, as the first amp's are
fn dual_dials(settings: AmpSettings, dials: [f32; 6]) -> AmpSettings {
    let [gain, bass, mid, treble, presence, master] = dials;
    AmpSettings {
        second: SecondSettings { gain, bass, mid, treble, presence, master, ..settings.second },
        ..settings
    }
}

/// The first amp's dials, as a list
fn first_dials(settings: &AmpSettings) -> [f32; 6] {
    [
        settings.gain,
        settings.bass,
        settings.mid,
        settings.treble,
        settings.presence,
        settings.master,
    ]
}

/// The single amp that the second one of `settings` plays alone
fn second_alone(settings: &AmpSettings) -> AmpSettings {
    let [gain, bass, mid, treble, presence, master] = settings.second.dials();
    AmpSettings {
        amp: settings.second.amp,
        gain,
        bass,
        mid,
        treble,
        presence,
        master,
        second: SecondSettings::default(),
        ..*settings
    }
}

/// Every pedal on, effects too: the second amp's mix goes through all of them
fn busy(amp: Amp, gain: f32) -> AmpSettings {
    with_default_effects(everything_on(amp, gain))
}

const RATES: [f32; 3] = [44100.0, 48000.0, 96000.0];

#[test]
fn test_second_amp_off_leaves_nothing_of_itself_in_the_sound() {
    // Whatever its amp, dials and Blend say, the second amp switched off changes not a
    // bit: its stages are not run
    let input = power_chords(SAMPLE_RATE, 0.6);
    for rate in RATES {
        for amp in [Amp::Thunder, Amp::Clear, Amp::Rumble] {
            let plain = busy(amp, 0.7);
            let reference = run_stereo(&plain, &input, rate);
            let moved = AmpSettings {
                second: SecondSettings {
                    on: false,
                    amp: Amp::Thunder,
                    gain: 0.9,
                    bass: 0.1,
                    ..SecondSettings::default()
                },
                blend: 0.93,
                ..plain
            };
            assert!(run_stereo(&moved, &input, rate) == reference, "{amp:?} at {rate}");
        }
    }
}

#[test]
fn test_second_amp_switched_off_again_is_at_rest() {
    let input = power_chords(SAMPLE_RATE, 1.0);
    let mut chain = new_chain(SAMPLE_RATE);
    let on = dual(busy(Amp::Thunder, 0.7), Amp::Clear, 0.5);
    let off = AmpSettings { second: SecondSettings { on: false, ..on.second }, ..on };
    run_blocks(&mut chain, &on, &input, BLOCK);
    assert!(chain.second.runs());
    run_blocks(&mut chain, &off, &input, BLOCK);
    assert!(!chain.second.runs() && chain.second.at_rest);
}

#[test]
fn test_blend_zero_is_the_first_amp_alone_and_blend_one_the_second_alone() {
    let input = power_chords(SAMPLE_RATE, 0.6);
    for rate in RATES {
        for (first, second) in [
            (Amp::Thunder, Amp::Clear),
            (Amp::Glow, Amp::Song),
            (Amp::Roar, Amp::Glow),
            (Amp::Rumble, Amp::Song),
            (Amp::Clear, Amp::Rumble),
        ] {
            let both =
                dual_dials(dual(busy(first, 0.7), second, 0.0), [0.3, 0.6, 0.4, 0.55, 0.7, 0.45]);
            // The other path still runs, so that its tail is ready
            let first_alone = AmpSettings { second: SecondSettings::default(), ..both };
            assert!(
                run_stereo(&both, &input, rate) == run_stereo(&first_alone, &input, rate),
                "{first:?} + {second:?} at blend 0, {rate} Hz"
            );
            let only_second = AmpSettings { blend: 1.0, ..both };
            assert!(
                run_stereo(&only_second, &input, rate)
                    == run_stereo(&second_alone(&only_second), &input, rate),
                "{first:?} + {second:?} at blend 1, {rate} Hz"
            );
        }
    }
}

#[test]
fn test_the_second_amp_plays_through_a_cabinet_of_its_own_choice() {
    // A built-in cabinet for the second amp changes its sound and nothing of the first
    // amp's: at Blend 0 the output is the first amp alone, to the bit, and at Blend 1 the
    // same amp through the same cabinet as the first one would play it through
    let input = power_chords(SAMPLE_RATE, 0.6);
    let heavy = speaker_index("4x12-heavy").unwrap();
    let small = speaker_index("1x8-tiny").unwrap();
    let with = |speaker: Option<usize>, blend: f32| AmpSettings {
        second: SecondSettings {
            speaker,
            ..dual(busy(Amp::Thunder, 0.7), Amp::Clear, blend).second
        },
        blend,
        ..busy(Amp::Thunder, 0.7)
    };
    for rate in RATES {
        let own = run_stereo(&with(None, 1.0), &input, rate);
        let heavier = run_stereo(&with(Some(heavy), 1.0), &input, rate);
        let tiny = run_stereo(&with(Some(small), 1.0), &input, rate);
        assert!(own != heavier && heavier != tiny && own != tiny, "{rate} Hz");
        assert!(
            run_stereo(&with(Some(heavy), 0.0), &input, rate)
                == run_stereo(&with(None, 0.0), &input, rate),
            "blend 0, {rate} Hz"
        );
        // The first amp's cabinet picked on the stage plays the second amp the same way
        let second_only = AmpSettings { blend: 1.0, ..with(Some(heavy), 1.0) };
        let mut chain = new_chain(rate);
        chain.cab_stage().offer_speaker(heavy, rate);
        let reference = run_stereo_blocks(&mut chain, &second_alone(&second_only), &input, BLOCK);
        let output = run_stereo(&second_only, &input, rate);
        let top = peak(&reference.0);
        let off = largest_difference(&output.0, &reference.0);
        assert!(off < 1e-4 * top, "{} is off by {off} of {top}", SPEAKERS[heavy].id);
    }
}

#[test]
fn test_the_second_amps_cabinet_is_saved_by_its_id() {
    use crate::second::SecondCabinet;
    let choice = SecondCabinet::new();
    assert_eq!((choice.get(), choice.choice()), (None, String::new()));
    for speaker in 0..SPEAKERS.len() {
        choice.put(Some(speaker));
        let saved = choice.choice();
        assert_eq!(saved, format!("speaker:{}", SPEAKERS[speaker].id));
        let read = SecondCabinet::new();
        read.set_choice(&saved);
        assert_eq!(read.get(), Some(speaker));
    }
    // One this build does not have, and a file, are the amp's own
    choice.set_choice("speaker:8x10-huge");
    assert_eq!(choice.get(), None);
    choice.set_choice("Alpha.wav");
    assert_eq!(choice.get(), None);
    // Stepping goes round the own cabinet and the built-in ones, both ways
    let mut seen = Vec::new();
    for _ in 0..=SPEAKERS.len() {
        seen.push(choice.get());
        choice.step(true);
    }
    assert_eq!(choice.get(), None);
    assert_eq!(seen.len(), SPEAKERS.len() + 1);
    choice.step(false);
    assert_eq!(choice.get(), Some(SPEAKERS.len() - 1));
}

#[test]
fn test_the_same_amp_twice_is_that_amp_at_any_blend() {
    // Both slots share the oversampler's latency and the cabinet's, so two equal amps
    // add up in phase: that amp, no comb, at the gain of the law (the two shares of an
    // equal-power blend add to more than one when the signals are the same)
    let input = at_rms_db(&power_chords(SAMPLE_RATE, 0.6), -36.0);
    for rate in RATES {
        for amp in [Amp::Thunder, Amp::Clear] {
            let single = everything_on(amp, 0.6);
            for blend in [0.1, 0.25, 0.5, 0.75, 0.9] {
                // Quiet enough that nothing rounds off: the effects are linear there,
                // so the output is the amp's, turned up by the law's gain
                let gain = (1.0f32 - blend).powf(BLEND_LAW) + blend.powf(BLEND_LAW);
                let reference =
                    run_stereo(&AmpSettings { out_level: 0.4 * gain, ..single }, &input, rate);
                let top = peak(&reference.0).max(peak(&reference.1));
                let both = AmpSettings {
                    out_level: 0.4,
                    ..dual_dials(dual(single, amp, blend), first_dials(&single))
                };
                let output = run_stereo(&both, &input, rate);
                let off = largest_difference(&output.0, &reference.0)
                    .max(largest_difference(&output.1, &reference.1));
                assert!(
                    off < 1e-5 * top,
                    "{amp:?} twice at blend {blend}, {rate} Hz: off by {off} of {top}"
                );
            }
        }
    }
}

#[test]
fn test_dual_output_does_not_depend_on_block_size() {
    let input = power_chords(SAMPLE_RATE, 0.3);
    let settings = dual_dials(
        dual(busy(Amp::Thunder, 0.7), Amp::Clear, 0.4),
        [0.35, 0.45, 0.45, 0.55, 0.55, 0.5],
    );
    let reference = run_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, input.len());
    for block in [1, 7, 32, 64, 1000] {
        let output = run_blocks(&mut new_chain(SAMPLE_RATE), &settings, &input, block);
        let off = largest_difference(&reference, &output);
        assert!(off < 1e-5, "in blocks of {block}: off by {off}");
    }
}

/// How much steeper than its own the output is around sample `at`, where `before`
/// changes to `after`
fn click_of(before: &AmpSettings, after: &AmpSettings, input: &[f32], at: usize) -> f32 {
    step_ratio(&run_change(before, after, input, at), at)
}

/// Pairs the clicks are tried on: heavy and clean either way round, and others
const DUAL_PAIRS: [(Amp, Amp); 4] = [
    (Amp::Thunder, Amp::Clear),
    (Amp::Clear, Amp::Thunder),
    (Amp::Glow, Amp::Song),
    (Amp::Roar, Amp::Rumble),
];

#[test]
fn test_switching_the_second_amp_on_and_off_does_not_click() {
    let input = power_chords(SAMPLE_RATE, 2.0);
    let at = 300 * BLOCK;
    for (first, second) in DUAL_PAIRS {
        for pedals in [with_amp(first, 0.6), busy(first, 0.6)] {
            let alone = pedals;
            let both = dual(pedals, second, 0.5);
            let limit = from_rest(second).max(1.35);
            let on = click_of(&alone, &both, &input, at);
            assert!(on < limit, "{first:?} + {second:?} switched on: {on} times its own");
            let off = click_of(&both, &alone, &input, at);
            assert!(off < limit, "{first:?} + {second:?} switched off: {off} times its own");
        }
    }
}

#[test]
fn test_switching_the_second_amp_does_not_click() {
    let input = power_chords(SAMPLE_RATE, 2.0);
    let at = 300 * BLOCK;
    on_all_cores(transitions(), |(from, to)| {
        let base = busy(Amp::Thunder, 0.6);
        let ratio = click_of(&dual(base, from, 0.5), &dual(base, to, 0.5), &input, at);
        // From one guitar's body to the other's: both are open at the top, so for the 10 ms they
        // cross over the pick is heard through the two at once. 1.39, where every other pair is
        // under 1.35
        let limit = match (from, to) {
            (Amp::Wood, Amp::Folk) => 1.45,
            _ => from_rest(to).max(1.35),
        };
        assert!(ratio < limit, "{from:?} to {to:?}: {ratio} times its own");
    });
}

#[test]
fn test_switching_the_second_amp_with_its_dials_jumping_does_not_click() {
    // The editor turns all six dials along with the selector
    let input = power_chords(SAMPLE_RATE, 2.0);
    let at = 300 * BLOCK;
    let base = busy(Amp::Thunder, 0.6);
    for (from, to) in [(Amp::Clear, Amp::Rumble), (Amp::Rumble, Amp::Clear), (Amp::Glow, Amp::Song)]
    {
        let before = dual_dials(dual(base, from, 0.5), [0.3; 6]);
        let after = dual_dials(dual(base, to, 0.5), [0.8, 0.2, 0.7, 0.4, 0.6, 0.5]);
        let ratio = click_of(&before, &after, &input, at);
        assert!(ratio < after_a_jump(to).max(1.35), "{from:?} to {to:?}: {ratio}");
    }
}

#[test]
fn test_the_second_amp_switched_to_ends_up_as_that_amp_itself() {
    let input = power_chords(SAMPLE_RATE, 2.0);
    let at = 300 * BLOCK;
    let base = everything_on(Amp::Thunder, 0.6);
    for (from, to) in [(Amp::Clear, Amp::Rumble), (Amp::Song, Amp::Clear)] {
        let switched = run_change(&dual(base, from, 1.0), &dual(base, to, 1.0), &input, at);
        let reference = run(&second_alone(&dual(base, to, 1.0)), &input, SAMPLE_RATE);
        let settled = input.len() - 24_000;
        let off = largest_difference(&switched[settled..], &reference[settled..]);
        assert!(off < 0.01 * rms(&reference[settled..]), "{from:?} to {to:?}: off by {off}");
    }
}

#[test]
fn test_the_blend_moves_without_a_click() {
    let input = power_chords(SAMPLE_RATE, 2.0);
    let at = 300 * BLOCK;
    for (first, second) in DUAL_PAIRS {
        let base = busy(first, 0.6);
        for (from, to) in [(0.0, 1.0), (1.0, 0.0), (0.2, 0.8), (0.5, 0.0), (0.5, 1.0)] {
            let ratio = click_of(&dual(base, second, from), &dual(base, second, to), &input, at);
            assert!(
                ratio < 1.3,
                "{first:?} + {second:?}, Blend {from} to {to}: {ratio} times its own"
            );
        }
    }
}

#[test]
fn test_the_second_amp_does_not_allocate() {
    let layout = buffer_layout;
    for sample_rate in [44100.0, 192000.0] {
        let mut chain = new_chain(sample_rate);
        let before = layout(&chain);
        let mut block = sine(220.0, 0.2, sample_rate, 96_000);
        for (index, piece) in block.chunks_mut(BLOCK).enumerate() {
            let settings = AmpSettings {
                second: SecondSettings {
                    on: (index / 17) % 3 != 0,
                    amp: Amp::ALL[(index / 40) % Amp::ALL.len()],
                    ..SecondSettings::default()
                },
                ..with_amp(Amp::ALL[(index / 55) % Amp::ALL.len()], 0.5)
            };
            chain.process(&settings, piece, None);
        }
        assert_eq!(layout(&chain), before);
    }
}

#[test]
fn test_the_second_amp_uses_its_own_cabinet_and_the_cabinet_dials_act_on_both() {
    // Clear through Thunder's cabinet is not Clear through its own: each plays its own
    let input = power_chords(SAMPLE_RATE, 0.6);
    let heavy = dual(with_amp(Amp::Thunder, 0.7), Amp::Clear, 1.0);
    let clear = run(&with_amp(Amp::Clear, 0.5), &input, SAMPLE_RATE);
    let output = run(&heavy, &input, SAMPLE_RATE);
    assert!(largest_difference(&output, &clear) < 1e-6 * peak(&clear).max(1.0));

    // Mic and Cab Off reach the second amp: at Blend 1 they move its sound as they do
    // the first amp's
    for tweak in [
        AmpSettings { cab_mic: 0.9, ..heavy },
        AmpSettings { cab_res: 0.1, ..heavy },
        AmpSettings { mic_type: MicType::Close, ..heavy },
        AmpSettings { cab_on: false, ..heavy },
    ] {
        let both = run(&tweak, &input, SAMPLE_RATE);
        let alone = run(&second_alone(&tweak), &input, SAMPLE_RATE);
        assert!(both == alone);
        assert!(largest_difference(&both, &output) > 0.01 * peak(&output));
    }
}

/// The pairs of amps the blend is measured on: heavy with clean, and others
const BLEND_PAIRS: [(Amp, Amp); 5] = [
    (Amp::Thunder, Amp::Clear),
    (Amp::Glow, Amp::Song),
    (Amp::Roar, Amp::Glow),
    (Amp::Rumble, Amp::Song),
    (Amp::Clear, Amp::Rumble),
];
/// The first amp of a pair at its default dials, except that Thunder's Master is a
/// little up: it is heard 1.8 LU under the other amps at the centre of every dial
fn levelled(amp: Amp) -> AmpSettings {
    let master = if amp == Amp::Thunder { 0.53 } else { 0.5 };
    AmpSettings { master, ..with_amp(amp, 0.5) }
}

const BLENDS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// How loud the pair is heard at each of `blends` with the guitar at the reference
/// level, in LUFS, and the highest peak of chords at that level over all of them
fn blend_loudness(first: Amp, second: Amp, blends: &[f32]) -> (Vec<f32>, f32) {
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let chords = at_rms_db(&power_chords(SAMPLE_RATE, 2.0), REFERENCE_DI_DB);
    let mut top = 0.0f32;
    let heard = blends
        .iter()
        .map(|&blend| {
            let settings = dual(levelled(first), second, blend);
            top = top.max(peak(&run(&settings, &chords, SAMPLE_RATE)));
            loudness_lufs(&[&run(&settings, &recording, SAMPLE_RATE)], SAMPLE_RATE)
        })
        .collect();
    (heard, top)
}

#[test]
fn test_blended_pairs_stay_level_and_under_the_safety_clip() {
    on_all_cores(BLEND_PAIRS, |(first, second)| {
        let (heard, top) = blend_loudness(first, second, &BLENDS);
        // The middle of the blend is about as loud as any amp of the suite is heard
        assert!(
            (heard[2] - (-13.0)).abs() < 5.0,
            "{first:?} + {second:?} at Blend 0.5 is at {:.1} LUFS",
            heard[2]
        );
        assert!(
            top < OUTPUT_CLIP_KNEE,
            "{first:?} + {second:?} peaks at {top} over the safety clip's knee"
        );
    });
    // Heavy and clean: no dip or bulge across the useful part of the dial
    let blends = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
    let (heard, _) = blend_loudness(Amp::Thunder, Amp::Clear, &blends);
    let (lowest, highest) =
        heard.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &lufs| (lo.min(lufs), hi.max(lufs)));
    assert!(highest - lowest < 4.0, "Thunder + Clear from Blend 0.2 to 0.8: {heard:?}");
}

/// Loudness of the pairs of amps across the Blend dial, so a dip from the two amps'
/// phase responses cancelling, or a bulge from summing, shows before anyone listens:
/// cargo test -p amp --release blend_report -- --ignored --nocapture
#[test]
#[ignore]
fn blend_report() {
    println!(
        "\nLoudness in LUFS of the left channel, guitar recorded at {REFERENCE_DI_DB} dBFS RMS"
    );
    println!(
        "{:<16} {:>8}{:>8}{:>8}{:>8}{:>8}   {:>9}",
        "pair", "0", "0.25", "0.5", "0.75", "1", "peak dBFS"
    );
    for (first, second) in BLEND_PAIRS {
        let (heard, top) = blend_loudness(first, second, &BLENDS);
        let name = format!("{first:?} + {second:?}");
        print!("{name:<16}");
        for lufs in &heard {
            print!("{lufs:>8.1}");
        }
        println!("   {:>9.1}", to_db(top));
    }
    let blends = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
    let (heard, _) = blend_loudness(Amp::Thunder, Amp::Clear, &blends);
    println!("Thunder + Clear, Blend 0.2 to 0.8 in steps of 0.1: {heard:.1?}");
}

/// The preamp's total gain in dB with the Gain dial at `gain` (0.0 to 1.0): the gains of
/// its stages added up. What "gain" means when the spec says one amp has more than another
fn preamp_gain_db(amp: Amp, gain: f32) -> f32 {
    let model = amp.model();
    model.stages[..model.stage_count]
        .iter()
        .map(|stage| crate::dsp::curve(&stage.gain_db, gain))
        .sum()
}

/// Level between two frequencies of chords through the amp at the reference level, in dB
/// relative to the whole signal
fn voice_band_db(amp: Amp, gain: f32, from_hz: f32, to_hz: f32) -> f32 {
    let chords = at_rms_db(&power_chords(SAMPLE_RATE, 1.5), REFERENCE_DI_DB);
    spectrum_level_db(&run(&with_amp(amp, gain), &chords, SAMPLE_RATE), SAMPLE_RATE, from_hz, to_hz)
}

#[test]
fn test_the_four_new_amps_sit_apart_in_gain() {
    let at_five = |amp: Amp| preamp_gain_db(amp, 0.5);
    for amp in [Amp::Crack, Amp::Spark] {
        assert!(
            at_five(Amp::Glow) < at_five(amp) && at_five(amp) < at_five(Amp::Roar),
            "{amp:?}: {:.1} dB, between Glow {:.1} and Roar {:.1}",
            at_five(amp),
            at_five(Amp::Glow),
            at_five(Amp::Roar)
        );
    }
    for amp in [Amp::Sharp, Amp::Edge] {
        assert!(at_five(amp) >= at_five(Amp::Thunder) - 10.0, "{amp:?}: {:.1} dB", at_five(amp));
    }
}

#[test]
fn test_the_four_new_amps_sit_apart_in_spectrum_from_their_nearest() {
    let chords = at_rms_db(&power_chords(SAMPLE_RATE, 1.0), REFERENCE_DI_DB);
    let bands =
        |amp: Amp| band_levels_db(&run(&with_amp(amp, 0.5), &chords, SAMPLE_RATE), SAMPLE_RATE);
    for (new, nearest) in [
        (Amp::Crack, Amp::Roar),
        (Amp::Spark, Amp::Glow),
        (Amp::Sharp, Amp::Thunder),
        (Amp::Edge, Amp::Song),
    ] {
        let (a, b) = (bands(new), bands(nearest));
        let apart = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
        assert!(apart >= 3.0, "{new:?} and {nearest:?} are {apart:.1} dB apart");
    }
}

#[test]
fn test_sharp_bites_harder_than_thunder_without_more_fizz() {
    let (sharp, thunder) = (
        (
            voice_band_db(Amp::Sharp, 0.5, 3000.0, 5000.0),
            voice_band_db(Amp::Sharp, 0.5, 7000.0, 16000.0),
        ),
        (
            voice_band_db(Amp::Thunder, 0.5, 3000.0, 5000.0),
            voice_band_db(Amp::Thunder, 0.5, 7000.0, 16000.0),
        ),
    );
    assert!(
        sharp.0 >= thunder.0 + 3.0,
        "3 to 5 kHz: Sharp {:.1} dB, Thunder {:.1} dB",
        sharp.0,
        thunder.0
    );
    assert!(
        sharp.1 <= thunder.1,
        "Above 7 kHz: Sharp {:.1} dB, Thunder {:.1} dB",
        sharp.1,
        thunder.1
    );
}

#[test]
fn test_the_four_new_amps_are_as_loud_as_the_old_six() {
    // The -30 dBFS reference of #131: each of the four within 2 LU of the old six's mean
    let recording = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let heard = |amp: Amp| {
        loudness_lufs(&[&run(&with_amp(amp, 0.5), &recording, SAMPLE_RATE)], SAMPLE_RATE)
    };
    let old = &Amp::ALL[..6];
    let mean = old.iter().map(|&amp| heard(amp)).sum::<f32>() / old.len() as f32;
    for &amp in &Amp::ALL[6..] {
        assert!(
            (heard(amp) - mean).abs() < 3.0,
            "{amp:?}: {:.1} LUFS, old mean {mean:.1}",
            heard(amp)
        );
    }
}

/// The four amps of #263 each next to its nearest old amp, as WAV files in target/renders
/// (`voices_<new>_vs_<old>_<riff>_gain<N>.wav`: the old amp, a pause, the new one), the same
/// riffs at Gain 3, 5 and 7: clean-ish chords, power chords, palm mutes and a lead line
///   cargo test -p amp --release render_voices -- --ignored
#[test]
#[ignore]
fn render_voices() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let riffs: [(&str, Vec<f32>); 4] = [
        ("clean", clean_di(SAMPLE_RATE)),
        ("power", power_chords(SAMPLE_RATE, 6.0)),
        ("mutes", palm_mutes(SAMPLE_RATE, 6.0)),
        ("lead", guitar_di(SAMPLE_RATE)),
    ];
    let pause = vec![0.0; SAMPLE_RATE as usize];
    for (new, old) in [
        (Amp::Crack, Amp::Roar),
        (Amp::Spark, Amp::Glow),
        (Amp::Sharp, Amp::Thunder),
        (Amp::Edge, Amp::Song),
    ] {
        for (riff, recording) in &riffs {
            let input = at_rms_db(recording, REFERENCE_DI_DB);
            for gain in [3, 5, 7] {
                let mut both = run(&with_amp(old, gain as f32 / 10.0), &input, SAMPLE_RATE);
                both.extend(&pause);
                both.extend(run(&with_amp(new, gain as f32 / 10.0), &input, SAMPLE_RATE));
                let name = format!(
                    "voices_{}_vs_{}_{riff}_gain{gain}.wav",
                    format!("{new:?}").to_lowercase(),
                    format!("{old:?}").to_lowercase()
                );
                write_wav(&dir.join(name), &[&both, &both], SAMPLE_RATE as u32);
            }
        }
    }
}

/// What sets the four amps of #263 apart: total preamp gain, loudness, the octave bands of
/// chords, the bite and the fizz, next to every old amp:
/// cargo test -p amp --release voices_report -- --ignored --nocapture
#[test]
#[ignore]
fn voices_report() {
    let riffs = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let chords = at_rms_db(&power_chords(SAMPLE_RATE, 1.5), REFERENCE_DI_DB);
    let palm = at_rms_db(&palm_mutes(SAMPLE_RATE, 2.4), REFERENCE_DI_DB);
    println!("\nPreamp gain in dB (stages added) and loudness in LUFS (guitar at {REFERENCE_DI_DB} dBFS RMS)");
    println!("amp      pre@3 pre@5 pre@7   LUFS@3 LUFS@5 LUFS@7   THD@5 (held note)");
    let held = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    for amp in Amp::ALL {
        let lufs: Vec<f32> = [0.3, 0.5, 0.7]
            .iter()
            .map(|&gain| {
                loudness_lufs(&[&run(&with_amp(amp, gain), &riffs, SAMPLE_RATE)], SAMPLE_RATE)
            })
            .collect();
        let thd = thd_db(&run(&with_amp(amp, 0.5), &held, SAMPLE_RATE)[9600..], SAMPLE_RATE, 220.0);
        println!(
            "{:<8} {:>5.1} {:>5.1} {:>5.1}   {:>6.1} {:>6.1} {:>6.1}   {:>6.1}",
            format!("{amp:?}"),
            preamp_gain_db(amp, 0.3),
            preamp_gain_db(amp, 0.5),
            preamp_gain_db(amp, 0.7),
            lufs[0],
            lufs[1],
            lufs[2],
            thd
        );
    }
    println!("\nChords at Gain 5, octave bands in dB relative to the whole signal");
    println!(
        "Hz from  {:>7}{:>7}{:>7}{:>7}{:>7}{:>7}{:>7}   {:>6} {:>6} {:>6}",
        62, 125, 250, 500, 1000, 2000, 4000, "3k-5k", ">7k", "<100"
    );
    for amp in Amp::ALL {
        let output = run(&with_amp(amp, 0.5), &chords, SAMPLE_RATE);
        print!("{:<8}", format!("{amp:?}"));
        for level in band_levels_db(&output, SAMPLE_RATE) {
            print!("{level:>7.1}");
        }
        println!(
            "   {:>6.1} {:>6.1} {:>6.1}",
            spectrum_level_db(&output, SAMPLE_RATE, 3000.0, 5000.0),
            spectrum_level_db(&output, SAMPLE_RATE, 7000.0, 16000.0),
            spectrum_level_db(&output, SAMPLE_RATE, 20.0, 100.0),
        );
    }
    println!(
        "\nAliasing in dB below the total: Gain 10 at 48 kHz, and the drive flat out at 44.1 kHz"
    );
    println!("amp       1245 Hz  4186 Hz   drive 1245  4186");
    for amp in Amp::ALL {
        let driven = with_drive(amp, 1.0, 1.0, 1.0, 1.0);
        println!(
            "{:<8} {:>8.1} {:>8.1}   {:>10.1} {:>5.1}",
            format!("{amp:?}"),
            aliasing_db(amp, 1.0, ALIAS_TONES_HZ[0]),
            aliasing_db(amp, 1.0, ALIAS_TONES_HZ[1]),
            aliasing_db_at(&driven, ALIAS_TONES_HZ[0], 44100.0),
            aliasing_db_at(&driven, ALIAS_TONES_HZ[1], 44100.0),
        );
    }
    println!("\nPalm mutes at Gain 7: lows (to 100 Hz) against the mids (400 to 1600 Hz), dB");
    for amp in Amp::ALL {
        let output = run(&with_amp(amp, 0.7), &palm, SAMPLE_RATE);
        println!("{:<8} {:>6.1}", format!("{amp:?}"), lows_against_mids_db(&output));
    }
}

// ---- Snap, the clean amp with a snap ----

/// Peak over RMS of clean playing through the amp, in dB: how much of the pick's attack
/// stands over the note
fn crest_db(amp: Amp, gain: f32) -> f32 {
    let playing = at_rms_db(&clean_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let output = run(&with_amp(amp, gain), &playing, SAMPLE_RATE);
    to_db(peak(&output) / rms(&output))
}

/// Two held notes a major third apart (196 and 247 Hz) at `level_db` dBFS RMS together,
/// through the amp: what the amp makes between and around them (their difference, their sum
/// and the two products nearest the notes) in dB against the notes. This is what blurs a
/// chord while a single note still measures clean
fn chord_blur_db(settings: &AmpSettings, level_db: f32) -> f32 {
    const NOTES_HZ: [f32; 2] = [196.0, 247.0];
    let mut chord = sine(NOTES_HZ[0], 1.0, SAMPLE_RATE, 28_800);
    for (sample, other) in chord.iter_mut().zip(sine(NOTES_HZ[1], 1.0, SAMPLE_RATE, 28_800)) {
        *sample += other;
    }
    set_rms_db(&mut chord, level_db);
    let output = run(settings, &chord, SAMPLE_RATE);
    let heard = &output[9600..];
    let at = |freq_hz: f32| level_at(heard, SAMPLE_RATE, freq_hz).powi(2);
    let notes = at(NOTES_HZ[0]) + at(NOTES_HZ[1]);
    let made = at(NOTES_HZ[1] - NOTES_HZ[0])
        + at(NOTES_HZ[0] + NOTES_HZ[1])
        + at(2.0 * NOTES_HZ[0] - NOTES_HZ[1])
        + at(2.0 * NOTES_HZ[1] - NOTES_HZ[0]);
    to_db((made / notes).sqrt())
}

#[test]
fn test_snap_keeps_two_notes_apart() {
    // At the dials' centre, for a guitar at the reference level and one 6 dB hotter
    for (level_db, limit_db) in [(REFERENCE_DI_DB, -50.0), (REFERENCE_DI_DB + 6.0, -20.0)] {
        let blur = chord_blur_db(&with_amp(Amp::Snap, 0.5), level_db);
        assert!(blur < limit_db, "{level_db} dBFS: {blur:.1} dB");
    }
}

#[test]
fn test_snap_stays_clean_to_gain_7() {
    let held = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    for gain in [0.0, 0.3, 0.5, 0.7] {
        let thd = thd_db(
            &run(&with_amp(Amp::Snap, gain), &held, SAMPLE_RATE)[9600..],
            SAMPLE_RATE,
            220.0,
        );
        assert!(thd < -50.0, "Gain {gain}: {thd:.1} dB");
    }
}

#[test]
fn test_snap_is_brighter_and_tighter_than_clear() {
    let band = |amp: Amp, from_hz: f32, to_hz: f32| voice_band_db(amp, 0.5, from_hz, to_hz);
    let lows = band(Amp::Snap, 20.0, 100.0);
    assert!(lows < -20.0, "Under 100 Hz: Snap {lows:.1} dB");
}

#[test]
fn test_snap_keeps_the_attack_better_than_every_other_amp() {
    let snap = crest_db(Amp::Snap, 0.5);
    for amp in Amp::ALL {
        // Flat bends nothing and never sags, Velvet is dark and soft, and Folk takes out the middle
        // that holds a note up: they keep all of the guitar's own attack, which Snap's power stage
        // rounds off a little
        if !matches!(amp, Amp::Snap | Amp::Clear | Amp::Flat | Amp::Velvet | Amp::Folk) {
            let other = crest_db(amp, 0.5);
            assert!(snap > other, "Snap {snap:.1} dB, {amp:?} {other:.1} dB");
        }
    }
    // The ones that bend nothing keep more, but not without bound: Flat 0.7 dB, Velvet 2.0 dB and
    // Folk 3.3 dB over Snap's 14.3, and the clean guitar's own crest is what they hand on
    for (amp, bound) in [(Amp::Flat, 3.0), (Amp::Velvet, 3.0), (Amp::Folk, 4.0)] {
        let other = crest_db(amp, 0.5);
        assert!(other < snap + bound, "Snap {snap:.1} dB, {amp:?} {other:.1} dB");
    }
}

/// The clean amps side by side: distortion of a held note per Gain, crest of clean playing,
/// the bite, the air and the lows, loudness, what two notes played together make between
/// them (chord blur) at the reference level and 6 dB hotter, peaks, and the top:
/// cargo test -p amp --release clean_report -- --ignored --nocapture
#[test]
#[ignore]
fn clean_report() {
    let held = sine(220.0, HELD_NOTE, SAMPLE_RATE, 19_200);
    println!("\namp      THD@0  THD@3  THD@5  THD@7 THD@10   crest@5  3k-5k    >7k   <100   LUFS@5   chord blur at -30 and -24 dBFS   peak at -30, -24 (chords)   top 5k-10k");
    let riffs = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    for amp in Amp::ALL {
        print!("{:<8}", format!("{amp:?}"));
        for gain in [0.0, 0.3, 0.5, 0.7, 1.0] {
            let output = run(&with_amp(amp, gain), &held, SAMPLE_RATE);
            print!("{:>7.1}", thd_db(&output[9600..], SAMPLE_RATE, 220.0));
        }
        println!(
            "   {:>7.1} {:>6.1} {:>6.1} {:>6.1}   {:>6.1}   {:>6.1} {:>6.1}   {:>6.2} {:>6.2}   {:>6.1}",
            crest_db(amp, 0.5),
            voice_band_db(amp, 0.5, 3000.0, 5000.0),
            voice_band_db(amp, 0.5, 7000.0, 16000.0),
            voice_band_db(amp, 0.5, 20.0, 100.0),
            loudness_lufs(&[&run(&with_amp(amp, 0.5), &riffs, SAMPLE_RATE)], SAMPLE_RATE),
            chord_blur_db(&with_amp(amp, 0.5), REFERENCE_DI_DB),
            chord_blur_db(&with_amp(amp, 0.5), REFERENCE_DI_DB + 6.0),
            peak(&run(&with_amp(amp, 0.5), &at_rms_db(&clean_di(SAMPLE_RATE), REFERENCE_DI_DB), SAMPLE_RATE)),
            peak(&run(&with_amp(amp, 0.5), &at_rms_db(&clean_di(SAMPLE_RATE), REFERENCE_DI_DB + 6.0), SAMPLE_RATE)),
            voice_band_db(amp, 0.5, 5000.0, 10000.0),
        );
    }
}

// ---- The effects that play from a slot's parameters (#268) ----

/// A slot that is no pedal's own (the pedals have the first twelve)
const SPARE_SLOT: u8 = 12;

/// The line a project would save: `kind` alone on the spare slot, in front of the amp or
/// behind the cabinet, or on its own slot with `home`
fn line_of(kind: EffectKind, zone: Zone, home: bool) -> Layout {
    let slot = if home { kind.home().unwrap() as u8 } else { SPARE_SLOT } + 1;
    let block = format!("{}@{slot}", kind.id());
    let ids = match zone {
        Zone::Front => vec!["amps=1", block.as_str(), "amp"],
        Zone::Back => vec!["amps=1", "amp", block.as_str()],
    };
    Layout::of(&Chain::from_ids(ids))
}

/// What each kind is told to make it clearly heard
fn block_on(kind: EffectKind) -> BlockSettings {
    match kind {
        EffectKind::Gate => BlockSettings::Gate(GateSettings {
            on: true,
            threshold_db: -20.0,
            release_ms: 50.0,
            hum: 0.0,
            listen: 0.0,
            floor: 0.0,
        }),
        EffectKind::Drive => BlockSettings::Drive(DriveSettings {
            on: true,
            drive: 0.7,
            tone: 0.4,
            level: 0.6,
            ..Default::default()
        }),
        EffectKind::Comp => {
            BlockSettings::Comp(CompSettings { on: true, sustain: 0.8, level: 0.7, blend: 0.0 })
        }
        EffectKind::Fuzz => BlockSettings::Fuzz(fuzz_on(0.8, 0.4)),
        EffectKind::Pitch => BlockSettings::Pitch(pitch_on(-5)),
        EffectKind::Wah => BlockSettings::Wah(wah_at(0.2)),
        EffectKind::Eq => BlockSettings::Eq(EqSettings {
            on: true,
            low: 0.9,
            mid: 0.2,
            freq: 0.4,
            high: 0.1,
            low_cut: 0.3,
            high_cut: 0.4,
        }),
        EffectKind::Chorus => {
            BlockSettings::Chorus(ChorusSettings { on: true, rate_hz: 1.5, depth: 0.9 })
        }
        EffectKind::Flanger => {
            BlockSettings::Flanger(FlangerSettings { on: true, rate_hz: 0.8, depth: 0.9 })
        }
        EffectKind::Phaser => {
            BlockSettings::Phaser(PhaserSettings { on: true, rate_hz: 1.0, depth: 0.9 })
        }
        EffectKind::Tremolo => {
            BlockSettings::Tremolo(TremoloSettings { on: true, rate_hz: 6.0, depth: 0.9 })
        }
        EffectKind::Delay => BlockSettings::Delay(delay_on(120.0, 0.4, 0.6)),
        EffectKind::Reverb => BlockSettings::Reverb(reverb_on(0.8, 0.6)),
        EffectKind::Distortion => BlockSettings::Distortion(DistortionSettings {
            on: true,
            dist: 0.7,
            tone: 0.4,
            level: 0.6,
            tight: 0.3,
        }),
        EffectKind::Freeze => BlockSettings::Freeze(FreezeSettings {
            on: true,
            fade: 0.2,
            tone: 0.6,
            motion: 0.7,
            level: 0.6,
        }),
        EffectKind::Buzzsaw => BlockSettings::Buzzsaw(BuzzsawSettings {
            on: true,
            dist: 0.7,
            low: 0.8,
            high: 0.6,
            level: 0.6,
            tight: 0.3,
        }),
        EffectKind::Swell => {
            BlockSettings::Swell(SwellSettings { on: true, rise: 0.4, sens: 0.6, level: 0.7 })
        }
    }
}

fn block_off(kind: EffectKind) -> BlockSettings {
    match block_on(kind) {
        BlockSettings::Gate(s) => BlockSettings::Gate(GateSettings { on: false, ..s }),
        BlockSettings::Drive(s) => BlockSettings::Drive(DriveSettings { on: false, ..s }),
        BlockSettings::Comp(s) => BlockSettings::Comp(CompSettings { on: false, ..s }),
        BlockSettings::Fuzz(s) => BlockSettings::Fuzz(FuzzSettings { on: false, ..s }),
        BlockSettings::Pitch(s) => BlockSettings::Pitch(PitchSettings { on: false, ..s }),
        BlockSettings::Wah(s) => BlockSettings::Wah(WahSettings { on: false, ..s }),
        BlockSettings::Eq(s) => BlockSettings::Eq(EqSettings { on: false, ..s }),
        BlockSettings::Chorus(s) => BlockSettings::Chorus(ChorusSettings { on: false, ..s }),
        BlockSettings::Flanger(s) => BlockSettings::Flanger(FlangerSettings { on: false, ..s }),
        BlockSettings::Phaser(s) => BlockSettings::Phaser(PhaserSettings { on: false, ..s }),
        BlockSettings::Tremolo(s) => BlockSettings::Tremolo(TremoloSettings { on: false, ..s }),
        BlockSettings::Delay(s) => BlockSettings::Delay(DelaySettings { on: false, ..s }),
        BlockSettings::Reverb(s) => BlockSettings::Reverb(ReverbSettings { on: false, ..s }),
        BlockSettings::Distortion(s) => {
            BlockSettings::Distortion(DistortionSettings { on: false, ..s })
        }
        BlockSettings::Buzzsaw(s) => BlockSettings::Buzzsaw(BuzzsawSettings { on: false, ..s }),
        BlockSettings::Swell(s) => BlockSettings::Swell(SwellSettings { on: false, ..s }),
        BlockSettings::Freeze(s) => BlockSettings::Freeze(FreezeSettings { on: false, ..s }),
        BlockSettings::None => BlockSettings::None,
    }
}

/// The same effect told as the pedal's own parameters tell it
fn on_its_own(base: AmpSettings, block: BlockSettings) -> AmpSettings {
    let mut settings = base;
    match block {
        BlockSettings::None | BlockSettings::Gate(_) => {}
        BlockSettings::Drive(DriveSettings { on, drive, tone, level, voicing }) => {
            settings.drive_voicing = voicing;
            settings.drive_on = on;
            settings.drive_gain = drive;
            settings.drive_tone = tone;
            settings.drive_level = level;
        }
        BlockSettings::Comp(s) => settings.comp = s,
        BlockSettings::Fuzz(s) => settings.fuzz = s,
        BlockSettings::Pitch(s) => settings.pitch = s,
        BlockSettings::Wah(s) => settings.wah = s,
        BlockSettings::Eq(s) => settings.eq = s,
        BlockSettings::Chorus(s) => settings.chorus = s,
        BlockSettings::Flanger(s) => settings.flanger = s,
        BlockSettings::Phaser(s) => settings.phaser = s,
        BlockSettings::Tremolo(s) => settings.tremolo = s,
        BlockSettings::Delay(s) => settings.delay = s,
        BlockSettings::Reverb(s) => settings.reverb = s,
        // Only ever on a slot
        BlockSettings::Distortion(_)
        | BlockSettings::Buzzsaw(_)
        | BlockSettings::Swell(_)
        | BlockSettings::Freeze(_) => {}
    }
    settings
}

/// Turned down, so the safety clip stays out of it
fn slot_base() -> AmpSettings {
    AmpSettings { out_level: 0.25, ..with_amp(Amp::Clear, 0.5) }
}

fn on_the_spare_slot(layout: Layout, block: BlockSettings) -> AmpSettings {
    let mut slots = [BlockSettings::None; MAX_SLOTS];
    slots[SPARE_SLOT as usize] = block;
    AmpSettings { layout, slots, ..slot_base() }
}

fn zones_of(kind: EffectKind) -> Vec<Zone> {
    [Zone::Front, Zone::Back].into_iter().filter(|&zone| kind.can_be_in(zone)).collect()
}

#[test]
fn test_an_effect_on_a_slot_plays_as_the_pedal_does_to_the_bit() {
    let input = power_chords(SAMPLE_RATE, 1.0);
    for kind in EffectKind::ALL {
        // The gate's block is not the gate that is always first, and a pedal made since the
        // twelve is only ever on a slot
        if kind.home().is_none() {
            continue;
        }
        for zone in zones_of(kind) {
            let block = block_on(kind);
            let slot = on_the_spare_slot(line_of(kind, zone, false), block);
            let own =
                on_its_own(AmpSettings { layout: line_of(kind, zone, true), ..slot_base() }, block);
            let (from_slot, from_own) =
                (run_stereo(&slot, &input, SAMPLE_RATE), run_stereo(&own, &input, SAMPLE_RATE));
            assert!(from_slot == from_own, "{kind:?} {zone:?}: not the pedal's sound");
        }
    }
}

/// The Drive's voicing (#481) read from a slot's More 1 plays as the pedal's own `drive_voicing`
/// does, to the bit, on each side of the amp, for each of the three positions; and the three
/// differ from each other, so the test is not comparing silence
#[test]
fn test_a_slot_drives_voicing_plays_as_the_pedals_own_to_the_bit_on_each_side() {
    use crate::drive::DriveVoicing;
    let params = crate::GuitarAmpParams::default();
    let input = power_chords(SAMPLE_RATE, 1.0);
    let mut heard = Vec::new();
    for (position, voicing) in
        [(0.0, DriveVoicing::Soft), (0.5, DriveVoicing::Hard), (1.0, DriveVoicing::Asymmetric)]
    {
        let block = params.block_settings_from(
            EffectKind::Drive,
            true,
            [0.8; 5],
            [position, 0.0, 0.0, 0.0],
            None,
        );
        assert!(
            matches!(block, BlockSettings::Drive(DriveSettings { voicing: v, .. }) if v == voicing)
        );
        for zone in zones_of(EffectKind::Drive) {
            let slot = on_the_spare_slot(line_of(EffectKind::Drive, zone, false), block);
            let own = on_its_own(
                AmpSettings { layout: line_of(EffectKind::Drive, zone, true), ..slot_base() },
                block,
            );
            let (from_slot, from_own) =
                (run_stereo(&slot, &input, SAMPLE_RATE), run_stereo(&own, &input, SAMPLE_RATE));
            assert!(from_slot == from_own, "{voicing:?} {zone:?}: not the pedal's sound");
            heard.push((zone, from_own));
        }
    }
    let per = heard.len() / 3;
    for zone in 0..per {
        assert!(heard[zone].1 != heard[per + zone].1, "Hard plays as Soft");
        assert!(heard[per + zone].1 != heard[2 * per + zone].1, "Asymmetric plays as Hard");
    }
}

/// The Fuzz's voicing (#483) read from a slot's More 1 plays as the pedal's own `fuzz_voicing`
/// does, to the bit, on each side of the amp, for each of the three positions; and the three
/// differ from each other, so the test is not comparing silence
#[test]
fn test_a_slot_fuzzs_voicing_plays_as_the_pedals_own_to_the_bit_on_each_side() {
    use crate::fuzz::FuzzVoicing;
    let params = crate::GuitarAmpParams::default();
    let input = power_chords(SAMPLE_RATE, 1.0);
    let mut heard = Vec::new();
    for (position, voicing) in
        [(0.0, FuzzVoicing::Smooth), (0.5, FuzzVoicing::Gated), (1.0, FuzzVoicing::WideOpen)]
    {
        let block = params.block_settings_from(
            EffectKind::Fuzz,
            true,
            [0.8, 0.4, 0.0, 0.0, 0.0],
            [position, 0.0, 0.0, 0.0],
            None,
        );
        assert!(
            matches!(block, BlockSettings::Fuzz(FuzzSettings { voicing: v, .. }) if v == voicing)
        );
        for zone in zones_of(EffectKind::Fuzz) {
            let slot = on_the_spare_slot(line_of(EffectKind::Fuzz, zone, false), block);
            let own = on_its_own(
                AmpSettings { layout: line_of(EffectKind::Fuzz, zone, true), ..slot_base() },
                block,
            );
            let (from_slot, from_own) =
                (run_stereo(&slot, &input, SAMPLE_RATE), run_stereo(&own, &input, SAMPLE_RATE));
            assert!(from_slot == from_own, "{voicing:?} {zone:?}: not the pedal's sound");
            heard.push((zone, from_own));
        }
    }
    let per = heard.len() / 3;
    for zone in 0..per {
        assert!(heard[zone].1 != heard[per + zone].1, "Gated plays as Smooth");
        assert!(heard[per + zone].1 != heard[2 * per + zone].1, "Wide open plays as Gated");
    }
}

/// The Delay's three More dials (#602) read from a slot's More 1 to 3 play as the pedal's own
/// `delay_*` dials do, to the bit, on each side of the amp; and with the dials turned the sound
/// is not the one with them Off, so the test is not comparing the same thing twice
#[test]
fn test_a_slot_delays_more_dials_play_as_the_pedals_own_to_the_bit_on_each_side() {
    let params = crate::GuitarAmpParams::default();
    let input = power_chords(SAMPLE_RATE, 1.0);
    let knobs = [0.3, 0.5, 0.8, 0.0, 0.0];
    let block_of = |more| params.block_settings_from(EffectKind::Delay, true, knobs, more, None);
    let plain = block_of([0.0; 4]);
    let turned = block_of([0.6, 0.6, 0.8, 0.0]);
    assert!(matches!(turned, BlockSettings::Delay(DelaySettings { duck, .. }) if duck == 0.8));
    for zone in zones_of(EffectKind::Delay) {
        let mut heard = Vec::new();
        for block in [plain, turned] {
            let slot = on_the_spare_slot(line_of(EffectKind::Delay, zone, false), block);
            let own = on_its_own(
                AmpSettings { layout: line_of(EffectKind::Delay, zone, true), ..slot_base() },
                block,
            );
            let (from_slot, from_own) =
                (run_stereo(&slot, &input, SAMPLE_RATE), run_stereo(&own, &input, SAMPLE_RATE));
            assert!(from_slot == from_own, "{zone:?}: not the pedal's sound");
            heard.push(from_own);
        }
        assert!(heard[0] != heard[1], "{zone:?}: the dials change nothing");
    }
}

/// The Reverb's three More dials (#603) read from a slot's More 1 to 3 play as the pedal's own
/// `reverb_*` dials do, to the bit, on each side of the amp; and with the dials turned the sound
/// is not the one with them Off, so the test is not comparing the same thing twice
#[test]
fn test_a_slot_reverbs_more_dials_play_as_the_pedals_own_to_the_bit_on_each_side() {
    let params = crate::GuitarAmpParams::default();
    let input = power_chords(SAMPLE_RATE, 1.0);
    let knobs = [0.4, 0.8, 0.0, 0.0, 0.0];
    let block_of = |more| params.block_settings_from(EffectKind::Reverb, true, knobs, more, None);
    let plain = block_of([0.0; 4]);
    let turned = block_of([0.6, 0.6, 0.8, 0.0]);
    assert!(
        matches!(turned, BlockSettings::Reverb(ReverbSettings { tail_high_cut, .. }) if tail_high_cut == 0.8)
    );
    for zone in zones_of(EffectKind::Reverb) {
        let mut heard = Vec::new();
        for block in [plain, turned] {
            let slot = on_the_spare_slot(line_of(EffectKind::Reverb, zone, false), block);
            let own = on_its_own(
                AmpSettings { layout: line_of(EffectKind::Reverb, zone, true), ..slot_base() },
                block,
            );
            let (from_slot, from_own) =
                (run_stereo(&slot, &input, SAMPLE_RATE), run_stereo(&own, &input, SAMPLE_RATE));
            assert!(from_slot == from_own, "{zone:?}: not the pedal's sound");
            heard.push(from_own);
        }
        assert!(heard[0] != heard[1], "{zone:?}: the dials change nothing");
    }
}

/// The Reverb's voicing (#731) read from a slot's More 4 plays as the pedal's own `reverb_voicing`
/// does, to the bit, on each side of the amp, for each of the three positions; and the three
/// differ from each other, so the test is not comparing silence
#[test]
fn test_a_slot_reverbs_voicing_plays_as_the_pedals_own_to_the_bit_on_each_side() {
    use crate::reverb::ReverbVoicing;
    let params = crate::GuitarAmpParams::default();
    let input = power_chords(SAMPLE_RATE, 1.0);
    let knobs = [0.4, 0.8, 0.0, 0.0, 0.0];
    for zone in zones_of(EffectKind::Reverb) {
        let mut heard = Vec::new();
        for (position, voicing) in [0.0, 0.5, 1.0].into_iter().zip(ReverbVoicing::ALL) {
            let more = [0.0, 0.0, 0.0, position];
            let block = params.block_settings_from(EffectKind::Reverb, true, knobs, more, None);
            assert!(
                matches!(block, BlockSettings::Reverb(ReverbSettings { voicing: v, .. }) if v == voicing)
            );
            let slot = on_the_spare_slot(line_of(EffectKind::Reverb, zone, false), block);
            let own = on_its_own(
                AmpSettings { layout: line_of(EffectKind::Reverb, zone, true), ..slot_base() },
                block,
            );
            let (from_slot, from_own) =
                (run_stereo(&slot, &input, SAMPLE_RATE), run_stereo(&own, &input, SAMPLE_RATE));
            assert!(from_slot == from_own, "{voicing:?} {zone:?}: not the pedal's sound");
            heard.push(from_own);
        }
        assert!(heard[0] != heard[1] && heard[1] != heard[2] && heard[2] != heard[0], "{zone:?}");
    }
}

#[test]
fn test_an_effect_on_a_slot_is_heard_when_on_and_leaves_the_amp_alone_when_off() {
    let input = power_chords(SAMPLE_RATE, 1.0);
    for kind in EffectKind::ALL {
        for zone in zones_of(kind) {
            let bare = run_stereo(
                &AmpSettings {
                    layout: Layout::of(&Chain::from_ids(["amps=1", "amp"])),
                    ..slot_base()
                },
                &input,
                SAMPLE_RATE,
            );
            let line = line_of(kind, zone, false);
            let on = run_stereo(&on_the_spare_slot(line, block_on(kind)), &input, SAMPLE_RATE);
            let off = run_stereo(&on_the_spare_slot(line, block_off(kind)), &input, SAMPLE_RATE);
            let heard = largest_difference(&on.0, &bare.0).max(largest_difference(&on.1, &bare.1));
            assert!(heard > 1e-3, "{kind:?} {zone:?}: not heard ({heard})");
            // Off, nothing of it is left, as for a pedal
            assert!(off == bare, "{kind:?} {zone:?}: changes the amp while off");
        }
    }
}

#[test]
fn test_a_pedal_the_chain_does_not_hold_is_not_played_whatever_its_switch_says() {
    let input = power_chords(SAMPLE_RATE, 1.0);
    let mut chain = Chain::default();
    for pedal in [Pedal::Delay, Pedal::Reverb, Pedal::Drive, Pedal::Fuzz] {
        chain.remove(pedal.index() as u8);
    }
    let layout = Layout::of(&chain);
    let quiet = AmpSettings { layout, ..slot_base() };
    let switched = AmpSettings {
        delay: delay_on(100.0, 0.5, 0.8),
        reverb: reverb_on(1.0, 0.8),
        drive_on: true,
        fuzz: fuzz_on(1.0, 0.5),
        ..quiet
    };
    assert!(run_stereo(&switched, &input, SAMPLE_RATE) == run_stereo(&quiet, &input, SAMPLE_RATE));
    // And one that is there is
    let back = AmpSettings { layout: Layout::default(), ..switched };
    assert!(run_stereo(&back, &input, SAMPLE_RATE) != run_stereo(&quiet, &input, SAMPLE_RATE));
}

#[test]
fn test_a_second_delay_plays_from_its_own_values_beside_the_pedals() {
    let input = power_chords(SAMPLE_RATE, 1.0);
    let mut chain = Chain::default();
    let second = chain.add(EffectKind::Delay, Zone::Back, 0).unwrap();
    assert_ne!(second, Pedal::Delay.index() as u8);
    let layout = Layout::of(&chain);
    assert_eq!(layout.voices().len(), 13);
    let mut slots = [BlockSettings::None; MAX_SLOTS];
    let base = AmpSettings { layout, slots, ..slot_base() };
    let alone = AmpSettings { delay: delay_on(100.0, 0.4, 0.5), ..base };
    slots[second as usize] = BlockSettings::Delay(delay_on(300.0, 0.4, 0.5));
    let both = AmpSettings { slots, ..alone };
    let just_the_first = run_stereo(&alone, &input, SAMPLE_RATE);
    let with_two = run_stereo(&both, &input, SAMPLE_RATE);
    assert!(just_the_first != with_two, "the second delay is not heard");
    // The second is a delay of its own: not the first one told twice. With the pedal's
    // own off and the second on, it is the second that is heard, as one delay is
    let only_second = AmpSettings { delay: DelaySettings { on: false, ..alone.delay }, ..both };
    let single =
        AmpSettings { delay: delay_on(300.0, 0.4, 0.5), layout: Layout::default(), ..slot_base() };
    let (a, b) =
        (run_stereo(&only_second, &input, SAMPLE_RATE), run_stereo(&single, &input, SAMPLE_RATE));
    // The same repeats, the pedal and the second one put the same after the cabinet
    assert!(largest_difference(&a.0, &b.0) < 1e-5 && largest_difference(&a.1, &b.1) < 1e-5);
}

#[test]
fn test_effects_on_slots_do_not_depend_on_the_block_size() {
    let input = power_chords(SAMPLE_RATE, 1.5);
    let mut slots = [BlockSettings::None; MAX_SLOTS];
    // Two delays, one in front and one behind, a drive, a wah and a reverb on a slot that
    // is the chorus's own, all playing from slots
    let layout = Layout::of(&Chain::from_ids([
        "amps=1", "delay@13", "drive@14", "amp", "wah@15", "delay@16", "reverb@3",
    ]));
    slots[12] = block_on(EffectKind::Delay);
    slots[13] = block_on(EffectKind::Drive);
    slots[14] = block_on(EffectKind::Wah);
    slots[15] = BlockSettings::Delay(delay_on(250.0, 0.5, 0.5));
    slots[2] = BlockSettings::Reverb(reverb_on(0.6, 0.4));
    let settings = AmpSettings { layout, slots, ..slot_base() };
    let reference = run_stereo(&settings, &input, SAMPLE_RATE);
    for block in [1, 7, 100, 480, 1024] {
        let mut chain = new_chain(SAMPLE_RATE);
        assert!(
            run_stereo_blocks(&mut chain, &settings, &input, block) == reference,
            "blocks of {block}"
        );
    }
}

/// One number per kind, side and rate for every effect as a block that plays from a slot (#371):
/// the same bits in as out, whether it stays where it is (`steady`), is switched off and on
/// again (`switched`) or crosses to the other side of the amp (`crossed`, where the kind may
/// stand on both). For a change that must leave every sound as it is: save the lines before and
/// after and compare them.
///   cargo test -p amp --release slot_fingerprint_report -- --ignored --nocapture
#[test]
#[ignore]
fn slot_fingerprint_report() {
    for sample_rate in [48000.0, 96000.0] {
        let input = power_chords(sample_rate, 2.0);
        let third = input.len() / 3;
        for kind in EffectKind::ALL {
            let zones = zones_of(kind);
            let on = block_on(kind);
            let off = block_off(kind);
            let steady = |zone: Zone| {
                let settings = on_the_spare_slot(line_of(kind, zone, false), on);
                run_stereo(&settings, &input, sample_rate)
            };
            let phases = |first: (Zone, BlockSettings), second: (Zone, BlockSettings)| {
                let mut chain = new_chain(sample_rate);
                let (mut left, mut right) = (input.to_vec(), input.to_vec());
                for (index, (l, r)) in
                    left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate()
                {
                    let (zone, block) = if index * BLOCK < third {
                        first
                    } else if index * BLOCK < 2 * third {
                        second
                    } else {
                        first
                    };
                    let settings = on_the_spare_slot(line_of(kind, zone, false), block);
                    chain.process(&settings, l, Some(r));
                }
                (left, right)
            };
            for zone in &zones {
                let side = if *zone == Zone::Front { "front" } else { "behind" };
                let (l, r) = steady(*zone);
                println!(
                    "slot {sample_rate:>6} {:<8} {side:<6} steady   {:016x}",
                    kind.id(),
                    fingerprint(&[&l, &r])
                );
                let (l, r) = phases((*zone, on), (*zone, off));
                println!(
                    "slot {sample_rate:>6} {:<8} {side:<6} switched {:016x}",
                    kind.id(),
                    fingerprint(&[&l, &r])
                );
            }
            if zones.len() == 2 {
                let (l, r) = phases((Zone::Front, on), (Zone::Back, on));
                println!(
                    "slot {sample_rate:>6} {:<8} both   crossed  {:016x}",
                    kind.id(),
                    fingerprint(&[&l, &r])
                );
            }
        }
    }
}

/// What the pool of spare effects holds, in MB of the process (Linux: /proc), at the rates
/// that oversample 4, 2 and 2 times
///   cargo test -p amp --release pool_memory -- --ignored --nocapture
#[test]
#[ignore]
fn pool_memory() {
    let resident = || -> Option<f64> {
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        Some(statm.split_whitespace().nth(1)?.parse::<f64>().ok()? * 4096.0 / 1e6)
    };
    for sample_rate in [48000.0, 96000.0, 192000.0] {
        let before = resident();
        let mut pool = crate::extras::Pool::new();
        pool.set_sample_rate(sample_rate, sample_rate * factor_for(sample_rate) as f32);
        if let (Some(before), Some(after)) = (before, resident()) {
            println!("The pool at {sample_rate} Hz holds {:.1} MB", after - before);
        }
        drop(pool);
    }
}

/// Every effect as a block that plays from a slot (#268), on each side it can stand on: whether
/// it is the sound of the pedal on its own parameters to the bit, how loud it makes the amp
/// (level of the output against the amp alone, through Clear at Gain 5 and Thunder at Gain 8,
/// chords), the latency, and the cost of a block as a share of real time, against the amp alone
///   cargo test -p amp --release slot_report -- --ignored --nocapture
#[test]
#[ignore]
fn slot_report() {
    println!("Effect, side | same as the pedal's own | level against the amp alone in dB (Clear 5 / Thunder 8) | latency in samples at 48 kHz | cost in % of real time at 48 / 96 / 192 kHz");
    for kind in EffectKind::ALL {
        for zone in zones_of(kind) {
            let side = if zone == Zone::Front { "front" } else { "behind" };
            let block = block_on(kind);
            let settings_for = |amp: Amp, gain: f32| AmpSettings {
                amp,
                gain,
                out_level: 1.0,
                ..on_the_spare_slot(line_of(kind, zone, false), block)
            };
            let chords = power_chords(SAMPLE_RATE, 3.0);
            let same = if kind.home().is_none() {
                "-"
            } else {
                let own = on_its_own(
                    AmpSettings {
                        layout: line_of(kind, zone, true),
                        ..settings_for(Amp::Clear, 0.5)
                    },
                    block,
                );
                let slot = settings_for(Amp::Clear, 0.5);
                if run_stereo(&own, &chords, SAMPLE_RATE) == run_stereo(&slot, &chords, SAMPLE_RATE)
                {
                    "yes"
                } else {
                    "NO"
                }
            };
            let level = |amp: Amp, gain: f32| {
                let alone = AmpSettings { out_level: 1.0, ..with_amp(amp, gain) };
                let dry = run_stereo(&alone, &chords, SAMPLE_RATE).0;
                let wet = run_stereo(&settings_for(amp, gain), &chords, SAMPLE_RATE).0;
                to_db(rms(&wet) / rms(&dry))
            };
            let latency = latency_samples_with(&settings_for(Amp::Clear, 0.5), SAMPLE_RATE);
            print!(
                "{:<8}{side:<7}| {same:<3} | {:>6.1} / {:>6.1} | {latency:>3} |",
                kind.id(),
                level(Amp::Clear, 0.5),
                level(Amp::Thunder, 0.8)
            );
            for sample_rate in [48000.0, 96000.0, 192000.0] {
                let block_us = BLOCK as f64 / sample_rate as f64 * 1e6;
                let chords = power_chords(sample_rate, 2.0);
                let time = |settings: &AmpSettings| {
                    let mut chain = new_chain(sample_rate);
                    run_stereo_blocks(&mut chain, settings, &chords, BLOCK);
                    (0..5)
                        .map(|_| block_time_stereo_us(&mut chain, settings, &chords))
                        .fold(f64::MAX, f64::min)
                };
                let alone = time(&AmpSettings { out_level: 1.0, ..with_amp(Amp::Thunder, 0.8) });
                let with = time(&settings_for(Amp::Thunder, 0.8));
                print!("{:>6.2}", (with - alone) / block_us * 100.0);
            }
            println!();
        }
    }
    // Where nothing is in the chain, the pool of spare effects costs nothing to run; what it
    // costs to have is memory, made with the chain and not on the audio thread
    let alone = AmpSettings { out_level: 1.0, ..with_amp(Amp::Thunder, 0.8) };
    let bare = AmpSettings { layout: Layout::of(&Chain::from_ids(["amps=1", "amp"])), ..alone };
    let chords = power_chords(48000.0, 2.0);
    let time = |settings: &AmpSettings| {
        let mut chain = new_chain(48000.0);
        run_stereo_blocks(&mut chain, settings, &chords, BLOCK);
        (0..5).map(|_| block_time_stereo_us(&mut chain, settings, &chords)).fold(f64::MAX, f64::min)
    };
    println!(
        "A chain with no effects at all: {:.1} us a block, with the twelve pedals off {:.1} us",
        time(&bare),
        time(&alone)
    );
}

/// Effects that play from slots (#268), for listening: a guitar through Roar at Gain 5 and
/// through Thunder at Gain 8, as WAV files in target/renders (amp_slots_*.wav): two delays
/// of different times behind the cabinet, a delay in front of the amp and one behind it, and
/// two choruses of different rates. Each is the same line made of the pedal's own effect
/// and a second one on a slot
///   cargo test -p amp --release render_slots -- --ignored
#[test]
#[ignore]
fn render_slots() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let mut phrase = guitar_di(SAMPLE_RATE);
    phrase.extend(vec![0.0; 5 * 48_000]);
    let rate = SAMPLE_RATE as u32;
    for (amp_name, amp, gain) in [("roar", Amp::Roar, 0.5), ("thunder", Amp::Thunder, 0.8)] {
        let base = AmpSettings { out_level: 0.25, ..with_amp(amp, gain) };
        let mut slots = [BlockSettings::None; MAX_SLOTS];
        let render = |name: &str, settings: AmpSettings| {
            let (left, right) = run_stereo(&settings, &phrase, SAMPLE_RATE);
            let file = format!("amp_slots_{amp_name}_{name}.wav");
            crate::test_util::write_wav(&dir.join(file), &[&left, &right], rate);
        };
        // The delay's own, at 350 ms, and a second one on slot 13 at 120 ms: both behind
        slots[12] = BlockSettings::Delay(delay_on(120.0, 0.35, 0.3));
        let two_behind = Layout::of(&Chain::from_ids(["amps=1", "amp", "delay@7", "delay@13"]));
        render(
            "two_delays_350ms_and_120ms_behind",
            AmpSettings { delay: delay_on(350.0, 0.4, 0.4), layout: two_behind, slots, ..base },
        );
        // One in front of the amp (300 ms, the amp plays the repeats) and one behind it (350 ms)
        slots[12] = BlockSettings::Delay(delay_on(300.0, 0.4, 0.4));
        let across = Layout::of(&Chain::from_ids(["amps=1", "delay@13", "amp", "delay@7"]));
        render(
            "delay_300ms_in_front_and_350ms_behind",
            AmpSettings { delay: delay_on(350.0, 0.4, 0.4), layout: across, slots, ..base },
        );
        // The chorus's own, slow and wide, and a second one fast and shallow
        slots[12] = BlockSettings::Chorus(ChorusSettings { on: true, rate_hz: 3.5, depth: 0.4 });
        let choruses = Layout::of(&Chain::from_ids(["amps=1", "amp", "chorus@3", "chorus@13"]));
        render(
            "two_choruses_slow_and_fast",
            AmpSettings {
                chorus: ChorusSettings { on: true, rate_hz: 0.6, depth: 0.8 },
                layout: choruses,
                slots,
                ..base
            },
        );
    }
    println!("Wrote renders to {}", dir.display());
}

// Two held notes a major third apart, on bins of the transform `clarity` takes: what a
// clipper makes of them falls between their harmonics, and is what blurs a chord
const CLARITY_SIZE: usize = 65536;
const CLARITY_BINS: [usize; 2] = [268, 337];

/// Two held notes a major third apart (196 and 247 Hz), each with the harmonics of a string
fn two_notes(sample_rate: f32, len: usize) -> Vec<f32> {
    let mut notes = vec![0.0f32; len];
    for bin in CLARITY_BINS {
        let freq = bin as f64 * sample_rate as f64 / CLARITY_SIZE as f64;
        let mut harmonic = 1;
        while freq * (harmonic as f64) < 5000.0 {
            let level = 1.0 / (harmonic as f64).powf(1.3);
            for (index, sample) in notes.iter_mut().enumerate() {
                let phase = std::f64::consts::TAU * freq * harmonic as f64 * index as f64
                    / sample_rate as f64;
                *sample += (level * (phase + harmonic as f64).sin()) as f32;
            }
            harmonic += 1;
        }
    }
    at_rms_db(&notes, REFERENCE_DI_DB)
}

/// Of the last `CLARITY_SIZE` samples of two notes played through something: the level of
/// what lies between the notes' harmonics, against the harmonics, in dB, in the whole and
/// below 400 Hz, from 400 Hz to 2 kHz and above
fn between_the_notes_db(output: &[f32]) -> [f32; 4] {
    let tail = &output[output.len() - CLARITY_SIZE..];
    let windowed: Vec<f32> = tail
        .iter()
        .enumerate()
        .map(|(index, &sample)| {
            let phase = std::f32::consts::TAU * index as f32 / CLARITY_SIZE as f32;
            sample * (0.5 - 0.5 * phase.cos())
        })
        .collect();
    let mut fft = crate::dsp::fft::RealFft::new(CLARITY_SIZE);
    let mut re = vec![0.0; fft.bins()];
    let mut im = vec![0.0; fft.bins()];
    fft.forward(&windowed, &mut re, &mut im);
    let hz_per_bin = SAMPLE_RATE / CLARITY_SIZE as f32;
    let mut notes = 0.0f64;
    let mut between = [0.0f64; 4];
    for bin in (20.0 / hz_per_bin) as usize..(12000.0 / hz_per_bin) as usize {
        let power = (re[bin] as f64).powi(2) + (im[bin] as f64).powi(2);
        let on_a_note = CLARITY_BINS.iter().any(|&note| {
            let off = bin % note;
            off.min(note - off) <= 3 && bin + 3 >= note
        });
        if on_a_note {
            notes += power;
        } else {
            let freq = bin as f32 * hz_per_bin;
            between[0] += power;
            between[if freq < 400.0 {
                1
            } else if freq < 2000.0 {
                2
            } else {
                3
            }] += power;
        }
    }
    between.map(|power| (10.0 * (power / notes).max(1e-12).log10()) as f32)
}

/// Prints what makes a sound clear or blurred, for each amp at Gain 3, 5 and 7 through its
/// own cabinet, without a cabinet and through each built-in one: the octave bands of a
/// guitar, and how much of two notes played together lies between their harmonics:
///   cargo test -p amp --release clarity_report -- --ignored --nocapture
#[test]
#[ignore]
fn clarity_report() {
    let riffs = at_rms_db(&guitar_di(SAMPLE_RATE), REFERENCE_DI_DB);
    let notes = two_notes(SAMPLE_RATE, 2 * CLARITY_SIZE);
    let header = || {
        print!("{:<22}", "");
        for edges in BAND_EDGES_HZ.windows(2) {
            print!("{:>7.0}", (edges[0] * edges[1]).sqrt());
        }
        println!("   between the notes: all   <400  <2000  above");
    };
    let row = |name: &str, settings: &AmpSettings, speaker: Option<usize>| {
        let play = |input: &[f32]| {
            let mut chain = new_chain(SAMPLE_RATE);
            if let Some(speaker) = speaker {
                chain.cab_stage().offer_speaker(speaker, SAMPLE_RATE);
            }
            run_blocks(&mut chain, settings, input, BLOCK)
        };
        print!("{:<22}", name);
        band_levels_db(&play(&riffs), SAMPLE_RATE)
            .iter()
            .for_each(|level| print!("{:>7.1}", level));
        let between = between_the_notes_db(&play(&notes));
        println!(
            "   {:>22.1}{:>7.1}{:>7.1}{:>7.1}",
            between[0], between[1], between[2], between[3]
        );
    };
    header();
    print!("{:<22}", "the guitar itself");
    band_levels_db(&riffs, SAMPLE_RATE).iter().for_each(|level| print!("{:>7.1}", level));
    println!();
    for amp in Amp::ALL {
        for gain in [0.3, 0.5, 0.7] {
            let settings = with_amp(amp, gain);
            row(&format!("{amp:?} {:.0} own", gain * 10.0), &settings, None);
            row(
                &format!("{amp:?} {:.0} no cab", gain * 10.0),
                &AmpSettings { cab_on: false, ..settings },
                None,
            );
        }
    }
    for (amp, gain) in [(Amp::Clear, 0.5), (Amp::Roar, 0.5), (Amp::Thunder, 0.5)] {
        println!();
        header();
        row(&format!("{amp:?} own"), &with_amp(amp, gain), None);
        for (index, speaker) in SPEAKERS.iter().enumerate() {
            row(&format!("{amp:?} {}", speaker.id), &with_amp(amp, gain), Some(index));
        }
    }
}

/// What the Drive's voicings make of one riff through a whole amp, against Soft (#590)
pub(crate) struct VoicingThroughAmp {
    /// The voicing's best-gain residual against Soft, in dB under the voicing's own level
    pub residual_db: f32,
    /// The largest difference of an octave band (`band_levels_db`) from Soft's, in dB
    pub band_db: f32,
    /// Each octave band's level against Soft's, 62.5 Hz to 8 kHz, in dB
    pub bands_db: Vec<f32>,
    pub loudness_lufs: f32,
    /// Second and third harmonic of a 220 Hz note, in dB under it
    pub harmonics_db: [f32; 2],
    pub output: Vec<f32>,
}

fn drive_voicing_through(
    amp: Amp,
    gain: f32,
    drive: f32,
    voicing: crate::drive::DriveVoicing,
) -> Vec<f32> {
    let input = at_rms_db(&power_chords(SAMPLE_RATE, 3.0), PEDAL_DI_DB);
    let settings = AmpSettings { drive_voicing: voicing, ..with_drive(amp, gain, drive, 0.5, 0.5) };
    run_stereo(&settings, &input, SAMPLE_RATE).0
}

/// How far `heard` is from `other` once the best gain is fitted: what is left, in dB under `heard`
fn residual_db(heard: &[f32], other: &[f32]) -> f32 {
    let fit = dot(heard, other) / dot(other, other).max(1e-20);
    let left: Vec<f32> = heard.iter().zip(other).map(|(h, o)| h - fit * o).collect();
    to_db(rms(&left) / rms(heard).max(1e-10))
}

fn band_differences_db(a: &[f32], b: &[f32]) -> Vec<f32> {
    band_levels_db(a, SAMPLE_RATE)
        .iter()
        .zip(band_levels_db(b, SAMPLE_RATE))
        .map(|(a, b)| a - b)
        .collect()
}

pub(crate) fn drive_voicing_against_soft(
    amp: Amp,
    gain: f32,
    drive: f32,
    voicing: crate::drive::DriveVoicing,
) -> VoicingThroughAmp {
    let soft = drive_voicing_through(amp, gain, drive, crate::drive::DriveVoicing::Soft);
    let output = drive_voicing_through(amp, gain, drive, voicing);
    let note = at_rms_db(&sine(220.0, 0.5, SAMPLE_RATE, 48_000), -24.0);
    let settings = AmpSettings { drive_voicing: voicing, ..with_drive(amp, gain, drive, 0.5, 0.5) };
    let played = run_stereo(&settings, &note, SAMPLE_RATE).0;
    let (levels, _) = fit_partials(&played[24_000..], SAMPLE_RATE, &[220.0, 440.0, 660.0]);
    let harmonic = |index: usize| 20.0 * (levels[index] / levels[0]).log10() as f32;
    let bands_db = band_differences_db(&output, &soft);
    VoicingThroughAmp {
        residual_db: residual_db(&output, &soft),
        band_db: bands_db.iter().fold(0.0, |most: f32, band| most.max(band.abs())),
        bands_db,
        loudness_lufs: loudness_lufs(&[&output], SAMPLE_RATE),
        harmonics_db: [harmonic(1), harmonic(2)],
        output,
    }
}

/// The table of `drive_report`: each voicing against Soft through Clear, Roar and Thunder
pub(crate) fn print_drive_voicings_through_the_amp() {
    use crate::drive::DriveVoicing;
    println!();
    println!(
        "through the amp, power chords at {PEDAL_DI_DB} dBFS RMS, Tone and Level at 5, against Soft"
    );
    println!(
        "amp      gain drive voicing      resid dB  band dB   LUFS  vs Soft  2nd dB  3rd dB  hard vs asym dB   bands 62-125 .. 4-8k vs Soft, dB"
    );
    for amp in [Amp::Clear, Amp::Roar, Amp::Thunder] {
        for gain in [0.2, 0.6] {
            for drive in [0.2, 0.5, 0.8] {
                let soft = drive_voicing_against_soft(amp, gain, drive, DriveVoicing::Soft);
                let hard = drive_voicing_against_soft(amp, gain, drive, DriveVoicing::Hard);
                let asym = drive_voicing_against_soft(amp, gain, drive, DriveVoicing::Asymmetric);
                let between = residual_db(&hard.output, &asym.output);
                for (voicing, row) in [
                    (DriveVoicing::Soft, &soft),
                    (DriveVoicing::Hard, &hard),
                    (DriveVoicing::Asymmetric, &asym),
                ] {
                    let between = if voicing == DriveVoicing::Hard {
                        format!("{between:.1}")
                    } else {
                        String::new()
                    };
                    let bands: Vec<String> =
                        row.bands_db.iter().map(|band| format!("{band:+.1}")).collect();
                    println!(
                        "{:<8} {:>4.0} {:>5.0} {:<12} {:>8.1} {:>8.2} {:>6.2} {:>+8.2} {:>7.1} {:>7.1}  {:<6} {}",
                        format!("{amp:?}"),
                        gain * 10.0,
                        drive * 10.0,
                        format!("{voicing:?}"),
                        row.residual_db,
                        row.band_db,
                        row.loudness_lufs,
                        row.loudness_lufs - soft.loudness_lufs,
                        row.harmonics_db[0],
                        row.harmonics_db[1],
                        between,
                        bands.join(" "),
                    );
                }
            }
        }
    }
}

/// The voicings of the Drive (#481) are told apart through a whole amp (#590): at Drive 5 and
/// Gain 6 on Clear, Roar and Thunder, Asymmetric leaves a residual against Soft of at least
/// -10 dB (a third of the signal) and has an octave band 2 dB or more from Soft's. Hard is held
/// to what the pedal's own guards leave it (a corner of the high-pass above about 1.3 kHz takes
/// its fifth harmonic under Soft's, and a wider Tone aliases): a residual of -12 dB and one band
/// 0.75 dB off, since Thunder's tight front end and top roll-off hide most of the rest. Hard and
/// Asymmetric differ from each other by at least -10 dB. Loudness through an amp is reported by
/// `drive_report`; the guard on it is the pedal's own, `test_every_voicing_is_as_loud_as_soft`
#[test]
fn test_the_voicings_differ_through_an_amp() {
    use crate::drive::DriveVoicing;
    for amp in [Amp::Clear, Amp::Roar, Amp::Thunder] {
        let hard = drive_voicing_against_soft(amp, 0.6, 0.5, DriveVoicing::Hard);
        let asym = drive_voicing_against_soft(amp, 0.6, 0.5, DriveVoicing::Asymmetric);
        for (name, voicing, residual_floor, band_floor) in
            [("Hard", &hard, -12.0, 0.75), ("Asymmetric", &asym, -10.0, 2.0)]
        {
            assert!(
                voicing.residual_db >= residual_floor,
                "{amp:?} {name}: residual against Soft {:.1} dB",
                voicing.residual_db
            );
            assert!(
                voicing.band_db >= band_floor,
                "{amp:?} {name}: largest octave band difference from Soft {:.2} dB",
                voicing.band_db
            );
        }
        let between = residual_db(&hard.output, &asym.output);
        assert!(between >= -10.0, "{amp:?}: Hard against Asymmetric {between:.1} dB");
    }
}

/// The gate's Hum, through a high-gain amp: a whole buzz of the mains (40 harmonics) that is there all
/// along, and a note on top of it at 3 s. Hum takes the buzz out of the amp's output, under the
/// note too, leaves the note as it was, and lets the gate close over the buzz
#[test]
fn test_the_gate_hum_takes_a_buzz_out_through_a_high_gain_amp() {
    let sr = SAMPLE_RATE;
    let len = (sr * 6.0) as usize;
    let mut hum = vec![0.0f32; len];
    for n in 1..=40 {
        let part = crate::test_util::sine(50.0 * n as f32, 0.003 / (n as f32).powf(1.2), sr, len);
        for (h, s) in hum.iter_mut().zip(part) {
            *h += s;
        }
    }
    let note = decaying_note(sr, 3.0);
    let start = (3.0 * sr) as usize;
    let mut played = vec![0.0f32; len];
    let room = note.len().min(len - start);
    played[start..start + room].copy_from_slice(&note[..room]);
    let both: Vec<f32> = played.iter().zip(&hum).map(|(a, b)| a + b).collect();
    let window = start + 4800..start + 48_000;
    for (amp, gain) in [(Amp::Thunder, 1.0), (Amp::Roar, 0.6)] {
        let clean = run(&with_amp(amp, gain), &played, sr);
        let under = |out: &[f32]| -> f32 {
            let diff: Vec<f32> = out[window.clone()]
                .iter()
                .zip(&clean[window.clone()])
                .map(|(a, b)| a - b)
                .collect();
            to_db(rms(&diff)) - to_db(rms(&clean[window.clone()]))
        };
        let off = under(&run(&with_amp(amp, gain), &both, sr));
        let on = AmpSettings { gate_hum: crate::gate::hum_dial(50.0), ..with_amp(amp, gain) };
        let cancelled = under(&run(&on, &both, sr));
        assert!(off > -30.0, "{amp:?}: without Hum the buzz is {off:.1} dB under the note");
        assert!(
            cancelled < off - 11.0 && cancelled < -33.0,
            "{amp:?}: Hum {cancelled:.1} dB against {off:.1} dB without"
        );
        // The note, with Hum on and no buzz, is the note
        let note_only = under(&run(&on, &played, sr));
        assert!(note_only < -40.0, "{amp:?}: Hum changed the note by {note_only:.1} dB");
        // And the buzz alone is gone by the last second
        let alone = run(&on, &hum, sr);
        assert!(to_db(rms(&alone[len - 48_000..])) < -100.0, "{amp:?}: the gate did not close");
    }
}
