//! Finds the moment a string is picked.
//!
//! A pick is an edge: within a millisecond there is far more in the highest part of the signal
//! than at any time in the last 30 ms. That is longer than a wave of the lowest string that is
//! played, so the pulses of a string that rings are not picks, however sharp they are.
//!
//! Nothing here allocates.

/// Samples the energy is summed over (0.7 ms at 48 kHz)
const BLOCK: usize = 32;
/// Blocks a pick has to stand out from (29 ms, a wave of 34 Hz)
const BLOCKS: usize = 44;
/// How far, in energy (9 dB)
const OVER: f32 = 8.0;
/// Less than this in a block is never a pick
const LEAST: f32 = 1.0e-9;
/// "Long ago"
const LONG: usize = 1 << 20;

pub struct PickFinder {
    last: f32,
    /// The block that is being filled: its samples so far, their energy, the largest step
    /// between two samples and how long ago that was
    len: usize,
    energy: f32,
    largest: f32,
    largest_ago: usize,
    blocks: [f32; BLOCKS],
    oldest: usize,
    since: usize,
}

impl PickFinder {
    pub fn new() -> Self {
        Self {
            last: 0.0,
            len: 0,
            energy: 0.0,
            largest: 0.0,
            largest_ago: 0,
            blocks: [0.0; BLOCKS],
            oldest: 0,
            since: LONG,
        }
    }

    /// Samples from the last pick to the newest sample
    pub fn since(&self) -> usize {
        self.since
    }

    #[inline]
    pub fn push(&mut self, sample: f32) {
        self.since = (self.since + 1).min(LONG);
        // The step from sample to sample is the signal with its highs raised by 6 dB an octave
        let step = (sample - self.last).abs();
        self.last = sample;
        self.energy += step * step;
        self.largest_ago += 1;
        if step >= self.largest {
            self.largest = step;
            self.largest_ago = 0;
        }
        self.len += 1;
        if self.len == BLOCK {
            let most = self.blocks.iter().copied().fold(LEAST, f32::max);
            if self.energy > OVER * most {
                self.since = self.largest_ago;
            }
            self.blocks[self.oldest] = self.energy;
            self.oldest = (self.oldest + 1) % BLOCKS;
            self.len = 0;
            self.energy = 0.0;
            self.largest = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: f32 = 48000.0;

    /// A string with `partials` overtones, all in step at the pick, that fades
    fn string(hz: f32, partials: usize, i: usize) -> f32 {
        let t = i as f32 / RATE;
        let wave: f32 = (1..=partials).map(|k| (TAU * hz * k as f32 * t).cos()).sum();
        0.3 * wave / partials as f32 * (-2.0 * t).exp()
    }

    /// The sample of every pick that is found
    fn picks(signal: impl Iterator<Item = f32>) -> Vec<usize> {
        let mut finder = PickFinder::new();
        let mut found = Vec::new();
        for (i, sample) in signal.enumerate() {
            let before = finder.since();
            finder.push(sample);
            if finder.since() <= before && finder.since() < LONG {
                found.push(i - finder.since());
            }
        }
        found
    }

    #[test]
    fn test_every_pick_is_found_where_it_is() {
        // Three notes, the later ones over what still rings of those before
        let starts = [1000, 9000, 17011];
        let found = picks((0..24000).map(|i| {
            let from = |start: usize, hz| if i >= start { string(hz, 20, i - start) } else { 0.0 };
            0.2 * from(starts[0], 82.4) + 0.5 * from(starts[1], 110.0) + from(starts[2], 196.0)
        }));
        assert_eq!(found.len(), 3, "found {found:?}");
        for (found, start) in found.iter().zip(starts) {
            assert!(found.abs_diff(start) <= 2, "a pick at {start} was found at {found}");
        }
    }

    #[test]
    fn test_a_string_that_rings_is_not_picked_again() {
        // The pulses of a low string are as sharp as its pick. 41 Hz is the low E of a bass
        for hz in [41.2, 55.0, 82.4, 146.8] {
            let found = picks((0..48000).map(|i| string(hz, 30, i)));
            assert_eq!(found.len(), 1, "{hz} Hz: found {found:?}");
        }
    }

    #[test]
    fn test_noise_and_a_swell_are_not_picks() {
        let mut seed = 1_u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f32 / u32::MAX as f32 - 0.5
        };
        let found = picks((0..96000).map(|i| {
            let swell = (i as f32 / 48000.0).min(1.0);
            0.001 * noise() + 0.3 * swell * (TAU * 220.0 * i as f32 / RATE).sin()
        }));
        // The noise itself starts with one
        assert!(found.len() <= 1 && found.iter().all(|&at| at < 64), "found {found:?}");
    }
}
