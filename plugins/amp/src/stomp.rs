//! What the pedals that bend the guitar itself (`distortion.rs`, `buzzsaw.rs`, `ring_mod.rs`,
//! `bitcrusher.rs`) have in common, which is everything but their sound: the switch and its
//! crossfade, dials that glide, and where the pedal stands.
//! In front of the amp it runs on one channel inside the amp's oversampling, behind the cabinet
//! on two, each with an oversampler of its own. The sound is a `Voice`, one a channel

use crate::dsp::filters::OnePoleLp;
use crate::dsp::oversample::{factor_for, Oversampler, MAX_FACTOR};
use crate::dsp::smoothing_coeff;
use crate::effect::{Effect, EffectSettings, Rates};
use crate::order::Zone;

/// The dials a `Voice` can have
pub const DIALS: usize = 6;

/// Where the dials stand, 0.0 to 1.0, in an order of the voice's own
pub type Dials = [f32; DIALS];

/// The dials are followed once in this many samples of the rate the pedal is called at, counted
/// across blocks: what comes out does not depend on the host's block size
const TICK: usize = 32;

/// Crossfade to and from the untouched signal when the pedal is switched
const FADE_MS: f32 = 10.0;

/// How fast the pedal follows its dials
const DIAL_SMOOTH_MS: f32 = 20.0;

/// A dial this close to where it is going has arrived
const DIAL_SETTLED: f32 = 1e-4;

/// The sound of a pedal, for one channel, at the rate it clips at
pub trait Voice {
    type Settings: EffectSettings;

    fn new() -> Self;

    /// Told once which channel it plays: 0 for the left one, and the one in front of the amp, or 1.
    /// For a voice whose two sides differ
    fn take_channel(&mut self, _channel: usize) {}

    /// The dials of `settings`, in the order `set` reads them
    fn dials(settings: &Self::Settings) -> Dials;

    /// Designs everything that depends on the rate. Does not allocate
    fn set_sample_rate(&mut self, rate: f32);

    /// Forgets the sound that went through, not the dials
    fn reset(&mut self);

    /// Moves to these dials over the next `steps` samples, at once for 0
    fn set(&mut self, dials: &Dials, steps: u32);

    /// The pedal's own signal for `block`, in place. Its length is even
    fn process(&mut self, block: &mut [f32]);
}

/// The coefficient of a one-pole with its corner at `hz`
pub fn pole(hz: f32, rate: f32) -> f32 {
    let mut filter = OnePoleLp::new();
    filter.set(hz, rate);
    filter.coeff()
}

/// `range` covered on a log scale
pub fn sweep(range: [f32; 2], position: f32) -> f32 {
    range[0] * (range[1] / range[0]).powf(position)
}

/// A pedal: a `Voice` a channel and everything around it
pub struct Stomp<V: Voice> {
    voices: [V; 2],
    // Behind the cabinet only: one per channel
    oversamplers: [Oversampler; 2],
    // Samples the pedal clips at per sample it is called with: 1 in front of the amp, whose
    // oversampling it is inside
    factor: usize,
    // Where the dials are, on their way to the settings, and samples until they move again
    dials: Dials,
    until_tick: usize,
    dial_coeff: f32,
    // Share of the pedal in its output: 0.0 switched off, 1.0 on
    mix: f32,
    fade_step: f32,
    // Off and faded out: the signal is left alone
    idle: bool,
}

impl<V: Voice> Stomp<V> {
    /// The rate the pedal is called at, and whether it raises that rate itself for the clipping
    /// (behind the cabinet) or is called at a raised rate already (in front of the amp). Never
    /// allocates
    pub fn set_sample_rate(&mut self, sample_rate: f32, oversampled_here: bool) {
        self.factor = if oversampled_here { factor_for(sample_rate) } else { 1 };
        for oversampler in &mut self.oversamplers {
            oversampler.set_factor(factor_for(sample_rate));
        }
        for voice in &mut self.voices {
            voice.set_sample_rate(sample_rate * self.factor as f32);
        }
        self.dial_coeff = smoothing_coeff(DIAL_SMOOTH_MS, sample_rate / TICK as f32);
        self.fade_step = 1.0 / (FADE_MS * 0.001 * sample_rate);
        self.rest();
    }

    /// As after a long time switched off. A pedal that is on fades in again
    fn rest(&mut self) {
        self.mix = 0.0;
        self.idle = true;
    }

    /// False if the block is to be left alone. Wakes a pedal that was idle and is switched on
    fn awake(&mut self, settings: &V::Settings) -> bool {
        if self.idle && !settings.is_on() {
            return false;
        }
        if self.idle {
            // Nothing is heard yet, so there is nothing to glide from
            self.dials = V::dials(settings);
            for (voice, oversampler) in self.voices.iter_mut().zip(&mut self.oversamplers) {
                voice.set(&self.dials, 0);
                voice.reset();
                oversampler.reset();
            }
            self.until_tick = TICK;
            self.mix = 0.0;
            self.idle = false;
        }
        true
    }

    /// Moves the dials where it is time to, and says how many samples they stand for from here
    fn follow_dials(&mut self, settings: &V::Settings) -> usize {
        if self.until_tick == 0 {
            self.until_tick = TICK;
            let wanted = V::dials(settings);
            if wanted != self.dials {
                for (dial, wanted) in self.dials.iter_mut().zip(wanted) {
                    let next = *dial + self.dial_coeff * (wanted - *dial);
                    *dial = if (wanted - next).abs() < DIAL_SETTLED { wanted } else { next };
                }
                for voice in &mut self.voices {
                    voice.set(&self.dials, (TICK * self.factor) as u32);
                }
            }
        }
        self.until_tick
    }

    /// The pedal's share of the next samples, as the switch says
    fn next_shares(&mut self, on: bool, shares: &mut [f32]) {
        for share in shares {
            if on {
                self.mix = (self.mix + self.fade_step).min(1.0);
            } else {
                self.mix = (self.mix - self.fade_step).max(0.0);
                self.idle = self.mix == 0.0;
            }
            *share = self.mix;
        }
    }

    /// In front of the amp: one channel, at the amp's oversampled rate
    pub fn process_mono(&mut self, settings: &V::Settings, block: &mut [f32]) {
        if !self.awake(settings) {
            return;
        }
        let mut done = 0;
        while done < block.len() && !self.idle {
            let len = self.follow_dials(settings).min(block.len() - done);
            let piece = &mut block[done..done + len];
            let (mut wet, mut shares) = ([0.0f32; TICK], [0.0f32; TICK]);
            self.next_shares(settings.is_on(), &mut shares[..len]);
            wet[..len].copy_from_slice(piece);
            self.voices[0].process(&mut wet[..len]);
            mix_into(piece, &wet[..len], &shares[..len]);
            self.until_tick -= len;
            done += len;
        }
    }

    /// Behind the cabinet: two channels at the host's rate, each raised for the clipping
    pub fn process_stereo(&mut self, settings: &V::Settings, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        if !self.awake(settings) {
            return;
        }
        let mut done = 0;
        while done < left.len() && !self.idle {
            let len = self.follow_dials(settings).min(left.len() - done);
            let mut shares = [0.0f32; TICK];
            self.next_shares(settings.is_on(), &mut shares[..len]);
            for (channel, block) in [&mut *left, &mut *right].into_iter().enumerate() {
                let piece = &mut block[done..done + len];
                let mut high = [0.0f32; TICK * MAX_FACTOR];
                let high = &mut high[..len * self.factor];
                self.oversamplers[channel].upsample(piece, high);
                self.voices[channel].process(high);
                let mut wet = [0.0f32; TICK];
                self.oversamplers[channel].downsample(high, &mut wet[..len]);
                mix_into(piece, &wet[..len], &shares[..len]);
            }
            self.until_tick -= len;
            done += len;
        }
    }
}

/// The pedal's signal `wet` into `block`, as much of it as `shares` says
fn mix_into(block: &mut [f32], wet: &[f32], shares: &[f32]) {
    for ((sample, &wet), &share) in block.iter_mut().zip(wet).zip(shares) {
        *sample = if share >= 1.0 { wet } else { *sample + share * (wet - *sample) };
    }
}

impl<V: Voice> Effect for Stomp<V> {
    type Settings = V::Settings;

    fn new() -> Self {
        let mut pedal = Self {
            voices: [V::new(), V::new()],
            oversamplers: [Oversampler::new(), Oversampler::new()],
            factor: 1,
            dials: [0.5; DIALS],
            until_tick: TICK,
            dial_coeff: 1.0,
            mix: 0.0,
            fade_step: 1.0,
            idle: true,
        };
        for (channel, voice) in pedal.voices.iter_mut().enumerate() {
            voice.take_channel(channel);
        }
        pedal.set_sample_rate(176_400.0, false);
        pedal
    }

    fn set_up(&mut self, zone: Zone, rates: Rates) {
        self.set_sample_rate(rates.in_zone(zone), zone == Zone::Back);
    }

    fn put_away(&mut self) {
        self.rest();
    }

    /// No tail: always idle, as the pedal counts in `AmpChain::is_idle`
    fn is_idle(&self) -> bool {
        true
    }

    fn process_front(&mut self, settings: &V::Settings, block: &mut [f32]) {
        self.process_mono(settings, block);
    }

    fn process_back(&mut self, settings: &V::Settings, left: &mut [f32], right: &mut [f32]) {
        self.process_stereo(settings, left, right);
    }
}

#[cfg(test)]
pub(crate) mod tests;
