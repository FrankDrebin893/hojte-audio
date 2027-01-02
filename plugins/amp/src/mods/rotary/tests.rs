//! The Rotary by itself: how it turns, what that does to a sound, and what it must not do

use super::super::MAX_RATE_HZ;
use super::*;
use crate::test_util::*;
use std::time::Instant;
use suite_common::measure::click_db;

const HOST_RATE: f32 = 48_000.0;
/// What the amp makes of it, which the pedal in front of the amp is called at
const FRONT_RATE: f32 = 192_000.0;

const SLOW: RotarySettings = RotarySettings {
    on: true,
    fast: false,
    speed: 0.5,
    ramp: 0.5,
    depth: 0.5,
    horn: 0.5,
    drive: 0.0,
};
const FAST: RotarySettings = RotarySettings { fast: true, ..SLOW };
const OFF: RotarySettings = RotarySettings { on: false, ..FAST };

fn at(rate: f32, stereo: bool) -> Rotary {
    let mut pedal = Rotary::new();
    pedal.set_sample_rate(rate, stereo);
    pedal
}

/// `input` through the pedal in blocks: on one channel, or the same on two. Returns the channels
fn run(
    pedal: &mut Rotary,
    settings: &RotarySettings,
    input: &[f32],
    stereo: bool,
    block: usize,
) -> Vec<Vec<f32>> {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    for (left, right) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        if stereo {
            pedal.process_stereo(settings, left, right);
        } else {
            pedal.process_mono(settings, left);
        }
    }
    if stereo {
        vec![left, right]
    } else {
        vec![left]
    }
}

fn behind(settings: &RotarySettings, input: &[f32]) -> Vec<Vec<f32>> {
    run(&mut at(HOST_RATE, true), settings, input, true, 64)
}

/// The level of a tone of `freq_hz` in `signal` and how far its pitch is off it, in dB and cents,
/// every 2 ms: the signal turned down to zero hertz and smoothed
fn followed(signal: &[f32], freq_hz: f32, rate: f32) -> Vec<(f32, f32)> {
    let hop = (0.002 * rate) as usize;
    let mut low = [[0.0f64; 2]; 4];
    let coeff =
        1.0 - (-std::f64::consts::TAU * (0.1 * freq_hz as f64).min(150.0) / rate as f64).exp();
    let (mut found, mut last) = (Vec::new(), None::<f64>);
    for (index, &sample) in signal.iter().enumerate() {
        let angle = std::f64::consts::TAU * freq_hz as f64 * index as f64 / rate as f64;
        let mut value = [sample as f64 * angle.cos(), -(sample as f64) * angle.sin()];
        for stage in &mut low {
            for (state, value) in stage.iter_mut().zip(&mut value) {
                *state += coeff * (*value - *state);
                *value = *state;
            }
        }
        if index % hop == 0 {
            let phase = value[1].atan2(value[0]);
            let turned = last.map_or(0.0, |last| {
                (phase - last + 3.0 * std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI
            });
            last = Some(phase);
            let off_hz = turned / std::f64::consts::TAU / 0.002;
            let cents = 1200.0 * (1.0 + off_hz / freq_hz as f64).log2();
            let level = 2.0 * (value[0] * value[0] + value[1] * value[1]).sqrt();
            found.push((to_db(level as f32), cents as f32));
        }
    }
    found
}

/// How far the level (in dB) and the pitch (in cents) of a tone move behind the pedal, from the
/// lowest to the highest, over three turns
fn movement(settings: &RotarySettings, freq_hz: f32) -> (f32, f32) {
    movement_at(HOST_RATE, true, settings, freq_hz)
}

fn movement_at(rate: f32, stereo: bool, settings: &RotarySettings, freq_hz: f32) -> (f32, f32) {
    let seconds = if settings.fast { 1.0 } else { 4.5 };
    let tone = sine(freq_hz, 0.1, rate, (seconds * rate) as usize);
    let output = run(&mut at(rate, stereo), settings, &tone, stereo, 64);
    let heard = followed(&output[0], freq_hz, rate);
    let settled = &heard[75..];
    let span = |of: fn(&(f32, f32)) -> f32| {
        let (low, high) = settled
            .iter()
            .map(of)
            .fold((f32::MAX, f32::MIN), |(low, high), x| (low.min(x), high.max(x)));
        high - low
    };
    (span(|found| found.0), span(|found| found.1))
}

/// How much louder a recording is with the pedal than without, in LU
fn louder(settings: &RotarySettings, recording: &[f32]) -> f32 {
    let output = behind(settings, recording);
    loudness_lufs(&[&output[0], &output[1]], HOST_RATE)
        - loudness_lufs(&[recording, recording], HOST_RATE)
}

/// The share of a core the pedal takes, in front of the amp or behind the cabinet
fn cost(settings: &RotarySettings, stereo: bool) -> f64 {
    let (rate, block) = if stereo { (HOST_RATE, 64) } else { (FRONT_RATE, 128) };
    let input = at_rms_db(&guitar_di(rate)[..rate as usize], PEDAL_DI_DB);
    let mut pedal = at(rate, stereo);
    let mut best = f64::MAX;
    for _ in 0..4 {
        let start = Instant::now();
        std::hint::black_box(run(&mut pedal, settings, &input, stereo, block));
        best = best.min(start.elapsed().as_secs_f64());
    }
    100.0 * best / (input.len() as f64 / rate as f64)
}

/// A switched-off pedal is not there, and one that is switched off is gone when it has faded
#[test]
fn test_off_leaves_the_signal_alone() {
    for stereo in [false, true] {
        let input = pluck(196.0, Pluck::OPEN, 3, HOST_RATE, 24_000);
        for played in [false, true] {
            let mut pedal = at(HOST_RATE, stereo);
            if played {
                run(&mut pedal, &RotarySettings { drive: 1.0, ..FAST }, &input, stereo, 64);
                run(&mut pedal, &OFF, &input[..4800], stereo, 64);
            }
            for channel in run(&mut pedal, &OFF, &input, stereo, 64) {
                assert!(channel == input, "stereo {stereo}, played before {played}");
            }
        }
    }
}

/// Turns a second of the horn and the drum once they have settled, off the two rotors
fn speeds(settings: &RotarySettings, rate: f32) -> [f64; 2] {
    let mut pedal = at(rate, true);
    let silence = vec![0.0; rate as usize / 10];
    run(&mut pedal, settings, &silence, true, 64);
    let before = [pedal.horn.turn, pedal.drum.turn];
    run(&mut pedal, settings, &silence, true, 64);
    let after = [pedal.horn.turn, pedal.drum.turn];
    // A tenth of a second is less than a turn at the slow speed and may be more than one at the
    // fast: how many whole ones it was is taken from the speed it says it has
    std::array::from_fn(|rotor| {
        let said = [pedal.horn.hz, pedal.drum.hz][rotor];
        let turned = after[rotor] - before[rotor];
        10.0 * (turned + (0.1 * said - turned).round())
    })
}

/// The two speeds are a cabinet's, and Speed moves both of them by the same share
#[test]
fn test_it_turns_as_fast_as_the_dials_say() {
    let turning = |settings: &RotarySettings, expected: [f64; 2], name: &str| {
        for rate in [44_100.0, 48_000.0, 192_000.0] {
            for (found, expected) in speeds(settings, rate).into_iter().zip(expected) {
                assert!(
                    (found / expected - 1.0).abs() < 0.01,
                    "{name} at {rate} Hz: {found:.3} turns a second, not {expected:.3}"
                );
            }
        }
    };
    turning(&SLOW, [0.8, 0.67], "Slow");
    turning(&FAST, [6.7, 5.7], "Fast");
    turning(&RotarySettings { speed: 0.0, ..SLOW }, [0.8 / 1.7, 0.67 / 1.7], "Slow, Speed 0");
    turning(&RotarySettings { speed: 1.0, ..FAST }, [6.7 * 1.7, 5.7 * 1.7], "Fast, Speed 10");
}

/// Seconds the horn and the drum take to get 95 % of the way from one speed to the other
fn ramps(from: &RotarySettings, to: &RotarySettings) -> [f32; 2] {
    let mut pedal = at(HOST_RATE, true);
    let piece = [0.0; 480];
    run(&mut pedal, from, &piece, true, 64);
    let start = [pedal.horn.hz, pedal.drum.hz];
    let mut arrived = [None; 2];
    for hundredth in 1..4000 {
        run(&mut pedal, to, &piece, true, 64);
        for (number, rotor) in [&pedal.horn, &pedal.drum].into_iter().enumerate() {
            let way = (rotor.hz - start[number]) / (rotor.target_hz - start[number]);
            if way >= 0.95 && arrived[number].is_none() {
                arrived[number] = Some(0.01 * hundredth as f32);
            }
        }
        if let [Some(horn), Some(drum)] = arrived {
            return [horn, drum];
        }
    }
    panic!("It never gets to its speed: {arrived:?}");
}

/// The light horn is at its new speed in about a second and the heavy drum takes about four
/// times as long. Ramp makes both four times quicker or slower
#[test]
fn test_it_takes_its_time_from_one_speed_to_the_other() {
    let close = |found: [f32; 2], expected: [f32; 2], name: &str| {
        for (found, expected) in found.into_iter().zip(expected) {
            assert!(
                (found / expected - 1.0).abs() < 0.07,
                "{name}: {found:.2} s, not {expected:.2}"
            );
        }
    };
    close(ramps(&SLOW, &FAST), [1.05, 4.8], "Speeding up");
    close(ramps(&FAST, &SLOW), [1.65, 3.9], "Slowing down");
    let ramp = |settings: RotarySettings, ramp: f32| RotarySettings { ramp, ..settings };
    close(ramps(&ramp(SLOW, 0.0), &ramp(FAST, 0.0)), [0.26, 1.2], "Speeding up, Ramp 0");
    close(ramps(&ramp(SLOW, 1.0), &ramp(FAST, 1.0)), [4.2, 19.2], "Speeding up, Ramp 10");
}

/// The swirl: the horn moves the pitch and the level of the highs, the faster it turns the more
/// of the pitch. The drum moves the level of the lows and much less of their pitch. With Depth at 0
/// the cabinet stands still
#[test]
fn test_the_horn_bends_the_highs_and_the_drum_throbs() {
    let within = |found: f32, low: f32, high: f32, what: &str| {
        assert!((low..high).contains(&found), "{what}: {found:.1}, not {low} to {high}");
    };
    let (level, pitch) = movement(&FAST, 2500.0);
    within(level, 3.0, 9.0, "dB the horn moves, fast");
    within(pitch, 25.0, 45.0, "cents the horn moves, fast");
    let (level, slow_pitch) = movement(&SLOW, 2500.0);
    within(level, 3.0, 9.0, "dB the horn moves, slow");
    within(pitch / slow_pitch, 6.0, 11.0, "how much less the pitch moves when it is slow");
    let (level, pitch) = movement(&FAST, 330.0);
    within(level, 2.0, 5.0, "dB the drum moves, fast");
    within(pitch, 8.0, 20.0, "cents the drum moves, fast");

    let (level, pitch) = movement(&RotarySettings { depth: 1.0, ..FAST }, 2500.0);
    within(level, 10.0, 22.0, "dB the horn moves with Depth at 10");
    within(pitch, 80.0, 150.0, "cents the horn moves with Depth at 10");
    for freq_hz in [330.0, 2500.0] {
        let (level, pitch) = movement(&RotarySettings { depth: 0.0, ..FAST }, freq_hz);
        assert!(level < 0.1 && pitch < 0.1, "{freq_hz} Hz, Depth 0: {level} dB, {pitch} cents");
    }
}

/// The horn goes by one microphone before the other, and the drum the other way round
#[test]
fn test_the_drum_turns_against_the_horn() {
    // How much of a turn the left microphone hears the loudest moment before the right one
    let ahead = |freq_hz: f32, turns_hz: f32| {
        let rate = HOST_RATE;
        let tone = sine(freq_hz, 0.1, rate, (2.0 * rate) as usize);
        let at = |signal: &[f32]| {
            // Ten whole turns, without what the level is on the average
            let levels = &followed(signal, freq_hz, rate)[75..][..(5000.0 / turns_hz) as usize];
            let mean = levels.iter().map(|(level, _)| level).sum::<f32>() / levels.len() as f32;
            let (mut sin, mut cos) = (0.0, 0.0);
            for (index, (level, _)) in levels.iter().enumerate() {
                let angle = std::f32::consts::TAU * turns_hz * 0.002 * index as f32;
                sin += (level - mean) * angle.sin();
                cos += (level - mean) * angle.cos();
            }
            sin.atan2(cos) / std::f32::consts::TAU
        };
        let output = behind(&FAST, &tone);
        (at(&output[1]) - at(&output[0]) + 0.5).rem_euclid(1.0) - 0.5
    };
    let (horn, drum) = (ahead(3000.0, HORN_HZ[1]), ahead(200.0, DRUM_HZ[1]));
    assert!((0.1..0.3).contains(&horn), "The horn is {horn:.2} turns ahead on the left");
    assert!((-0.3..-0.1).contains(&drum), "The drum is {drum:.2} turns ahead on the left");
}

/// Wherever one of its dials stands, the others as they come, it is as loud as switched off within
/// 1 LU, and within 2 LU with Depth, Horn and Drive at any of their ends at once, at either speed
#[test]
fn test_it_is_about_as_loud_as_switched_off() {
    let recordings = [
        at_rms_db(&guitar_di(HOST_RATE), PEDAL_DI_DB),
        at_rms_db(&clean_di(HOST_RATE), PEDAL_DI_DB),
    ];
    let mut played = vec![("its defaults", SLOW)];
    for position in [0.0, 0.25, 0.5, 0.75, 1.0] {
        for speed in [SLOW, FAST] {
            played.extend([
                ("Depth", RotarySettings { depth: position, ..speed }),
                ("Horn", RotarySettings { horn: position, ..speed }),
                ("Drive", RotarySettings { drive: position.max(0.01), ..speed }),
                ("Speed", RotarySettings { speed: position, ..speed }),
            ]);
        }
    }
    let mut limits: Vec<_> = played.into_iter().map(|each| (each, 1.0)).collect();
    for corner in 0..16 {
        let end = |bit: u32| (corner >> bit & 1) as f32;
        let speed = if end(3) > 0.5 { FAST } else { SLOW };
        let settings = RotarySettings { depth: end(0), horn: end(1), drive: end(2), ..speed };
        limits.push((("the ends", settings), 2.0));
    }
    on_all_cores(limits, |((dial, settings), limit)| {
        for recording in &recordings {
            let louder = louder(&settings, recording);
            assert!(louder.abs() < limit, "{louder:+.2} LU, {dial} of {settings:?}");
        }
    });
}

/// Two microphones make it wide, and it is still there when they are summed
#[test]
fn test_it_is_wide_and_sums_to_mono() {
    let clean = clean_di(HOST_RATE);
    for (settings, alike) in [(FAST, 0.5..0.8), (RotarySettings { depth: 1.0, ..FAST }, 0.2..0.5)] {
        let output = behind(&settings, &clean);
        let found = correlation(&output[0], &output[1]);
        assert!(alike.contains(&found), "Left against right {found:.2}, not {alike:?}");
        let sum: Vec<f32> = output[0].iter().zip(&output[1]).map(|(l, r)| 0.5 * (l + r)).collect();
        let lost = loudness_lufs(&[&output[0]], HOST_RATE) - loudness_lufs(&[&sum], HOST_RATE);
        assert!(lost < 3.0, "The sum loses {lost:.1} LU, Depth {}", settings.depth);
    }
}

/// Horn is which of the two is heard: at 0 the highs are gone, at 10 the lows
#[test]
fn test_horn_goes_from_the_drum_to_the_horn() {
    let riff = at_rms_db(&guitar_di(HOST_RATE), PEDAL_DI_DB);
    let level = |horn: f32, freq_hz: f32| {
        let still = RotarySettings { horn, depth: 0.0, ..SLOW };
        let output = &behind(&still, &riff)[0];
        spectrum_level_db(output, HOST_RATE, 0.8 * freq_hz, 1.25 * freq_hz)
            - spectrum_level_db(&riff, HOST_RATE, 0.8 * freq_hz, 1.25 * freq_hz)
    };
    let lows = level(0.5, 200.0) - level(1.0, 200.0);
    let highs = level(0.5, 3000.0) - level(0.0, 3000.0);
    // What the other one has left of them is in there too
    assert!(lows > 12.0, "Horn at 10 takes {lows:.1} dB off the lows");
    assert!(highs > 12.0, "Horn at 0 takes {highs:.1} dB off the highs");
}

/// Drive is off at 0, which is clean, and grows from a little warmth to a growl
#[test]
fn test_drive_goes_from_clean_to_a_growl() {
    let distortion = |drive: f32| {
        let still = RotarySettings { depth: 0.0, drive, ..SLOW };
        let output = &behind(&still, &sine(220.0, 0.178, HOST_RATE, 24_000))[0][9600..];
        thd_db(output, HOST_RATE, 220.0)
    };
    let found = [0.0, 0.01, 0.25, 0.5, 0.75, 1.0].map(distortion);
    assert!(found[0] < -120.0, "{:.1} dB with Drive off", found[0]);
    assert!(found[1] < -50.0, "{:.1} dB with Drive at 0.1", found[1]);
    assert!(found.windows(2).all(|pair| pair[1] > pair[0]), "{found:?}");
    assert!((-25.0..-18.0).contains(&found[3]), "{:.1} dB with Drive at 5", found[3]);
    assert!(found[5] > -12.0, "{:.1} dB with Drive at 10", found[5]);
}

/// What the amplifier clips is at the frequencies it should be, in front of the amp, which raises
/// the rate, and behind the cabinet, where the pedal does it itself
#[test]
fn test_drive_does_not_alias() {
    let mut places = Vec::new();
    for freq_hz in [1245.0, 4186.0] {
        places.extend([176_400.0, 192_000.0, 384_000.0].map(|rate| (rate, false, freq_hz)));
        places.extend([44_100.0, 48_000.0, 88_200.0, 192_000.0].map(|rate| (rate, true, freq_hz)));
    }
    on_all_cores(places, |(rate, stereo, freq_hz)| {
        let len = (0.3 * rate) as usize;
        let note = sine(freq_hz, 0.178, rate, len);
        let still = RotarySettings { depth: 0.0, drive: 1.0, ..SLOW };
        let output = &run(&mut at(rate, stereo), &still, &note, stereo, 64)[0];
        let (_, aliasing) = fit_partials(&output[len / 3..], rate, &harmonics_of(freq_hz, rate));
        assert!(aliasing < -80.0, "{freq_hz} Hz at {rate} Hz, stereo {stereo}: {aliasing:.1} dB");
    });
}

/// Something on the pedal is switched or jumps from one end to the other again and again while a
/// low note goes on, at eight places in the note's wave each way: a switch at its zero crossings
/// only is a switch where nothing jumps
#[test]
fn test_nothing_clicks() {
    let wild = RotarySettings { depth: 1.0, ..FAST };
    let full = RotarySettings { drive: 1.0, ..wild };
    let off = |settings: RotarySettings| RotarySettings { on: false, ..settings };
    let changes: [(&str, RotarySettings, RotarySettings); 9] = [
        ("the switch", FAST, OFF),
        ("the switch with Depth at 10", wild, off(wild)),
        ("the switch with Drive", full, off(full)),
        ("Fast", FAST, SLOW),
        ("Depth", full, RotarySettings { depth: 0.0, ..full }),
        ("Horn", RotarySettings { horn: 0.0, ..FAST }, RotarySettings { horn: 1.0, ..FAST }),
        ("Drive", RotarySettings { drive: 1.0, ..FAST }, FAST),
        ("Speed", RotarySettings { speed: 0.0, ..FAST }, RotarySettings { speed: 1.0, ..FAST }),
        ("Ramp", RotarySettings { ramp: 0.0, ..FAST }, RotarySettings { ramp: 1.0, ..SLOW }),
    ];
    let low_e = 82.4;
    let played = [(HOST_RATE, true), (FRONT_RATE, false)]
        .into_iter()
        .flat_map(|place| changes.map(|change| (place, change)));
    on_all_cores(played, |((rate, stereo), (name, one, other))| {
        // Ten waves and five sixteenths of one
        let piece = (10.3125 * rate / low_e) as usize;
        let note = sine(low_e, 0.178, rate, 17 * piece);
        // A low note has next to nothing over 4 kHz, where a click is; the loudest that either
        // setting makes by itself (`Drive`'s harmonics) is what the change is held against
        let steady = [one, other].map(|settings| {
            let output = &run(&mut at(rate, stereo), &settings, &note, stereo, 64)[0];
            click_db(&output[(0.05 * rate) as usize..], rate)
        });
        let mut pedal = at(rate, stereo);
        let output: Vec<f32> = note
            .chunks(piece)
            .enumerate()
            .flat_map(|(index, piece)| {
                let settings = if index % 2 == 0 { one } else { other };
                run(&mut pedal, &settings, piece, stereo, 64).remove(0)
            })
            .collect();
        let (found, limit) = (click_db(&output, rate), steady[0].max(steady[1]).max(-75.0));
        assert!(found < limit + 3.0, "{name} at {rate} Hz: {found:.1} dB against {limit:.1}");
    });
}

#[test]
fn test_output_does_not_depend_on_the_block_size() {
    let input = guitar_di(HOST_RATE)[..24_000].to_vec();
    let settings = RotarySettings { drive: 0.6, ..FAST };
    for stereo in [false, true] {
        let whole = run(&mut at(HOST_RATE, stereo), &settings, &input, stereo, input.len());
        for block in [1, 7, 32, 64, 480] {
            let blocks = run(&mut at(HOST_RATE, stereo), &settings, &input, stereo, block);
            assert!(blocks == whole, "Blocks of {block}, stereo {stereo}");
        }
    }
}

// The rates it runs at: behind the cabinet the host's, and in front of the amp
const PLACES: [(f32, bool); 4] =
    [(44_100.0, true), (96_000.0, true), (192_000.0, true), (FRONT_RATE, false)];

/// The swirl is as deep whatever rate the host runs at, and for the one microphone in front of the
/// amp as for each of the two behind the cabinet
#[test]
fn test_it_moves_as_much_at_every_rate() {
    for freq_hz in [330.0, 1000.0, 2500.0] {
        let (level, pitch) = movement(&FAST, freq_hz);
        for (rate, stereo) in PLACES {
            let (found_level, found_pitch) = movement_at(rate, stereo, &FAST, freq_hz);
            assert!(
                (found_level - level).abs() < 0.5 && (found_pitch / pitch - 1.0).abs() < 0.1,
                "{freq_hz} Hz at {rate} Hz, stereo {stereo}: {found_level:.1} dB and \
                 {found_pitch:.1} cents, not {level:.1} and {pitch:.1}"
            );
        }
    }
}

/// It does the same to a tone whatever rate the host runs at and on either side of the amp, within
/// 0.3 dB and for its harmonics 1 dB
#[test]
fn test_it_is_the_same_cabinet_at_every_rate() {
    let tone = |rate: f32, stereo: bool, freq_hz: f32| {
        let note = sine(freq_hz, 0.178, rate, (0.4 * rate) as usize);
        let settings = RotarySettings { depth: 0.0, drive: 0.5, ..FAST };
        let output = &run(&mut at(rate, stereo), &settings, &note, stereo, 64)[0][note.len() / 2..];
        [(0.3, to_db(level_at(output, rate, freq_hz))), (1.0, thd_db(output, rate, freq_hz))]
    };
    for freq_hz in [82.5, 220.0, 800.0, 1900.0, 4500.0] {
        // The harmonics of the highest two are over what the lowest rates have
        let compared = if freq_hz < 1000.0 { 2 } else { 1 };
        for (rate, stereo) in PLACES {
            let expected = tone(HOST_RATE, true, freq_hz);
            let found = tone(rate, stereo, freq_hz);
            for ((within, found), (_, expected)) in found.into_iter().zip(expected).take(compared) {
                assert!(
                    (found - expected).abs() < within,
                    "{freq_hz} Hz at {rate} Hz, stereo {stereo}: {found:.2} dB, not {expected:.2}"
                );
            }
        }
    }
}

/// Its dials in every corner, for something far too loud and for silence
#[test]
fn test_output_is_bounded_and_silence_stays_silent() {
    let mut noise = Noise::new(5);
    let loud: Vec<f32> = (0..9600).map(|_| 8.0 * noise.next()).collect();
    let silence = vec![0.0; 9600];
    for corner in 0..64 {
        let dial = |bit: u32| (corner >> bit & 1) as f32;
        let settings = RotarySettings {
            on: true,
            fast: dial(0) > 0.5,
            speed: dial(1),
            ramp: dial(2),
            depth: dial(3),
            horn: dial(4),
            drive: dial(5),
        };
        for channel in behind(&settings, &loud) {
            assert!(channel.iter().all(|sample| sample.abs() < 60.0), "{settings:?}");
        }
        for channel in behind(&settings, &silence) {
            assert!(peak(&channel) < 1e-6, "{settings:?}: {}", peak(&channel));
        }
    }
}

#[test]
fn test_nothing_is_allocated_after_new() {
    let mut pedal = Rotary::new();
    let buffers = pedal.buffers();
    for (rate, stereo) in [(44_100.0, true), (MAX_RATE_HZ, false), (192_000.0, true)] {
        pedal.set_sample_rate(rate, stereo);
        run(&mut pedal, &RotarySettings { depth: 1.0, ..FAST }, &[0.1; 4096], stereo, 512);
    }
    assert_eq!(pedal.buffers(), buffers);
}

/// What the pedal does to tones and to playing, over its dials:
///   cargo test -p amp --profile optimised rotary_report -- --ignored --nocapture
#[test]
#[ignore]
fn rotary_report() {
    pin_thread();
    println!(
        "level (dB) and pitch (cents) from lowest to highest, of tones behind the cabinet, left"
    );
    let tones = [110.0, 330.0, 600.0, 1000.0, 1500.0, 2500.0, 4000.0];
    println!("{:<22}{}", "", tones.map(|hz| format!("{hz:>12.0} Hz")).join(""));
    for (name, settings) in [("Slow", SLOW), ("Fast", FAST)] {
        for depth in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let found = tones.map(|hz| movement(&RotarySettings { depth, ..settings }, hz));
            let found = found.map(|(db, cents)| format!("{db:>8.1}{cents:>7.1}")).join("");
            println!("{:<22}{found}", format!("{name}, Depth {:.1}", 10.0 * depth));
        }
    }
    let riff = at_rms_db(&guitar_di(HOST_RATE), PEDAL_DI_DB);
    let clean = at_rms_db(&clean_di(HOST_RATE), PEDAL_DI_DB);
    println!(
        "\nloudness against off (LU): a riff, clean playing; left against right; the mono sum"
    );
    let dial = |name: &str, set: fn(f32) -> RotarySettings| {
        for position in [0.0, 0.01, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0] {
            let settings = set(position);
            let output = behind(&settings, &clean);
            let sum: Vec<f32> =
                output[0].iter().zip(&output[1]).map(|(l, r)| 0.5 * (l + r)).collect();
            println!(
                "{:<22}{:>7.2}{:>7.2}{:>7.2}{:>7.2}",
                format!("{name} {:.1}", 10.0 * position),
                louder(&settings, &riff),
                louder(&settings, &clean),
                correlation(&output[0], &output[1]),
                loudness_lufs(&[&sum], HOST_RATE) - loudness_lufs(&[&clean], HOST_RATE),
            );
        }
    };
    dial("Depth", |depth| RotarySettings { depth, ..FAST });
    dial("Depth, slow", |depth| RotarySettings { depth, ..SLOW });
    dial("Horn", |horn| RotarySettings { horn, ..FAST });
    dial("Drive", |drive| RotarySettings { drive, ..FAST });
    dial("Speed", |speed| RotarySettings { speed, ..FAST });
    println!(
        "\nloudness against off (LU) with more than one dial away from 5: a riff, clean playing"
    );
    for (depth, horn, drive) in (0..18).map(|n| (n / 9, n / 3 % 3, n % 3)) {
        let at = |step: i32| 0.5 * step as f32;
        let (depth, horn, drive) = (at(2 * depth), at(horn), at(drive));
        let settings = RotarySettings { depth, horn, drive, ..FAST };
        println!(
            "Depth {:>4.1}  Horn {:>4.1}  Drive {:>4.1}{:>7.2}{:>7.2}",
            10.0 * depth,
            10.0 * horn,
            10.0 * drive,
            louder(&settings, &riff),
            louder(&settings, &clean),
        );
    }
    println!("\noctave bands 62 Hz to 8 kHz against off, a riff (dB)");
    for (name, settings) in [
        ("Fast", FAST),
        ("Depth 0", RotarySettings { depth: 0.0, ..FAST }),
        ("Horn 0", RotarySettings { horn: 0.0, ..FAST }),
        ("Horn 10", RotarySettings { horn: 1.0, ..FAST }),
        ("Drive 5", RotarySettings { drive: 0.5, ..FAST }),
        ("Drive 10", RotarySettings { drive: 1.0, ..FAST }),
    ] {
        let output = &behind(&settings, &riff)[0];
        let level = to_db(rms(output)) - to_db(rms(&riff));
        let (heard, off) = (band_levels_db(output, HOST_RATE), band_levels_db(&riff, HOST_RATE));
        let bands: Vec<String> =
            heard.iter().zip(&off).map(|(a, b)| format!("{:>7.1}", a - b + level)).collect();
        println!("{name:<12}{}", bands.join(""));
    }
    println!("\ndistortion of a held 220 Hz at -18 dBFS (dB)");
    for drive in [0.0, 0.01, 0.25, 0.5, 0.75, 1.0] {
        let still = RotarySettings { depth: 0.0, drive, ..SLOW };
        let output = &behind(&still, &sine(220.0, 0.178, HOST_RATE, 24_000))[0][9600..];
        println!("Drive {:>4.1}{:>8.1}", 10.0 * drive, thd_db(output, HOST_RATE, 220.0));
    }
    println!("\nshare of a core (%): in front of the amp, behind the cabinet");
    for (name, settings) in
        [("Drive Off", FAST), ("Drive 5", RotarySettings { drive: 0.5, ..FAST })]
    {
        println!("{name:<12}{:>6.2}{:>6.2}", cost(&settings, false), cost(&settings, true));
    }
}
