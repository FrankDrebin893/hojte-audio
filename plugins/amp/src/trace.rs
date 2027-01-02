//! What a pedal does to a sound, for the panel of the pedals' drawer: found out by playing notes
//! through the pedal as it comes, and not drawn by hand, so a pedal that is changed, or a new one,
//! is shown as it is. What is played and how it is looked at is the pedal's `guide::Shows`.
//!
//! Everything here allocates and plays up to a few seconds of sound. It is for the editor, which
//! keeps what it got (`of`), and never for the audio thread.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use crate::dsp::db_to_gain;
use crate::dsp::filters::{Biquad, BiquadCoeffs};
use crate::effect::{Rates, CHUNK};
use crate::effects::{BlockSettings, Body};
use crate::guide::{self, Meters, Shows};
use crate::order::Zone;
use crate::slots::{EffectKind, KNOBS, MORE_KNOBS};
use crate::GuitarAmpParams;

/// The rate everything is played at
const RATE: f32 = 48_000.0;
/// How long a pedal plays before it is looked at, in seconds: what it smooths has come to rest
const SETTLE_S: f32 = 0.4;
/// The level a chord is strummed at, in dBFS RMS: the one the pedals' own levels are matched at
const STRUMMED_DB: f32 = -24.0;
/// The peak of a held note that is picked hard
const PICKED: f32 = 0.25;
/// The held note. Its period is a whole number of samples
const HELD_HZ: f32 = 200.0;
/// How many periods of the held note show what a pedal that distorts does: few enough to see what
/// becomes of the shape of one
const DIRT_PERIODS: usize = 2;
/// The same for a pedal that makes them longer or shorter: enough to count them
const HELD_PERIODS: usize = 4;
/// The string that is plucked for the pictures of a level
const STRING_HZ: f32 = 110.0;
/// How long the short note sounds whose echoes are looked at, in seconds
const SHORT_S: f32 = 0.16;
/// What of a sound one point of its level is the level of, in seconds: a few of the string's own
/// swings, so that they do not show in it
const LEVEL_WINDOW_S: f32 = 0.06;
/// The click that is put in a note to read the tone at that moment: small, so that nothing clips
const CLICK: f32 = 0.01;
/// How long after the click is listened, in seconds
const CLICK_S: f32 = 0.05;

/// How many points a line has
pub(crate) const POINTS: usize = 384;
/// The lowest and highest frequency of a tone curve
pub(crate) const TONE_HZ: [f32; 2] = [60.0, 10_000.0];

/// What lies along the foot of a picture
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Axis {
    /// The frequencies of `TONE_HZ`; a point is a level in dB
    Tone,
    /// This many seconds; a point is a level in dB
    Seconds(f32),
    /// A few periods of a note; a point is -1 to 1
    Wave,
}

/// The picture of what a pedal does
#[derive(Debug)]
pub(crate) struct Trace {
    pub heading: String,
    /// The sound the pedal is compared with, and the one it makes: `POINTS` points each
    pub lines: [Vec<f32>; 2],
    /// What the two are called
    pub names: [String; 2],
    /// The value at the picture's top and at its foot
    pub range: [f32; 2],
    pub axis: Axis,
    /// For a pedal that distorts: how dirty it is, and its lows and highs against the middle,
    /// where 5 is as the guitar has them
    pub meters: Option<Meters>,
}

impl Trace {
    /// Whether the first line shows anywhere but under the second: a pedal that only adds
    /// something after a note leaves the note as it is
    pub(crate) fn is_two_lines(&self) -> bool {
        let [top, foot] = self.range;
        let near = (top - foot).abs() / 50.0;
        let shows = |level: f32| (level - foot) * (top - foot) > 0.0;
        self.lines[0].iter().zip(&self.lines[1]).any(|(a, b)| shows(*a) && (a - b).abs() > near)
    }
}

/// The picture of `kind`, which is found out the first time it is asked for
pub(crate) fn of(kind: EffectKind) -> &'static Trace {
    static KEPT: [OnceLock<Trace>; EffectKind::ALL.len()] =
        [const { OnceLock::new() }; EffectKind::ALL.len()];
    KEPT[kind.index()].get_or_init(|| look(kind))
}

fn look(kind: EffectKind) -> Trace {
    let params = GuitarAmpParams::default();
    let comes = params.as_it_comes(kind).knobs;
    let guide = guide::pedal(kind);
    match guide.shows {
        Shows::Dirt => {
            let mut player = Player::new(&params, kind, [0.5; KNOBS]);
            let mut trace = held(&mut player, DIRT_PERIODS, "driven");
            trace.meters = Some(meters(&params, kind));
            trace
        }
        Shows::Held(first, name) => {
            let mut knobs = comes;
            knobs[0] = first;
            held(&mut Player::new(&params, kind, knobs), HELD_PERIODS, name)
        }
        Shows::Ringing(seconds) => {
            let note = pluck(STRING_HZ, seconds);
            level(&mut Player::new(&params, kind, comes), &note, "Loudness of a note ringing out")
        }
        Shows::After(seconds) => {
            let mut note = pluck(STRING_HZ, seconds);
            for (at, sample) in note.iter_mut().enumerate() {
                *sample *= ((SHORT_S - at as f32 / RATE) / 0.02).clamp(0.0, 1.0);
            }
            level(&mut Player::new(&params, kind, comes), &note, "Loudness of a short note")
        }
        Shows::Sweep => sweep(&params, kind, comes),
        Shows::Ends(dials, names) => {
            let lines = [0.0, 1.0].map(|end| {
                let mut knobs = comes;
                for &dial in dials {
                    knobs[dial] = end;
                }
                tone_of(&clicks(&params, kind, knobs, &[SETTLE_S])[0])
            });
            tone(lines, names)
        }
    }
}

/// A pedal by itself, switched on, as it stands behind a cabinet: two sides, of which the left
/// one is listened to
struct Player {
    body: Body,
    settings: BlockSettings,
}

impl Player {
    fn new(params: &GuitarAmpParams, kind: EffectKind, knobs: [f32; KNOBS]) -> Player {
        let more = [0.0; MORE_KNOBS];
        let settings = params.block_settings_from(kind, true, knobs, more, None);
        let rates = Rates { host: RATE, oversampled: 4.0 * RATE };
        let mut body = Body::new(kind);
        body.set_sample_rate(rates);
        body.set_up(Zone::Back, rates);
        body.tell(&settings, Zone::Back, 0, true);
        let mut player = Player { body, settings };
        player.play(&vec![0.0; samples(SETTLE_S)]);
        player
    }

    fn play(&mut self, input: &[f32]) -> Vec<f32> {
        let mut left = input.to_vec();
        let mut right = input.to_vec();
        for (left, right) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            self.body.tell(&self.settings, Zone::Back, left.len() as u32, false);
            self.body.process_back(&self.settings, left, right);
        }
        left
    }
}

fn samples(seconds: f32) -> usize {
    (seconds * RATE) as usize
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
}

fn to_db(gain: f32) -> f32 {
    20.0 * gain.max(1e-6).log10()
}

/// A string plucked at `freq_hz` that rings for `seconds`, its upper harmonics dying first. Its
/// first tenth of a second is as loud as a strummed chord
fn pluck(freq_hz: f32, seconds: f32) -> Vec<f32> {
    let mut note = vec![0.0; samples(seconds)];
    for number in 1..=12 {
        let number = number as f32;
        for (at, sample) in note.iter_mut().enumerate() {
            let t = at as f32 / RATE;
            let fall = (-(0.9 + 0.45 * number) * t).exp();
            *sample += (TAU * number * freq_hz * t).sin() / number * fall;
        }
    }
    let scale = db_to_gain(STRUMMED_DB) / rms(&note[..samples(0.1)]);
    for (at, sample) in note.iter_mut().enumerate() {
        *sample *= scale * (at as f32 / (0.002 * RATE)).min(1.0);
    }
    note
}

/// The say of what is `away` from the middle of a stretch that is evened out, which ends at -1
/// and 1
fn fade(away: f32) -> f32 {
    (1.0 + (PI * away).cos()) / 2.0
}

/// The level of `note` and of what the pedal makes of it, as the time goes, against where the note
/// begins
fn level(player: &mut Player, note: &[f32], heading: &str) -> Trace {
    let window: Vec<f32> = {
        let count = samples(LEVEL_WINDOW_S);
        (0..count).map(|at| fade((2 * at + 1) as f32 / count as f32 - 1.0)).collect()
    };
    let shares: f32 = window.iter().sum();
    let levels = |sound: &[f32]| -> Vec<f32> {
        (0..POINTS)
            .map(|point| {
                let at = point * (sound.len() - window.len()) / (POINTS - 1);
                let near = sound[at..].iter().zip(&window);
                let power: f32 = near.map(|(sample, share)| share * sample * sample).sum();
                to_db((power / shares).sqrt())
            })
            .collect()
    };
    let mut lines = [levels(note), levels(&player.play(note))];
    let loudest = lines[0].iter().copied().fold(f32::MIN, f32::max);
    for level in lines.iter_mut().flatten() {
        *level -= loudest;
    }
    Trace {
        heading: heading.to_owned(),
        lines,
        names: ["without".to_owned(), "with the pedal".to_owned()],
        range: [9.0, -42.0],
        axis: Axis::Seconds(note.len() as f32 / RATE),
        meters: None,
    }
}

/// So many periods of a held note, clean and as the pedal makes it, each as high as the picture and
/// starting on its way up through the middle
fn held(player: &mut Player, periods: usize, name: &str) -> Trace {
    let note = held_note();
    let shape = |sound: &[f32]| -> Vec<f32> {
        let period = (RATE / HELD_HZ) as usize;
        // Twice as long as what shows, so that a note an octave down has its start in it
        let end = &sound[sound.len() - 2 * periods * period - 1..];
        let peak = end.iter().fold(1e-6_f32, |peak, sample| peak.max(sample.abs()));
        let middle = end.iter().sum::<f32>() / end.len() as f32;
        let start = end
            .windows(2)
            .position(|pair| pair[0] <= middle && pair[1] > middle)
            .unwrap_or_default()
            .min(periods * period);
        (0..POINTS)
            .map(|point| {
                let along = point as f32 / (POINTS - 1) as f32 * (periods * period) as f32;
                let (at, share) = (start + along as usize, along.fract());
                let next = end[(at + 1).min(end.len() - 1)];
                (end[at] + (next - end[at]) * share) / peak
            })
            .collect()
    };
    Trace {
        heading: "A held note".to_owned(),
        lines: [shape(&note), shape(&player.play(&note))],
        names: ["clean".to_owned(), name.to_owned()],
        range: [1.25, -1.25],
        axis: Axis::Wave,
        meters: None,
    }
}

fn held_note() -> Vec<f32> {
    (0..samples(0.6)).map(|at| PICKED * (TAU * HELD_HZ * at as f32 / RATE).sin()).collect()
}

/// How dirty the pedal of `kind` is with every dial at noon, and where its lows and highs stand
/// against the middle compared with the guitar's
fn meters(params: &GuitarAmpParams, kind: EffectKind) -> Meters {
    let mut player = Player::new(params, kind, [0.5; KNOBS]);
    // An E chord's three lowest strings
    let mut chord = pluck(82.4, 1.0);
    for freq_hz in [123.5, 164.8] {
        for (sample, more) in chord.iter_mut().zip(pluck(freq_hz, 1.0)) {
            *sample += more;
        }
    }
    let scale = db_to_gain(STRUMMED_DB) / rms(&chord[..samples(0.1)]);
    chord.iter_mut().for_each(|sample| *sample *= scale);
    let ([low, bright], [guitar_low, guitar_bright]) =
        (balance(&player.play(&chord)), balance(&chord));

    let held = Player::new(params, kind, [0.5; KNOBS]).play(&held_note());
    let dirt = to_db(added(&held[held.len() - samples(0.2)..]));
    let meter = |value: f32| value.round().clamp(0.0, 10.0) as u8;
    Meters {
        // 32 dB under the note is clean to the ear, 7 dB under it is as square as a wave gets
        dirt: meter(10.0 * (dirt + 32.0) / 25.0).max(1),
        low_end: meter(5.0 + 0.35 * (low - guitar_low)),
        bright: meter(5.0 + 0.35 * (bright - guitar_bright)),
    }
}

/// How far the lows (under 250 Hz) and the highs (over 2 kHz) of a sound are from its middle, in dB
fn balance(sound: &[f32]) -> [f32; 2] {
    let band = |coeffs: &[BiquadCoeffs]| {
        let mut filters: Vec<Biquad> = coeffs
            .iter()
            .map(|&coeffs| {
                let mut filter = Biquad::new();
                filter.set(coeffs);
                filter
            })
            .collect();
        let passed: Vec<f32> = sound
            .iter()
            .map(|&sample| {
                filters.iter_mut().fold(f64::from(sample), |x, filter| filter.process(x)) as f32
            })
            .collect();
        to_db(rms(&passed))
    };
    const Q: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let (lows, highs) = (250.0, 2000.0);
    let middle =
        band(&[BiquadCoeffs::highpass(lows, Q, RATE), BiquadCoeffs::lowpass(highs, Q, RATE)]);
    let low = band(&[BiquadCoeffs::lowpass(lows, Q, RATE); 2]);
    let high = band(&[BiquadCoeffs::highpass(highs, Q, RATE); 2]);
    [low - middle, high - middle]
}

/// The share of a held note that is not the note: what a pedal added to it. `sound` is a whole
/// number of its periods long
fn added(sound: &[f32]) -> f32 {
    let middle = sound.iter().sum::<f32>() / sound.len() as f32;
    let (mut re, mut im) = (0.0, 0.0);
    for (at, sample) in sound.iter().enumerate() {
        let (sin, cos) = (TAU * HELD_HZ * at as f32 / RATE).sin_cos();
        re += sample * cos;
        im += sample * sin;
    }
    let note = (2.0 * (re * re + im * im)).sqrt() / sound.len() as f32;
    let whole = (rms(sound).powi(2) - middle * middle).max(0.0);
    (whole - note * note).max(0.0).sqrt() / note.max(1e-6)
}

/// The tone of a pedal that sweeps at the two moments it is the furthest apart at
fn sweep(params: &GuitarAmpParams, kind: EffectKind, knobs: [f32; KNOBS]) -> Trace {
    /// How many frequencies the moments are compared at: a whole curve for each takes too long
    const COMPARED: usize = 48;
    let moments: Vec<f32> = (0..14).map(|moment| 0.3 + 0.25 * moment as f32).collect();
    let clicks = clicks(params, kind, knobs, &moments);
    let rough: Vec<[f32; COMPARED]> = clicks
        .iter()
        .map(|click| {
            std::array::from_fn(|place| {
                let freq_hz = tone_hz(place as f32 / (COMPARED - 1) as f32);
                10.0 * power_at(click, freq_hz).max(1e-3).log10()
            })
        })
        .collect();
    let apart = |a: usize, b: usize| -> f32 {
        rough[a].iter().zip(&rough[b]).map(|(a, b)| (a - b).abs()).sum()
    };
    let (_, first, second) = (0..moments.len())
        .flat_map(|a| (a + 1..moments.len()).map(move |b| (a, b)))
        .map(|(a, b)| (apart(a, b), a, b))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((0.0, 0, 0));
    let mut trace = tone(
        [first, second].map(|moment| tone_of(&clicks[moment])),
        ["a moment later", "one moment"],
    );
    trace.range = [9.0, -21.0];
    trace
}

fn tone(lines: [Vec<f32>; 2], names: [&str; 2]) -> Trace {
    Trace {
        heading: "Tone".to_owned(),
        lines,
        names: names.map(str::to_owned),
        range: [15.0, -25.0],
        axis: Axis::Tone,
        meters: None,
    }
}

/// What a pedal makes of a click at each of `moments`, in seconds after a note began: the click is
/// put in the note there, and what the note with it has over the note without is the click's own.
/// (A pedal that hears nothing rests, so a click by itself would not tell.)
fn clicks(
    params: &GuitarAmpParams,
    kind: EffectKind,
    knobs: [f32; KNOBS],
    moments: &[f32],
) -> Vec<Vec<f32>> {
    let last = moments.iter().copied().fold(0.0, f32::max);
    let note = pluck(STRING_HZ, last + 2.0 * CLICK_S);
    let mut clicked = note.clone();
    for &moment in moments {
        clicked[samples(moment)] += CLICK;
    }
    let plain = Player::new(params, kind, knobs).play(&note);
    let clicked = Player::new(params, kind, knobs).play(&clicked);
    let click: Vec<f32> = clicked.iter().zip(&plain).map(|(a, b)| (a - b) / CLICK).collect();
    moments
        .iter()
        .map(|&moment| click[samples(moment)..samples(moment + CLICK_S)].to_vec())
        .collect()
}

/// The frequency that stands `along` a tone curve, 0 to 1 and a little beyond either end
fn tone_hz(along: f32) -> f32 {
    TONE_HZ[0] * (TONE_HZ[1] / TONE_HZ[0]).powf(along)
}

/// How much of `freq_hz` the response `ir` lets through, as a power
fn power_at(ir: &[f32], freq_hz: f32) -> f32 {
    let (sin, cos) = (TAU * freq_hz / RATE).sin_cos();
    let (mut re, mut im, mut turn) = (0.0_f32, 0.0_f32, (1.0_f32, 0.0_f32));
    for sample in ir {
        re += sample * turn.0;
        im += sample * turn.1;
        turn = (turn.0 * cos - turn.1 * sin, turn.0 * sin + turn.1 * cos);
    }
    re * re + im * im
}

/// The level of the response `ir` at each point of a tone curve in dB, evened out over a sixth of
/// an octave: the teeth of a comb up there are finer than an ear hears apart
fn tone_of(ir: &[f32]) -> Vec<f32> {
    /// How many frequencies are looked at for each point of the curve, and how many of them on
    /// either side of one have a say in it
    const FINER: usize = 2;
    const REACH: usize = 17;
    let last = ((POINTS - 1) * FINER) as f32;
    let power: Vec<f32> = (0..(POINTS - 1) * FINER + 1 + 2 * REACH)
        .map(|point| power_at(ir, tone_hz((point as f32 - REACH as f32) / last)))
        .collect();
    (0..POINTS)
        .map(|point| {
            let (mut sum, mut shares) = (0.0, 0.0);
            let near = &power[point * FINER..=point * FINER + 2 * REACH];
            for (place, power) in near.iter().enumerate() {
                let share = fade((place as f32 - REACH as f32) / (REACH as f32 + 1.0));
                sum += share * power;
                shares += share;
            }
            10.0 * (sum / shares).max(1e-12).log10()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The point of a tone curve nearest `freq_hz`
    fn at(freq_hz: f32) -> usize {
        let along = (freq_hz / TONE_HZ[0]).ln() / (TONE_HZ[1] / TONE_HZ[0]).ln();
        (along * (POINTS - 1) as f32).round() as usize
    }

    /// The point `seconds` into the picture of a level, and the level of each line there
    fn levels_at(trace: &Trace, seconds: f32) -> [f32; 2] {
        let Axis::Seconds(whole) = trace.axis else { panic!("{} goes by no time", trace.heading) };
        let point = (seconds / whole * (POINTS - 1) as f32).round() as usize;
        [trace.lines[0][point], trace.lines[1][point]]
    }

    /// How many times a line goes up through the middle
    fn starts(line: &[f32]) -> usize {
        line.windows(2).filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0).count()
    }

    #[test]
    fn test_every_pedal_has_a_picture_whose_two_lines_are_apart() {
        for guide in &guide::PEDALS {
            let (kind, trace) = (guide.kind, of(guide.kind));
            for line in &trace.lines {
                assert_eq!(line.len(), POINTS, "{kind:?}");
                assert!(line.iter().all(|point| point.is_finite()), "{kind:?}");
            }
            let [top, foot] = trace.range;
            let apart = trace.lines[0]
                .iter()
                .zip(&trace.lines[1])
                .map(|(a, b)| (a.clamp(foot, top) - b.clamp(foot, top)).abs())
                .fold(0.0, f32::max);
            let share = apart / (top - foot);
            assert!(share > 0.04, "{kind:?}: the lines are {share} of the height apart");
            assert!(!trace.heading.is_empty() && trace.names.iter().all(|name| !name.is_empty()));
            // A delay adds its repeats and leaves the note under its own line
            assert_eq!(trace.is_two_lines(), kind != EffectKind::Delay, "{kind:?}");
        }
    }

    #[test]
    fn test_the_dirt_pedals_alone_have_meters_and_the_fuzz_is_the_dirtier() {
        for guide in &guide::PEDALS {
            let dirt = guide.group == guide::Use::Dirt;
            assert_eq!(of(guide.kind).meters.is_some(), dirt, "{:?}", guide.kind);
            assert_eq!(matches!(guide.shows, Shows::Dirt), dirt, "{:?}", guide.kind);
        }
        let dirt = |kind| of(kind).meters.unwrap().dirt;
        assert!(dirt(EffectKind::Fuzz) > dirt(EffectKind::Drive));
        assert!(dirt(EffectKind::Drive) > 3);
    }

    // What the meters read on a pedal that changes nothing
    #[test]
    fn test_a_flat_eq_is_clean_and_has_the_guitars_own_lows_and_highs() {
        let meters = meters(&GuitarAmpParams::default(), EffectKind::Eq);
        assert_eq!(meters, Meters { dirt: 1, low_end: 5, bright: 5 });
    }

    #[test]
    fn test_the_eq_goes_up_and_down_and_the_wah_from_heel_to_toe() {
        let [down, up] = &of(EffectKind::Eq).lines;
        for freq_hz in [80.0, 800.0, 7000.0] {
            let (down, up) = (down[at(freq_hz)], up[at(freq_hz)]);
            assert!(down < -3.0 && up > 3.0, "{freq_hz} Hz: {down} and {up}");
        }
        let peak =
            |line: &Vec<f32>| (0..POINTS).max_by(|a, b| line[*a].total_cmp(&line[*b])).unwrap();
        let [heel, toe] = &of(EffectKind::Wah).lines;
        assert!(peak(toe) > peak(heel) + POINTS / 8, "{} and {}", peak(heel), peak(toe));
    }

    #[test]
    fn test_the_echoes_of_a_short_note_fall_and_the_reverb_rings_on_after_it() {
        let delay = of(EffectKind::Delay);
        // As it comes the repeats are 350 ms apart; each is looked at in its middle
        let echoes = [1.0, 2.0, 3.0].map(|number| levels_at(delay, 0.35 * number + 0.08));
        for pair in echoes.windows(2) {
            assert!(pair[1][1] < pair[0][1] - 3.0, "the repeats do not fall: {echoes:?}");
        }
        assert!(echoes.iter().all(|[without, with]| *without < -60.0 && *with > -42.0));
        let [without, with] = levels_at(of(EffectKind::Reverb), 0.5);
        assert!(without < -60.0 && with > -40.0, "{without} and {with}");
    }

    #[test]
    fn test_the_comp_keeps_a_note_up_and_the_tremolo_pulses() {
        let comp = of(EffectKind::Comp);
        let ([_, early], [late_without, late]) = (levels_at(comp, 0.1), levels_at(comp, 2.6));
        assert!(late > late_without + 3.0, "{late_without} and {late}");
        assert!(early > late, "the note still dies");
        // Five pulses in each second of the three, as it comes
        let [without, with] = &of(EffectKind::Tremolo).lines;
        let beside: Vec<f32> = with.iter().zip(without).map(|(with, no)| with - no).collect();
        let middle = beside.iter().sum::<f32>() / POINTS as f32;
        let pulses = starts(&beside.iter().map(|level| level - middle).collect::<Vec<_>>());
        assert!((13..=17).contains(&pulses), "{pulses} pulses in three seconds");
    }

    #[test]
    fn test_a_note_an_octave_down_goes_half_as_often_up_through_the_middle() {
        let [clean, shifted] = &of(EffectKind::Pitch).lines;
        // The first start is at the picture's left edge, which both have
        let (clean, shifted) = (starts(clean), starts(shifted));
        assert!((3..=5).contains(&clean) && (1..=3).contains(&shifted), "{clean} and {shifted}");
        assert!(shifted * 2 <= clean + 1, "{clean} and {shifted}");
    }

    // A pedal that is swept is caught at the same two moments every time: the picture is the same
    // in every window and in every test
    #[test]
    fn test_a_picture_is_the_same_each_time_it_is_worked_out() {
        for kind in [EffectKind::Flanger, EffectKind::Delay] {
            assert_eq!(look(kind).lines, of(kind).lines, "{kind:?}");
        }
    }
}
