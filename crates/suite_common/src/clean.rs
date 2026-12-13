//! The kit of the clean-sound track (`tracks/clean/README.md`): what each plugin's
//! `clean_scorecard` test plays, measures and prints.
//!
//! Every plugin prints one line, `CLEAN <plugin> {"name": number, ...}`, which
//! `tracks/clean/score.sh` collects. A number that is not finite stops the test with a panic
//! naming it: a measurement that failed is never printed, never left out of a mean and never
//! turned into a number that looks fine.
//!
//! The instruments are played through [`Voiced`]: the DSP of each plugin, one block of
//! [`BLOCK`] samples at a time, at [`RATE`]. A host (`suite_common::host`) gives a plugin
//! its parameters at their defaults and keeps no audio, and the track sets every parameter to
//! its two ends, so the DSP is played directly, with the settings the plugin's `process`
//! reads once per block.

use crate::measure::{click_db, loudness_k, CLICK_SETTLE_S};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;

/// The sample rate every measurement is made at
pub const RATE: f32 = 48_000.0;

/// The block of the time per block: what a DAW calls a plugin with at a short buffer
pub const BLOCK: usize = 128;

/// Frequencies of the aliasing measure, Hz, from 1 to 12 kHz. None divides the sample rate
/// (6 and 12 kHz would put the aliases on the harmonics), and their harmonics fall between each
/// other's aliases
pub const ALIAS_TONES_HZ: [f32; 8] =
    [1245.0, 2093.0, 3136.0, 4186.0, 5919.0, 7459.0, 9397.0, 11840.0];

/// What one plugin measured: named numbers, printed as one line
pub struct Card {
    plugin: &'static str,
    numbers: BTreeMap<String, f64>,
}

impl Card {
    pub fn new(plugin: &'static str) -> Self {
        Self { plugin, numbers: BTreeMap::new() }
    }

    /// Adds a number. Panics when it is not finite (a failed measurement, a division by zero) or
    /// when the name is there already, so neither can pass for a result
    pub fn put(&mut self, name: &str, value: f64) {
        assert!(
            value.is_finite(),
            "{}: {name} measured {value}, which is no number: the measurement failed",
            self.plugin
        );
        assert!(
            self.numbers.insert(name.to_owned(), value).is_none(),
            "{}: {name} is put twice",
            self.plugin
        );
    }

    /// The line `score.sh` reads
    pub fn line(&self) -> String {
        let json = serde_json::to_string(&self.numbers).expect("numbers are always JSON");
        format!("CLEAN {} {json}", self.plugin)
    }

    pub fn print(&self) {
        println!("{}", self.line());
    }
}

/// Level of the signal's RMS in dB of full scale, -200 for digital silence
pub fn rms_db(samples: &[f32]) -> f64 {
    let power =
        samples.iter().map(|&s| s as f64 * s as f64).sum::<f64>() / samples.len().max(1) as f64;
    (10.0 * power.max(1e-20).log10()).max(-200.0)
}

/// Level of the signal's DC, its mean, in dB of full scale, -200 for none
pub fn dc_db(samples: &[f32]) -> f64 {
    let mean = samples.iter().map(|&s| s as f64).sum::<f64>() / samples.len().max(1) as f64;
    (20.0 * mean.abs().max(1e-10).log10()).max(-200.0)
}

/// The smallest of `repeats` runs of `run`, in microseconds: a wall clock only gets slower
/// from what else the machine does, so the fastest run is the best reading
pub fn best_micros(repeats: usize, mut run: impl FnMut()) -> f64 {
    (0..repeats.max(1))
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1e6
        })
        .fold(f64::INFINITY, f64::min)
}

/// A plugin that plays notes, as far as the track needs it
pub trait Voiced: Sized {
    /// The settings its `process` reads once per block (the plugin's own struct)
    type Settings: Copy;
    /// The plugin as it starts, at [`RATE`]
    fn create() -> Self;
    fn apply(&mut self, settings: &Self::Settings);
    fn note_on(&mut self, note: u8, velocity: f32);
    fn note_off(&mut self, note: u8);
    /// The next sample, left and right together
    fn next(&mut self) -> f32;
}

/// `seconds` of the plugin's sound
pub fn render<V: Voiced>(voice: &mut V, seconds: f32) -> Vec<f32> {
    let heard: Vec<f32> = (0..(seconds * RATE) as usize).map(|_| voice.next()).collect();
    assert_finite(&heard, "the instrument");
    heard
}

/// Panics when a sample of what a plugin played is NaN or infinite. The measures fold a NaN
/// into their floor (-200 dB reads as the best card there is), so it must stop here
pub fn assert_finite(samples: &[f32], what: &str) {
    if let Some(at) = samples.iter().position(|s| !s.is_finite()) {
        panic!("{what} played {} at sample {at}: no score can be read from that", samples[at]);
    }
}

/// The largest click, [`click_db`], at the start and at the end of a note, over `notes`: 30 ms of
/// silence, 150 ms of the note held, and 150 ms after it is let go. The first is read over the
/// whole of it, the second from 50 ms before the note is let go. Returns the pair (on, off)
pub fn note_clicks_db<V: Voiced>(settings: &V::Settings, notes: &[u8]) -> (f32, f32) {
    let (mut on, mut off) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &note in notes {
        let mut voice = V::create();
        voice.apply(settings);
        let mut heard = render(&mut voice, 0.030);
        voice.note_on(note, 0.8);
        heard.extend(render(&mut voice, 0.150));
        let off_at = heard.len();
        voice.note_off(note);
        heard.extend(render(&mut voice, 0.150));
        on = on.max(click_db(&heard[..off_at], RATE));
        let from = off_at - (0.050 * RATE) as usize;
        off = off.max(click_db(&heard[from..], RATE));
    }
    (on, off)
}

/// The largest click of a parameter jumped from one end to the other and back while a note is
/// held: 30 ms of silence, the note under `from` for 100 ms, `to` for 100 ms, `from` again for
/// 100 ms. Read from 50 ms after the note starts, so the pluck is not in it
pub fn jump_click_db<V: Voiced>(note: u8, from: &V::Settings, to: &V::Settings) -> f32 {
    let mut voice = V::create();
    voice.apply(from);
    let mut heard = render(&mut voice, 0.030);
    voice.note_on(note, 0.8);
    heard.extend(render(&mut voice, 0.100));
    voice.apply(to);
    heard.extend(render(&mut voice, 0.100));
    voice.apply(from);
    heard.extend(render(&mut voice, 0.100));
    click_db(&heard[((0.030 + 0.050 - CLICK_SETTLE_S) * RATE) as usize..], RATE)
}

/// What is heard after the last note has died: the plugin plays `note` for `hold_s`, is let go,
/// and after `wait_s` the next second is read. Returns (RMS level, DC level), both in dB of full scale
pub fn after_the_note_db<V: Voiced>(
    settings: &V::Settings,
    note: u8,
    hold_s: f32,
    wait_s: f32,
) -> (f64, f64) {
    let mut voice = V::create();
    voice.apply(settings);
    voice.note_on(note, 0.8);
    render(&mut voice, hold_s);
    voice.note_off(note);
    black_box(render(&mut voice, wait_s));
    let last = render(&mut voice, 1.0);
    (rms_db(&last), dc_db(&last))
}

/// How unevenly the notes of a range sound: the loudest note's K-weighted loudness minus the
/// quietest's, in dB (LU), each played alone at velocity 0.8 and read over its first `window_s`
pub fn evenness_db<V: Voiced>(settings: &V::Settings, notes: &[u8], window_s: f32) -> f64 {
    let loudness: Vec<f32> = notes
        .iter()
        .map(|&note| {
            let mut voice = V::create();
            voice.apply(settings);
            voice.note_on(note, 0.8);
            loudness_k(&render(&mut voice, window_s), RATE)
        })
        .collect();
    let loudest = loudness.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let quietest = loudness.iter().copied().fold(f32::INFINITY, f32::min);
    assert!(quietest > -150.0, "a note of the range made no sound: {loudness:?}");
    (loudest - quietest) as f64
}

/// Microseconds of one block of [`BLOCK`] samples per sounding note: the `notes` are struck
/// together, the first 20 blocks are let go, and the next 200 are timed; the fastest of 5 runs
pub fn micros_per_block_per_voice<V: Voiced>(settings: &V::Settings, notes: &[u8]) -> f64 {
    let blocks = 200;
    let micros = (0..5)
        .map(|_| {
            let mut voice = V::create();
            voice.apply(settings);
            for &note in notes {
                voice.note_on(note, 0.8);
            }
            let mut sum = 0.0f32;
            for _ in 0..20 * BLOCK {
                sum += voice.next();
            }
            let start = Instant::now();
            for _ in 0..blocks * BLOCK {
                sum += voice.next();
            }
            let elapsed = start.elapsed().as_secs_f64() * 1e6;
            assert!(sum.is_finite(), "the instrument played a sample that is no number");
            black_box(sum);
            elapsed
        })
        .fold(f64::INFINITY, f64::min);
    micros / blocks as f64 / notes.len() as f64
}

/// A plugin that plays what it is given, as far as the track needs it
pub trait Processed: Sized {
    /// What its `process` reads once per block
    type Settings: Copy;
    /// The plugin as it starts, at [`RATE`]
    fn create() -> Self;
    /// Plays `block` in place under `settings`
    fn process(&mut self, settings: &Self::Settings, block: &mut [f32]);
}

/// The level of the made-up guitar: a sine at this amplitude (-15 dBFS) is what the amp's own
/// tests feed it
pub const INPUT_LEVEL: f32 = 0.178;

/// `input` through the plugin in blocks of [`BLOCK`]. `settings_at(block_index)` is what it is told
pub fn run<E: Processed>(
    effect: &mut E,
    input: &[f32],
    mut settings_at: impl FnMut(usize) -> E::Settings,
) -> Vec<f32> {
    let mut output = input.to_vec();
    for (index, block) in output.chunks_mut(BLOCK).enumerate() {
        effect.process(&settings_at(index), block);
    }
    assert_finite(&output, "the effect");
    output
}

/// `len` samples of a sine of `freq_hz`, the phase in f64
pub fn tone(freq_hz: f32, amplitude: f32, len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| {
            amplitude
                * (std::f64::consts::TAU * i as f64 * freq_hz as f64 / RATE as f64).sin() as f32
        })
        .collect()
}

/// Aliasing of an effect that plays a sine at each of [`ALIAS_TONES_HZ`] (three quarters of a
/// second at [`INPUT_LEVEL`], the last two thirds read): the level of what is not a harmonic of
/// the sine's output, in dB against the whole, [`crate::measure::alias_level_db`]. `ratio` is the
/// output's frequency over the input's (2^(shift/12) for a shifter, 1 for the rest). Returns the
/// level of every tone, in the order of [`ALIAS_TONES_HZ`]
pub fn alias_sweep_db<E: Processed>(settings: &E::Settings, ratio: f32) -> Vec<f64> {
    ALIAS_TONES_HZ
        .iter()
        .map(|&freq| {
            let len = (0.75 * RATE) as usize;
            let mut effect = E::create();
            let output = run(&mut effect, &tone(freq, INPUT_LEVEL, len), |_| *settings);
            crate::measure::alias_level_db(
                &output[len / 3..],
                RATE,
                &crate::measure::harmonics_of(freq * ratio, RATE),
            )
        })
        .collect()
}

/// The click at the start and at the end of a burst of 400 Hz that starts and ends at a zero of the
/// wave (so the input has none): 30 ms of silence, 150 ms of the tone (60 whole waves), then 300 ms
/// of silence for the effect to answer in. The start is read up to where the burst ends, the end
/// from 50 ms before. Returns (start, end)
pub fn burst_clicks_db<E: Processed>(settings: &E::Settings) -> (f32, f32) {
    let lead = (0.030 * RATE) as usize;
    let burst = (0.150 * RATE) as usize;
    let mut input = vec![0.0; lead];
    input.extend(tone(400.0, INPUT_LEVEL, burst));
    input.extend(vec![0.0; (0.300 * RATE) as usize]);
    let output = run(&mut E::create(), &input, |_| *settings);
    let end = lead + burst;
    (click_db(&output[..end], RATE), click_db(&output[end - (0.050 * RATE) as usize..], RATE))
}

/// The click of a setting jumped from `from` to `to` and back while 400 Hz plays: 300 ms under
/// `from` (the effect settles), 150 ms under `to`, 150 ms under `from`; read from 100 ms
pub fn effect_jump_click_db<E: Processed>(from: &E::Settings, to: &E::Settings) -> f32 {
    let step = (0.150 * RATE) as usize / BLOCK;
    let settle = (0.300 * RATE) as usize / BLOCK;
    let input = tone(400.0, INPUT_LEVEL, (0.600 * RATE) as usize);
    let output = run(&mut E::create(), &input, |block| {
        if block >= settle && block < settle + step {
            *to
        } else {
            *from
        }
    });
    click_db(&output[(0.100 * RATE) as usize..], RATE)
}

/// What an effect adds to silence: `settle_s` of digital silence in, then the next second is
/// read. Returns (RMS level, DC level), dB of full scale
pub fn silence_db<E: Processed>(settings: &E::Settings, settle_s: f32) -> (f64, f64) {
    let silence = vec![0.0; ((settle_s + 1.0) * RATE) as usize];
    let output = run(&mut E::create(), &silence, |_| *settings);
    let last = &output[(settle_s * RATE) as usize..];
    (rms_db(last), dc_db(last))
}

/// Microseconds of one block of [`BLOCK`] samples of 400 Hz at [`INPUT_LEVEL`] through the
/// effect: 50 blocks to settle, 300 timed, the fastest of 5 runs
pub fn micros_per_block<E: Processed>(settings: &E::Settings) -> f64 {
    let blocks = 300;
    let input = tone(400.0, INPUT_LEVEL, (50 + blocks) * BLOCK);
    (0..5)
        .map(|_| {
            let mut effect = E::create();
            let mut audio = input.clone();
            let mut chunks = audio.chunks_mut(BLOCK);
            for block in chunks.by_ref().take(50) {
                effect.process(settings, block);
            }
            let start = Instant::now();
            for block in chunks {
                effect.process(settings, block);
            }
            let elapsed = start.elapsed().as_secs_f64() * 1e6;
            assert_finite(&audio, "the effect");
            black_box(&audio);
            elapsed
        })
        .fold(f64::INFINITY, f64::min)
        / blocks as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up instrument: a sine that starts and stops with a note, with a click when the
    /// settings jump
    struct Beeper {
        phase: f64,
        on: bool,
        step: f64,
        offset: f32,
    }

    impl Voiced for Beeper {
        type Settings = f32;
        fn create() -> Self {
            Self { phase: 0.0, on: false, step: 0.0, offset: 0.0 }
        }
        fn apply(&mut self, settings: &f32) {
            self.offset = *settings;
        }
        fn note_on(&mut self, note: u8, _velocity: f32) {
            self.step =
                std::f64::consts::TAU * 55.0 * 2f64.powf((note as f64 - 33.0) / 12.0) / RATE as f64;
            self.on = true;
        }
        fn note_off(&mut self, _note: u8) {
            self.on = false;
        }
        fn next(&mut self) -> f32 {
            self.phase += self.step;
            if self.on {
                0.3 * self.phase.sin() as f32 + self.offset
            } else {
                0.0
            }
        }
    }

    /// A made-up instrument and a made-up effect that go to NaN
    struct Broken;

    impl Voiced for Broken {
        type Settings = ();
        fn create() -> Self {
            Broken
        }
        fn apply(&mut self, _: &()) {}
        fn note_on(&mut self, _: u8, _: f32) {}
        fn note_off(&mut self, _: u8) {}
        fn next(&mut self) -> f32 {
            f32::NAN
        }
    }

    impl Processed for Broken {
        type Settings = ();
        fn create() -> Self {
            Broken
        }
        fn process(&mut self, _: &(), block: &mut [f32]) {
            block.fill(f32::INFINITY);
        }
    }

    #[test]
    fn test_a_plugin_that_plays_nan_is_stopped_not_scored() {
        let panics = |f: fn()| std::panic::catch_unwind(f).is_err();
        assert!(panics(|| {
            note_clicks_db::<Broken>(&(), &[60]);
        }));
        assert!(panics(|| {
            after_the_note_db::<Broken>(&(), 60, 0.1, 0.1);
        }));
        assert!(panics(|| {
            evenness_db::<Broken>(&(), &[60, 64], 0.1);
        }));
        assert!(panics(|| {
            micros_per_block_per_voice::<Broken>(&(), &[60]);
        }));
        assert!(panics(|| {
            alias_sweep_db::<Broken>(&(), 1.0);
        }));
        assert!(panics(|| {
            burst_clicks_db::<Broken>(&());
        }));
        assert!(panics(|| {
            silence_db::<Broken>(&(), 0.1);
        }));
        assert!(panics(|| {
            micros_per_block::<Broken>(&());
        }));
    }

    #[test]
    fn test_a_card_refuses_what_is_no_number() {
        let mut card = Card::new("x");
        card.put("a_lower", -3.5);
        assert_eq!(card.line(), "CLEAN x {\"a_lower\":-3.5}");
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let result = std::panic::catch_unwind(|| Card::new("x").put("b", bad));
            assert!(result.is_err(), "{bad} was taken");
        }
        let twice = std::panic::catch_unwind(|| {
            let mut card = Card::new("x");
            card.put("a", 1.0);
            card.put("a", 2.0);
        });
        assert!(twice.is_err());
    }

    #[test]
    fn test_levels_of_silence_and_of_a_constant() {
        assert_eq!(rms_db(&[0.0; 10]), -200.0);
        assert_eq!(dc_db(&[0.0; 10]), -200.0);
        assert!((dc_db(&[0.1; 10]) + 20.0).abs() < 1e-6);
        assert!((rms_db(&[0.5, -0.5, 0.5, -0.5]) + 6.02).abs() < 0.01);
    }

    #[test]
    fn test_the_probes_find_a_click_that_is_there() {
        // The made-up note starts at a zero crossing, so it starts clean, and is cut off in the
        // middle of its wave: that cut is a step, and the end reads far above the start
        let (on, off) = note_clicks_db::<Beeper>(&0.0, &[60]);
        assert!(on < -35.0, "{on}");
        assert!(off > on + 20.0, "{on} at the start, {off} at the cut");
        let quiet = jump_click_db::<Beeper>(60, &0.0, &0.0);
        let jumped = jump_click_db::<Beeper>(60, &0.0, &0.2);
        assert!(jumped > quiet + 20.0, "{quiet} dB without a jump, {jumped} dB with one");
    }

    #[test]
    fn test_the_probes_read_the_floor_after_a_note() {
        let (rms, dc) = after_the_note_db::<Beeper>(&0.0, 60, 0.1, 0.1);
        assert_eq!((rms, dc), (-200.0, -200.0));
    }

    #[test]
    fn test_evenness_is_the_distance_between_the_loudest_and_the_quietest() {
        // The sine is as loud in every note, up to what the ear weighs: low notes read quieter
        let even = evenness_db::<Beeper>(&0.0, &[60, 64, 67, 72], 0.3);
        assert!(even < 1.0, "{even}");
        let uneven = evenness_db::<Beeper>(&0.0, &[28, 60], 0.3);
        assert!(uneven > 3.0, "{uneven}");
    }
}
