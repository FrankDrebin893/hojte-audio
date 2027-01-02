use super::*;
use crate::test_util::*;

const RATE: f32 = 48_000.0;

fn swell(rise: f32, sens: f32) -> SwellSettings {
    SwellSettings { on: true, rise, sens, level: 0.5 }
}

/// Samples in `ms`
fn samples(ms: f32, rate: f32) -> usize {
    (ms * 0.001 * rate).round() as usize
}

/// Notes of a guitar at the seconds and frequencies of `notes`, each at the share of full scale
/// it names, and ringing on under the next: notes on strings of their own
fn picked(notes: &[(f32, f32, f32)], seconds: f32, rate: f32) -> Vec<f32> {
    let mut guitar = vec![0.0; (seconds * rate) as usize];
    for (index, &(at, freq, level)) in notes.iter().enumerate() {
        let from = (at * rate) as usize;
        let mut note = pluck(freq, Pluck::OPEN, 1 + index as u32, rate, guitar.len() - from);
        let scale = level / peak(&note);
        note.iter_mut().for_each(|sample| *sample *= scale);
        for (sample, note) in guitar[from..].iter_mut().zip(note) {
            *sample += note;
        }
    }
    guitar
}

/// A pedal that is switched on, for pieces of `zone`
fn new_swell(settings: &SwellSettings, zone: Zone, rates: Rates) -> Swell {
    let mut pedal = Swell::new();
    pedal.set_sample_rate(rates);
    pedal.set_up(zone, rates);
    pedal.tell(Some(settings), zone, 0, true);
    pedal
}

/// `signal` through the pedal, which hears `guitar` as it goes: behind the cabinet at the host's
/// rate, in pieces of `piece` samples
fn back(
    settings: SwellSettings,
    guitar: &[f32],
    signal: &[f32],
    rate: f32,
    piece: usize,
) -> Vec<f32> {
    let mut pedal = new_swell(&settings, Zone::Back, Rates { host: rate, oversampled: 4.0 * rate });
    let (mut left, mut right) = (signal.to_vec(), signal.to_vec());
    for ((guitar, left), right) in
        guitar.chunks(piece).zip(left.chunks_mut(piece)).zip(right.chunks_mut(piece))
    {
        pedal.hear(guitar, 0);
        pedal.process_back(&settings, left, right);
    }
    assert_eq!(left, right);
    left
}

/// The gain the pedal gives each sample while it hears `guitar`: what it makes of a constant.
/// The sample that was played at `t` leaves the pedal `HOLD_BACK_MS` later
fn gains(settings: SwellSettings, guitar: &[f32], rate: f32) -> Vec<f32> {
    back(settings, guitar, &vec![1.0; guitar.len()], rate, CHUNK)
}

/// A string at `freq` that is picked as loud as `level`, `seconds` of it
fn note(freq: f32, level: f32, seed: u32, seconds: f32, rate: f32) -> Vec<f32> {
    let mut note = pluck(freq, Pluck::OPEN, seed, rate, samples(1000.0 * seconds, rate));
    let scale = level / peak(&note);
    note.iter_mut().for_each(|sample| *sample *= scale);
    note
}

/// The moments in seconds at which the pedal takes the guitar for a new note: a pick, or whatever
/// comes up once it is shut
fn starts(sens: f32, guitar: &[f32], rate: f32) -> Vec<f32> {
    let mut follower = Follower::new();
    follower.set_sample_rate(rate);
    let mut starts = Vec::new();
    for (index, sample) in guitar.iter().enumerate() {
        let before = follower.moving;
        follower.follow(&swell(0.5, sens), &[*sample], &mut [0.0]);
        let now = follower.moving;
        let closing = |moving| matches!(moving, Move::Closing { .. });
        if closing(now) && !closing(before) || before == Move::Shut && now != Move::Shut {
            starts.push(index as f32 / rate);
        }
    }
    starts
}

/// The moments in seconds at which the gain reaches nothing
fn shuts(gains: &[f32], rate: f32) -> Vec<f32> {
    gains
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] > 1e-4 && pair[1] <= 1e-4)
        .map(|(index, _)| index as f32 / rate)
        .collect()
}

#[test]
fn test_settings_default_to_off_with_the_dials_in_the_middle() {
    let settings = SwellSettings::default();
    assert_eq!(settings, SwellSettings { on: false, rise: 0.5, sens: 0.5, level: 0.5 });
}

#[test]
fn test_off_leaves_the_signal_alone_also_once_it_has_faded() {
    let guitar = picked(&[(0.1, 196.0, 0.3), (0.5, 220.0, 0.3)], 1.0, RATE);
    let off = SwellSettings { on: false, ..swell(0.5, 0.5) };
    assert_eq!(back(off, &guitar, &guitar, RATE, CHUNK), guitar);

    // On for half of it
    let rates = Rates { host: RATE, oversampled: 4.0 * RATE };
    let mut pedal = new_swell(&swell(0.5, 0.5), Zone::Back, rates);
    let (mut left, mut right) = (guitar.clone(), guitar.clone());
    let half = guitar.len() / 2 / CHUNK;
    for (piece, ((heard, left), right)) in
        guitar.chunks(CHUNK).zip(left.chunks_mut(CHUNK)).zip(right.chunks_mut(CHUNK)).enumerate()
    {
        let settings = SwellSettings { on: piece < half, ..swell(0.5, 0.5) };
        pedal.tell(Some(&settings), Zone::Back, 0, false);
        pedal.hear(heard, 0);
        pedal.process_back(&settings, left, right);
    }
    let faded = half * CHUNK + samples(FADE_MS, RATE) + 1;
    assert_ne!(left[..half * CHUNK], guitar[..half * CHUNK]);
    assert_eq!(left[faded..], guitar[faded..]);
    assert_eq!(right[faded..], guitar[faded..]);
}

/// The pick is gone, and the note comes up over Rise
#[test]
fn test_a_note_fades_in_without_its_pick() {
    for rise in [0.0, 0.5, 1.0] {
        let guitar = picked(&[(0.5, 196.0, 0.3)], 2.9, RATE);
        let gains = gains(swell(rise, 0.5), &guitar, RATE);
        let after = |ms: f32| gains[samples(500.0 + HOLD_BACK_MS + ms, RATE)];
        // Half of Rise later most of the way is left, and some ms after Rise nothing is
        let half = after(0.5 * rise_ms(rise));
        assert!((0.01..0.2).contains(&half), "Rise {rise}: {half}");
        assert_eq!(after(rise_ms(rise) + 15.0), 1.0, "Rise {rise}");
        let up = samples(500.0 + HOLD_BACK_MS + 15.0, RATE);
        assert!(gains[up..].windows(2).all(|pair| pair[1] >= pair[0]), "Rise {rise}");
    }
}

const SIX_NOTES: [f32; 6] = [110.0, 146.8, 196.0, 246.9, 329.6, 440.0];

/// How soon the pedal is shut, for six strings picked in ten ways each: from silence nothing of
/// the pick gets by. Over another string, picked as loud half a second before (by then it rings
/// about 8 dB under the new one), it is shut 3 ms after the pick for nine in ten of them and 5 ms
/// after it for all it hears, which with Sens at 5 is all but one in sixty
#[test]
fn test_it_is_shut_when_the_pick_comes() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        for ringing in [0.0, 0.3] {
            let shut_after = |ms: f32, gains: &[f32]| {
                let pick = samples(500.0 + HOLD_BACK_MS, rate);
                peak(&gains[pick + samples(ms, rate)..pick + samples(ms + 5.0, rate)]) <= 0.01
            };
            let (mut at_once, mut soon, mut late) = (0, 0, 0);
            for freq in SIX_NOTES {
                for seed in 1..=10 {
                    let mut guitar = note(164.8, ringing, 40 + seed, 0.55, rate);
                    let picked = &mut guitar[samples(500.0, rate)..];
                    for (sample, note) in picked.iter_mut().zip(note(freq, 0.3, seed, 0.05, rate)) {
                        *sample += note;
                    }
                    let gains = gains(swell(0.5, 0.5), &guitar, rate);
                    at_once += shut_after(0.0, &gains) as usize;
                    soon += shut_after(3.0, &gains) as usize;
                    late += shut_after(5.0, &gains) as usize;
                }
            }
            assert!(late >= 59 && soon >= 54, "{rate} Hz over {ringing}: {soon}, {late} of 60");
            assert!(ringing > 0.0 || at_once == 60, "{rate} Hz from silence: {at_once} of 60");
        }
    }
}

/// Notes that follow each other faster are harder to tell apart, the one before them being still
/// loud: with Sens at 5 the pedal hears nine in ten of those 0.4 s apart, and with Sens at 9 of
/// those 0.3 s apart. (`swell_picks_report` prints the rest. These strings are picked without the
/// noise of a pick, and are harder to hear than those of a recording)
#[test]
fn test_it_hears_notes_that_follow_each_other() {
    for (apart, sens) in [(0.4, 0.5), (0.3, 0.9)] {
        for one_string in [false, true] {
            let heard = heard_of_sixty(apart, sens, one_string);
            assert!(heard >= 54, "{apart} s apart at Sens {sens}, {one_string}: {heard} of 60");
        }
    }
}

/// How many of sixty notes the pedal hears that are picked `apart` seconds after another as loud,
/// which rings on, or ends where the new one begins on `one_string`
fn heard_of_sixty(apart: f32, sens: f32, one_string: bool) -> usize {
    let mut heard = 0;
    for freq in SIX_NOTES {
        for seed in 1..=10 {
            let mut guitar = note(164.8, 0.3, 40 + seed, apart + 0.06, RATE);
            let (_, picked) = guitar.split_at_mut(samples(1000.0 * apart, RATE));
            for (sample, note) in picked.iter_mut().zip(note(freq, 0.3, seed, 0.06, RATE)) {
                *sample = if one_string { note } else { *sample + note };
            }
            let after = |&at: &f32| (-0.001..0.02).contains(&(at - apart));
            heard += starts(sens, &guitar, RATE).iter().any(after) as usize;
        }
    }
    heard
}

/// A new note shuts the pedal whatever still rings: another string, the same note on the same
/// string, and a note as loud as the one before it
#[test]
fn test_each_new_note_starts_from_nothing() {
    let times = [0.2, 0.6, 1.0, 1.4, 1.8];
    let scale = [196.0f32, 220.0, 261.6, 196.0, 329.6];
    let notes: Vec<_> = times.iter().zip(scale).map(|(&at, freq)| (at, freq, 0.25)).collect();
    let on_strings_of_their_own = picked(&notes, 2.2, RATE);
    // The same note again and again, each one ending the one before it
    let mut on_one_string = vec![0.0; on_strings_of_their_own.len()];
    for (index, at) in times.iter().enumerate() {
        let from = (at * RATE) as usize;
        let note = picked(&[(0.0, 196.0 + 0.01 * index as f32, 0.25)], 2.2 - at, RATE);
        on_one_string[from..from + note.len()].copy_from_slice(&note);
    }
    for guitar in [on_strings_of_their_own, on_one_string] {
        let gains = gains(swell(0.3, 0.5), &guitar, RATE);
        let shuts = shuts(&gains, RATE);
        assert_eq!(shuts.len(), times.len(), "{shuts:?}");
        for (shut, at) in shuts.iter().zip(times) {
            let late = (shut - at) * 1000.0;
            assert!((0.0..HOLD_BACK_MS + 3.0).contains(&late), "{at} s: {late} ms");
        }
    }
}

/// A held note is one note: vibrato, a low string whose periods are long, and a bend
#[test]
fn test_a_held_note_is_left_to_ring() {
    // Twelve harmonics of a string that is `cents` off `freq` as time goes
    let held = |freq: f32, cents: &dyn Fn(f32) -> f32| -> Vec<f32> {
        let mut phase = 0.0f32;
        (0..(2.0 * RATE) as usize)
            .map(|index| {
                let t = index as f32 / RATE;
                phase = (phase + freq * (cents(t) / 1200.0).exp2() / RATE).fract();
                // Struck in two milliseconds, and dying away
                let level = 0.2 * (t / 0.002).min(1.0) * (-t / 1.5).exp();
                let harmonic = |n: f32| (std::f32::consts::TAU * n * phase).sin() / n;
                level * (1..=12).map(|n| harmonic(n as f32)).sum::<f32>()
            })
            .collect()
    };
    let mut sounds: Vec<_> = [41.2, 61.7, 82.4, 110.0]
        .map(|freq| (format!("{freq} Hz, still"), held(freq, &|_| 0.0)))
        .into();
    for freq in [146.8, 246.9, 392.0, 659.3] {
        for (times, wide) in [(4.0, 30.0), (5.5, 50.0), (7.0, 50.0), (5.5, 100.0)] {
            let vibrato = |t: f32| wide * (std::f32::consts::TAU * times * t).sin();
            let name = format!("{freq} Hz, {wide} cents {times} times a second");
            sounds.push((name, held(freq, &vibrato)));
        }
        for (cents, seconds) in [(100.0, 0.08), (200.0, 0.15), (300.0, 0.3)] {
            let bend = |t: f32| ((t - 0.5) / seconds).clamp(0.0, 1.0) * cents;
            sounds.push((format!("{freq} Hz, bent {cents} cents"), held(freq, &bend)));
        }
    }
    for (name, guitar) in sounds {
        for sens in [0.0, 0.5, 0.7, 0.9] {
            let starts = starts(sens, &guitar, RATE);
            assert!(starts.iter().all(|&at| at < 0.03), "{name} at Sens {sens}: {starts:?}");
        }
    }
}

/// Neither do two strings that are picked together, a little apart, and beat 1 to 8 times a
/// second, with Sens up to 7. (With Sens at 8 and 9 about one pair in a hundred does, seconds
/// after the pick)
#[test]
fn test_strings_that_beat_are_left_to_ring() {
    for freq in [82.4, 98.0, 110.0, 146.8, 196.0, 246.9, 329.6, 440.0] {
        for (seed, beats) in [1.0, 2.0, 3.0, 5.0, 8.0].into_iter().enumerate() {
            let seed = 1 + seed as u32;
            let mut guitar = note(freq, 0.2, seed, 3.0, RATE);
            let other = note(freq + beats, 0.2, 20 + seed, 3.0, RATE);
            guitar.iter_mut().zip(other).for_each(|(sample, other)| *sample += other);
            for sens in [0.0, 0.5, 0.7] {
                let starts = starts(sens, &guitar, RATE);
                let name = format!("{freq} Hz, {beats} Hz at Sens {sens}");
                assert!(starts.iter().all(|&at| at < 0.03), "{name}: {starts:?}");
            }
        }
    }
}

/// Sens is how softly a string can be picked and still start a new note, over one that rings
#[test]
fn test_sens_finds_softer_picks() {
    let found = |sens: f32, level: f32| {
        let guitar = picked(&[(0.2, 196.0, 0.4), (1.2, 329.6, level)], 1.6, RATE);
        let gains = gains(swell(0.2, sens), &guitar, RATE);
        !shuts(&gains[samples(1100.0, RATE)..], RATE).is_empty()
    };
    let softest = |sens: f32| {
        (0..40)
            .map(|step| db_to_gain(-step as f32 - 8.0))
            .take_while(|&level| found(sens, level))
            .count()
    };
    let (low, middle, high) = (softest(0.0), softest(0.5), softest(1.0));
    assert!(low < middle && middle < high && high >= low + 5, "{low} {middle} {high}");
}

/// When the strings are still, the pedal shuts, and what comes up from silence without a pick, as
/// a slide or a tap does, fades in too
#[test]
fn test_it_shuts_when_the_guitar_goes_quiet_and_fades_in_what_comes_next() {
    let mut guitar = picked(&[(0.2, 196.0, 0.3)], 3.0, RATE);
    let stop = samples(1000.0, RATE);
    for (index, sample) in guitar[stop..].iter_mut().enumerate() {
        *sample *= (-(index as f32) / (0.01 * RATE)).exp();
    }
    // From 2 s on a tone that takes 0.3 s to come: no pick in it
    for (index, sample) in guitar.iter_mut().enumerate() {
        let t = index as f32 / RATE;
        *sample +=
            0.2 * ((t - 2.0) / 0.3).clamp(0.0, 1.0) * (std::f32::consts::TAU * 220.0 * t).sin();
    }
    let gains = gains(swell(0.4, 0.5), &guitar, RATE);
    let at = |seconds: f32| gains[(seconds * RATE) as usize];
    assert_eq!(at(0.99), 1.0);
    // Not before it has been quiet for a while, and not at once
    assert_eq!(at(1.05), 1.0);
    assert!((0.1..0.99).contains(&at(1.0 + 0.1 + 0.001 * (QUIET_MS + 0.4 * FALL_MS))));
    assert_eq!(at(1.6), 0.0);
    assert_eq!(at(1.99), 0.0);
    assert!((0.0..0.1).contains(&at(2.06)), "{}", at(2.06));
    assert_eq!(at(2.5), 1.0);
}

#[test]
fn test_level_is_unity_at_five_and_spans_twelve_db_each_way() {
    let guitar = picked(&[(0.1, 196.0, 0.3)], 1.0, RATE);
    let last = |level: f32| {
        let settings = SwellSettings { level, ..swell(0.2, 0.5) };
        *gains(settings, &guitar, RATE).last().unwrap()
    };
    assert_eq!(last(0.5), 1.0);
    assert!((to_db(last(0.0)) + 12.0).abs() < 0.01);
    assert!((to_db(last(1.0)) - 12.0).abs() < 0.01);
}

#[test]
fn test_output_does_not_depend_on_block_size() {
    let guitar = picked(&[(0.05, 196.0, 0.3), (0.3, 220.0, 0.3)], 0.6, RATE);
    let whole = back(swell(0.3, 0.5), &guitar, &guitar, RATE, CHUNK);
    for piece in [1, 7, 31] {
        assert_eq!(back(swell(0.3, 0.5), &guitar, &guitar, RATE, piece), whole, "{piece}");
    }
}

/// A note comes up as fast at every sample rate, and in front of the amp, where the pedal runs
/// oversampled, as behind it
#[test]
fn test_times_are_the_same_at_every_rate_and_in_both_places() {
    let half = |gains: &[f32], rate: f32| {
        let from = samples(150.0, rate);
        let at = gains[from..].iter().position(|&gain| gain >= 0.5).unwrap();
        (from + at) as f32 / rate * 1000.0 - 100.0 - HOLD_BACK_MS
    };
    let settings = swell(0.5, 0.5);
    let expected = rise_ms(0.5) * 0.5f32.powf(1.0 / RISE_POWER);
    for rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
        let guitar = picked(&[(0.1, 196.0, 0.3)], 0.6, rate);
        let behind = half(&gains(settings, &guitar, rate), rate);
        // The pick has to be heard and the pedal shut first
        let late = behind - expected;
        assert!((0.0..7.0).contains(&late), "{rate}: {behind} ms, not {expected}");

        let factor = if rate < 88_200.0 { 4 } else { 2 };
        let oversampled = rate * factor as f32;
        let mut pedal = new_swell(&settings, Zone::Front, Rates { host: rate, oversampled });
        let mut signal = vec![1.0; guitar.len() * factor];
        for (guitar, signal) in guitar.chunks(CHUNK).zip(signal.chunks_mut(CHUNK * factor)) {
            pedal.hear(guitar, 0);
            pedal.process_front(&settings, signal);
        }
        let front = half(&signal, oversampled);
        assert!((front - behind).abs() < 0.1, "{rate}: {front} ms and {behind} ms");
    }
}

/// Behind a pedal that answers late the gain comes as much later
#[test]
fn test_it_waits_for_a_signal_that_is_late() {
    let guitar = picked(&[(0.1, 196.0, 0.3), (0.4, 246.9, 0.3)], 0.8, RATE);
    let settings = swell(0.3, 0.5);
    let now = gains(settings, &guitar, RATE);
    let rates = Rates { host: RATE, oversampled: 4.0 * RATE };
    for lag in [1, 700, samples(MOST_LAG_MS, RATE)] {
        let mut pedal = new_swell(&settings, Zone::Back, rates);
        let (mut left, mut right) = (vec![1.0; guitar.len()], vec![1.0; guitar.len()]);
        for ((guitar, left), right) in
            guitar.chunks(CHUNK).zip(left.chunks_mut(CHUNK)).zip(right.chunks_mut(CHUNK))
        {
            pedal.hear(guitar, lag);
            pedal.process_back(&settings, left, right);
        }
        let from = samples(20.0, RATE);
        for (late, now) in left[from + lag..].iter().zip(&now[from..]) {
            assert!((late - now).abs() < 1e-3, "{lag}: {late} {now}");
        }
    }
}

/// Neither a pick that shuts it nor the switch nor a dial makes a step in a note that sounds
#[test]
fn test_shutting_switching_and_dials_do_not_click() {
    let guitar = picked(&[(0.1, 196.0, 0.3), (0.5, 246.9, 0.3), (0.9, 196.0, 0.3)], 1.4, RATE);
    let tone = sine(110.0, 0.5, RATE, guitar.len());
    let rates = Rates { host: RATE, oversampled: 4.0 * RATE };
    let mut pedal = new_swell(&swell(0.1, 0.5), Zone::Back, rates);
    let (mut left, mut right) = (tone.clone(), tone.clone());
    for (piece, ((heard, left), right)) in
        guitar.chunks(CHUNK).zip(left.chunks_mut(CHUNK)).zip(right.chunks_mut(CHUNK)).enumerate()
    {
        // Another switch and other dials every 40 pieces, 27 ms
        let turn = piece / 40;
        let settings = SwellSettings {
            on: turn % 5 != 4,
            rise: [0.0, 1.0, 0.3][turn % 3],
            sens: [0.5, 1.0, 0.0][(turn / 2) % 3],
            level: [0.5, 0.0, 0.5, 0.8][turn % 4],
        };
        pedal.tell(Some(&settings), Zone::Back, 0, false);
        pedal.hear(heard, 0);
        pedal.process_back(&settings, left, right);
    }
    // The tone alone moves by 0.0072 a sample, by 0.014 at the highest level used. The steepest
    // the pedal does is to shut, from the tone's peak: 1.5 times in 2.5 ms
    let steepest = 1.5 * 0.5 * db_to_gain(0.6 * LEVEL_DB) / (SHUT_MS * 0.001 * RATE);
    let step = largest_step(&left);
    assert!(step < 0.015 + steepest, "{step}, steepest {steepest}");
}

#[test]
fn test_each_channel_keeps_its_own_sound() {
    let guitar = picked(&[(0.1, 196.0, 0.3)], 1.0, RATE);
    let settings = swell(0.1, 0.5);
    let mut pedal = new_swell(&settings, Zone::Back, Rates { host: RATE, oversampled: 4.0 * RATE });
    let mut left = sine(330.0, 0.3, RATE, guitar.len());
    let mut right = sine(440.0, 0.2, RATE, guitar.len());
    let dry = (left.clone(), right.clone());
    for ((guitar, left), right) in
        guitar.chunks(CHUNK).zip(left.chunks_mut(CHUNK)).zip(right.chunks_mut(CHUNK))
    {
        pedal.hear(guitar, 0);
        pedal.process_back(&settings, left, right);
    }
    // Once it is up, each one is itself, held back
    let (up, hold) = (samples(500.0, RATE), samples(HOLD_BACK_MS, RATE));
    assert_eq!(left[up..], dry.0[up - hold..guitar.len() - hold]);
    assert_eq!(right[up..], dry.1[up - hold..guitar.len() - hold]);
}

#[test]
fn test_output_is_bounded_and_finite_with_extreme_input() {
    let mut noise = Noise::new(7);
    let guitar: Vec<f32> = (0..samples(500.0, RATE))
        .map(|index| match (index / 2000) % 4 {
            0 => 1e6 * noise.next(),
            1 => 0.0,
            2 => 1e-30,
            _ => 100.0,
        })
        .collect();
    let settings = SwellSettings { level: 1.0, ..swell(0.0, 1.0) };
    let output = back(settings, &guitar, &guitar, RATE, CHUNK);
    assert!(output.iter().all(|sample| sample.is_finite()));
    assert!(peak(&output) <= 4.0 * peak(&guitar));
}

/// When the pedal starts a new note in the recordings named in `AMP_INPUT_WAV` (a colon between
/// them), at Sens 0, 5 and 10, in seconds. Writes each recording through the pedal alone to
/// `target/renders` (`amp_swell_alone_<name>.wav`) and says what the pedal costs in front of the
/// amp, at the raised rate, and behind the cabinet. Ahead of that, how many of sixty made-up notes
/// it hears by how fast they follow each other
///   AMP_INPUT_WAV=<a.wav:b.wav> cargo test -p amp swell_picks_report -- --ignored --nocapture
#[test]
#[ignore]
fn swell_picks_report() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/renders");
    std::fs::create_dir_all(&dir).unwrap();
    for apart in [0.2, 0.3, 0.4, 0.5] {
        for one_string in [false, true] {
            let heard = [0.0, 0.5, 0.7, 0.9].map(|sens| heard_of_sixty(apart, sens, one_string));
            println!("{apart} s apart, one string {one_string}: {heard:?} at Sens 0, 5, 7, 9");
        }
    }
    for path in std::env::var("AMP_INPUT_WAV").expect("AMP_INPUT_WAV").split(':') {
        let (guitar, rate) = read_wav_mono(path);
        let rate = rate as f32;
        for sens in [0.0, 0.5, 1.0] {
            let picks = starts(sens, &guitar, rate);
            println!("{path} sens {sens} picks {picks:.3?}");
        }
        let settings = swell(0.5, 0.5);
        let share = |began: std::time::Instant| {
            100.0 * began.elapsed().as_secs_f32() / (guitar.len() as f32 / rate)
        };
        let began = std::time::Instant::now();
        let output = back(settings, &guitar, &guitar, rate, CHUNK);
        let behind = share(began);
        let mut pedal =
            new_swell(&settings, Zone::Front, Rates { host: rate, oversampled: 4.0 * rate });
        let mut block = [0.1; 4 * CHUNK];
        let began = std::time::Instant::now();
        for guitar in guitar.chunks(CHUNK) {
            pedal.hear(guitar, 0);
            pedal.process_front(&settings, &mut block[..4 * guitar.len()]);
        }
        println!("{path} costs {:.2} % of a core in front, {behind:.2} % behind", share(began));
        let name = std::path::Path::new(path).file_stem().unwrap().to_str().unwrap();
        write_wav(&dir.join(format!("amp_swell_alone_{name}.wav")), &[&output], rate as u32);
    }
}
