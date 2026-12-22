//! Undo and Redo of the last overdub (#611): the kept copy, filled as the head goes round.

use super::*;

pub(super) const RATE: f32 = 48_000.0;
pub(super) const FADE: usize = 240;
/// The loop's length in these tests, in samples
pub(super) const LEN: usize = 2400;

pub(super) fn tone(at: usize, hz: f32, amp: f32) -> f32 {
    amp * (std::f32::consts::TAU * hz * at as f32 / RATE).sin()
}

/// A looper that holds one second, with a loop of `LEN` samples of a 330 Hz tone playing in it
pub(super) fn with_loop() -> Looper {
    let mut looper = Looper::with_seconds(1.0);
    let control = looper.control();
    control.press();
    let mut left: Vec<f32> = (0..LEN).map(|i| tone(i, 330.0, 0.3)).collect();
    looper.process(&LooperSettings::default(), &mut left, None);
    control.press();
    looper.process(&LooperSettings::default(), &mut [0.0; 1], None);
    assert_eq!(looper.state(), State::Playing);
    looper
}

/// `size` samples through the looper, the live input being `live(position of the loop)`; what
/// comes out is returned
pub(super) fn run(looper: &mut Looper, size: usize, live: impl Fn(usize) -> f32) -> Vec<f32> {
    if size == 0 {
        return Vec::new();
    }
    let pos = looper.pos;
    let mut block: Vec<f32> = (0..size).map(|i| live((pos + i) % LEN)).collect();
    looper.process(&LooperSettings::default(), &mut block, None);
    block
}

pub(super) fn silence(_: usize) -> f32 {
    0.0
}

/// The overdub's own sound
pub(super) fn dub(at: usize) -> f32 {
    tone(at, 440.0, 0.2)
}

/// A second overdub's sound
pub(super) fn dub_two(at: usize) -> f32 {
    tone(at, 700.0, 0.15)
}

/// Plays on silent until the loop is about to start again
pub(super) fn to_the_start(looper: &mut Looper) {
    let left = (LEN - looper.pos) % LEN;
    run(looper, left, silence);
    assert_eq!(looper.pos, 0);
}

/// One whole pass of what the loop plays, taken from the start of the loop
pub(super) fn pass(looper: &mut Looper) -> Vec<f32> {
    to_the_start(looper);
    run(looper, LEN, silence)
}

/// Overdubs `samples` of `live` from where the loop is, then ends the overdub
pub(super) fn overdub(looper: &mut Looper, samples: usize, live: impl Fn(usize) -> f32) {
    looper.control().press();
    run(looper, 1, &live);
    run(looper, samples - 1, &live);
    looper.control().press();
}

/// The loop as it plays once a pass has gone by since whatever happened, so no fade is in it
pub(super) fn settled(looper: &mut Looper) -> Vec<f32> {
    run(looper, LEN + 2 * FADE, silence);
    pass(looper)
}

pub(super) fn max_step(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

#[test]
fn test_undo_takes_back_the_last_overdub_and_redo_puts_it_back() {
    let mut looper = with_loop();
    let control = looper.control();
    let base = pass(&mut looper);
    assert_eq!(control.track_take(0), Take::None);
    overdub(&mut looper, LEN, dub);
    let dubbed = settled(&mut looper);
    assert_ne!(dubbed, base);
    assert_eq!(control.track_take(0), Take::Undo);
    control.undo_track(0);
    assert_eq!(settled(&mut looper), base);
    assert_eq!(control.track_take(0), Take::Redo);
    control.undo_track(0);
    assert_eq!(settled(&mut looper), dubbed);
    assert_eq!(control.track_take(0), Take::Undo);
}

#[test]
fn test_undo_while_overdubbing_ends_it_and_takes_it_back() {
    let mut looper = with_loop();
    let control = looper.control();
    let base = pass(&mut looper);
    control.press();
    run(&mut looper, 1200, dub);
    assert_eq!(looper.state(), State::Overdubbing);
    control.undo_track(0);
    run(&mut looper, 1, dub);
    assert_eq!(looper.state(), State::Playing);
    assert_eq!(control.track_take(0), Take::Redo);
    assert_eq!(settled(&mut looper), base);
}

#[test]
fn test_undo_takes_back_only_the_last_of_two_overdubs() {
    let mut looper = with_loop();
    let control = looper.control();
    to_the_start(&mut looper);
    overdub(&mut looper, LEN, dub);
    let first = settled(&mut looper);
    overdub(&mut looper, LEN, dub_two);
    let second = settled(&mut looper);
    assert_ne!(first, second);
    control.undo_track(0);
    assert_eq!(settled(&mut looper), first);
    // One step only: the button now reads Redo
    assert_eq!(control.track_take(0), Take::Redo);
}

#[test]
fn test_undo_is_right_at_any_moment_after_an_overdub_shorter_than_a_loop() {
    let base = pass(&mut with_loop());
    // (how long the overdub runs, how long after its start the Undo comes)
    for (overdub_len, undo_at) in [
        (900, 900),
        (900, 901),
        (900, 1500),
        (900, LEN - 1),
        (900, LEN),
        (900, LEN + 1),
        (900, 2 * LEN + 77),
        (LEN, LEN),
        (LEN + 700, LEN + 701),
        (50, 60),
        (1500, 1500 + FADE / 2),
    ] {
        let mut looper = with_loop();
        to_the_start(&mut looper);
        looper.control().press();
        run(&mut looper, overdub_len, dub);
        looper.control().press();
        run(&mut looper, undo_at - overdub_len, silence);
        looper.control().undo_track(0);
        assert_eq!(settled(&mut looper), base, "overdub of {overdub_len}, Undo after {undo_at}");
    }
}

#[test]
fn test_an_overdub_straight_after_an_undo_keeps_the_undone_loop_under_it() {
    let base = pass(&mut with_loop());
    for gap in [0, 1, 300, 1200, LEN - 1, LEN + 5] {
        let mut looper = with_loop();
        let control = looper.control();
        to_the_start(&mut looper);
        overdub(&mut looper, LEN, dub);
        run(&mut looper, 500, silence);
        control.undo_track(0);
        run(&mut looper, gap.max(1), silence);
        // The next overdub starts while the copying of the first has not come round
        overdub(&mut looper, 2 * LEN, dub_two);
        let second = settled(&mut looper);
        assert_ne!(second, base);
        control.undo_track(0);
        assert_eq!(settled(&mut looper), base, "second overdub {gap} samples after the Undo");
        control.undo_track(0);
        assert_eq!(settled(&mut looper), second, "Redo after a gap of {gap}");
    }
}

#[test]
fn test_a_new_overdub_drops_the_redo() {
    let mut looper = with_loop();
    let control = looper.control();
    overdub(&mut looper, LEN, dub);
    run(&mut looper, 300, silence);
    control.undo_track(0);
    run(&mut looper, 300, silence);
    assert_eq!(control.track_take(0), Take::Redo);
    control.press();
    run(&mut looper, 10, silence);
    assert_eq!(control.track_take(0), Take::Undo);
}

#[test]
fn test_undo_does_nothing_with_nothing_overdubbed() {
    let control;
    {
        let mut looper = Looper::with_seconds(1.0);
        control = looper.control();
        // Empty
        control.undo_track(0);
        run(&mut looper, 100, silence);
        assert_eq!(control.track_take(0), Take::None);
        // Recording
        control.press();
        run(&mut looper, 1000, |i| tone(i, 330.0, 0.3));
        control.undo_track(0);
        run(&mut looper, 10, silence);
        assert_eq!(looper.state(), State::Recording);
        assert_eq!(control.track_take(0), Take::None);
        control.press();
        run(&mut looper, 1, silence);
    }
    // A fresh loop, and a pass of track 2
    let mut looper = with_loop();
    let control = looper.control();
    let base = pass(&mut looper);
    control.undo_track(0);
    assert_eq!(settled(&mut looper), base);
    assert_eq!(control.track_take(0), Take::None);
    to_the_start(&mut looper);
    control.press_track(1);
    run(&mut looper, LEN, |i| tone(i, 550.0, 0.2));
    assert_eq!(control.track_state(1), State::Playing);
    let with_two = pass(&mut looper);
    control.undo_track(1);
    assert_eq!(control.track_take(1), Take::None);
    assert_eq!(settled(&mut looper), with_two);
}

#[test]
fn test_undo_and_redo_do_not_click() {
    let mut looper = with_loop();
    let control = looper.control();
    let base = pass(&mut looper);
    overdub(&mut looper, LEN, dub);
    let dubbed = settled(&mut looper);
    let own = max_step(&base).max(max_step(&dubbed));
    // The fade moves from one version to the other in 5 ms: one step of it is the most it adds
    let allowed = own + 0.5 / FADE as f32;
    for round in 0..2 {
        for at in [0, 1, 700, 1500] {
            to_the_start(&mut looper);
            let mut out = run(&mut looper, at, silence);
            control.undo_track(0);
            out.extend(run(&mut looper, LEN, silence));
            assert!(
                max_step(&out) <= allowed,
                "round {round}, at {at}: step {} against {allowed}",
                max_step(&out)
            );
        }
    }
}

#[test]
fn test_undo_on_track_2_leaves_track_1_alone() {
    let mut looper = with_loop();
    let control = looper.control();
    to_the_start(&mut looper);
    control.press_track(1);
    run(&mut looper, LEN, |i| tone(i, 550.0, 0.2));
    to_the_start(&mut looper);
    let one_and_two = pass(&mut looper);
    // Overdub track 2, then take it back: track 1 and the pass of track 2 stay
    to_the_start(&mut looper);
    control.press_track(1);
    run(&mut looper, LEN, |i| tone(i, 880.0, 0.2));
    control.press_track(1);
    run(&mut looper, 1, silence);
    assert_eq!(control.track_take(1), Take::Undo);
    assert_eq!(control.track_take(0), Take::None);
    assert_ne!(settled(&mut looper), one_and_two);
    control.undo_track(1);
    assert_eq!(settled(&mut looper), one_and_two);
    assert_eq!(control.track_take(1), Take::Redo);
    assert_eq!(control.track_take(0), Take::None);
}

#[test]
fn test_clear_drops_the_undo() {
    let mut looper = with_loop();
    let control = looper.control();
    overdub(&mut looper, LEN, dub);
    run(&mut looper, 100, silence);
    assert_eq!(control.track_take(0), Take::Undo);
    control.clear_track(0);
    run(&mut looper, 2 * FADE, silence);
    assert_eq!(looper.state(), State::Empty);
    assert_eq!(control.track_take(0), Take::None);
    // Clearing track 1 empties the others, and their undo with it
    let mut looper = with_loop();
    let control = looper.control();
    to_the_start(&mut looper);
    control.press_track(1);
    run(&mut looper, LEN, |i| tone(i, 550.0, 0.2));
    to_the_start(&mut looper);
    overdub(&mut looper, LEN, dub);
    assert_eq!(control.track_take(1), Take::None);
    control.press_track(1);
    run(&mut looper, 10, silence);
    control.press_track(1);
    run(&mut looper, 10, silence);
    assert_eq!(control.track_take(1), Take::Undo);
    control.clear_track(0);
    run(&mut looper, 2 * FADE + 10, silence);
    assert_eq!(control.track_take(1), Take::None);
    assert_eq!(control.track_take(0), Take::None);
    // And a track's own Clear drops its undo
    let mut looper = with_loop();
    let control = looper.control();
    to_the_start(&mut looper);
    control.press_track(1);
    run(&mut looper, LEN, |i| tone(i, 550.0, 0.2));
    control.press_track(1);
    run(&mut looper, 10, silence);
    assert_eq!(control.track_take(1), Take::Undo);
    control.clear_track(1);
    run(&mut looper, 10, silence);
    assert_eq!(control.track_take(1), Take::None);
    assert_eq!(control.track_take(0), Take::None);
}
