//! The pitch shifter of the Pitch Shifter plugin and of the Guitar Amp's pitch pedal.
//!
//! `PitchShifter` is what the plugins hold: the dry signal, the blend, the switch to and from a
//! shift of nothing, and the step down to the rate the engine works at. The shifting itself is
//! in `spectral`, and what keeps the guitar's tone in `tone` and `age`.

mod age;
mod pick;
mod spectral;
mod tone;

use spectral::{Engine, CHUNKS};

/// How far the dry signal, and with it a shift of nothing, lags the input, in samples
const MIN_DELAY: usize = 2;

/// The engine runs at the host's rate divided by a whole number, as near to this as that gets
const ENGINE_RATE: f32 = 48000.0;

/// Largest such number (768 kHz)
const MAX_FACTOR: usize = 16;

/// Length of the filter that steps the rate down and up again: this many taps per factor,
/// plus one. Its delay is half of that, each way
const TAPS_PER_FACTOR: usize = 12;
const MAX_TAPS: usize = TAPS_PER_FACTOR * MAX_FACTOR + 1;

/// Where the filter is 6 dB down, as a share of the engine's rate (21 kHz at 48 kHz)
const FILTER_CUTOFF: f32 = 0.44;

const HIGH_LEN: usize = 256;
const HIGH_MASK: usize = HIGH_LEN - 1;
const LOW_LEN: usize = 32;
const LOW_MASK: usize = LOW_LEN - 1;

/// One channel: its engine, the last few samples for the dry signal, and the history of the
/// filters around the engine
struct Channel {
    engine: Engine,
    dry: [f32; 4],
    // Input at the host's rate, for stepping down
    high: Vec<f32>,
    // The engine's output, for stepping up
    low: Vec<f32>,
    low_pos: usize,
}

impl Channel {
    fn new() -> Self {
        Self {
            engine: Engine::new(),
            dry: [0.0; 4],
            high: vec![0.0; HIGH_LEN],
            low: vec![0.0; LOW_LEN],
            low_pos: 0,
        }
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.dry = [0.0; 4];
        self.high.fill(0.0);
        self.low.fill(0.0);
        self.low_pos = 0;
    }
}

/// A pitch shifter for chords as well as single notes, with a fixed latency.
///
/// The shifted signal lags the input by a fixed time, the largest of 5, 11, 21 and 43 ms (at
/// 48 kHz; a tenth more at 44.1 kHz) that
/// `set_latency_ms` allows (the longer, the cleaner). A shift of nothing passes the input
/// through bit for bit, `MIN_DELAY` samples late, and so does the dry part of the blend.
pub struct PitchShifter {
    channels: [Channel; 2],

    // Samples taken in so far
    pos: usize,

    semitones: i32,
    // How much of the output is the shifted signal (1.0) rather than the dry input (0.0)
    blend: f32,

    sample_rate: f32,
    latency_ms: f32,
    smoothness_ms: f32,

    // The engine's rate is the host's divided by this
    factor: usize,
    taps: Vec<f32>,
    num_taps: usize,

    // The engines are working: there is a shift, or one is fading out
    running: bool,
    // Samples until the engines' first output after a start has come through
    warm_up: usize,
    // Share of the engines in the shifted signal, the rest being the dry input: 0.0 at a
    // shift of nothing, 1.0 once a shift has faded in
    heard: f32,
    fade_step: f32,
    // The chunk length the latency setting asks for, as an index into `CHUNKS`
    window: usize,
}

impl Default for PitchShifter {
    fn default() -> Self {
        Self::new()
    }
}

impl PitchShifter {
    pub fn new() -> Self {
        let mut shifter = Self {
            channels: [Channel::new(), Channel::new()],
            pos: 0,
            semitones: 0,
            blend: 1.0,
            sample_rate: 44100.0,
            latency_ms: 15.0,
            smoothness_ms: 2.0,
            factor: 1,
            taps: vec![0.0; MAX_TAPS],
            num_taps: 1,
            running: false,
            warm_up: 0,
            heard: 0.0,
            fade_step: 1.0,
            window: 0,
        };
        shifter.update_timing();
        shifter.reset();
        shifter
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.factor = ((sample_rate / ENGINE_RATE).round() as usize).clamp(1, MAX_FACTOR);

        // A windowed sinc (Blackman) that cuts at the engine's band, with a gain of 1
        self.num_taps = TAPS_PER_FACTOR * self.factor + 1;
        let middle = (self.num_taps - 1) as f32 / 2.0;
        let cutoff = FILTER_CUTOFF / self.factor as f32;
        let mut sum = 0.0;
        for (i, tap) in self.taps[..self.num_taps].iter_mut().enumerate() {
            let t = i as f32 - middle;
            let sinc = if t == 0.0 {
                2.0 * cutoff
            } else {
                (std::f32::consts::TAU * cutoff * t).sin() / (std::f32::consts::PI * t)
            };
            let phase = std::f32::consts::TAU * i as f32 / (self.num_taps - 1) as f32;
            *tap = sinc * (0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos());
            sum += *tap;
        }
        for tap in &mut self.taps[..self.num_taps] {
            *tap /= sum;
        }

        self.update_timing();
        self.reset();
    }

    /// Most the shifted signal may lag the input. The lag is fixed: the largest of the
    /// engine's chunk lengths that fits (the smallest, about 5 ms, where none does). A longer
    /// one is cleaner, most of all on low notes and chords
    pub fn set_latency_ms(&mut self, latency_ms: f32) {
        if latency_ms != self.latency_ms {
            self.latency_ms = latency_ms;
            self.update_timing();
        }
    }

    /// Length of the crossfade between the input and the shifted signal when a shift starts,
    /// ends, or takes another latency
    pub fn set_smoothness_ms(&mut self, smoothness_ms: f32) {
        if smoothness_ms != self.smoothness_ms {
            self.smoothness_ms = smoothness_ms;
            self.update_timing();
        }
    }

    pub fn set_semitones(&mut self, semitones: i32) {
        if semitones != self.semitones {
            self.semitones = semitones;
            let ratio = 2.0_f32.powf(semitones as f32 / 12.0);
            for channel in &mut self.channels {
                channel.engine.set_ratio(ratio);
            }
        }
    }

    /// Mix of the dry input (0.0) and the shifted one (1.0). The dry part is the input
    /// `MIN_DELAY` samples late, which is also what a shift of nothing is, so at a shift of
    /// nothing the two are the same signal and the mix leaves it as it is.
    pub fn set_blend(&mut self, blend: f32) {
        self.blend = blend.clamp(0.0, 1.0);
    }

    /// Samples the shifted signal lags the input by, at the host's rate
    pub fn latency_samples(&self) -> usize {
        let engine = CHUNKS[self.window] - 1;
        if self.factor == 1 {
            engine
        } else {
            engine * self.factor + self.num_taps - 1
        }
    }

    /// Address and capacity of every buffer, for tests that hold a host's audio thread to
    /// never allocating or resizing one
    pub fn buffers(&self) -> Vec<(usize, usize)> {
        let mut all = vec![(self.taps.as_ptr() as usize, self.taps.capacity())];
        for channel in &self.channels {
            all.push((channel.high.as_ptr() as usize, channel.high.capacity()));
            all.push((channel.low.as_ptr() as usize, channel.low.capacity()));
            all.extend(channel.engine.buffers());
        }
        all
    }

    pub fn reset(&mut self) {
        for channel in &mut self.channels {
            channel.reset();
        }
        self.pos = 0;
        self.running = false;
        self.warm_up = 0;
        self.heard = 0.0;
    }

    /// Converts the parameters to sample counts for the current sample rate
    fn update_timing(&mut self) {
        let engine_rate = self.sample_rate / self.factor as f32;
        let filters = if self.factor == 1 { 0.0 } else { (self.num_taps - 1) as f32 };
        let lag_ms =
            |chunk: usize| ((chunk - 1) as f32 / engine_rate + filters / self.sample_rate) * 1000.0;
        self.window =
            (0..CHUNKS.len()).rev().find(|&i| lag_ms(CHUNKS[i]) <= self.latency_ms).unwrap_or(0);
        self.fade_step = 1.0 / (self.smoothness_ms * 0.001 * self.sample_rate).max(1.0);
    }

    /// Processes one mono sample
    pub fn process_sample(&mut self, input: f32) -> f32 {
        self.process_frame([input, 0.0], 1)[0]
    }

    /// Processes one stereo frame. Each channel is shifted on its own, by the same amount
    /// and with the same latency.
    pub fn process_stereo(&mut self, left: f32, right: f32) -> (f32, f32) {
        let output = self.process_frame([left, right], 2);
        (output[0], output[1])
    }

    fn process_frame(&mut self, input: [f32; 2], channels: usize) -> [f32; 2] {
        // A shift is wanted, and at the latency the engines have
        let shifting = self.semitones != 0;
        let settled = self.channels[0].engine.window() == self.window;
        if !self.running && shifting {
            // Start from nothing heard: the engines begin a new output at the latency asked
            // for, and are faded in once their first chunk has come through
            for channel in &mut self.channels {
                channel.engine.set_window(self.window);
            }
            self.running = true;
            self.warm_up = self.latency_samples() + 1;
        }

        let phase = self.pos % self.factor;
        let mut output = [0.0; 2];
        for (index, channel) in self.channels[..channels].iter_mut().enumerate() {
            let dry = channel.dry[self.pos.wrapping_sub(MIN_DELAY) & 3];
            channel.dry[self.pos & 3] = input[index];

            let wet = if self.factor == 1 {
                if self.running {
                    channel.engine.process(input[index])
                } else {
                    channel.engine.feed(input[index]);
                    0.0
                }
            } else {
                channel.high[self.pos & HIGH_MASK] = input[index];
                if phase == 0 {
                    let mut low = 0.0;
                    for (i, tap) in self.taps[..self.num_taps].iter().enumerate() {
                        low += tap * channel.high[self.pos.wrapping_sub(i) & HIGH_MASK];
                    }
                    channel.low_pos = (channel.low_pos + 1) & LOW_MASK;
                    channel.low[channel.low_pos] = if self.running {
                        channel.engine.process(low)
                    } else {
                        channel.engine.feed(low);
                        0.0
                    };
                }
                // Every sample of the engine's is `factor` of the host's: the taps a whole
                // number of them apart meet the samples there are
                let mut high = 0.0;
                let mut tap = phase;
                let mut back = 0;
                while tap < self.num_taps {
                    high +=
                        self.taps[tap] * channel.low[channel.low_pos.wrapping_sub(back) & LOW_MASK];
                    tap += self.factor;
                    back += 1;
                }
                high * self.factor as f32
            };

            // At a shift of nothing, faded out, the output is the dry input, bit for bit
            let shifted = if self.heard <= 0.0 {
                dry
            } else if self.heard >= 1.0 {
                wet
            } else {
                dry + self.heard * (wet - dry)
            };
            output[index] = if self.blend <= 0.0 {
                dry
            } else if self.blend < 1.0 && self.heard > 0.0 {
                (1.0 - self.blend) * dry + self.blend * shifted
            } else {
                shifted
            };
        }
        self.pos = self.pos.wrapping_add(1);

        if self.running {
            if self.warm_up > 0 {
                self.warm_up -= 1;
            } else if shifting && settled {
                self.heard = (self.heard + self.fade_step).min(1.0);
            } else {
                self.heard = (self.heard - self.fade_step).max(0.0);
                // Faded out: the engines rest, and start over when there is a shift again
                self.running = self.heard > 0.0;
            }
        }

        output
    }
}

#[cfg(test)]
mod tests;
