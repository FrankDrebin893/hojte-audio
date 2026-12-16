//! The A/B switch on the strip (#610): what a click on A, B and Copy does to the project's two
//! sides, and when the buttons are not there
use super::*;
use crate::ab_compare::{AbCompare, AbSide};
use crate::editor::ab_compare::{AB_A_X, AB_BUTTON_Y, AB_B_X, AB_COPY_X};
use crate::looper_preset::{RigSnapshot, SavedJam};
use crate::user_presets::tests::{as_one_edit, Host as Told};
use crate::user_presets::UserPreset;

fn button(x: f32) -> Pos2 {
    Pos2::new(x, AB_BUTTON_Y)
}

/// A rig with a sound away from the defaults and a factory preset on the strip
fn rig() -> GuitarAmpParams {
    let params =
        GuitarAmpParams { amp: EnumParam::new("Amp", Amp::Thunder), ..GuitarAmpParams::default() };
    params.preset.store(2, Ordering::Relaxed);
    params
}

/// The edits loading `sound` makes, to compare with what a click did
fn edits_of_loading(params: &GuitarAmpParams, sound: &UserPreset) -> Vec<(char, ParamPtr)> {
    let host = Told::default();
    sound.load(params, &ParamSetter::new(&host));
    let told = host.told.lock().unwrap().clone();
    told
}

#[test]
fn test_clicking_b_a_and_copy_switches_and_copies_the_sides() {
    let params = rig();
    let host = Told::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = bank_harness(&params, &setter);
    assert_eq!(AbSide::of(&params), AbSide::A);

    // B: the first time it is a copy of A, so nothing is set
    click(&mut harness, button(AB_B_X));
    assert_eq!(AbSide::of(&params), AbSide::B);
    assert!(host.told.lock().unwrap().is_empty(), "nothing heard changes");
    let a = RigSnapshot::capture(&params);
    assert_eq!(AbCompare::of(&params).other, Some(a.clone()));
    // B again: it plays already
    click(&mut harness, button(AB_B_X));
    assert!(host.told.lock().unwrap().is_empty());

    // A: A's sound is loaded as one edit
    click(&mut harness, button(AB_A_X));
    assert_eq!(AbSide::of(&params), AbSide::A);
    let told = host.told.lock().unwrap().clone();
    assert!(as_one_edit(&told));
    assert_eq!(told, edits_of_loading(&params, &a.sound));
    host.told.lock().unwrap().clear();

    // Copy: the other side is the live sound now, and nothing is set
    params.preset.store(4, Ordering::Relaxed);
    click(&mut harness, button(AB_COPY_X));
    assert_eq!(AbSide::of(&params), AbSide::A);
    assert_eq!(AbCompare::of(&params).other, Some(RigSnapshot::capture(&params)));
    assert!(host.told.lock().unwrap().is_empty());
}

// While the tuner is on its display takes the place of the preset display, and the buttons go
// with it: a click where they stand does nothing
#[test]
fn test_the_buttons_are_not_there_while_the_tuner_is_on() {
    let params =
        GuitarAmpParams { tuner_on: BoolParam::new("Tuner", true).non_automatable(), ..rig() };
    let host = Told::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = bank_harness(&params, &setter);
    for x in [AB_B_X, AB_COPY_X, AB_A_X] {
        click(&mut harness, button(x));
    }
    assert_eq!(AbCompare::of(&params), AbCompare::default());
    assert!(host.told.lock().unwrap().is_empty());
}

// While the looper's recording preset is on the rig, the switch does nothing: the looper puts
// its own snapshot back when the recording ends
#[test]
fn test_the_buttons_do_nothing_while_a_recording_preset_is_on_the_rig() {
    let params = rig();
    let mut jam = SavedJam::capture(&params);
    // Held for the whole test: the looper is not given up on while the harness draws
    jam.since = std::time::Instant::now() + std::time::Duration::from_secs(3600);
    *params.looper_jam.lock().unwrap() = Some(jam);
    let host = Told::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = bank_harness(&params, &setter);
    for x in [AB_B_X, AB_COPY_X, AB_A_X] {
        click(&mut harness, button(x));
    }
    assert_eq!(AbCompare::of(&params), AbCompare::default());
    assert!(host.told.lock().unwrap().is_empty());
}
