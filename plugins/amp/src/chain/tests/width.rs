//! Width (#612): the finished sound spread into stereo in front of the Output level. What holds
//! it to the improvement loop's scorecard, and the report that prints it

use super::*;
use crate::width::tests::{band_correlation, noise};
use crate::width::{gains, WIDTH_LOW_CUT_HZ};

/// The settings the scorecard is measured at, a share of the dial: 0, 2.5, 5, 7.5 and 10
const WIDTHS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// The amps the scorecard is measured through: a clean one and a crunch, the gate out of the way
fn amps() -> [AmpSettings; 2] {
    [
        AmpSettings { gate_on: false, ..with_amp(Amp::Clear, 0.3) },
        AmpSettings { gate_on: false, ..with_amp(Amp::Roar, 0.5) },
    ]
}

fn widened(base: &AmpSettings, width: f32) -> AmpSettings {
    AmpSettings { width, ..*base }
}

/// The two channels added and halved
fn fold(left: &[f32], right: &[f32]) -> Vec<f32> {
    left.iter().zip(right).map(|(l, r)| 0.5 * (l + r)).collect()
}

/// A guitar played through the amp: four seconds of the made-up recording
fn guitar() -> Vec<f32> {
    guitar_di(SAMPLE_RATE)[..(4.0 * SAMPLE_RATE) as usize].to_vec()
}

/// The five measures of the scorecard at one setting, against Width 0: the mono fold's and the
/// stereo pair's K-weighted level in dB, the correlation an octave under the Low cut and from 1
/// to 5 kHz (white noise through the amp), and the deepest notch of the mono fold from 100 Hz to
/// 8 kHz in dB under its median (sines through the amp)
struct Scorecard {
    fold_db: f32,
    stereo_db: f32,
    low_correlation: f32,
    wide_correlation: f32,
    notch_db: f32,
}

/// Log-spaced from 100 Hz to 8 kHz, six to the octave
fn notch_freqs() -> Vec<f32> {
    (0..=38).map(|step| 100.0 * 2f32.powf(step as f32 / 6.0)).filter(|&hz| hz <= 8000.0).collect()
}

/// What the scorecard holds every Width against, played once for all of them: the amp at Width 0
struct Narrow {
    levels: (f32, f32),
    // One per `notch_freqs`
    tones: Vec<f32>,
}

impl Narrow {
    fn of(base: &AmpSettings) -> Self {
        Self {
            levels: levels(base),
            tones: notch_freqs().into_iter().map(|hz| tone_rms(base, hz)).collect(),
        }
    }
}

/// Loudness of the mono fold and of the stereo pair, a guitar through the amp
fn levels(settings: &AmpSettings) -> (f32, f32) {
    let (l, r) = run_stereo(settings, &guitar(), SAMPLE_RATE);
    (loudness_lufs(&[&fold(&l, &r)], SAMPLE_RATE), loudness_lufs(&[&l, &r], SAMPLE_RATE))
}

/// The mono fold's level with a quiet sine through the amp
fn tone_rms(settings: &AmpSettings, hz: f32) -> f32 {
    let (l, r) = run_stereo(settings, &sine(hz, 0.01, SAMPLE_RATE, 9600), SAMPLE_RATE);
    rms(&fold(&l, &r)[4800..])
}

fn scorecard(base: &AmpSettings, narrow: &Narrow, width: f32) -> Scorecard {
    let ((fold_0, stereo_0), (fold_w, stereo_w)) = (narrow.levels, levels(&widened(base, width)));

    let hiss: Vec<f32> = noise(7, (2.0 * SAMPLE_RATE) as usize).iter().map(|x| 0.2 * x).collect();
    let (l, r) = run_stereo(&widened(base, width), &hiss, SAMPLE_RATE);
    let low = WIDTH_LOW_CUT_HZ / 2.0;
    let low_correlation =
        band_correlation(&l, &r, SAMPLE_RATE, low / 2f32.sqrt(), low * 2f32.sqrt());
    let wide_correlation = band_correlation(&l, &r, SAMPLE_RATE, 1000.0, 5000.0);

    // The mono fold's response at each frequency against the same amp at Width 0: the amp in
    // front of the stage is the same, so what is left is what the stage does to the fold
    let ratios: Vec<f32> = notch_freqs()
        .into_iter()
        .zip(&narrow.tones)
        .map(|(hz, at_0)| to_db(tone_rms(&widened(base, width), hz) / at_0))
        .collect();
    let mut sorted = ratios.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = sorted[sorted.len() / 2];
    let notch_db = sorted[0] - median;
    Scorecard {
        fold_db: fold_w - fold_0,
        stereo_db: stereo_w - stereo_0,
        low_correlation,
        wide_correlation,
        notch_db,
    }
}

#[test]
fn test_width_keeps_the_scorecard_at_every_setting() {
    // The improvement loop's scorecard (#614), with the full-Width correlation bound of the
    // spec's Question 1 (under 0.45, both level rules kept)
    for base in amps() {
        let narrow = Narrow::of(&base);
        for width in WIDTHS {
            let card = scorecard(&base, &narrow, width);
            let at = format!("{:?} at Width {:.1}", base.amp, width * 10.0);
            assert!(card.fold_db.abs() < 1.0, "{at}: mono fold {:.2} dB", card.fold_db);
            assert!(card.stereo_db.abs() < 0.5, "{at}: stereo {:.2} dB", card.stereo_db);
            assert!(card.notch_db > -3.0, "{at}: a notch of {:.2} dB", card.notch_db);
            assert!(card.low_correlation > 0.95, "{at}: low {:.3}", card.low_correlation);
            if width == 1.0 {
                assert!(card.wide_correlation < 0.45, "{at}: wide {:.3}", card.wide_correlation);
            }
            if width == 0.0 {
                assert!(card.wide_correlation > 0.9999, "{at}: {:.5}", card.wide_correlation);
            }
        }
    }
}

#[test]
fn test_width_off_leaves_the_chain_as_it_was_and_a_mono_layout_never_hears_it() {
    let guitar = &guitar()[..48_000];
    for base in amps() {
        let with_effects = with_default_effects(base);
        // Off, the pair is the chain's pair as it was: with no stereo effect the two channels
        // are the same to the bit, and each is the mono layout's channel
        let (l, r) = run_stereo(&base, guitar, SAMPLE_RATE);
        assert!(l.iter().zip(&r).all(|(a, b)| a.to_bits() == b.to_bits()));
        let mono = run(&base, guitar, SAMPLE_RATE);
        assert!(l.iter().zip(&mono).all(|(a, b)| a.to_bits() == b.to_bits()));
        // Under the Off mark is Off
        let (l_off, r_off) = run_stereo(&widened(&with_effects, 0.005), guitar, SAMPLE_RATE);
        let (l_0, r_0) = run_stereo(&with_effects, guitar, SAMPLE_RATE);
        assert!(l_off.iter().zip(&l_0).all(|(a, b)| a.to_bits() == b.to_bits()));
        assert!(r_off.iter().zip(&r_0).all(|(a, b)| a.to_bits() == b.to_bits()));
        // A mono layout skips the stage: full Width is Width Off there
        for settings in [base, with_effects] {
            let wide = run(&widened(&settings, 1.0), guitar, SAMPLE_RATE);
            let off = run(&settings, guitar, SAMPLE_RATE);
            assert!(wide.iter().zip(&off).all(|(a, b)| a.to_bits() == b.to_bits()));
        }
        // And turned up it does make the pair two
        let (l, r) = run_stereo(&widened(&base, 1.0), guitar, SAMPLE_RATE);
        assert!(correlation(&l, &r) < 0.9, "{:?}", base.amp);
    }
}

#[test]
fn test_turning_width_glides_with_no_click_at_either_end_of_the_dial() {
    // Width jumped from one end of the dial to the other halfway through a held note glides
    // there: no step larger than the note's own at either Width, at 44.1 and 192 kHz
    for sample_rate in [44100.0, 192000.0] {
        let len = (0.4 * sample_rate) as usize;
        let note = sine(330.0, HELD_NOTE, sample_rate, len);
        let base = AmpSettings { gate_on: false, ..with_amp(Amp::Clear, 0.3) };
        let at = len / 2;
        let window = at..at + (0.05 * sample_rate) as usize;
        for (from, to) in [(0.0, 1.0), (1.0, 0.0)] {
            let mut chain = new_chain(sample_rate);
            let (mut left, mut right) = (note.clone(), note.clone());
            for (start, (l, r)) in left.chunks_mut(BLOCK).zip(right.chunks_mut(BLOCK)).enumerate() {
                let width = if start * BLOCK < at { from } else { to };
                chain.process(&widened(&base, width), l, Some(r));
            }
            let steady = |width: f32| {
                let (l, r) = run_stereo(&widened(&base, width), &note, sample_rate);
                largest_step(&l[window.clone()]).max(largest_step(&r[window.clone()]))
            };
            let own = steady(from).max(steady(to));
            for channel in [&left, &right] {
                let step = largest_step(&channel[window.clone()]);
                assert!(
                    step <= own * 1.05,
                    "{sample_rate} Hz, Width {from} to {to}: a step of {step:.5}, the note's {own:.5}"
                );
            }
        }
    }
}

#[test]
fn test_the_tuner_silences_width_too() {
    let settings = AmpSettings { tuner_on: true, ..widened(&with_default_effects(amps()[1]), 1.0) };
    let (l, r) = run_stereo(&settings, &guitar()[..24_000], SAMPLE_RATE);
    assert!(l[2400..].iter().chain(&r[2400..]).all(|&x| x == 0.0));
}

/// The scorecard at every setting, and the gains it is built from:
///   cargo test -p amp --release width_report -- --ignored --nocapture
#[test]
#[ignore]
fn width_report() {
    println!(
        "Width (#612): a guitar through the amp for the levels, white noise for the correlations,"
    );
    println!("sines from 100 Hz to 8 kHz for the mono fold's deepest notch. Levels in dB against Width 0. 48 kHz");
    println!(
        "{:<8}{:>7}{:>8}{:>8}{:>10}{:>10}{:>14}{:>14}{:>10}",
        "amp", "width", "a", "g", "fold dB", "stereo dB", "corr <cut", "corr 1-5 kHz", "notch dB"
    );
    for base in amps() {
        let narrow = Narrow::of(&base);
        for width in WIDTHS {
            let card = scorecard(&base, &narrow, width);
            let (a, g) = gains(width);
            println!(
                "{:<8}{:>7.1}{:>8.3}{:>8.3}{:>10.2}{:>10.2}{:>14.3}{:>14.3}{:>10.2}",
                format!("{:?}", base.amp),
                width * 10.0,
                a,
                g,
                card.fold_db,
                card.stereo_db,
                card.low_correlation,
                card.wide_correlation,
                card.notch_db
            );
        }
    }
    // The stage's own cost, alone, on two seconds of noise in pieces of `CHUNK`: the fastest of
    // seven runs, at Off (a branch) and at 10
    println!();
    println!("The Width stage alone, ns per stereo sample (fastest of seven runs)");
    for sample_rate in [48000.0, 96000.0, 192000.0] {
        let len = (2.0 * sample_rate) as usize;
        let (left, right) = (noise(8, len), noise(9, len));
        let time = |width: f32| {
            (0..7)
                .map(|_| {
                    let mut widener = crate::width::Widener::new();
                    widener.set_sample_rate(sample_rate);
                    widener.set_width(width, 0);
                    let (mut l, mut r) = (left.clone(), right.clone());
                    let start = Instant::now();
                    for (l, r) in l.chunks_mut(CHUNK).zip(r.chunks_mut(CHUNK)) {
                        widener.process(l, r);
                    }
                    std::hint::black_box((&l, &r));
                    start.elapsed().as_secs_f64() * 1e9 / len as f64
                })
                .fold(f64::MAX, f64::min)
        };
        let (off, on) = (time(0.0), time(1.0));
        let share = on * 1e-9 * sample_rate as f64 * 100.0;
        println!("{sample_rate:>8} Hz: Off {off:>6.2} ns, Width 10 {on:>6.2} ns ({share:.2} % of real time)");
    }
}
