//! Reverse (#611): a track that reads its loop backwards, in time with the others.

use super::undo_tests::{
    dub, max_step, overdub, pass, run, settled, silence, to_the_start, tone, with_loop, FADE, LEN,
};
use super::*;

/// The loop as it plays, read backwards
fn mirrored(x: &[f32]) -> Vec<f32> {
    x.iter().rev().copied().collect()
}

/// Two passes are the same sound to within rounding
fn same(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len());
    let worst = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
    assert!(worst < 1e-5, "differ by {worst}");
}

#[test]
fn test_reverse_plays_the_loop_backwards() {
    let mut looper = with_loop();
    let control = looper.control();
    let forward = pass(&mut looper);
    control.reverse_track(0);
    run(&mut looper, 1, silence);
    assert!(control.track_reversed(0));
    let backwards = settled(&mut looper);
    same(&backwards, &mirrored(&forward));
}

#[test]
fn test_reverse_twice_is_forward_and_in_time() {
    let mut looper = with_loop();
    let control = looper.control();
    let forward = pass(&mut looper);
    control.reverse_track(0);
    run(&mut looper, 3 * LEN + 77, silence);
    control.reverse_track(0);
    run(&mut looper, 5, silence);
    assert!(!control.track_reversed(0));
    for _ in 0..1000 {
        run(&mut looper, LEN, silence);
    }
    same(&settled(&mut looper), &forward);
}

#[test]
fn test_switching_reverse_does_not_click() {
    let mut looper = with_loop();
    let control = looper.control();
    let own = max_step(&pass(&mut looper));
    for moment in [0, 333, 1000, 2000] {
        run(&mut looper, moment, silence);
        control.reverse_track(0);
        let across = run(&mut looper, 3 * FADE, silence);
        // The two read positions are different sounds: the crossfade adds at most its own slope
        assert!(max_step(&across) <= own + 0.6 / FADE as f32 + 1e-4, "{moment}");
    }
}

#[test]
fn test_an_overdub_in_reverse_plays_backwards_when_forward_again() {
    let mut looper = with_loop();
    let control = looper.control();
    let base = pass(&mut looper);
    control.reverse_track(0);
    run(&mut looper, 1, silence);
    to_the_start(&mut looper);
    run(&mut looper, 1, silence);
    to_the_start(&mut looper);
    // The overdub runs over the head's positions 0 to LEN: it lands on the mirrored samples
    overdub(&mut looper, LEN, dub);
    control.reverse_track(0);
    let forward_again = settled(&mut looper);
    for (at, heard) in forward_again.iter().enumerate().take(LEN - 2 * FADE).skip(2 * FADE) {
        let expected = base[at] + dub(LEN - 1 - at);
        assert!((heard - expected).abs() < 1e-4, "{at}: {heard} against {expected}");
    }
}

#[test]
fn test_a_reversed_track_2_stays_in_time_with_track_1() {
    let mut looper = with_loop();
    let control = looper.control();
    to_the_start(&mut looper);
    control.press_track(1);
    run(&mut looper, LEN, |i| tone(i, 550.0, 0.2));
    // Track 1 muted: what is heard is track 2 alone
    control.stop_track(0);
    let two = settled(&mut looper);
    control.reverse_track(1);
    let two_backwards = settled(&mut looper);
    same(&two_backwards, &mirrored(&two));
    // Track 1 back, track 2 muted: track 1 alone, forward; then both: the sum, each its own way
    control.stop_track(0);
    control.stop_track(1);
    let one = settled(&mut looper);
    control.stop_track(1);
    let both = settled(&mut looper);
    let sum: Vec<f32> = one.iter().zip(&two_backwards).map(|(a, b)| a + b).collect();
    same(&both, &sum);
}

#[test]
fn test_reverse_set_while_recording_applies_once_it_plays() {
    let mut looper = Looper::with_seconds(1.0);
    let control = looper.control();
    control.reverse_track(0);
    run(&mut looper, 1, silence);
    assert!(control.track_reversed(0));
    control.press();
    let mut left: Vec<f32> = (0..LEN).map(|i| tone(i, 330.0, 0.3)).collect();
    looper.process(&LooperSettings::default(), &mut left, None);
    control.press();
    run(&mut looper, 1, silence);
    assert_eq!(looper.state(), State::Playing);
    let heard = settled(&mut looper);
    let recorded = looper.recorded().0.to_vec();
    same(&heard, &mirrored(&recorded));
}

#[test]
fn test_clear_sets_a_track_forward() {
    let mut looper = with_loop();
    let control = looper.control();
    control.reverse_track(0);
    run(&mut looper, 100, silence);
    assert!(control.track_reversed(0));
    control.clear_track(0);
    run(&mut looper, 4 * FADE, silence);
    assert_eq!(looper.state(), State::Empty);
    assert!(!control.track_reversed(0));
}

#[test]
fn test_undo_works_in_reverse() {
    let mut looper = with_loop();
    let control = looper.control();
    let base = pass(&mut looper);
    control.reverse_track(0);
    run(&mut looper, 10, silence);
    to_the_start(&mut looper);
    overdub(&mut looper, LEN, dub);
    let dubbed = settled(&mut looper);
    control.undo_track(0);
    same(&settled(&mut looper), &mirrored(&base));
    control.undo_track(0);
    same(&settled(&mut looper), &dubbed);
}

#[test]
fn test_turning_round_while_the_copy_is_pending_leaves_undo_right() {
    let base = pass(&mut with_loop());
    // An overdub of part of a loop, Reverse pressed (and pressed back) at several moments after it
    // while the head is still copying, then Undo: the loop is as it was, whichever way it is read
    for (dub_len, turn_after, undo_after) in
        [(600, 100, 300), (1200, 700, 50), (2000, 1500, 600), (300, 10, 1000), (2400, 2300, 100)]
    {
        for back in [false, true] {
            let mut looper = with_loop();
            let control = looper.control();
            to_the_start(&mut looper);
            overdub(&mut looper, dub_len, dub);
            run(&mut looper, turn_after, silence);
            control.reverse_track(0);
            run(&mut looper, undo_after, silence);
            if back {
                control.reverse_track(0);
                run(&mut looper, 20, silence);
            }
            control.undo_track(0);
            let heard = settled(&mut looper);
            if back {
                same(&heard, &base);
            } else {
                same(&heard, &mirrored(&base));
            }
        }
    }
}
