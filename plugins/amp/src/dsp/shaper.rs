use super::pair::Pair;

// Below this input step the antialiased shapers fall back to the plain curve, because the
// difference quotient would divide rounding noise by almost nothing
const MIN_STEP: f64 = 1e-6;

// The same for the second-order shaper, which divides by the step twice
const MIN_STEP_2: f64 = 1e-5;

// Where the power clipper reaches its ceiling of 1.0
const POWER_CLIP_CORNER: f64 = 1.5;

// Level where the output clip starts to round off peaks
pub const OUTPUT_CLIP_KNEE: f32 = 0.75;

/// `asym_clip` of two inputs at once: see `AsymClipper::process_pair`
#[inline(always)]
pub fn asym_clip_pair(inputs: [f32; 2], positive: f32, negative: f32) -> [f32; 2] {
    let limits = |x: f32| if x >= 0.0 { positive } else { negative } as f64;
    let inputs_wide = Pair::new(inputs[0] as f64, inputs[1] as f64);
    let ratios = inputs_wide / Pair::new(limits(inputs[0]), limits(inputs[1]));
    let outputs = inputs_wide / (Pair::both(1.0) + ratios * ratios).sqrt();
    [outputs.first() as f32, outputs.second() as f32]
}

/// Gain stage curve: unit slope through zero, then bends towards `positive` above and
/// `-negative` below. Smooth everywhere, also where the two halves meet
#[inline]
pub fn asym_clip(x: f32, positive: f32, negative: f32) -> f32 {
    asym_curve(x as f64, positive as f64, negative as f64) as f32
}

#[inline]
fn asym_curve(x: f64, positive: f64, negative: f64) -> f64 {
    let ratio = x / if x >= 0.0 { positive } else { negative };
    x / (1.0 + ratio * ratio).sqrt()
}

/// Integral of `asym_curve` from zero, and the integral of that
#[cfg(test)]
#[inline]
fn asym_integral(x: f64, positive: f64, negative: f64) -> f64 {
    AsymLimits::new(positive, negative).integral(x)
}

/// Natural logarithm of a positive, normal, finite number, within 1e-9 of `f64::ln`: the exponent is
/// read from the bits, and the rest is the series of the inverse hyperbolic tangent of
/// `(m - 1) / (m + 1)`, which is small once `m` is within a factor of root two of one.
/// It stands where the clippers took `ln` of something at least one, so it is cheaper than
/// the library's, which also has to cope with zero, negatives and the like
#[inline(always)]
fn fast_ln(x: f64) -> f64 {
    const BIAS: i64 = 1023;
    const MANTISSA: u64 = (1 << 52) - 1;
    let bits = x.to_bits();
    let mut exponent = ((bits >> 52) as i64) - BIAS;
    let mut mantissa = f64::from_bits((bits & MANTISSA) | ((BIAS as u64) << 52));
    if mantissa > std::f64::consts::SQRT_2 {
        mantissa *= 0.5;
        exponent += 1;
    }
    let s = (mantissa - 1.0) / (mantissa + 1.0);
    let s2 = s * s;
    let series = 1.0
        + s2 * (1.0 / 3.0
            + s2 * (1.0 / 5.0 + s2 * (1.0 / 7.0 + s2 * (1.0 / 9.0 + s2 * (1.0 / 11.0)))));
    exponent as f64 * std::f64::consts::LN_2 + 2.0 * s * series
}

#[cfg(test)]
#[inline]
fn asym_second_integral(x: f64, positive: f64, negative: f64) -> f64 {
    AsymLimits::new(positive, negative).second_integral(x)
}

/// The two limits of `asym_curve` with what the integral needs of them worked out once: a
/// division per sample saved in every gain stage
#[derive(Clone, Copy)]
struct AsymLimits {
    positive: f64,
    negative: f64,
    // 1 / limit and limit squared, for the positive and the negative side
    inverse: [f64; 2],
    square: [f64; 2],
}

impl AsymLimits {
    fn new(positive: f64, negative: f64) -> Self {
        Self {
            positive,
            negative,
            inverse: [1.0 / positive, 1.0 / negative],
            square: [positive * positive, negative * negative],
        }
    }

    #[inline]
    fn curve(&self, x: f64) -> f64 {
        asym_curve(x, self.positive, self.negative)
    }

    /// Integral of `asym_curve` from zero
    #[inline]
    fn integral(&self, x: f64) -> f64 {
        let side = (x < 0.0) as usize;
        let ratio = x * self.inverse[side];
        self.square[side] * ((1.0 + ratio * ratio).sqrt() - 1.0)
    }

    /// Integral of `integral` from zero
    #[inline]
    fn second_integral(&self, x: f64) -> f64 {
        let side = (x < 0.0) as usize;
        let limit = if side == 0 { self.positive } else { self.negative };
        let ratio = x * self.inverse[side];
        let root = (1.0 + ratio * ratio).sqrt();
        // The inverse hyperbolic sine of `ratio`, with the root that is already there
        let arsinh = fast_ln(ratio.abs() + root).copysign(ratio);
        self.square[side] * (0.5 * (x * root + limit * arsinh) - x)
    }

    /// The limit on the side of each of two inputs, one over it, and its square
    #[inline(always)]
    fn sides(&self, inputs: Pair) -> (Pair, Pair, Pair) {
        let (first, second) = ((inputs.first() < 0.0) as usize, (inputs.second() < 0.0) as usize);
        let limits = [self.positive, self.negative];
        (
            Pair::new(limits[first], limits[second]),
            Pair::new(self.inverse[first], self.inverse[second]),
            Pair::new(self.square[first], self.square[second]),
        )
    }

    /// `integral` of two inputs at once
    #[inline(always)]
    fn integral_pair(&self, inputs: Pair) -> Pair {
        let (_, inverses, squares) = self.sides(inputs);
        let ratios = inputs * inverses;
        squares * ((Pair::both(1.0) + ratios * ratios).sqrt() - Pair::both(1.0))
    }

    /// `second_integral` of two inputs at once
    #[inline(always)]
    fn second_integral_pair(&self, inputs: Pair) -> Pair {
        let (limits, inverses, squares) = self.sides(inputs);
        let ratios = inputs * inverses;
        let roots = (Pair::both(1.0) + ratios * ratios).sqrt();
        let logarithms = ratios.abs() + roots;
        let arsinhs = Pair::new(
            fast_ln(logarithms.first()).copysign(ratios.first()),
            fast_ln(logarithms.second()).copysign(ratios.second()),
        );
        squares * (Pair::both(0.5) * (inputs * roots + limits * arsinhs) - inputs)
    }
}

/// Power stage curve: symmetric, nearly straight at low levels, then a firm ceiling at 1.0
#[cfg(test)]
#[inline]
pub fn power_clip(x: f32) -> f32 {
    power_curve(x as f64) as f32
}

#[inline]
fn power_curve(x: f64) -> f64 {
    if x.abs() < POWER_CLIP_CORNER {
        x - x * x * x * (4.0 / 27.0)
    } else {
        x.signum()
    }
}

/// Integral of `power_curve` from zero
#[inline]
fn power_integral(x: f64) -> f64 {
    if x.abs() < POWER_CLIP_CORNER {
        let square = x * x;
        square * 0.5 - square * square / 27.0
    } else {
        x.abs() - 0.5625
    }
}

/// Power stage curve of an amp that stays clean: straight up to `knee`, then bending over
/// to the same ceiling of 1.0, which it reaches at `2.0 - knee`. A note that stays under
/// the knee is not touched at all; only what goes over it, the attack of a string picked
/// hard, is rounded off
#[inline]
fn kneed_curve(x: f64, knee: f64) -> f64 {
    let level = x.abs();
    let corner = 2.0 - knee;
    if level <= knee {
        x
    } else if level < corner {
        let over = level - knee;
        (level - over * over / (2.0 * (corner - knee))).copysign(x)
    } else {
        x.signum()
    }
}

/// Integral of `kneed_curve` from zero
#[inline]
fn kneed_integral(x: f64, knee: f64) -> f64 {
    let level = x.abs();
    let corner = 2.0 - knee;
    let bend = corner - knee;
    if level <= knee {
        0.5 * level * level
    } else if level < corner {
        let over = level - knee;
        0.5 * level * level - over * over * over / (6.0 * bend)
    } else {
        0.5 * corner * corner - bend * bend / 6.0 + (level - corner)
    }
}

/// Limiter for the output: leaves everything below the knee untouched, then bends smoothly
/// towards 1.0
#[inline]
pub fn output_clip(x: f32) -> f32 {
    let level = x.abs();
    if level <= OUTPUT_CLIP_KNEE {
        x
    } else {
        let range = 1.0 - OUTPUT_CLIP_KNEE;
        (OUTPUT_CLIP_KNEE + range * ((level - OUTPUT_CLIP_KNEE) / range).tanh()).copysign(x)
    }
}

/// Runs a curve antialiased: the output is the curve's average over the path from the
/// previous input to this one (its integral, differenced). The harmonics that would fold
/// back come out much weaker than by evaluating the curve at single points, for half a
/// sample of delay. Double precision, because the difference of two integrals loses digits
#[derive(Clone, Copy)]
struct Averager {
    last_input: f64,
    last_integral: f64,
}

impl Averager {
    fn new() -> Self {
        Self { last_input: 0.0, last_integral: 0.0 }
    }

    #[inline]
    fn process(&mut self, input: f64, integral: f64, curve: impl Fn(f64) -> f64) -> f64 {
        let step = input - self.last_input;
        let output = if step.abs() > MIN_STEP {
            (integral - self.last_integral) / step
        } else {
            curve(0.5 * (input + self.last_input))
        };
        self.last_input = input;
        self.last_integral = integral;
        output
    }
}

/// `asym_clip`, antialiased, to the first order like the `Averager` or to the second.
///
/// Second order: the output is the curve weighted over the path through the last three
/// inputs (a triangle instead of a box), worked out from the curve's second integral,
/// differenced twice. What folds back is weaker again by about as much as the first order
/// gained, for one sample of delay instead of half, and about four times the work
#[derive(Clone, Copy)]
pub struct AsymClipper {
    limits: AsymLimits,
    second_order: bool,
    // The input one and two samples ago
    last_input: f64,
    earlier_input: f64,
    // The integral at the last input: the first one, or the second in second order
    last_integral: f64,
    // Second order: the last difference quotient of the second integral
    last_quotient: f64,
}

impl AsymClipper {
    pub fn new() -> Self {
        Self {
            limits: AsymLimits::new(1.0, 1.0),
            second_order: false,
            last_input: 0.0,
            earlier_input: 0.0,
            last_integral: 0.0,
            last_quotient: 0.0,
        }
    }

    /// Call `reset` after either of these
    pub fn set_limits(&mut self, positive: f32, negative: f32) {
        self.limits = AsymLimits::new(positive as f64, negative as f64);
    }

    pub fn set_second_order(&mut self, second_order: bool) {
        self.second_order = second_order;
    }

    /// As if the input had stood where `other` saw it last: for taking over from it
    /// while it runs
    pub fn follow(&mut self, other: &FineClipper) {
        self.reset(other.clipper.last_input as f32);
    }

    /// `rest` is the input the clipper sits at in silence (the stage's operating point)
    pub fn reset(&mut self, rest: f32) {
        let rest = rest as f64;
        self.last_input = rest;
        self.earlier_input = rest;
        if self.second_order {
            self.last_integral = self.limits.second_integral(rest);
            self.last_quotient = self.limits.integral(rest);
        } else {
            self.last_integral = self.limits.integral(rest);
        }
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        self.step(input as f64) as f32
    }

    #[inline]
    fn step(&mut self, input: f64) -> f64 {
        let output =
            if self.second_order { self.second_order(input) } else { self.first_order(input) };
        self.last_input = input;
        output
    }

    /// Two samples at once: what two calls of `process` give, to the bit, in less time.
    /// Much of what the clipper costs is square roots and divisions. Those of a sample do
    /// not wait for the sample before, and the processor does two of either in the time
    /// of one when they are handed to it as a pair. Where the input hardly moves, as in
    /// silence, the two are done one by one: there the clipper works another way
    #[inline(always)]
    pub fn process_pair(&mut self, inputs: Pair) -> Pair {
        // The input one and two samples earlier
        let before = Pair::new(self.earlier_input, self.last_input);
        let last_inputs = inputs.after(before);
        let steps = inputs - last_inputs;
        let spans = inputs - before;
        let min_step = if self.second_order { MIN_STEP_2 } else { MIN_STEP };
        let moving = |step: f64| step.abs() > min_step;
        let all_moving = moving(steps.first())
            && moving(steps.second())
            && (!self.second_order || (moving(spans.first()) && moving(spans.second())));
        if !all_moving {
            return Pair::new(self.step(inputs.first()), self.step(inputs.second()));
        }

        let outputs = if self.second_order {
            let seconds = self.limits.second_integral_pair(inputs);
            let quotients = (seconds - seconds.after(Pair::both(self.last_integral))) / steps;
            let last_quotients = quotients.after(Pair::both(self.last_quotient));
            self.last_integral = seconds.second();
            self.last_quotient = quotients.second();
            self.earlier_input = inputs.first();
            Pair::both(2.0) * (quotients - last_quotients) / spans
        } else {
            let integrals = self.limits.integral_pair(inputs);
            let last_integrals = integrals.after(Pair::both(self.last_integral));
            self.last_integral = integrals.second();
            (integrals - last_integrals) / steps
        };
        self.last_input = inputs.second();
        outputs
    }

    #[inline]
    fn first_order(&mut self, input: f64) -> f64 {
        let integral = self.limits.integral(input);
        let step = input - self.last_input;
        let output = if step.abs() > MIN_STEP {
            (integral - self.last_integral) / step
        } else {
            self.limits.curve(0.5 * (input + self.last_input))
        };
        self.last_integral = integral;
        output
    }

    #[inline]
    fn second_order(&mut self, input: f64) -> f64 {
        let limits = &self.limits;
        let second = limits.second_integral(input);

        let step = input - self.last_input;
        let quotient = if step.abs() > MIN_STEP_2 {
            (second - self.last_integral) / step
        } else {
            limits.integral(0.5 * (input + self.last_input))
        };

        let span = input - self.earlier_input;
        let output = if span.abs() > MIN_STEP_2 {
            2.0 * (quotient - self.last_quotient) / span
        } else {
            // The input turned around, or stands still: the same weighting, written for
            // the point halfway between this input and the one before last
            let middle = 0.5 * (input + self.earlier_input);
            let offset = middle - self.last_input;
            if offset.abs() > MIN_STEP_2 {
                2.0 / offset
                    * (limits.integral(middle)
                        + (self.last_integral - limits.second_integral(middle)) / offset)
            } else {
                limits.curve(0.5 * (middle + self.last_input))
            }
        };

        self.earlier_input = self.last_input;
        self.last_integral = second;
        self.last_quotient = quotient;
        output
    }
}

/// `asym_clip`, antialiased to the second order at twice the rate it is called at: for a
/// stage that is handed square waves, where the second order alone leaves aliasing at
/// about -70 dB whatever is done to the stages around it.
///
/// Each call takes two steps, to halfway between the last input and this one and then to
/// this one, which is the straight line the antialiasing takes the input to follow anyway.
/// The two results and the two before them are weighted 1, 3, 3, 1 and summed. Together
/// that averages the curve over a bell two and a half samples wide in place of the second
/// order's triangle of two, which is what lets through 15 dB less of what would fold
/// back. A quarter of a sample later than the second order, and twice the work
#[derive(Clone, Copy)]
pub struct FineClipper {
    clipper: AsymClipper,
    // The results of the last two half steps, the older one first
    history: [f64; 2],
}

impl FineClipper {
    pub fn new() -> Self {
        let mut clipper = AsymClipper::new();
        clipper.set_second_order(true);
        clipper.reset(0.0);
        Self { clipper, history: [0.0; 2] }
    }

    /// Call `reset` after this
    pub fn set_limits(&mut self, positive: f32, negative: f32) {
        self.clipper.set_limits(positive, negative);
    }

    /// `rest` is the input the clipper sits at in silence (the stage's operating point)
    pub fn reset(&mut self, rest: f32) {
        self.clipper.reset(rest);
        self.history = [self.clipper.limits.curve(rest as f64); 2];
    }

    /// As if the input had stood where `other` saw it last: for taking over from it
    /// while it runs
    pub fn follow(&mut self, other: &AsymClipper) {
        self.reset(other.last_input as f32);
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let input = input as f64;
        // The two steps as a pair: see `AsymClipper::process_pair`
        let steps =
            self.clipper.process_pair(Pair::new(0.5 * (self.clipper.last_input + input), input));
        let (halfway, there) = (steps.first(), steps.second());
        let output = 0.125 * (there + 3.0 * (halfway + self.history[1]) + self.history[0]);
        self.history = [halfway, there];
        output as f32
    }
}

/// The curve of the drive pedal's Hard voicing (#481): odd, straight through zero with unit
/// slope up to `knee`, then a smooth bend (the first derivative is continuous at the knee)
/// to a firm `ceiling` it never reaches: `knee + width * u / sqrt(1 + u * u)` with `u` the
/// distance past the knee in widths, `width = ceiling - knee`. A sharper knee and a firmer
/// ceiling than `asym_curve`, which bends from the first sample
#[inline]
pub fn hard_clip(x: f32, knee: f32, ceiling: f32) -> f32 {
    HardLimits::new(knee as f64, ceiling as f64).curve(x as f64) as f32
}

/// The knee and the width of `hard_clip`, with its integrals in closed form
#[derive(Clone, Copy)]
struct HardLimits {
    knee: f64,
    width: f64,
}

impl HardLimits {
    fn new(knee: f64, ceiling: f64) -> Self {
        Self { knee, width: ceiling - knee }
    }

    // The part of the magnitude `a` that is below the knee, the distance past it, that
    // distance in widths and the root of one plus its square
    #[inline(always)]
    fn parts(&self, a: f64) -> (f64, f64, f64, f64) {
        let below = a.min(self.knee);
        let past = (a - self.knee).max(0.0);
        let u = past / self.width;
        (below, past, u, (1.0 + u * u).sqrt())
    }

    #[inline]
    fn curve(&self, x: f64) -> f64 {
        let (below, _, u, root) = self.parts(x.abs());
        (below + if u > 0.0 { self.width * u / root } else { 0.0 }).copysign(x)
    }

    /// Integral of `curve` from zero: even
    #[inline]
    fn integral(&self, x: f64) -> f64 {
        let (below, past, _, root) = self.parts(x.abs());
        0.5 * below * below + self.knee * past + self.width * self.width * (root - 1.0)
    }

    /// Integral of `integral` from zero: odd
    #[inline]
    fn second_integral(&self, x: f64) -> f64 {
        let (below, past, u, root) = self.parts(x.abs());
        let (knee, width) = (self.knee, self.width);
        let value = below * below * below / 6.0
            + 0.5 * knee * knee * past
            + 0.5 * knee * past * past
            + 0.5 * width * width * width * (u * root + (u + root).ln())
            - width * width * past;
        value.copysign(x)
    }
}

/// `hard_clip`, antialiased to the second order as `AsymClipper` is (the same weighting of
/// the second integral's difference quotients, the same fall back where the input hardly
/// moves). `process_pair` is the two samples one after the other, so it is the same to the
/// bit as `process` twice
#[derive(Clone, Copy)]
pub struct HardClipper {
    limits: HardLimits,
    // The input one and two samples ago
    last_input: f64,
    earlier_input: f64,
    // The second integral at the last input, and the last difference quotient of it
    last_integral: f64,
    last_quotient: f64,
}

impl HardClipper {
    pub fn new() -> Self {
        let mut clipper = Self {
            limits: HardLimits::new(0.34, 0.46),
            last_input: 0.0,
            earlier_input: 0.0,
            last_integral: 0.0,
            last_quotient: 0.0,
        };
        clipper.reset(0.0);
        clipper
    }

    /// Call `reset` after this
    pub fn set_shape(&mut self, knee: f32, ceiling: f32) {
        self.limits = HardLimits::new(knee as f64, ceiling as f64);
    }

    /// `rest` is the input the clipper sits at in silence
    pub fn reset(&mut self, rest: f32) {
        let rest = rest as f64;
        self.last_input = rest;
        self.earlier_input = rest;
        self.last_integral = self.limits.second_integral(rest);
        self.last_quotient = self.limits.integral(rest);
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let input = input as f64;
        let limits = &self.limits;
        let second = limits.second_integral(input);

        let step = input - self.last_input;
        let quotient = if step.abs() > MIN_STEP_2 {
            (second - self.last_integral) / step
        } else {
            limits.integral(0.5 * (input + self.last_input))
        };

        let span = input - self.earlier_input;
        let output = if span.abs() > MIN_STEP_2 {
            2.0 * (quotient - self.last_quotient) / span
        } else {
            // The input turned around, or stands still: the same weighting, written for
            // the point halfway between this input and the one before last
            let middle = 0.5 * (input + self.earlier_input);
            let offset = middle - self.last_input;
            if offset.abs() > MIN_STEP_2 {
                2.0 / offset
                    * (limits.integral(middle)
                        + (self.last_integral - limits.second_integral(middle)) / offset)
            } else {
                limits.curve(0.5 * (middle + self.last_input))
            }
        };

        self.earlier_input = self.last_input;
        self.last_input = input;
        self.last_integral = second;
        self.last_quotient = quotient;
        output as f32
    }

    /// Two samples: what two calls of `process` give, to the bit
    #[inline]
    pub fn process_pair(&mut self, inputs: [f32; 2]) -> [f32; 2] {
        [self.process(inputs[0]), self.process(inputs[1])]
    }
}

/// `power_clip`, antialiased. With a knee it is `kneed_curve` instead
#[derive(Clone, Copy)]
pub struct PowerClipper {
    averager: Averager,
    // Where the straight part of the curve ends. 0.0 for the curve that bends from the start
    knee: f64,
}

impl PowerClipper {
    pub fn new() -> Self {
        Self { averager: Averager::new(), knee: 0.0 }
    }

    /// The share of the ceiling up to which the stage leaves the signal as it is, under
    /// 1.0. 0.0 for the curve that bends from the start. Call `reset` after this
    pub fn set_knee(&mut self, knee: f32) {
        self.knee = knee as f64;
    }

    pub fn reset(&mut self) {
        self.averager = Averager::new();
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let input = input as f64;
        let knee = self.knee;
        if knee > 0.0 {
            self.averager.process(input, kneed_integral(input, knee), |x| kneed_curve(x, knee))
                as f32
        } else {
            self.averager.process(input, power_integral(input), power_curve) as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{fit_partials, harmonics_of, sine};

    #[test]
    fn fast_ln_matches_ln() {
        let mut worst: f64 = 0.0;
        for i in 0..=99_900 {
            let x = 1.0 + i as f64 * 0.01;
            worst = worst.max((fast_ln(x) - x.ln()).abs());
        }
        assert!(worst < 1e-9, "worst error {worst}");
        assert_eq!(fast_ln(1.0), 0.0);
    }

    #[test]
    fn test_asym_clip_is_bounded_monotonic_and_asymmetric() {
        let mut previous = -10.0;
        for i in -5000..=5000 {
            let output = asym_clip(i as f32 * 0.01, 1.0, 1.6);
            assert!(output > previous, "Not monotonic at {}", i);
            assert!(output < 1.0 && output > -1.6);
            previous = output;
        }
        assert!(asym_clip(50.0, 1.0, 1.6) > 0.99);
        assert!(asym_clip(-50.0, 1.0, 1.6) < -1.59);
        assert_eq!(asym_clip(0.0, 1.0, 1.6), 0.0);
    }

    #[test]
    fn test_curves_are_smooth() {
        // The slope may not jump anywhere: a kink is what aliases most
        let step = 1e-3;
        let slope_jump = |curve: &dyn Fn(f64) -> f64| {
            (-4000..4000)
                .map(|i| {
                    let x = i as f64 * step;
                    ((curve(x + step) - curve(x)) - (curve(x) - curve(x - step))).abs() / step
                })
                .fold(0.0, f64::max)
        };
        assert!(slope_jump(&|x| asym_curve(x, 1.0, 1.6)) < 2e-3);
        assert!(slope_jump(&power_curve) < 2e-3);

        assert!((asym_curve(1e-4, 1.0, 1.6) / 1e-4 - 1.0).abs() < 1e-6);
        assert!((asym_curve(-1e-4, 1.0, 1.6) / -1e-4 - 1.0).abs() < 1e-6);
        assert!((power_curve(1e-4) / 1e-4 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_integrals_match_their_curves() {
        let step = 1e-5;
        for i in -40..=40 {
            let x = i as f64 * 0.1 + 0.013;
            let asym_slope = (asym_integral(x + step, 1.2, 0.8)
                - asym_integral(x - step, 1.2, 0.8))
                / (2.0 * step);
            assert!((asym_slope - asym_curve(x, 1.2, 0.8)).abs() < 1e-6, "asym at {}", x);
            let power_slope = (power_integral(x + step) - power_integral(x - step)) / (2.0 * step);
            assert!((power_slope - power_curve(x)).abs() < 1e-6, "power at {}", x);
            let second_slope = (asym_second_integral(x + step, 1.2, 0.8)
                - asym_second_integral(x - step, 1.2, 0.8))
                / (2.0 * step);
            assert!(
                (second_slope - asym_integral(x, 1.2, 0.8)).abs() < 1e-6,
                "asym, second, at {}",
                x
            );
        }
        assert_eq!(asym_second_integral(0.0, 1.2, 0.8), 0.0);
    }

    #[test]
    fn test_power_clip_is_nearly_clean_at_half_level_and_bounded() {
        assert!((power_clip(0.5) - 0.5).abs() < 0.02);
        assert_eq!(power_clip(3.0), 1.0);
        assert_eq!(power_clip(-3.0), -1.0);
        assert!((power_clip(1.499) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn test_output_clip_is_clean_below_knee_and_bounded_above() {
        assert_eq!(output_clip(0.5), 0.5);
        assert_eq!(output_clip(-OUTPUT_CLIP_KNEE), -OUTPUT_CLIP_KNEE);

        let mut previous = 0.0;
        for i in 1..1000 {
            let output = output_clip(i as f32 * 0.01);
            assert!(output >= previous && output <= 1.0, "Not monotonic or unbounded at {}", i);
            previous = output;
        }
        assert_eq!(output_clip(-5.0), -output_clip(5.0));
    }

    #[test]
    fn test_antialiased_clippers_follow_their_curves_on_slow_signals() {
        let mut asym = AsymClipper::new();
        asym.set_limits(1.0, 1.6);
        let mut second = second_order_clipper(1.0, 1.6, 0.0);
        let mut power = PowerClipper::new();

        // First order is half a sample late, so compare with the curve at the midpoint.
        // Second order is a whole sample late, once it has seen even steps
        let input = sine(100.0, 3.0, 192_000.0, 4000);
        for (index, pair) in input.windows(2).enumerate() {
            let middle = 0.5 * (pair[0] + pair[1]);
            asym.process(pair[0]);
            second.process(pair[0]);
            power.process(pair[0]);
            let mut asym_next = asym;
            let mut second_next = second;
            let mut power_next = power;
            assert!((asym_next.process(pair[1]) - asym_clip(middle, 1.0, 1.6)).abs() < 1e-3);
            assert!(
                index < 2
                    || (second_next.process(pair[1]) - asym_clip(pair[0], 1.0, 1.6)).abs() < 1e-3
            );
            assert!((power_next.process(pair[1]) - power_clip(middle)).abs() < 1e-3);
        }
    }

    fn second_order_clipper(positive: f32, negative: f32, rest: f32) -> AsymClipper {
        let mut clipper = AsymClipper::new();
        clipper.set_limits(positive, negative);
        clipper.set_second_order(true);
        clipper.reset(rest);
        clipper
    }

    #[test]
    fn test_second_order_clipper_is_exact_on_quiet_and_on_still_signals() {
        // Where the steps are too small to divide by, and where they are just large enough
        for level in [1e-7, 1e-5, 1e-3, 0.1] {
            let mut asym = second_order_clipper(1.0, 1.6, 0.1);
            let input: Vec<f32> =
                sine(220.0, level, 192_000.0, 4000).iter().map(|s| s + 0.1).collect();
            // From the third sample on: until then the steps from rest are uneven
            for (index, pair) in input.windows(2).enumerate() {
                asym.process(pair[0]);
                if index < 2 {
                    continue;
                }
                let mut next = asym;
                let error = (next.process(pair[1]) - asym_clip(pair[0], 1.0, 1.6)).abs();
                assert!(error < 1e-6 + 1e-3 * level, "Level {}: off by {}", level, error);
            }
        }
        // A step and then nothing: the output settles on the curve
        let mut asym = second_order_clipper(1.0, 1.6, 0.0);
        let outputs: Vec<f32> = (0..4).map(|_| asym.process(2.0)).collect();
        assert!(outputs.iter().all(|s| s.is_finite()));
        assert_eq!(outputs[3], asym_clip(2.0, 1.0, 1.6));
    }

    #[test]
    fn test_antialiased_clipper_aliases_less_than_the_plain_curve() {
        let sample_rate = 192_000.0;
        let input = sine(4186.0, 30.0, sample_rate, 38_400);
        let harmonics = harmonics_of(4186.0, sample_rate);
        // Where harmonics 42 to 47 land once folded: all in the audible range
        let folded: Vec<f64> =
            (42..=47).map(|n| (n as f64 * 4186.0 - sample_rate as f64).abs()).collect();
        let partials = [harmonics.clone(), folded].concat();

        let plain: Vec<f32> = input.iter().map(|&s| asym_clip(s, 1.0, 1.6)).collect();
        let mut clipper = AsymClipper::new();
        clipper.set_limits(1.0, 1.6);
        let antialiased: Vec<f32> = input.iter().map(|&s| clipper.process(s)).collect();

        let folded_db = |output: &[f32]| {
            let (levels, _) = fit_partials(&output[4800..], sample_rate, &partials);
            let energy: f64 = levels[harmonics.len()..].iter().map(|level| level * level).sum();
            10.0 * (energy / (levels[0] * levels[0])).log10()
        };
        let mut second = second_order_clipper(1.0, 1.6, 0.0);
        let second: Vec<f32> = input.iter().map(|&s| second.process(s)).collect();

        let (plain_db, antialiased_db, second_db) =
            (folded_db(&plain), folded_db(&antialiased), folded_db(&second));
        assert!(
            antialiased_db < plain_db - 15.0 && second_db < antialiased_db - 10.0,
            "Plain {:.1} dB, antialiased {:.1} dB, to the second order {:.1} dB",
            plain_db,
            antialiased_db,
            second_db
        );
    }

    #[test]
    fn test_silence_gives_silence() {
        let mut asym = AsymClipper::new();
        let mut second = second_order_clipper(1.0, 1.6, 0.0);
        let mut fine = fine_clipper(1.0, 1.6, 0.0);
        let mut power = PowerClipper::new();
        for _ in 0..16 {
            assert_eq!(asym.process(0.0), 0.0);
            assert_eq!(second.process(0.0), 0.0);
            assert_eq!(fine.process(0.0), 0.0);
            assert_eq!(power.process(0.0), 0.0);
        }
    }

    fn fine_clipper(positive: f32, negative: f32, rest: f32) -> FineClipper {
        let mut clipper = FineClipper::new();
        clipper.set_limits(positive, negative);
        clipper.reset(rest);
        clipper
    }

    #[test]
    fn test_fine_clipper_follows_the_curve_a_sample_and_a_quarter_late() {
        // A slow signal, so the curve is close to straight between the samples
        let mut fine = fine_clipper(1.0, 1.6, 0.0);
        let input = sine(100.0, 3.0, 192_000.0, 4000);
        let output: Vec<f32> = input.iter().map(|&s| fine.process(s)).collect();
        for index in 4..input.len() {
            let late = 0.75 * input[index - 1] + 0.25 * input[index - 2];
            assert!((output[index] - asym_clip(late, 1.0, 1.6)).abs() < 1e-3, "At {index}");
        }

        // At rest on a stage's operating point it gives the curve there, from the start,
        // and after a step it settles on the curve at the new value
        let mut fine = fine_clipper(1.2, 0.9, -0.1);
        assert_eq!(fine.process(-0.1), asym_clip(-0.1, 1.2, 0.9));
        let outputs: Vec<f32> = (0..5).map(|_| fine.process(2.0)).collect();
        assert!(outputs.iter().all(|s| s.is_finite()));
        assert_eq!(outputs[4], asym_clip(2.0, 1.2, 0.9));
    }

    #[test]
    fn test_fine_clipper_aliases_less_than_the_second_order_on_a_square_wave() {
        // A sine so far over the limits that it crosses them within a fifth of a sample:
        // what comes out is a square wave, every edge of it one step
        let sample_rate = 176_400.0;
        let freq = 4186.0;
        let input = sine(freq, 80.0, sample_rate, 35_280);
        let harmonics = harmonics_of(freq, sample_rate);
        // Where harmonics 42 to 47 land once folded: all of them can be heard
        let folded: Vec<f64> =
            (42..=47).map(|n| (n as f64 * freq as f64 - sample_rate as f64).abs()).collect();
        let partials = [harmonics.clone(), folded].concat();
        let folded_db = |output: &[f32]| {
            let (levels, _) = fit_partials(&output[4410..], sample_rate, &partials);
            let energy: f64 = levels[harmonics.len()..].iter().map(|level| level * level).sum();
            10.0 * (energy / (levels[0] * levels[0])).log10()
        };

        let mut second = second_order_clipper(1.0, 1.4, 0.0);
        let second: Vec<f32> = input.iter().map(|&s| second.process(s)).collect();
        let mut fine = fine_clipper(1.0, 1.4, 0.0);
        let fine: Vec<f32> = input.iter().map(|&s| fine.process(s)).collect();
        let (second_db, fine_db) = (folded_db(&second), folded_db(&fine));
        assert!(
            fine_db < second_db - 10.0,
            "Second order {second_db:.1} dB, at twice the rate {fine_db:.1} dB"
        );
    }

    #[test]
    fn test_clippers_take_over_from_each_other_where_the_input_stands() {
        // The one that starts while the other runs gives the curve at the last input
        // until it has seen the input move
        let mut second = second_order_clipper(1.0, 1.4, 0.0);
        let mut fine = fine_clipper(1.0, 1.4, 0.0);
        for &sample in &sine(1000.0, 0.8, 176_400.0, 100) {
            second.process(sample);
        }
        let stands_at = second.last_input as f32;
        fine.follow(&second);
        assert_eq!(fine.process(stands_at), asym_clip(stands_at, 1.0, 1.4));

        // The second order knows all it needs after two inputs: from there it is as if
        // it had run all along
        let rest = sine(1000.0, 0.8, 176_400.0, 200);
        let mut alone = second_order_clipper(1.0, 1.4, 0.0);
        let mut taking_over = second_order_clipper(1.0, 1.4, 0.0);
        for (index, &sample) in rest.iter().enumerate() {
            fine.process(sample);
            let expected = alone.process(sample);
            if index == 100 {
                taking_over.follow(&fine);
            }
            if index > 102 {
                assert_eq!(taking_over.process(sample), expected);
            } else if index > 100 {
                taking_over.process(sample);
            }
        }
    }

    /// Loud, quiet, standing still and turning around on the spot, around a stage's
    /// operating point
    fn signal_with_stillness() -> Vec<f32> {
        let mut signal = sine(4186.0, 60.0, 176_400.0, 600);
        signal.extend(sine(220.0, 0.3, 176_400.0, 600));
        signal.extend(sine(1000.0, 3e-6, 176_400.0, 300));
        signal.extend([0.0; 7]);
        signal.extend([
            0.5,
            0.5,
            0.5,
            -0.2,
            0.5,
            -0.2,
            0.5,
            0.5 + 4e-6,
            0.5,
            0.5 + 2e-5,
            0.5,
            1e-7,
            0.0,
            -1e-7,
        ]);
        signal.extend(sine(82.0, 8.0, 176_400.0, 601));
        signal.iter().map(|sample| sample + 0.1).collect()
    }

    /// The hard curve (#481): odd, unit slope through zero, straight up to the knee, smooth
    /// there, and under its ceiling for any input
    #[test]
    fn test_hard_clip_is_odd_straight_to_the_knee_smooth_and_under_its_ceiling() {
        let (knee, ceiling) = (0.3f32, 0.5f32);
        for i in -2000..=2000 {
            let x = i as f32 * 0.005;
            let y = hard_clip(x, knee, ceiling);
            assert_eq!(hard_clip(-x, knee, ceiling), -y, "odd at {x}");
            assert!(y.abs() < ceiling || x.abs() > 100.0, "{x} gives {y}");
            if x.abs() <= knee {
                assert_eq!(y, x, "straight at {x}");
            }
        }
        assert!(
            hard_clip(1000.0, knee, ceiling) > 0.499 && hard_clip(1000.0, knee, ceiling) <= ceiling
        );
        assert!((hard_clip(1e-4, knee, ceiling) / 1e-4 - 1.0).abs() < 1e-6);
        // Monotonic, and the slope does not jump anywhere, the knee included
        let limits = HardLimits::new(knee as f64, ceiling as f64);
        let step = 1e-3;
        let (mut previous, mut worst_jump) = (-10.0, 0.0f64);
        for i in -4000..4000 {
            let x = i as f64 * step;
            assert!(limits.curve(x) > previous - 1e-12, "monotonic at {x}");
            previous = limits.curve(x);
            let jump = ((limits.curve(x + step) - limits.curve(x))
                - (limits.curve(x) - limits.curve(x - step)))
            .abs()
                / step;
            worst_jump = worst_jump.max(jump);
        }
        assert!(worst_jump < 1e-2, "the slope jumps by {worst_jump}");
        // At the knee itself the slope is the same from both sides
        let slope = |from: f64, to: f64| (limits.curve(to) - limits.curve(from)) / (to - from);
        let (left, right) =
            (slope(knee as f64 - 1e-6, knee as f64), slope(knee as f64, knee as f64 + 1e-6));
        assert!((left - right).abs() < 1e-4, "slope {left} against {right} at the knee");
    }

    /// The integrals are the curve's, in closed form: their slopes are the curve and the
    /// first integral, and they agree with a numeric integration
    #[test]
    fn test_hard_integrals_match_the_curve() {
        let limits = HardLimits::new(0.3, 0.5);
        let step = 1e-5;
        for i in -40..=40 {
            let x = i as f64 * 0.05 + 0.013;
            let first = (limits.integral(x + step) - limits.integral(x - step)) / (2.0 * step);
            assert!((first - limits.curve(x)).abs() < 1e-6, "first at {x}");
            let second = (limits.second_integral(x + step) - limits.second_integral(x - step))
                / (2.0 * step);
            assert!((second - limits.integral(x)).abs() < 1e-6, "second at {x}");
        }
        assert_eq!(limits.integral(0.0), 0.0);
        assert_eq!(limits.second_integral(0.0), 0.0);
        // Simpson's rule over the curve from zero to 2.5, and over the first integral
        let simpson = |function: &dyn Fn(f64) -> f64, to: f64| {
            let n = 20_000;
            let h = to / n as f64;
            let sum: f64 = (0..=n)
                .map(|k| {
                    let weight = if k == 0 || k == n {
                        1.0
                    } else if k % 2 == 1 {
                        4.0
                    } else {
                        2.0
                    };
                    weight * function(k as f64 * h)
                })
                .sum();
            sum * h / 3.0
        };
        assert!((simpson(&|x| limits.curve(x), 2.5) - limits.integral(2.5)).abs() < 1e-8);
        assert!((simpson(&|x| limits.integral(x), 2.5) - limits.second_integral(2.5)).abs() < 1e-8);
        // The first integral is even and the second odd
        assert_eq!(limits.integral(-1.7), limits.integral(1.7));
        assert_eq!(limits.second_integral(-1.7), -limits.second_integral(1.7));
    }

    fn hard_clipper(knee: f32, ceiling: f32) -> HardClipper {
        let mut clipper = HardClipper::new();
        clipper.set_shape(knee, ceiling);
        clipper.reset(0.0);
        clipper
    }

    #[test]
    fn test_hard_clipper_follows_its_curve_on_slow_signals_and_is_exact_when_still() {
        let mut clipper = hard_clipper(0.3, 0.5);
        let input = sine(100.0, 2.0, 192_000.0, 4800);
        let output: Vec<f32> = input.iter().map(|&s| clipper.process(s)).collect();
        // The second order is a sample late at most, and the curve barely moves in one
        for i in 2..input.len() {
            let late = hard_clip(input[i - 1], 0.3, 0.5);
            assert!((output[i] - late).abs() < 2e-3, "sample {i}");
        }
        let mut still = hard_clipper(0.3, 0.5);
        still.reset(0.7);
        for _ in 0..100 {
            assert!((still.process(0.7) - hard_clip(0.7, 0.3, 0.5)).abs() < 1e-6);
        }
        let mut silent = HardClipper::new();
        assert!((0..100).all(|_| silent.process(0.0) == 0.0));
    }

    #[test]
    fn test_hard_clipper_aliases_less_than_the_plain_curve() {
        let sample_rate = 192_000.0;
        let input = sine(4186.0, 30.0, sample_rate, 38_400);
        let harmonics = harmonics_of(4186.0, sample_rate);
        let folded: Vec<f64> =
            (42..=47).map(|n| (n as f64 * 4186.0 - sample_rate as f64).abs()).collect();
        let partials = [harmonics.clone(), folded].concat();
        let plain: Vec<f32> = input.iter().map(|&s| hard_clip(s, 0.3, 0.5)).collect();
        let mut clipper = hard_clipper(0.3, 0.5);
        let antialiased: Vec<f32> = input.iter().map(|&s| clipper.process(s)).collect();
        let folded_db = |output: &[f32]| {
            let (levels, _) = fit_partials(&output[4800..], sample_rate, &partials);
            let energy: f64 = levels[harmonics.len()..].iter().map(|level| level * level).sum();
            10.0 * (energy / (levels[0] * levels[0])).log10()
        };
        let (plain_db, antialiased_db) = (folded_db(&plain), folded_db(&antialiased));
        assert!(
            antialiased_db < plain_db - 20.0,
            "Plain {plain_db:.1} dB, antialiased {antialiased_db:.1} dB"
        );
    }

    #[test]
    fn test_hard_clipper_gives_two_samples_at_once_what_it_gives_one_by_one() {
        let signal = signal_with_stillness();
        let mut single = hard_clipper(0.3, 0.5);
        single.reset(0.1);
        let mut paired = single;
        let expected: Vec<f32> = signal.iter().map(|&sample| single.process(sample)).collect();
        let mut output = Vec::new();
        for pair in signal.as_chunks::<2>().0 {
            output.extend(paired.process_pair([pair[0], pair[1]]));
        }
        assert!(output.iter().all(|sample| sample.is_finite()));
        assert_eq!(output[..], expected[..output.len()]);
    }

    #[test]
    fn test_clippers_give_two_samples_at_once_what_they_give_one_by_one() {
        let signal = signal_with_stillness();
        for second_order in [false, true] {
            // Pairs that start on an even sample and pairs that start on an odd one
            for lead in [0, 1] {
                let mut single = AsymClipper::new();
                single.set_limits(1.0, 1.4);
                single.set_second_order(second_order);
                single.reset(0.1);
                let mut paired = single;
                let expected: Vec<f32> =
                    signal.iter().map(|&sample| single.process(sample)).collect();
                let mut output: Vec<f32> =
                    signal[..lead].iter().map(|&sample| paired.process(sample)).collect();
                for pair in signal[lead..].as_chunks::<2>().0 {
                    let clipped = paired.process_pair(Pair::new(pair[0] as f64, pair[1] as f64));
                    output.extend([clipped.first() as f32, clipped.second() as f32]);
                }
                assert!(output.iter().all(|sample| sample.is_finite()));
                assert_eq!(
                    output[..],
                    expected[..output.len()],
                    "Second order: {second_order}, lead {lead}"
                );
            }
        }

        // The finer one takes its two steps as a pair: the same as taking them one by one
        let mut fine = fine_clipper(1.0, 1.4, 0.1);
        let mut steps = second_order_clipper(1.0, 1.4, 0.1);
        let mut history = [asym_curve(0.1f32 as f64, 1.0f32 as f64, 1.4f32 as f64); 2];
        for &sample in &signal {
            let input = sample as f64;
            let halfway = steps.step(0.5 * (steps.last_input + input));
            let there = steps.step(input);
            let expected = 0.125 * (there + 3.0 * (halfway + history[1]) + history[0]);
            history = [halfway, there];
            assert_eq!(fine.process(sample), expected as f32);
        }

        for pair in signal.as_chunks::<2>().0 {
            let expected = [asym_clip(pair[0], 1.2, 0.9), asym_clip(pair[1], 1.2, 0.9)];
            assert_eq!(asym_clip_pair([pair[0], pair[1]], 1.2, 0.9), expected);
        }
    }
}
