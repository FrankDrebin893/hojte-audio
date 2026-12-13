//! The faults of the amp's picture, counted state by state for the look track (`tracks/look/README.md`):
//! `cargo test -p amp --lib audit_report -- --ignored --nocapture` prints one `AUDIT` line a state
//!. The states are the ones the snapshot tests draw: the
//! window at its default size and its smallest, the update line, a second amp, the wah, the tuner,
//! the metronome, the looper, the settings and audio plates, the preset plate, an amp and a cabinet
//! drawer, and the More side of two pedals, each at the window's default and at its smallest where it has both.
use super::*;
use suite_common::ui::audit;
use suite_common::ui::snapshot::newer_version;

fn report(state: &str, harness: &mut Harness) {
    audit::report("amp", state, harness);
}

#[test]
#[ignore = "a report, run by tracks/look/score.sh"]
fn audit_report() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let default_height = (WINDOW_HEIGHT as f32 * DEFAULT_ZOOM).round() as u32;

    // The window as it opens, at the design size, at the default zoom and at the smallest
    report("default", &mut harness_of(&params, &setter, None, |_| {}));
    report(
        "default_zoom",
        &mut line_harness(DEFAULT_WIDTH, default_height, &params, &setter, 0.0).0,
    );
    report("smallest", &mut line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 0.0).0);

    // The update line: its own harness, as the snapshot test draws it
    {
        let lamp_reading = LampReading::new();
        let cab_loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
        let update = newer_version();
        let view = Rc::new(RefCell::new(fresh_view(&params, &lamp_reading)));
        let tuner = TunerReading::new();
        let mut harness = pedal_harness(WINDOW_WIDTH, WINDOW_HEIGHT, {
            let (setter, params) = (&setter, &params);
            move |ctx| {
                let shared = Shared {
                    tuner: &tuner,
                    lamp_reading: &lamp_reading,
                    beats: &BeatReading::default(),
                    looper: &test_looper(),
                    midi: &test_midi(),
                    cab_loader: &cab_loader,
                    load_cabinet: &|| {},
                    audio_host: None,
                    update: &update,
                    audio: None,
                    more: test_more(),
                };
                draw(ctx, setter, params, &mut view.borrow_mut(), &shared);
            }
        });
        report("update", &mut harness);
    }

    // Other lanes and pedals
    let dual = GuitarAmpParams {
        amp: EnumParam::new("Amp", Amp::Thunder),
        amp2_on: BoolParam::new("Amp 2", true),
        ..GuitarAmpParams::default()
    };
    dual.cabinet_second.put(crate::amp::model::speaker_index("1x15-deep"));
    report("dual", &mut harness_of(&dual, &setter, None, |_| {}));
    let wah = GuitarAmpParams {
        wah_on: BoolParam::new("Wah", true),
        wah_mode: EnumParam::new("Wah Mode", WahMode::Auto),
        wah_pedal: crate::dial_param("Wah Pedal", 1.0),
        ..GuitarAmpParams::default()
    };
    report("wah", &mut harness_of(&wah, &setter, None, |_| {}));
    let tuner = GuitarAmpParams {
        tuner_on: BoolParam::new("Tuner", true).non_automatable(),
        ..GuitarAmpParams::default()
    };
    report("tuner", &mut harness_of(&tuner, &setter, Some(81.0), |_| {}));
    let metronome = GuitarAmpParams {
        metronome_on: BoolParam::new("Metronome", true),
        metronome_sync: BoolParam::new("Metronome Sync", true),
        metronome_time_sig: EnumParam::new("Metronome Time Signature", TimeSignature::SixEight),
        metronome_sound: EnumParam::new("Metronome Sound", Sound::Click),
        metronome_out: EnumParam::new("Metronome Output", ClickOut::Separate),
        ..GuitarAmpParams::default()
    };
    report(
        "metronome",
        &mut harness_of(&metronome, &setter, None, |view| view.plate = Some(Open::Metronome)),
    );

    // The looper, playing
    let rate = 48_000;
    loop_shows(LoopState::Playing, 10 * rate, 10 * rate * 3 / 10, 40 * rate);
    report(
        "looper",
        &mut harness_of(&params, &setter, None, |view| view.plate = Some(Open::Looper)),
    );
    loop_shows(LoopState::Empty, 0, 0, 40 * rate);

    // The plates under the strip
    report(
        "settings",
        &mut harness_of(&params, &setter, None, |view| view.plate = Some(Open::Settings(None))),
    );
    {
        let machine = TwoInterfaces;
        let prefs = Prefs {
            backend: "alsa".into(),
            input_device: Some("Scarlett 2i2 USB".into()),
            input_channel: 3,
            midi_input: Some("FCB1010 USB MIDI".into()),
            midi_channel: 3,
            ..Prefs::default()
        };
        let mut harness = harness_with(&params, &setter, None, Some(&machine), |view| {
            view.plate = Some(Open::Settings(Some(AudioChoice::open(&machine, prefs))));
        });
        report("audio_panel", &mut harness);
    }
    {
        let _folder = FOLDER_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        no_presets_folder();
        report("presets", &mut harness_of(&params, &setter, None, presets_open));
    }

    // The drawers
    let (mut harness, view) = bank_harness(&params, &setter);
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(0, drawer::What::Amp));
    harness.run_ok();
    harness.run_ok();
    report("amp_drawer", &mut harness);
    drop(harness);
    with_cabinet_files("audit-drawer", &["alpha.wav", "room mic.wav"], || {
        let (mut harness, view) = bank_harness(&params, &setter);
        open_cabinet_drawer(&view, &mut harness, 0);
        report("cabinet_drawer", &mut harness);
    });

    // The More side of two pedals, over the line at a zoom of 0.8 and at the smallest window
    let _lists = list_drive_and_comp();
    let more = GuitarAmpParams::default();
    let (chain, drive, comp) = two_of_each();
    more.chain.put(chain);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &more, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(drive).turned(comp);
    harness.run_ok();
    report("more", &mut harness);
    drop(harness);
    let (mut harness, view) = line_harness(MIN_WIDTH, MIN_HEIGHT, &more, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(drive);
    harness.run_ok();
    report("more_smallest", &mut harness);
}
