use crate::dsp::filters::{OnePoleHp, ANTI_DENORMAL};
use crate::dsp::oversample::{factor_for, Oversampler, MAX_FACTOR};
use crate::dsp::pair::Pair;
use crate::dsp::shaper::{asym_clip, hard_clip, AsymClipper, HardClipper};
use crate::dsp::{curve, db_to_gain, lerp, Ramp};
use crate::effect::{Effect, EffectSettings, Rates};
use crate::order::Zone;
use nih_plug::prelude::Enum;

// Only what is above this corner is amplified and clipped: up to Drive 6 (`HEAVY_FROM`) the
// low end stays out of the clipping and passes underneath it, clean; above it the corner
// glides down to the voicing's `heavy_body_hz`. Soft's corner; the others have their own
// (`VoicingTuning::body_hz`)
const BODY_HZ: f32 = 720.0;

// Gain of the clipped path in dB with Drive at 0 and at 10
const DRIVE_DB: [f32; 2] = [12.0, 42.0];

/// Where on the Drive dial (0.0 to 1.0) the heavy half starts (#681): under it the pedal is
/// the pedal it was, to the bit
const HEAVY_FROM: f32 = 0.6;

/// The corner of the low-pass that takes the lows out of the clean signal added back to the
/// clipped one at Drive 10: what is below it is not added back (the clipping makes the low end
/// there), what is above it is, so the top of the pedal's sound is as it was
const DRY_LOWS_HZ: f32 = 300.0;

/// How far Tone tilts what goes into the clipping around `TILT_PIVOT_HZ` at either end of the
/// dial, the whole difference between low and high in dB: Tone 5 is flat
const TONE_TILT_DB: f32 = 12.0;

/// Where the tilt in front of the clipping turns
const TILT_PIVOT_HZ: f32 = 1000.0;

/// What is added to the lows going into the clipping at Drive 10, as a multiple of what is
/// below `LIFT_HZ` (0.0 at the start of the heavy half): a distortion that makes its harmonics
/// out of everything leaves less of the low end of a loud, dense signal, and this puts it back
const HEAVY_LOW_LIFT: f32 = 1.0;

/// The corner of what `HEAVY_LOW_LIFT` adds
const LIFT_HZ: f32 = 160.0;

/// Where on the Drive dial the heavy half stands: 0.0 up to `HEAVY_FROM`, 1.0 at Drive 10
fn heavy_amount(drive: f32) -> f32 {
    ((drive - HEAVY_FROM) / (1.0 - HEAVY_FROM)).clamp(0.0, 1.0)
}

/// What the lows and the highs of the tilt are multiplied by at `tilt` (-1.0 at Tone 0, 1.0 at Tone
/// 10): the lows rise and the top falls by half of `TONE_TILT_DB` each at Tone 0, the other way at
/// Tone 10, in dB in proportion to `tilt`
fn tilt_gains(tilt: f32) -> (f32, f32) {
    let boost = db_to_gain(0.5 * TONE_TILT_DB * tilt.abs());
    let cut = 1.0 / boost;
    if tilt > 0.0 {
        (cut, boost)
    } else {
        (boost, cut)
    }
}

/// The coefficient of a one-pole with its corner at `hz`
fn pole_coeff(hz: f32, sample_rate: f32) -> f32 {
    let hz = hz.min(0.45 * sample_rate);
    (1.0 - (-std::f64::consts::TAU * hz as f64 / sample_rate as f64).exp()) as f32
}

/// How the pedal clips (#481)
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DriveVoicing {
    /// The pedal as it always was: a smooth bend, the two halves a little apart
    #[default]
    #[id = "soft"]
    #[name = "Soft"]
    Soft,
    /// A sharper knee and a firmer ceiling: tighter, more of a distortion pedal
    #[id = "hard"]
    #[name = "Hard"]
    Hard,
    /// The two halves of the wave clip at clearly different levels: even harmonics, a
    /// looser, more amp-like bite
    #[id = "asymmetric"]
    #[name = "Asymmetric"]
    Asymmetric,
}

/// The shape of a voicing's clipping, against a full-scale input
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// Where the clipped path tops out upwards and downwards (`AsymClipper`)
    Bend { up: f32, down: f32 },
    /// Straight to `knee`, then a smooth bend to `ceiling` (`HardClipper`)
    Knee { knee: f32, ceiling: f32 },
}

/// What sets a voicing apart: its clipping, and what is taken off the output in dB across
/// Drive (0, 5, 10) so that Level at 5 is about as loud as the pedal switched off
#[derive(Clone, Copy, Debug)]
pub struct VoicingTuning {
    pub shape: Shape,
    pub trim_db: &'static [f32],
    /// The corner of the high-pass in front of the clipping (#590): what is below it stays
    /// out of the clipping. Higher is tighter, lower is bigger-bodied
    pub body_hz: f32,
    /// What the corner of the Tone low-pass is multiplied by (#590): above 1.0 lets more of
    /// the top through
    pub tone_scale: f32,
    /// What is added to the driven signal before the clipper (#590), which makes the two
    /// halves of the wave clip unevenly. What the clipper makes of the bias alone is taken
    /// off its output again, so no offset is added to the sound
    pub bias: f32,
    /// The corner of the high-pass at Drive 10 (#681): the corner glides to it from `body_hz`
    /// across the heavy half of the dial, so the low end goes into the clipping
    pub heavy_body_hz: f32,
    /// What is taken off the output in dB across the heavy half of the dial (0.0 at its start,
    /// 1.0 at Drive 10), on top of `trim_db`, so Level at 5 stays as loud
    pub heavy_trim_db: &'static [f32],
}

impl VoicingTuning {
    /// The highest the clipped path goes
    #[cfg(test)]
    pub fn ceiling(&self) -> f32 {
        match self.shape {
            Shape::Bend { up, down } => up.max(down),
            Shape::Knee { ceiling, .. } => ceiling,
        }
    }
}

/// The voicings, in the order of `DriveVoicing`. Soft is what the pedal always had, the
/// small difference between its two limits adding a little second harmonic: do not touch it
/// (`test_soft_is_the_pedal_that_was`). The others are tuned by `drive_report`
pub const DRIVE_VOICINGS: [VoicingTuning; 3] = [
    VoicingTuning {
        shape: Shape::Bend { up: 0.5, down: 0.56 },
        trim_db: &[-7.0, -11.5, -12.5],
        body_hz: BODY_HZ,
        tone_scale: 1.0,
        bias: 0.0,
        heavy_body_hz: 40.0,
        heavy_trim_db: &[0.0, 0.0],
    },
    VoicingTuning {
        shape: Shape::Knee { knee: 0.34, ceiling: 0.46 },
        trim_db: &[-5.3, -8.8, -11.22, -11.32, -11.49],
        body_hz: 1250.0,
        tone_scale: 1.0,
        bias: 0.0,
        heavy_body_hz: 60.0,
        heavy_trim_db: &[0.0, 0.0],
    },
    VoicingTuning {
        shape: Shape::Bend { up: 0.25, down: 0.75 },
        trim_db: &[-3.61, -7.65, -10.35, -10.73, -11.05],
        body_hz: 200.0,
        tone_scale: 0.5,
        bias: 0.3,
        heavy_body_hz: 30.0,
        heavy_trim_db: &[0.0, 0.08, 0.22, 0.24, 0.0],
    },
];

impl DriveVoicing {
    fn tuning(self) -> &'static VoicingTuning {
        &DRIVE_VOICINGS[self as usize]
    }

    /// What the clipper of this voicing puts out for the bias alone
    fn bias_response(self) -> f32 {
        let tuning = self.tuning();
        match tuning.shape {
            Shape::Bend { up, down } => asym_clip(tuning.bias, up, down),
            Shape::Knee { knee, ceiling } => hard_clip(tuning.bias, knee, ceiling),
        }
    }
}

/// `x` with the bias added: untouched, to the bit, where there is none
#[inline(always)]
fn biased(x: f32, bias: f32) -> f32 {
    if bias != 0.0 {
        x + bias
    } else {
        x
    }
}

/// `x` with what the bias alone makes of the clipper taken off
#[inline(always)]
fn unbiased(x: f32, response: f32) -> f32 {
    if response != 0.0 {
        x - response
    } else {
        x
    }
}

// Corner (-3 dB) of the low-pass after the clipping with Tone at 0 and at 10
const TONE_HZ: [f32; 2] = [1500.0, 7000.0];

// The low-pass is two equal one-pole sections. Each has its corner this many times higher,
// so that together they are 3 dB down at the corner asked for
const TONE_SECTION_RATIO: f32 = 1.554;

// Output gain in dB with Level at 0 and at 10
const LEVEL_DB: [f32; 2] = [-20.0, 20.0];

// Crossfade to and from the untouched signal when the pedal is switched
const FADE_MS: f32 = 10.0;

/// Overdrive pedal, in front of the amp here (`BackDrive` is the one behind the cabinet, #268):
/// mid-focused, with the low end kept out of the clipping up to Drive 6 (`HEAVY_FROM`; above it
/// the low end goes in). With little Drive and a lot of Level it tightens and pushes a high gain
/// amp; with more Drive it is an overdrive of its own, and above 6 a distortion. Runs at the
/// oversampled rate
pub struct Drive {
    sample_rate: f32,
    // One high-pass in front of the clipping for each voicing, each with its own corner; the
    // one of a voicing that takes over starts from the state of the one it follows
    bodies: [OnePoleHp; 3],
    // What each voicing's clipper puts out for its bias alone
    responses: [f32; 3],
    gain: Ramp,
    // Soft and Asymmetric, each with its limits for good (a voicing is a clipper chosen, never
    // one whose limits move: what it remembers of the input would then be from another curve)
    bends: [AsymClipper; 2],
    hard: HardClipper,
    // The voicing asked for, the one clipping now (or fading in) and the one fading out
    wanted: DriveVoicing,
    to: DriveVoicing,
    from: DriveVoicing,
    // 0.0 to 1.0 across a change of voicing, which `fading` says is under way
    crossfade: Ramp,
    fading: bool,
    // What the voicing `to` is trimmed by against Soft: 1.0 for Soft itself, to the bit
    voicing_gain: Ramp,
    drive_position: f32,
    // The last input of the clippers, for a clipper that takes over
    last_driven: f32,
    // The corner of the Tone low-pass for Soft, before a voicing's `tone_scale`
    tone_hz: f32,
    // Low-pass of two one-pole sections, written out so its coefficient can glide
    tone_coeff: Ramp,
    tone_state: [f32; 2],
    level: Ramp,
    // Share of the pedal in its output: 0.0 switched off, 1.0 on
    mix: Ramp,
    fade_steps: u32,
    // The heavy half of the Drive dial (#681): how far into it the dial stands, 0.0 to 1.0
    // (at 0.0, and with the tilt at 0.0, the pedal is the pedal it was, to the bit)
    heavy: Ramp,
    // Where in the heavy half the dial stands, for the trims
    heavy_position: f32,
    // The corner of each voicing's high-pass as a coefficient at Drive 6 and at Drive 10
    body_coeffs: [[f32; 2]; 3],
    // The tilt of Tone in front of the clipping, -1.0 to 1.0, and its low-pass
    tilt: Ramp,
    tilt_state: f32,
    tilt_coeff: f32,
    // The `tilt` the gains below were worked out for, and the gains (`tilt_gains`)
    tilt_seen: f32,
    tilt_gain: (f32, f32),
    // The low-pass the heavy half's lift of the lows is taken from
    lift_state: f32,
    lift_coeff: f32,
    // The low-pass of the clean signal whose share is taken out of what is added back
    dry_state: f32,
    dry_coeff: f32,
}

/// Where in `DRIVE_VOICINGS` the clipper of a voicing that bends stands in `Drive::bends`
fn bend_index(voicing: DriveVoicing) -> usize {
    usize::from(voicing == DriveVoicing::Asymmetric)
}

impl Drive {
    pub fn new() -> Self {
        // Antialiased to the second order: with Drive up, the pedal clips harder than any
        // one stage of an amp, and it only costs anything while it is switched on
        let bend = |voicing: DriveVoicing| {
            let mut clipper = AsymClipper::new();
            if let Shape::Bend { up, down } = voicing.tuning().shape {
                clipper.set_limits(up, down);
            }
            clipper.set_second_order(true);
            clipper.reset(0.0);
            clipper
        };
        let mut hard = HardClipper::new();
        if let Shape::Knee { knee, ceiling } = DriveVoicing::Hard.tuning().shape {
            hard.set_shape(knee, ceiling);
        }
        hard.reset(0.0);
        Self {
            sample_rate: 176_400.0,
            bodies: [OnePoleHp::new(); 3],
            responses: [
                DriveVoicing::Soft.bias_response(),
                DriveVoicing::Hard.bias_response(),
                DriveVoicing::Asymmetric.bias_response(),
            ],
            gain: Ramp::new(1.0),
            bends: [bend(DriveVoicing::Soft), bend(DriveVoicing::Asymmetric)],
            hard,
            wanted: DriveVoicing::Soft,
            to: DriveVoicing::Soft,
            from: DriveVoicing::Soft,
            crossfade: Ramp::new(1.0),
            fading: false,
            voicing_gain: Ramp::new(1.0),
            drive_position: 0.0,
            last_driven: 0.0,
            tone_hz: TONE_SECTION_RATIO * TONE_HZ[0],
            tone_coeff: Ramp::new(1.0),
            tone_state: [0.0; 2],
            level: Ramp::new(1.0),
            mix: Ramp::new(0.0),
            fade_steps: 1,
            heavy: Ramp::new(0.0),
            heavy_position: 0.0,
            body_coeffs: [[1.0; 2]; 3],
            tilt: Ramp::new(0.0),
            tilt_state: 0.0,
            tilt_coeff: 1.0,
            tilt_seen: 0.0,
            tilt_gain: (1.0, 1.0),
            lift_state: 0.0,
            lift_coeff: 1.0,
            dry_state: 0.0,
            dry_coeff: 1.0,
        }
    }

    /// `sample_rate` is the rate the pedal runs at (the oversampled one)
    pub fn configure(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        for (body, tuning) in self.bodies.iter_mut().zip(&DRIVE_VOICINGS) {
            body.set(tuning.body_hz, sample_rate);
        }
        for (coeffs, (body, tuning)) in
            self.body_coeffs.iter_mut().zip(self.bodies.iter().zip(&DRIVE_VOICINGS))
        {
            *coeffs = [body.coeff(), pole_coeff(tuning.heavy_body_hz, sample_rate)];
        }
        self.tilt_coeff = pole_coeff(TILT_PIVOT_HZ, sample_rate);
        self.lift_coeff = pole_coeff(LIFT_HZ, sample_rate);
        self.dry_coeff = pole_coeff(DRY_LOWS_HZ, sample_rate);
        self.fade_steps = ((FADE_MS * 0.001 * sample_rate).round() as u32).max(1);
    }

    pub fn reset(&mut self) {
        for body in &mut self.bodies {
            body.reset();
        }
        self.start_clipper(DriveVoicing::Soft, 0.0);
        self.start_clipper(DriveVoicing::Hard, 0.0);
        self.start_clipper(DriveVoicing::Asymmetric, 0.0);
        self.last_driven = 0.0;
        self.settle_voicing();
        self.tone_state = [0.0; 2];
        self.tilt_state = 0.0;
        self.lift_state = 0.0;
        self.dry_state = 0.0;
    }

    /// The voicing asked for is the one that clips, with nothing fading
    fn settle_voicing(&mut self) {
        self.to = self.wanted;
        self.from = self.wanted;
        self.fading = false;
        self.crossfade.snap();
        self.retarget_voicing_gain(0);
        self.voicing_gain.snap();
    }

    /// What the voicing `to` is trimmed by against Soft at this Drive: the same curve across
    /// Drive as the trim, as a difference (0 dB, so exactly 1.0, for Soft itself)
    fn retarget_voicing_gain(&mut self, steps: u32) {
        let soft = curve(DriveVoicing::Soft.tuning().trim_db, self.drive_position);
        let own = curve(self.to.tuning().trim_db, self.drive_position);
        let soft_heavy = curve(DriveVoicing::Soft.tuning().heavy_trim_db, self.heavy_position);
        let own_heavy = curve(self.to.tuning().heavy_trim_db, self.heavy_position);
        let gain = db_to_gain(own - soft + (own_heavy - soft_heavy));
        self.voicing_gain.set_target(gain, steps);
    }

    /// The Tone low-pass moves to the corner of the voicing that clips, over `steps`
    fn retarget_tone(&mut self, steps: u32) {
        let hz = self.tone_hz * self.to.tuning().tone_scale;
        self.tone_coeff
            .set_target(1.0 - (-std::f32::consts::TAU * hz / self.sample_rate).exp(), steps);
    }

    /// The clipper of `voicing` starts from where the driven signal stands (before the bias)
    fn start_clipper(&mut self, voicing: DriveVoicing, rest: f32) {
        let rest = biased(rest, voicing.tuning().bias);
        match voicing.tuning().shape {
            Shape::Bend { .. } => self.bends[bend_index(voicing)].reset(rest),
            Shape::Knee { .. } => self.hard.reset(rest),
        }
    }

    /// Begins the change to the voicing asked for: it fades in over the switch time as the
    /// one before fades out, and the trim glides with it
    fn begin_change(&mut self) {
        self.from = self.to;
        self.to = self.wanted;
        self.fading = true;
        // The high-pass of the voicing that comes in has been idle: it takes up where the
        // one that goes out stands
        let leaving = self.bodies[self.from as usize];
        self.bodies[self.to as usize].follow(&leaving);
        self.start_clipper(self.to, self.last_driven);
        self.retarget_tone(self.fade_steps);
        self.crossfade = Ramp::new(0.0);
        self.crossfade.set_target(1.0, self.fade_steps);
        self.retarget_voicing_gain(self.fade_steps);
    }

    fn clip_one(&mut self, voicing: DriveVoicing, driven: f32) -> f32 {
        let driven = biased(driven, voicing.tuning().bias);
        let clipped = match voicing.tuning().shape {
            Shape::Bend { .. } => self.bends[bend_index(voicing)].process(driven),
            Shape::Knee { .. } => self.hard.process(driven),
        };
        unbiased(clipped, self.responses[voicing as usize])
    }

    /// One sample through the clipper of the voicing `to`, or through both while the voicing
    /// changes, each with what its own high-pass makes of `dry`
    fn clip_voiced(&mut self, dry: f32, gain: f32) -> f32 {
        let driven = self.bodies[self.to as usize].process(dry) * gain;
        self.last_driven = driven;
        if !self.fading {
            return self.clip_one(self.to, driven);
        }
        let leaving = self.bodies[self.from as usize].process(dry) * gain;
        let share = self.crossfade.next();
        let before = self.clip_one(self.from, leaving);
        let after = self.clip_one(self.to, driven);
        if share >= 1.0 {
            self.fading = false;
            self.from = self.to;
            if self.wanted != self.to {
                self.begin_change();
            }
            return after;
        }
        before + share * (after - before)
    }

    /// Crossfades to the pedal or to the untouched signal. Nothing is reset: what the
    /// filters still hold from before has faded long before the pedal is heard
    pub fn set_on(&mut self, on: bool) {
        let target = if on { 1.0 } else { 0.0 };
        if target != self.mix.target() {
            self.mix.set_target(target, self.fade_steps);
        }
    }

    /// Samples the pedal takes to fade in or out when it is switched
    pub fn fade_steps(&self) -> u32 {
        self.fade_steps
    }

    /// Moves to the dial positions (0.0 to 1.0) over the next `steps` samples
    pub fn set(&mut self, drive: f32, tone: f32, level: f32, voicing: DriveVoicing, steps: u32) {
        self.tone_hz = TONE_SECTION_RATIO * TONE_HZ[0] * (TONE_HZ[1] / TONE_HZ[0]).powf(tone);
        // Soft's trim is in the Level; the other voicings differ from it by `voicing_gain`
        let amount = heavy_amount(drive);
        self.heavy_position = amount;
        let level_db = lerp(LEVEL_DB[0], LEVEL_DB[1], level)
            + curve(DRIVE_VOICINGS[0].trim_db, drive)
            + curve(DRIVE_VOICINGS[0].heavy_trim_db, amount);
        self.heavy.set_target(amount, steps);
        self.tilt.set_target((tone - 0.5) * 2.0, steps);
        self.gain.set_target(db_to_gain(lerp(DRIVE_DB[0], DRIVE_DB[1], drive)), steps);
        self.level.set_target(db_to_gain(level_db), steps);
        self.drive_position = drive;
        self.wanted = voicing;
        // A change of voicing moves the trim and the Tone corner over its own fade
        if !self.fading {
            self.retarget_voicing_gain(steps);
            self.retarget_tone(steps);
        }
        // Not heard, so there is nothing to glide from
        if self.is_idle() {
            self.snap_dials();
            if self.to != self.wanted {
                self.start_clipper(self.wanted, 0.0);
            }
            self.settle_voicing();
            self.retarget_tone(0);
        }
    }

    /// Ends the moves started by `set` and `set_on` at once
    pub fn snap(&mut self) {
        self.snap_dials();
        self.mix.snap();
    }

    fn snap_dials(&mut self) {
        self.gain.snap();
        self.tone_coeff.snap();
        self.level.snap();
        self.heavy.snap();
        self.tilt.snap();
        // A voicing that is fading stays at it: it is a switch, with a fade of its own
        if !self.fading {
            self.voicing_gain.snap();
        }
    }

    /// True while the pedal is off and has faded out: `process` then leaves the signal alone
    pub fn is_idle(&self) -> bool {
        self.mix.value() == 0.0 && self.mix.target() == 0.0
    }

    pub fn process(&mut self, block: &mut [f32]) {
        if self.is_idle() {
            return;
        }
        if !self.fading && self.wanted != self.to {
            self.begin_change();
        }
        if self.heavy_active() {
            self.process_heavy(block);
            return;
        }
        if !self.fading && self.to == DriveVoicing::Hard {
            self.process_hard(block);
            return;
        }
        if self.fading {
            // A change of voicing under way: both clippers, one sample at a time
            for sample in block {
                let dry = *sample;
                let gain = self.gain.next();
                let clipped = self.clip_voiced(dry, gain) * self.voicing_gain.next();
                *sample = self.finish(dry, clipped);
            }
            return;
        }
        // Two samples at a time, for the clipper: see `AsymClipper::process_pair`. The trim
        // against Soft is exactly 1.0 for Soft, so Soft leaves the signal as it was
        let index = bend_index(self.to);
        let (body, bias, response) = self.own();
        let (pairs, rest) = block.as_chunks_mut::<2>();
        for pair in pairs {
            let (first_dry, second_dry) = (pair[0], pair[1]);
            let first = self.bodies[body].process(first_dry) * self.gain.next();
            let second = self.bodies[body].process(second_dry) * self.gain.next();
            self.last_driven = second;
            let clipped = self.clip_pair(
                index,
                Pair::new(biased(first, bias) as f64, biased(second, bias) as f64),
            );
            let (trim_first, trim_second) = (self.voicing_gain.next(), self.voicing_gain.next());
            let (first_out, second_out) = (
                unbiased(clipped.first() as f32, response),
                unbiased(clipped.second() as f32, response),
            );
            pair[0] = self.finish(first_dry, first_out * trim_first);
            pair[1] = self.finish(second_dry, second_out * trim_second);
        }
        for sample in rest {
            let dry = *sample;
            let driven = self.bodies[body].process(dry) * self.gain.next();
            self.last_driven = driven;
            let clipped = unbiased(self.bends[index].process(biased(driven, bias)), response);
            let trim = self.voicing_gain.next();
            *sample = self.finish(dry, clipped * trim);
        }
    }

    /// Whether the heavy half of the Drive dial or the tilt of Tone is in play (or moving to
    /// or from rest): the pedal then takes `process_heavy`, and otherwise it is the pedal it was
    fn heavy_active(&self) -> bool {
        self.heavy.value() != 0.0
            || self.heavy.target() != 0.0
            || self.tilt.value() != 0.0
            || self.tilt.target() != 0.0
    }

    /// The pedal with the heavy half of Drive and the tilt of Tone, one sample at a time: the
    /// body corner glides down, the clean signal goes out of the sum, a second stage clips in
    /// front of the voicing's own
    fn process_heavy(&mut self, block: &mut [f32]) {
        for sample in block {
            let dry = *sample;
            let amount = self.heavy.next();
            let tilt = self.tilt.next();
            let gain = self.gain.next();
            self.tilt_state += self.tilt_coeff * (dry - self.tilt_state) + ANTI_DENORMAL;
            if tilt != self.tilt_seen {
                self.tilt_seen = tilt;
                self.tilt_gain = tilt_gains(tilt);
            }
            let tilted = if tilt == 0.0 { dry } else { self.tilted(dry) };
            self.lift_state += self.lift_coeff * (tilted - self.lift_state) + ANTI_DENORMAL;
            let tilted = tilted + HEAVY_LOW_LIFT * amount * self.lift_state;
            let clipped = self.clip_heavy(tilted, gain, amount) * self.voicing_gain.next();
            self.dry_state += self.dry_coeff * (dry - self.dry_state) + ANTI_DENORMAL;
            let added_back = dry - amount * self.dry_state;
            *sample = self.finish_with(dry, added_back + clipped);
        }
    }

    /// `dry` with its lows and highs about `TILT_PIVOT_HZ` turned against each other by the tilt
    /// of `tilt_gain` (-1.0 to 1.0, which is `TONE_TILT_DB` apart at the ends); the low-pass
    /// state is up to date
    fn tilted(&self, dry: f32) -> f32 {
        let low = self.tilt_state;
        let high = dry - low;
        self.tilt_gain.0 * low + self.tilt_gain.1 * high
    }

    /// The body high-pass of voicing `index`, its corner `amount` of the way down the heavy
    /// half
    fn body_heavy(&mut self, index: usize, input: f32, amount: f32) -> f32 {
        let [from, to] = self.body_coeffs[index];
        self.bodies[index].set_coeff(from + amount * (to - from));
        self.bodies[index].process(input)
    }

    fn clip_heavy(&mut self, tilted: f32, gain: f32, amount: f32) -> f32 {
        let driven = self.body_heavy(self.to as usize, tilted, amount) * gain;
        self.last_driven = driven;
        if !self.fading {
            return self.clip_one(self.to, driven);
        }
        let leaving = self.body_heavy(self.from as usize, tilted, amount) * gain;
        let share = self.crossfade.next();
        let before = self.clip_one(self.from, leaving);
        let after = self.clip_one(self.to, driven);
        if share >= 1.0 {
            self.fading = false;
            self.from = self.to;
            if self.wanted != self.to {
                self.begin_change();
            }
            return after;
        }
        before + share * (after - before)
    }

    /// Where the voicing that clips keeps its high-pass, and its bias and what the bias alone makes of its clipper
    fn own(&self) -> (usize, f32, f32) {
        (self.to as usize, self.to.tuning().bias, self.responses[self.to as usize])
    }

    /// The Hard voicing, two samples at a time (`HardClipper::process_pair`)
    fn process_hard(&mut self, block: &mut [f32]) {
        let (body, bias, response) = self.own();
        let (pairs, rest) = block.as_chunks_mut::<2>();
        for pair in pairs {
            let (first_dry, second_dry) = (pair[0], pair[1]);
            let first = self.bodies[body].process(first_dry) * self.gain.next();
            let second = self.bodies[body].process(second_dry) * self.gain.next();
            self.last_driven = second;
            let clipped = self.hard.process_pair([biased(first, bias), biased(second, bias)]);
            let (trim_first, trim_second) = (self.voicing_gain.next(), self.voicing_gain.next());
            pair[0] = self.finish(first_dry, unbiased(clipped[0], response) * trim_first);
            pair[1] = self.finish(second_dry, unbiased(clipped[1], response) * trim_second);
        }
        for sample in rest {
            let dry = *sample;
            let driven = self.bodies[body].process(dry) * self.gain.next();
            self.last_driven = driven;
            let clipped = unbiased(self.hard.process(biased(driven, bias)), response);
            let trim = self.voicing_gain.next();
            *sample = self.finish(dry, clipped * trim);
        }
    }

    /// Kept out of the loop in `process`: compiled into it, the same work takes half as
    /// long again (`stage_report`: 72 against 48 ns per sample at 48 kHz)
    #[inline(never)]
    fn clip_pair(&mut self, index: usize, driven: Pair) -> Pair {
        self.bends[index].process_pair(driven)
    }

    /// Everything behind the clipping, for one sample
    fn finish(&mut self, dry: f32, clipped: f32) -> f32 {
        self.finish_with(dry, dry + clipped)
    }

    #[inline(always)]
    fn finish_with(&mut self, dry: f32, summed: f32) -> f32 {
        let coeff = self.tone_coeff.next();
        self.tone_state[0] += coeff * (summed - self.tone_state[0]) + ANTI_DENORMAL;
        self.tone_state[1] += coeff * (self.tone_state[0] - self.tone_state[1]) + ANTI_DENORMAL;
        let wet = self.tone_state[1] * self.level.next();

        let mix = self.mix.next();
        if mix >= 1.0 {
            wet
        } else {
            dry + mix * (wet - dry)
        }
    }
}

// Samples at the host's rate worked on at a time behind the cabinet
const BACK_PIECE: usize = 32;

/// The drive pedal behind the cabinet (#268): two channels at the host's rate, each raised to
/// the rate the clipping needs and brought back, as the fuzz does there. One `Drive` a channel,
/// with the same dials; the pedal's own switch is held on while this is awake and the
/// crossfade to the untouched signal is made here, at the host's rate, so that a pedal that is
/// off leaves the signal alone to the bit, and does not even pass the oversampler
pub struct BackDrive {
    sides: [Drive; 2],
    oversamplers: [Oversampler; 2],
    factor: usize,
    // Share of the pedal in the output: 0.0 switched off, 1.0 on
    share: Ramp,
    fade_steps: u32,
    // Off and faded out: the signal is left alone
    idle: bool,
}

impl BackDrive {
    pub fn new() -> Self {
        let mut pedal = Self {
            sides: [Drive::new(), Drive::new()],
            oversamplers: [Oversampler::new(), Oversampler::new()],
            factor: MAX_FACTOR,
            share: Ramp::new(0.0),
            fade_steps: 1,
            idle: true,
        };
        pedal.configure(44_100.0);
        pedal
    }

    /// `sample_rate` is the host's. Never allocates
    pub fn configure(&mut self, sample_rate: f32) {
        self.factor = factor_for(sample_rate);
        for oversampler in &mut self.oversamplers {
            oversampler.set_factor(self.factor);
        }
        for side in &mut self.sides {
            side.configure(sample_rate * self.factor as f32);
        }
        self.fade_steps = ((FADE_MS * 0.001 * sample_rate).round() as u32).max(1);
        self.reset();
    }

    /// As after a long time switched off
    pub fn reset(&mut self) {
        self.share = Ramp::new(0.0);
        self.idle = true;
    }

    /// Moves to the dial positions (0.0 to 1.0) over the next `steps` samples of the raised rate
    pub fn set(&mut self, drive: f32, tone: f32, level: f32, voicing: DriveVoicing, steps: u32) {
        for side in &mut self.sides {
            side.set(drive, tone, level, voicing, steps);
        }
    }

    /// Crossfades to the pedal or to the untouched signal. A pedal that was idle starts from
    /// rest, with its dials where they were last set
    pub fn set_on(&mut self, on: bool) {
        if on && self.idle {
            for (side, oversampler) in self.sides.iter_mut().zip(&mut self.oversamplers) {
                side.reset();
                oversampler.reset();
                side.set_on(true);
                side.snap();
            }
            self.idle = false;
        }
        let target = if on { 1.0 } else { 0.0 };
        if !self.idle && target != self.share.target() {
            self.share.set_target(target, self.fade_steps);
        }
    }

    /// Ends the moves started by `set` and `set_on` at once
    pub fn snap(&mut self) {
        for side in &mut self.sides {
            side.snap();
        }
        self.share.snap();
        self.settle();
    }

    /// True while the pedal is off and has faded out
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    /// Falls idle where the pedal has faded out
    fn settle(&mut self) {
        if !self.idle && self.share.value() == 0.0 && self.share.target() == 0.0 {
            for side in &mut self.sides {
                side.set_on(false);
                side.snap();
            }
            self.idle = true;
        }
    }

    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        if self.idle {
            return;
        }
        let factor = self.factor;
        for (left, right) in left.chunks_mut(BACK_PIECE).zip(right.chunks_mut(BACK_PIECE)) {
            let len = left.len();
            let mut shares = [0.0f32; BACK_PIECE];
            for share in &mut shares[..len] {
                *share = self.share.next();
            }
            for (channel, block) in [left, right].into_iter().enumerate() {
                let mut high = [0.0f32; BACK_PIECE * MAX_FACTOR];
                let high = &mut high[..len * factor];
                self.oversamplers[channel].upsample(block, high);
                self.sides[channel].process(high);
                let mut wet = [0.0f32; BACK_PIECE];
                self.oversamplers[channel].downsample(high, &mut wet[..len]);
                for ((sample, &wet), &share) in block.iter_mut().zip(&wet).zip(&shares) {
                    *sample = if share >= 1.0 { wet } else { *sample + share * (wet - *sample) };
                }
            }
            self.settle();
            if self.idle {
                return;
            }
        }
    }
}

/// What a drive on a slot is told: the switch, the three dials, 0.0 to 1.0, and the voicing
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct DriveSettings {
    pub on: bool,
    pub drive: f32,
    pub tone: f32,
    pub level: f32,
    pub voicing: DriveVoicing,
}

impl EffectSettings for DriveSettings {
    fn is_on(&self) -> bool {
        self.on
    }

    fn pushes_the_amp(&self) -> bool {
        self.on
    }
}

/// The drive as the chain plays it: one instance for each side, the one behind the cabinet
/// raising the rate itself
pub struct DriveEffect {
    front: Drive,
    back: BackDrive,
}

#[cfg(test)]
impl DriveEffect {
    /// Whether the pedal behind the cabinet is off and has faded out
    pub(crate) fn back_is_idle(&self) -> bool {
        self.back.is_idle()
    }
}

impl Effect for DriveEffect {
    type Settings = DriveSettings;

    fn new() -> Self {
        DriveEffect { front: Drive::new(), back: BackDrive::new() }
    }

    fn set_sample_rate(&mut self, rates: Rates) {
        self.front.configure(rates.oversampled);
        self.back.configure(rates.host);
    }

    fn set_up(&mut self, _zone: Zone, _rates: Rates) {
        self.front.reset();
        self.back.reset();
        self.front.set_on(false);
        self.back.set_on(false);
        self.front.snap();
        self.back.snap();
    }

    /// The side the pedal is not on is put to rest (the chain then tells it its switch, see
    /// `tell_home`)
    fn set_up_home(&mut self, zone: Zone, _rates: Rates) {
        match zone {
            Zone::Front => self.back.reset(),
            Zone::Back => self.front.reset(),
        }
    }

    fn put_away(&mut self) {
        self.front.reset();
        self.back.reset();
    }

    /// The one in front of the amp is put to rest with the amp's stages (`rest_with_amp`)
    fn rest(&mut self) {
        self.back.reset();
    }

    fn rest_with_amp(&mut self) {
        self.front.reset();
    }

    fn amp_fade_steps(&self) -> u32 {
        self.front.fade_steps()
    }

    /// The switch follows the side the pedal is on; the dials are told wherever it stands
    fn tell_home(&mut self, settings: &DriveSettings, zone: Option<Zone>, steps: u32, snap: bool) {
        let DriveSettings { on, drive, tone, level, voicing } = *settings;
        self.front.set_on(on && zone == Some(Zone::Front));
        self.back.set_on(on && zone == Some(Zone::Back));
        self.front.set(drive, tone, level, voicing, steps);
        self.back.set(drive, tone, level, voicing, steps);
        if snap {
            self.front.snap();
            self.back.snap();
        }
    }

    /// No tail: always idle, as the pedal counts in `AmpChain::is_idle`
    fn is_idle(&self) -> bool {
        true
    }

    fn tell(&mut self, settings: Option<&DriveSettings>, zone: Zone, steps: u32, snap: bool) {
        match settings {
            Some(&DriveSettings { on, drive, tone, level, voicing }) => {
                self.front.set_on(on && zone == Zone::Front);
                self.back.set_on(on && zone == Zone::Back);
                self.front.set(drive, tone, level, voicing, steps);
                self.back.set(drive, tone, level, voicing, steps);
                if snap {
                    self.front.snap();
                    self.back.snap();
                }
            }
            None => {
                self.front.set_on(false);
                self.back.set_on(false);
            }
        }
    }

    fn process_front(&mut self, _settings: &DriveSettings, block: &mut [f32]) {
        self.front.process(block);
    }

    fn process_back(&mut self, _settings: &DriveSettings, left: &mut [f32], right: &mut [f32]) {
        self.back.process_stereo(left, right);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::test_util::{
        at_rms_db, band_level_db, peak, power_chords, rms, sine, thd_db, to_db, PEDAL_DI_DB,
    };

    const SAMPLE_RATE: f32 = 192_000.0;
    const LEN: usize = 96_000;

    pub fn new_drive(sample_rate: f32, drive: f32, tone: f32, level: f32) -> Drive {
        new_voiced_drive(sample_rate, drive, tone, level, DriveVoicing::Soft)
    }

    pub fn new_voiced_drive(
        sample_rate: f32,
        drive: f32,
        tone: f32,
        level: f32,
        voicing: DriveVoicing,
    ) -> Drive {
        let mut pedal = Drive::new();
        pedal.configure(sample_rate);
        pedal.set_on(true);
        pedal.set(drive, tone, level, voicing, 0);
        pedal.snap();
        pedal
    }

    fn run(drive: f32, tone: f32, level: f32, input: &[f32]) -> Vec<f32> {
        let mut output = input.to_vec();
        new_drive(SAMPLE_RATE, drive, tone, level).process(&mut output);
        output
    }

    fn largest_step(samples: &[f32]) -> f32 {
        samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn test_switched_off_it_leaves_the_signal_alone() {
        let input = sine(220.0, 0.3, SAMPLE_RATE, 4800);
        let mut pedal = Drive::new();
        pedal.configure(SAMPLE_RATE);
        pedal.set(1.0, 1.0, 1.0, DriveVoicing::Soft, 128);
        let mut output = input.clone();
        pedal.process(&mut output);
        assert!(pedal.is_idle());
        assert_eq!(input, output);
    }

    #[test]
    fn test_drive_dial_adds_distortion() {
        let input = sine(440.0, 0.178, SAMPLE_RATE, LEN);
        let distortion =
            |drive: f32| thd_db(&run(drive, 0.5, 0.5, &input)[LEN / 2..], SAMPLE_RATE, 440.0);
        let (low, centre, full) = (distortion(0.0), distortion(0.5), distortion(1.0));
        assert!(low < -26.0, "Drive 0 is not nearly clean: {:.1} dB", low);
        assert!(centre > low + 8.0, "Drive 5 at {:.1} dB, drive 0 at {:.1} dB", centre, low);
        assert!(full > centre + 1.0, "Drive 10 at {:.1} dB, drive 5 at {:.1} dB", full, centre);
        assert!(full > -16.0, "Drive 10: {:.1} dB", full);
    }

    #[test]
    fn test_lows_are_cut_against_the_mids_and_stay_clean() {
        // Quiet enough to be linear
        let gain = |drive: f32, freq_hz: f32| {
            let input = sine(freq_hz, 0.001, SAMPLE_RATE, LEN);
            to_db(rms(&run(drive, 0.5, 0.5, &input)[LEN / 2..]) / rms(&input))
        };
        // Up to `HEAVY_FROM`: above it the low end goes into the clipping (#681, see
        // `test_the_heavy_half_lets_the_low_end_in`)
        for drive in [0.0, 0.2, 0.5, HEAVY_FROM] {
            let (lows, mids) = (gain(drive, 80.0), gain(drive, 1000.0));
            assert!(
                lows < mids - 8.0,
                "Drive {}: {:.1} dB at 80 Hz, {:.1} dB at 1 kHz",
                drive * 10.0,
                lows,
                mids
            );
        }

        // A low note is clipped less than one in the middle of the neck
        let low_note = sine(82.0, 0.178, SAMPLE_RATE, LEN);
        let mid_note = sine(660.0, 0.178, SAMPLE_RATE, LEN);
        let low = thd_db(&run(0.3, 1.0, 0.5, &low_note)[LEN / 2..], SAMPLE_RATE, 82.0);
        let mid = thd_db(&run(0.3, 1.0, 0.5, &mid_note)[LEN / 2..], SAMPLE_RATE, 660.0);
        assert!(low < mid - 6.0, "82 Hz at {:.1} dB, 660 Hz at {:.1} dB", low, mid);
    }

    #[test]
    fn test_tone_dial_opens_the_top() {
        let input = power_chords(SAMPLE_RATE, 0.5);
        let top = |tone: f32| {
            let output = run(0.5, tone, 0.5, &input);
            band_level_db(&output, SAMPLE_RATE, Some(3000.0), None) + to_db(rms(&output))
        };
        let (dark, centre, bright) = (top(0.0), top(0.5), top(1.0));
        assert!(
            centre > dark + 2.0 && bright > centre + 2.0,
            "Above 3 kHz: {:.1}, {:.1}, {:.1} dB",
            dark,
            centre,
            bright
        );

        // And leaves the low end alone
        let low = |tone: f32| {
            to_db(rms(&run(0.0, tone, 0.5, &sine(100.0, 0.001, SAMPLE_RATE, LEN))[LEN / 2..]))
        };
        // Tone's low-pass leaves the low end alone; what moves it is the tilt in front of the
        // clipping (#681), which at Drive 0 reaches the low end only through the clipped path
        // (the clean signal is not tilted), and by less than the tilt itself
        let (dark, bright) = (low(0.0), low(1.0));
        assert!(
            dark > bright && dark - bright < 0.5 * TONE_TILT_DB,
            "{dark:.1} dB, {bright:.1} dB"
        );
    }

    #[test]
    fn test_level_dial_spans_forty_decibels_with_unity_near_the_middle() {
        // A guitar recorded hot, at the level the pedal was matched at
        let input = at_rms_db(&power_chords(SAMPLE_RATE, 1.0), PEDAL_DI_DB + 6.0);
        let level =
            |drive: f32, level: f32| to_db(rms(&run(drive, 0.5, level, &input)) / rms(&input));
        assert!((level(0.3, 1.0) - level(0.3, 0.0) - 40.0).abs() < 0.5);
        for drive in [0.0, 0.3, 0.5] {
            let centre = level(drive, 0.5);
            assert!(
                centre.abs() < 2.0,
                "Drive {}: {:.1} dB against bypassed at Level 5",
                drive * 10.0,
                centre
            );
        }
        assert!(level(1.0, 0.5).abs() < 4.0, "Drive 10: {:.1} dB", level(1.0, 0.5));
    }

    #[test]
    fn test_switching_does_not_click_or_reset() {
        let input = sine(220.0, 0.3, SAMPLE_RATE, LEN);
        let mut pedal = new_drive(SAMPLE_RATE, 0.7, 0.5, 0.5);
        let mut output = input.clone();
        for (index, block) in output.chunks_mut(128).enumerate() {
            pedal.set_on(!(250..500).contains(&index));
            pedal.process(block);
        }
        let (off, on) = (250 * 128, 500 * 128);
        let fade = (FADE_MS * 0.001 * SAMPLE_RATE) as usize + 1;
        assert_eq!(output[off + fade..on], input[off + fade..on]);
        assert!(rms(&output[on + fade..]) > 0.05);

        let own_step = largest_step(&output[..off]).max(largest_step(&input));
        assert!(largest_step(&output[off - 1..off + fade + 1]) < own_step * 1.1);
        assert!(largest_step(&output[on - 1..on + fade + 1]) < own_step * 1.1);
    }

    #[test]
    fn test_output_is_bounded_and_finite() {
        for sample_rate in [176_400.0, 192_000.0, 384_000.0, 768_000.0] {
            let input = sine(300.0, 4.0, sample_rate, 19_200);
            for (drive, tone, level) in
                [(0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (1.0, 0.0, 1.0), (0.0, 1.0, 1.0)]
            {
                let mut output = input.clone();
                new_drive(sample_rate, drive, tone, level).process(&mut output);
                assert!(output.iter().all(|s| s.is_finite()));
                // The clean path is not limited: at most the input and the clipped path, times Level
                let ceiling = DRIVE_VOICINGS.iter().map(VoicingTuning::ceiling).fold(0.0, f32::max);
                let limit = (4.0 + ceiling) * db_to_gain(LEVEL_DB[1]);
                assert!(peak(&output) <= limit, "Peak {} at {} Hz", peak(&output), sample_rate);
            }
        }
    }

    const VOICINGS: [DriveVoicing; 3] =
        [DriveVoicing::Soft, DriveVoicing::Hard, DriveVoicing::Asymmetric];

    fn run_voiced(voicing: DriveVoicing, drive: f32, level: f32, input: &[f32]) -> Vec<f32> {
        let mut output = input.to_vec();
        new_voiced_drive(SAMPLE_RATE, drive, 0.5, level, voicing).process(&mut output);
        output
    }

    /// What a project and a preset store of the voicing: ids and order are frozen, a new voicing
    /// goes at the end
    #[test]
    fn test_the_voicing_ids_are_frozen() {
        let ids: Vec<&str> = (0..DriveVoicing::variants().len())
            .map(|index| DriveVoicing::ids().unwrap()[index])
            .collect();
        assert_eq!(ids, ["soft", "hard", "asymmetric"]);
        assert_eq!(DriveVoicing::variants(), ["Soft", "Hard", "Asymmetric"]);
        assert_eq!(DRIVE_VOICINGS.len(), ids.len());
        assert_eq!(DriveVoicing::from_index(0), DriveVoicing::Soft);
    }

    /// Soft is the pedal as it was: its clipper's limits, its trim and the trim against itself
    /// (exactly 1.0, so nothing is multiplied into the signal that was not before)
    #[test]
    fn test_soft_is_the_pedal_that_was() {
        let soft = DriveVoicing::Soft.tuning();
        assert!(matches!(soft.shape, Shape::Bend { up, down } if up == 0.5 && down == 0.56));
        assert_eq!(soft.trim_db, [-7.0, -11.5, -12.5]);
        for step in 0..=10 {
            let mut pedal = new_drive(SAMPLE_RATE, step as f32 / 10.0, 0.5, 0.5);
            assert_eq!(pedal.voicing_gain.value(), 1.0);
            assert_eq!(pedal.voicing_gain.target(), 1.0);
            assert_eq!(pedal.voicing_gain.next(), 1.0);
        }
        assert_eq!(DriveVoicing::default(), DriveVoicing::Soft);
    }

    /// A hash of what the pedal puts out for a short riff, in blocks of 64: the same hashes as on
    /// `main` before #681 (`GOLDEN`)
    fn fingerprint(voicing: DriveVoicing, drive: f32) -> u64 {
        let mut output = at_rms_db(&power_chords(SAMPLE_RATE, 0.5), PEDAL_DI_DB);
        let mut pedal = new_voiced_drive(SAMPLE_RATE, drive, 0.5, 0.5, voicing);
        for block in output.chunks_mut(64) {
            pedal.process(block);
        }
        output.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, sample| {
            (hash ^ u64::from(sample.to_bits())).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// The pedal at Drive 0 to 6 with Tone 5 is the pedal that was, to the bit (#681): what it puts
    /// out for a riff hashes as it did on `main` before the heavy half and the tilt, in every
    /// voicing. (Tone 5 is the normalized 0.5, exactly)
    #[test]
    fn test_under_drive_6_with_tone_5_the_pedal_is_as_it_was() {
        const DRIVES: [f32; 5] = [0.0, 0.25, 0.5, 0.55, HEAVY_FROM];
        const GOLDEN: [[u64; 5]; 3] = [
            [
                0xcd39b92b8d7536ef,
                0x776337a12a569c5b,
                0x4564ff77fcd20f63,
                0xae021923fa5ddef4,
                0x7eb5d24039f2dd39,
            ],
            [
                0x9b5fe51e0c4da446,
                0x9750e0db14492486,
                0x5bf797f1e41bd114,
                0x63f80f92dc7e282a,
                0x6b2ca5f900dc2fbe,
            ],
            [
                0x7acdb476250527d1,
                0xfed987688cea8e6e,
                0x13a2c73069ae6553,
                0xc27c1f1f2907b2e5,
                0x11f0c59413cf87ce,
            ],
        ];
        for (voicing, golden) in VOICINGS.into_iter().zip(GOLDEN) {
            for (drive, hash) in DRIVES.into_iter().zip(golden) {
                assert!(!new_voiced_drive(SAMPLE_RATE, drive, 0.5, 0.5, voicing).heavy_active());
                assert_eq!(fingerprint(voicing, drive), hash, "{voicing:?} at Drive {drive}");
            }
        }
        // Past it, or with Tone away from 5, the pedal is the new one
        assert!(new_voiced_drive(SAMPLE_RATE, 0.7, 0.5, 0.5, DriveVoicing::Soft).heavy_active());
        assert!(new_voiced_drive(SAMPLE_RATE, 0.2, 0.4, 0.5, DriveVoicing::Soft).heavy_active());
    }

    /// The tilt of Tone is flat at 5, lifts the lows and lowers the top below it, and does the
    /// opposite above it, by `TONE_TILT_DB` between the ends
    #[test]
    fn test_tone_tilts_what_goes_into_the_clipping_about_a_pivot() {
        assert_eq!(tilt_gains(0.0), (1.0, 1.0));
        let db = |gain: f32| to_db(gain);
        let (low, high) = tilt_gains(-1.0);
        assert!(
            (db(low) - 0.5 * TONE_TILT_DB).abs() < 0.01
                && (db(high) + 0.5 * TONE_TILT_DB).abs() < 0.01
        );
        let (low, high) = tilt_gains(1.0);
        assert!(
            (db(low) + 0.5 * TONE_TILT_DB).abs() < 0.01
                && (db(high) - 0.5 * TONE_TILT_DB).abs() < 0.01
        );
        // A preset at Tone 6.5 moves by about a third of it, at most 1.8 dB
        let (low, high) = tilt_gains(0.3);
        assert!(db(high).abs() < 2.0 && db(low).abs() < 2.0, "{:.2} {:.2}", db(low), db(high));
    }

    /// Over `HEAVY_FROM` the low end goes into the clipping instead of staying out of it (#681):
    /// the pedal's small-signal gain at 80 Hz is no longer 8 dB or more under that at 1 kHz at
    /// Drive 10, and glides there across the heavy half
    #[test]
    fn test_the_heavy_half_lets_the_low_end_in() {
        let gain = |drive: f32, freq_hz: f32| {
            let input = sine(freq_hz, 0.001, SAMPLE_RATE, LEN);
            to_db(rms(&run(drive, 0.5, 0.5, &input)[LEN / 2..]) / rms(&input))
        };
        let gap = |drive: f32| gain(drive, 80.0) - gain(drive, 1000.0);
        assert!(gap(HEAVY_FROM) < -8.0, "Drive 6: {:.1} dB", gap(HEAVY_FROM));
        assert!(gap(1.0) > -3.0, "Drive 10: {:.1} dB", gap(1.0));
        let mut last = gap(HEAVY_FROM);
        for drive in [0.7, 0.8, 0.9, 1.0] {
            assert!(
                gap(drive) >= last - 0.5,
                "Drive {} falls: {:.1} after {last:.1}",
                drive * 10.0,
                gap(drive)
            );
            last = gap(drive);
        }
    }

    /// Flat out the pedal is a compressed, thick distortion on its own: the riff has a crest of
    /// at most 6 dB (a crest of a few dB is a wave nearly clipped throughout), and a held note is
    /// distorted at least as much as at Drive 6, to the end of the dial
    #[test]
    fn test_flat_out_the_pedal_is_a_heavy_distortion() {
        let riff = at_rms_db(&power_chords(SAMPLE_RATE, 3.0), PEDAL_DI_DB);
        let note = sine(220.0, 0.0447, SAMPLE_RATE, LEN);
        for voicing in VOICINGS {
            let output = run_voiced(voicing, 1.0, 0.5, &riff);
            let crest = to_db(peak(&output[9600..]) / rms(&output[9600..]));
            assert!(crest <= 6.0, "{voicing:?}: crest {crest:.1} dB");
            let thd = |drive: f32| {
                thd_db(&run_voiced(voicing, drive, 0.5, &note)[LEN / 2..], SAMPLE_RATE, 220.0)
            };
            // Asymmetric's note is already full of even harmonics at Drive 6: its crest is
            // what it shows
            let floor = if voicing == DriveVoicing::Asymmetric { -0.5 } else { 3.0 };
            assert!(
                thd(1.0) >= thd(HEAVY_FROM) + floor,
                "{voicing:?}: {:.1} dB against {:.1} dB",
                thd(1.0),
                thd(HEAVY_FROM)
            );
        }
    }

    /// Asymmetric makes the second harmonic that Soft's small difference only hints at, and
    /// Hard's third and fifth are stronger than Soft's at Drive 5
    #[test]
    fn test_the_voicings_have_characters_of_their_own() {
        let input = sine(440.0, 0.178, SAMPLE_RATE, LEN);
        let harmonics = |voicing: DriveVoicing, drive: f32| {
            let output = run_voiced(voicing, drive, 0.5, &input);
            let (levels, _) = crate::test_util::fit_partials(
                &output[LEN / 2..],
                SAMPLE_RATE,
                &[440.0, 880.0, 1320.0, 2200.0],
            );
            levels.iter().map(|level| level / levels[0]).collect::<Vec<f64>>()
        };
        for drive in [0.3, 0.5, 1.0] {
            let (soft, asym) =
                (harmonics(DriveVoicing::Soft, drive), harmonics(DriveVoicing::Asymmetric, drive));
            assert!(
                asym[1] > 3.0 * soft[1],
                "Drive {}: second harmonic {:.4} against Soft's {:.4}",
                drive * 10.0,
                asym[1],
                soft[1]
            );
        }
        let (soft, hard) = (harmonics(DriveVoicing::Soft, 0.5), harmonics(DriveVoicing::Hard, 0.5));
        assert!(hard[2] > soft[2] && hard[3] > soft[3], "Hard {hard:?} against Soft {soft:?}");
    }

    /// A voicing is as loud as Soft at Level 5 for a guitar at `PEDAL_DI_DB`: within 0.3 LU (`drive_report` prints them)
    #[test]
    fn test_every_voicing_is_as_loud_as_soft() {
        use crate::test_util::loudness_lufs;
        let input = at_rms_db(&power_chords(SAMPLE_RATE, 3.0), PEDAL_DI_DB);
        let lufs = |output: &[f32]| loudness_lufs(&[output], SAMPLE_RATE);
        for drive in [0.0, 0.25, 0.5, 0.7, 0.75, 0.8, 0.9, 1.0] {
            let soft = lufs(&run_voiced(DriveVoicing::Soft, drive, 0.5, &input));
            for voicing in [DriveVoicing::Hard, DriveVoicing::Asymmetric] {
                let heard = lufs(&run_voiced(voicing, drive, 0.5, &input));
                assert!(
                    (heard - soft).abs() < 0.3,
                    "{voicing:?} at Drive {}: {heard:.2} LUFS against Soft's {soft:.2}",
                    drive * 10.0
                );
            }
        }
    }

    /// Level 5 at Drive 10 is about as loud as at Drive 6, in every voicing (#681)
    #[test]
    fn test_the_heavy_half_holds_the_level() {
        use crate::test_util::loudness_lufs;
        let input = at_rms_db(&power_chords(SAMPLE_RATE, 3.0), PEDAL_DI_DB);
        let lufs = |voicing: DriveVoicing, drive: f32| {
            loudness_lufs(&[&run_voiced(voicing, drive, 0.5, &input)], SAMPLE_RATE)
        };
        for voicing in VOICINGS {
            for drive in [0.7, 0.8, 0.9, 1.0] {
                let change = lufs(voicing, drive) - lufs(voicing, HEAVY_FROM);
                assert!(
                    change.abs() < 1.0,
                    "{voicing:?} at Drive {}: {change:.2} LU from Drive 6",
                    drive * 10.0
                );
            }
        }
    }

    /// Nothing that is not a harmonic of the note is less than 72 dB under it (the pedal's own
    /// limit, Soft flat out at 4 kHz is at 74) in any voicing
    #[test]
    fn test_no_voicing_aliases() {
        // The pedal runs at the oversampled rate, 4 times the host's up to 48 kHz and 2 times
        // from 88.2 kHz: 176.4 and 192 kHz serve hosts at 44.1, 48 and 96 kHz, 384 kHz one at
        // 192 kHz
        for sample_rate in [176_400.0, 192_000.0, 384_000.0] {
            for voicing in VOICINGS {
                for drive in [0.5, 1.0] {
                    for freq_hz in [1245.0, 4186.0] {
                        let len = (0.5 * sample_rate) as usize;
                        let mut output = sine(freq_hz, 0.178, sample_rate, len);
                        new_voiced_drive(sample_rate, drive, 0.5, 0.5, voicing)
                            .process(&mut output);
                        let (_, aliasing) = crate::test_util::fit_partials(
                            &output[len / 3..],
                            sample_rate,
                            &crate::test_util::harmonics_of(freq_hz, sample_rate),
                        );
                        assert!(
                            aliasing < -72.0,
                            "{voicing:?} Drive {} at {sample_rate} Hz, {freq_hz} Hz: {aliasing:.1} dB",
                            drive * 10.0
                        );
                    }
                }
            }
        }
    }

    /// The pedal behind the cabinet at the host's own rates: the clipping is raised in rate
    /// there, and no voicing aliases more than the limit of the pedal (under -72 dB, as in front)
    #[test]
    fn test_no_voicing_aliases_behind_the_cabinet_at_the_hosts_rates() {
        for host_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
            for voicing in VOICINGS {
                for freq_hz in [1245.0, 4186.0] {
                    let len = (0.5 * host_rate) as usize;
                    let mut left = sine(freq_hz, 0.178, host_rate, len);
                    let mut right = left.clone();
                    let mut pedal = BackDrive::new();
                    pedal.configure(host_rate);
                    pedal.set_on(true);
                    pedal.set(1.0, 0.5, 0.5, voicing, 0);
                    pedal.snap();
                    pedal.process_stereo(&mut left, &mut right);
                    let (_, aliasing) = crate::test_util::fit_partials(
                        &left[len / 3..],
                        host_rate,
                        &crate::test_util::harmonics_of(freq_hz, host_rate),
                    );
                    assert!(
                        aliasing < -72.0,
                        "{voicing:?} at {host_rate} Hz, {freq_hz} Hz: {aliasing:.1} dB"
                    );
                }
            }
        }
    }

    /// What a voicing's bias makes of its clipper in silence is taken off again: nothing is
    /// added to the sound (#590)
    #[test]
    fn test_a_bias_adds_no_offset_in_silence() {
        for voicing in VOICINGS {
            for drive in [0.0, 0.5, 1.0] {
                let mut output = vec![0.0; 9_600];
                new_voiced_drive(SAMPLE_RATE, drive, 0.5, 0.5, voicing).process(&mut output);
                let most = output[2_400..].iter().fold(0.0f32, |most, s| most.max(s.abs()));
                assert!(most < 1e-4, "{voicing:?} Drive {}: {most} in silence", drive * 10.0);
            }
        }
    }

    #[test]
    fn test_every_voicing_is_bounded_and_finite() {
        for voicing in VOICINGS {
            let input = sine(300.0, 4.0, SAMPLE_RATE, 19_200);
            for (drive, level) in [(0.0, 0.0), (1.0, 1.0), (1.0, 0.0), (0.0, 1.0)] {
                let output = run_voiced(voicing, drive, level, &input);
                assert!(output.iter().all(|s| s.is_finite()), "{voicing:?}");
                assert!(peak(&output) < 4.0 * db_to_gain(LEVEL_DB[1]) + 1.0, "{voicing:?}");
            }
        }
    }

    /// Switching voicing while playing makes no click: the largest step between two samples
    /// across the change is not more than the signal's own, and the sound is the new
    /// voicing's once it has faded
    #[test]
    fn test_switching_voicing_while_playing_does_not_click() {
        let input = sine(220.0, 0.3, SAMPLE_RATE, LEN);
        for from in VOICINGS {
            for to in VOICINGS.into_iter().filter(|&to| to != from) {
                let mut pedal = new_voiced_drive(SAMPLE_RATE, 0.7, 0.5, 0.5, from);
                let mut output = input.clone();
                let switch = LEN / 2;
                for (index, block) in output.chunks_mut(128).enumerate() {
                    if index * 128 >= switch {
                        pedal.set(0.7, 0.5, 0.5, to, 64);
                    }
                    pedal.process(block);
                }
                let steady =
                    |voicing| largest_step(&run_voiced(voicing, 0.7, 0.5, &input)[LEN / 4..]);
                let own = steady(from).max(steady(to));
                let across = largest_step(&output[switch - 1..switch + 4 * 1920]);
                assert!(across < own * 1.2, "{from:?} to {to:?}: step {across} against {own}");
                // Settled: the same as the new voicing played from the start, once the
                // filters of both have forgotten what came before
                let fade = (FADE_MS * 0.001 * SAMPLE_RATE) as usize + 1;
                let settled = run_voiced(to, 0.7, 0.5, &input);
                let from_at = switch + 4 * fade;
                let error = output[from_at..]
                    .iter()
                    .zip(&settled[from_at..])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f32::max);
                assert!(error < 1e-3, "{from:?} to {to:?}: settled {error} away");
            }
        }
    }

    #[test]
    fn test_a_block_is_what_its_samples_give_one_by_one_in_every_voicing_and_across_a_change() {
        let mut input = power_chords(SAMPLE_RATE, 0.25);
        input.extend([0.0; 4801]);
        for from in VOICINGS {
            for to in VOICINGS {
                let run_in = |piece: usize| {
                    let mut pedal = new_voiced_drive(SAMPLE_RATE, 0.8, 0.6, 0.7, from);
                    let mut output = input.clone();
                    let mut played = 0;
                    for block in output.chunks_mut(piece) {
                        if played >= 12_000 {
                            pedal.set(0.8, 0.6, 0.7, to, 0);
                        }
                        played += block.len();
                        pedal.process(block);
                    }
                    output
                };
                let one_by_one = run_in(1);
                assert!(one_by_one.iter().all(|sample| sample.is_finite()));
                // The change begins at the first block that starts past 12000 samples: the
                // pieces end on it only where they divide it
                assert!(run_in(128) == one_by_one || 12_000 % 128 != 0, "{from:?} {to:?}");
                assert!(run_in(100) == one_by_one, "{from:?} {to:?}");
            }
        }
    }

    /// The tuning by ear and by number: loudness against Soft and against the pedal off,
    /// the harmonics, and the aliasing floor of each voicing, at Drive 0, 5 and 10 and Level 5
    #[test]
    #[ignore = "a report: cargo test -p amp --release drive_report -- --ignored --nocapture"]
    fn drive_report() {
        use crate::test_util::{fit_partials, harmonics_of, loudness_lufs};
        let input = at_rms_db(&power_chords(SAMPLE_RATE, 6.0), PEDAL_DI_DB);
        let lufs = |output: &[f32]| loudness_lufs(&[output], SAMPLE_RATE);
        println!("pedal off {:.2} LUFS", lufs(&input));
        println!("voicing      drive  LUFS   vs Soft  2nd dB  3rd dB  5th dB  alias dB");
        let note = sine(440.0, 0.178, SAMPLE_RATE, LEN);
        for drive in [0.0, 0.25, 0.5, 0.6, 0.7, 0.75, 0.8, 0.9, 1.0] {
            let soft = lufs(&run_voiced(DriveVoicing::Soft, drive, 0.5, &input));
            for voicing in VOICINGS {
                let heard = lufs(&run_voiced(voicing, drive, 0.5, &input));
                let output = run_voiced(voicing, drive, 0.5, &note);
                let (levels, aliasing) = fit_partials(
                    &output[LEN / 2..],
                    SAMPLE_RATE,
                    &harmonics_of(440.0, SAMPLE_RATE),
                );
                let db = |index: usize| 20.0 * (levels[index] / levels[0]).log10();
                println!(
                    "{:<12} {:>5.1} {:>6.2} {:>+8.2} {:>7.1} {:>7.1} {:>7.1} {:>9.1}",
                    format!("{voicing:?}"),
                    drive * 10.0,
                    heard,
                    heard - soft,
                    db(1),
                    db(2),
                    db(4),
                    aliasing
                );
            }
        }
        crate::chain::tests::print_drive_voicings_through_the_amp();
    }

    #[test]
    fn test_a_block_is_what_its_samples_give_one_by_one() {
        let mut input = power_chords(SAMPLE_RATE, 0.25);
        input.extend([0.0; 4801]);
        let run_in = |piece: usize, drive: f32| {
            let mut pedal = new_drive(SAMPLE_RATE, drive, 0.6, 0.7);
            let mut output = input.clone();
            output.chunks_mut(piece).for_each(|piece| pedal.process(piece));
            output
        };
        for drive in [0.8, 0.9] {
            let one_by_one = run_in(1, drive);
            assert!(one_by_one.iter().all(|sample| sample.is_finite()));
            assert!(run_in(128, drive) == one_by_one);
            assert!(run_in(37, drive) == one_by_one);
        }
    }
}
