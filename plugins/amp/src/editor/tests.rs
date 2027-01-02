use super::*;
use crate::Amp;
#[cfg(target_os = "linux")]
use std::cell::RefCell;
#[cfg(target_os = "linux")]
use std::rc::Rc;
#[cfg(target_os = "linux")]
use suite_common::ui::snapshot::{pedal_harness, Harness, NoHost};

/// The tests that point the presets at a folder of their own, one at a time: the folder is
/// named in the environment, which every test shares
#[cfg(target_os = "linux")]
static FOLDER_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// The faults of the pictures, counted for the look track (`tests/audit.rs`)
#[cfg(target_os = "linux")]
mod audit;

// The strip's picture is compiled in and is what the strip is drawn with: a build without it is a
// build of other sources (`cargo xtask check-art` looks for it in the bundles)
#[test]
fn test_the_strip_is_drawn_with_its_art() {
    use nih_plug_egui::egui;

    // A PNG's width and height, in its header
    let side = |at: usize| {
        let bytes = ui::artwork::RACK_STRIP[at..at + 4].try_into().expect("four bytes");
        u32::from_be_bytes(bytes) as usize
    };
    let plate = [side(16), side(20)];
    let ctx = egui::Context::default();
    ui::install(&ctx);
    // What a graphics card takes at least, where egui assumes less
    let input = || egui::RawInput { max_texture_side: Some(8192), ..Default::default() };
    // The fonts take effect from the next frame on
    let _ = ctx.run(input(), |_| {});
    let output = ctx.run(input(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| ui::slim_strip(ui, strip_face()));
    });
    let drawn: Vec<_> =
        output.textures_delta.set.iter().map(|(_, delta)| delta.image.size()).collect();
    assert!(drawn.contains(&plate), "the strip has lost its art: {plate:?} is not in {drawn:?}");
}

#[cfg(target_os = "linux")]
thread_local! {
    /// The looper the window of this test reads: empty until a test shows another state
    static LOOPER: Arc<LooperControl> = Arc::new(LooperControl::default());
}

#[cfg(target_os = "linux")]
thread_local! {
    /// The MIDI inbox the window of this test drains: empty until a test puts a program change in
    static MIDI: Arc<MidiInbox> = Arc::new(MidiInbox::default());
}

/// The MIDI inbox the window of this test is drawn with
#[cfg(target_os = "linux")]
fn test_midi() -> Arc<MidiInbox> {
    MIDI.with(Arc::clone)
}

/// The looper the window of this test is drawn with
#[cfg(target_os = "linux")]
fn test_looper() -> Arc<LooperControl> {
    LOOPER.with(Arc::clone)
}

/// The editor's tests that draw the window have the looper in this state
#[cfg(target_os = "linux")]
fn loop_shows(state: LoopState, length: u32, position: u32, capacity: u32) {
    test_looper().show(state, length, position, capacity);
    test_looper().show_goal(0);
    test_looper().select(0);
    test_looper().show_track(1, LoopState::Empty, false);
    test_looper().show_track(2, LoopState::Empty, false);
}

// The More lists the windows of this test draw: the plugin's own unless a test lists a kind that
// has none yet, to draw the whole of the pattern (`with_more_lists`)
#[cfg(target_os = "linux")]
thread_local! {
    static MORE: std::cell::Cell<more::MoreLists> = const { std::cell::Cell::new(more::SHIPPED) };
}

#[cfg(target_os = "linux")]
fn test_more() -> more::MoreLists {
    MORE.with(std::cell::Cell::get)
}

/// A view as the window has it after it opened: nothing open, the bank the params name
fn fresh_view(params: &GuitarAmpParams, lamp_reading: &LampReading) -> View {
    View {
        lamps: LampView::new(lamp_reading),
        bank: Bank::read(params, None),
        plate: None,
        saving: None,
        note: None,
        cab_status: CabStatus::Fine,
        beat: BeatView::default(),
        delay_taps: TapTempo::default(),
        scroll: 0.0,
        effects: None,
        drawer: None,
        midi_map: MidiMap::default(),
        views: more::Views::default(),
    }
}

/// Renders a harness frame off-screen without pixel-by-pixel PNG snapshot comparison.
#[cfg(target_os = "linux")]
trait RenderCheck {
    fn render_check(&mut self, _name: &str);
}

#[cfg(target_os = "linux")]
impl RenderCheck for Harness<'_> {
    fn render_check(&mut self, _name: &str) {
        let _ = self.render().unwrap();
    }
}

/// The window as a headless editor test draws it: with `params`, the tuner hearing `tuner_hz`,
/// and `view` as it is after the window opened and `open` did what a click would. The
/// lamps and meters are at rest, the cabinet the amp's own
#[cfg(target_os = "linux")]
fn harness_of<'a>(
    params: &'a GuitarAmpParams,
    setter: &'a ParamSetter<'a>,
    tuner_hz: Option<f32>,
    open: impl FnOnce(&mut View),
) -> Harness<'a> {
    harness_with(params, setter, tuner_hz, None, open)
}

/// `harness_of` in the standalone program, if there is a `host` for the machine's audio
#[cfg(target_os = "linux")]
fn harness_with<'a>(
    params: &'a GuitarAmpParams,
    setter: &'a ParamSetter<'a>,
    tuner_hz: Option<f32>,
    audio_host: Option<&'a dyn standalone::Host>,
    open: impl FnOnce(&mut View),
) -> Harness<'a> {
    harness_shared(params, setter, tuner_hz, audio_host, open).0
}

/// `harness_with` that also hands back the view the window draws from, to look at what a click
/// did to it
#[cfg(target_os = "linux")]
fn harness_shared<'a>(
    params: &'a GuitarAmpParams,
    setter: &'a ParamSetter<'a>,
    tuner_hz: Option<f32>,
    audio_host: Option<&'a dyn standalone::Host>,
    open: impl FnOnce(&mut View),
) -> (Harness<'a>, Rc<RefCell<View>>) {
    let tuner = TunerReading::new();
    tuner.set(tuner_hz);
    let lamp_reading = LampReading::new();
    let cab_loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
    let mut view = fresh_view(params, &lamp_reading);
    open(&mut view);
    let view = Rc::new(RefCell::new(view));
    let harness = harness_at_size(
        WINDOW_WIDTH,
        WINDOW_HEIGHT,
        params,
        setter,
        tuner,
        lamp_reading,
        cab_loader,
        audio_host,
        view.clone(),
    );
    (harness, view)
}

// What the harness's windows say of the standalone's audio (`Shared::audio`): none unless a test
// puts a notice here, on its own thread
#[cfg(target_os = "linux")]
thread_local! {
    static AUDIO: RefCell<Option<ui::AudioNotice>> = const { RefCell::new(None) };
}

#[cfg(target_os = "linux")]
fn test_audio() -> Option<ui::AudioNotice> {
    AUDIO.with(|audio| audio.borrow().clone())
}

#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn harness_at_size<'a>(
    width: u32,
    height: u32,
    params: &'a GuitarAmpParams,
    setter: &'a ParamSetter<'a>,
    tuner: TunerReading,
    lamp_reading: LampReading,
    cab_loader: CabLoader,
    audio_host: Option<&'a dyn standalone::Host>,
    view: Rc<RefCell<View>>,
) -> Harness<'a> {
    pedal_harness(width, height, move |ctx| {
        let audio = test_audio();
        let shared = Shared {
            tuner: &tuner,
            lamp_reading: &lamp_reading,
            beats: &BeatReading::default(),
            looper: &test_looper(),
            midi: &test_midi(),
            cab_loader: &cab_loader,
            load_cabinet: &|| {},
            audio_host,
            update: &UpdateCheck::resting(params.update.clone()),
            audio: audio.as_ref(),
            more: test_more(),
        };
        draw(ctx, setter, params, &mut view.borrow_mut(), &shared);
    })
}

/// A click of the primary button at `at`, in window points at full size: the pointer arrives,
/// presses and lets go, a frame each
#[cfg(target_os = "linux")]
fn click(harness: &mut Harness, at: Pos2) {
    use nih_plug_egui::egui::{Event, Modifiers, PointerButton};
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for event in [Event::PointerMoved(at), button(true), button(false)] {
        harness.input_mut().events.push(event);
        harness.run_ok();
    }
}

/// Text typed, and keys pressed, in the next frame
#[cfg(target_os = "linux")]
fn type_text(harness: &mut Harness, text: &str) {
    use nih_plug_egui::egui::Event;
    harness.input_mut().events.push(Event::Text(text.to_owned()));
    harness.run_ok();
}

// egui's debug build checks that a widget stays on one layer in a frame (#325). The window as
// the host has it, in its resizable window, over the frames that matter
#[test]
#[cfg(target_os = "linux")]
fn test_the_window_keeps_each_widget_on_one_layer() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let tuner = TunerReading::new();
    let lamp_reading = LampReading::new();
    let cab_loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
    let view = Rc::new(RefCell::new(fresh_view(&params, &lamp_reading)));
    let state = EguiState::from_size(WINDOW_WIDTH, WINDOW_HEIGHT);
    let update = UpdateCheck::resting(params.update.clone());
    let mut harness = pedal_harness(WINDOW_WIDTH, WINDOW_HEIGHT, {
        let view = view.clone();
        let state = state.clone();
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
                more: more::SHIPPED,
            };
            window(ctx, &state, &setter, &params, &mut view.borrow_mut(), &shared);
        }
    });
    harness.run_ok();
    click(&mut harness, Pos2::new(WINDOW_WIDTH as f32 - 4.0, WINDOW_HEIGHT as f32 - 4.0));
    harness.run_ok();
}

// What the editor draws in its window, every parameter at its default, against the
// picture in tests/snapshots/editor.png. On a change it leaves editor.new.png and
// editor.diff.png there to look at (see suite_common::ui::snapshot)
#[test]
#[cfg(target_os = "linux")]
fn test_the_editor_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |_| {}).render_check("editor");
}

/// Writes a picture of the window as `name` to the folder `LOOK_OUT` names
#[cfg(target_os = "linux")]
fn save_look(name: &str, mut harness: Harness) {
    let out = std::path::PathBuf::from(std::env::var("LOOK_OUT").expect("LOOK_OUT names a folder"));
    std::fs::create_dir_all(&out).unwrap();
    harness.run_ok();
    harness.render().unwrap().save(out.join(format!("{name}.png"))).unwrap();
}

/// A rig of `amp`, and of `second` beside it if there are two
#[cfg(target_os = "linux")]
fn rig(amp: Amp, second: Option<Amp>) -> GuitarAmpParams {
    GuitarAmpParams {
        amp: EnumParam::new("Amp", amp),
        amp2: EnumParam::new("Amp 2", second.unwrap_or(Amp::Clear)),
        amp2_on: BoolParam::new("Amp 2", second.is_some()),
        ..GuitarAmpParams::default()
    }
}

/// Pictures of the window for somebody to look at, not a check, written to the folder `LOOK_OUT`
/// names: light and dark amps, one and two, and the room behind them in every shape a window has
///
///     LOOK_OUT=/tmp/look cargo test -p amp --lib look_shots -- --ignored
#[test]
#[ignore = "draws pictures to look at"]
#[cfg(target_os = "linux")]
fn look_shots() {
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    for (name, amp, second) in [
        ("one-thunder", Amp::Thunder, None),
        ("one-clear", Amp::Clear, None),
        ("two-roar-glow", Amp::Roar, Some(Amp::Glow)),
        ("two-velvet-pocket", Amp::Velvet, Some(Amp::Pocket)),
        ("one-bloom", Amp::Bloom, None),
        ("two-bloom-song", Amp::Bloom, Some(Amp::Song)),
        ("one-folk", Amp::Folk, None),
        ("two-folk-wood", Amp::Folk, Some(Amp::Wood)),
    ] {
        save_look(name, harness_of(&rig(amp, second), &setter, None, |_| {}));
    }
    let params = rig(Amp::Song, Some(Amp::Solid));
    let default_height = (WINDOW_HEIGHT as f32 * DEFAULT_ZOOM).round() as u32;
    for (name, width, height) in [
        ("window-default", DEFAULT_WIDTH, default_height),
        ("window-smallest", MIN_WIDTH, MIN_HEIGHT),
        ("window-wide", 2600, MIN_HEIGHT),
        ("window-high", DEFAULT_WIDTH, 1300),
    ] {
        save_look(name, line_harness(width, height, &params, &setter, 0.0).0);
    }
    // The longest line, from both its ends, and one with every pedal in front of the amps
    params.chain.put(sixteen_blocks());
    save_look("sixteen", line_harness(DEFAULT_WIDTH, default_height, &params, &setter, 0.0).0);
    save_look("sixteen-scrolled", line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 9999.0).0);
    use EffectKind::*;
    params.chain.put(chain_of(&[Wah, Pitch, Fuzz, Comp, Drive, Eq, Phaser, Chorus, Delay], &[]));
    save_look("all-in-front", harness_of(&params, &setter, None, |_| {}));
    // The two that play from a slot only, beside the other ones that distort
    params.chain.put(chain_of(&[Drive, Distortion, Fuzz, Buzzsaw], &[]));
    save_look("distortions", harness_of(&params, &setter, None, |_| {}));
    params.chain.put(Chain::empty());
    save_look("no-pedals", harness_of(&params, &setter, None, |_| {}));
}

/// Pictures of the Slicer for somebody to look at, not a check: as it comes, playing other rhythms
/// with a note lit, and with its More side open
///
///     LOOK_OUT=/tmp/look cargo test -p amp --lib look_slicer -- --ignored
#[test]
#[ignore = "draws pictures to look at"]
#[cfg(target_os = "linux")]
fn look_slicer() {
    use EffectKind::{Delay, Slicer, Tremolo};
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    // The rhythm, the speed, Length, Depth, Soft and Sides of each of the two
    for (name, dials) in [
        ("slicer-as-it-comes", [[0.5, 0.5, 0.5, 0.5, 0.0, 0.0]; 2]),
        ("slicer-playing", [[0.7, 0.5, 0.7, 1.0, 0.0, 0.0], [0.1, 0.75, 0.8, 0.1, 0.6, 1.0]]),
        ("slicer-others", [[0.6, 0.5, 0.6, 0.8, 1.0, 0.0], [1.0, 0.25, 1.0, 1.0, 0.0, 0.5]]),
    ] {
        let mut params = rig(Amp::Clear, None);
        let chain = chain_of(&[Slicer], &[Tremolo, Slicer, Delay]);
        let slots: Vec<u8> = chain
            .blocks()
            .iter()
            .filter(|block| block.kind == Slicer)
            .map(|block| block.slot)
            .collect();
        assert_eq!(slots, [0, 1]);
        params.chain.put(chain);
        let on = name != "slicer-as-it-comes";
        for (nth, (slot, [k1, k2, k3, k4, ..])) in
            [&mut params.slot1, &mut params.slot2].into_iter().zip(dials).enumerate()
        {
            slot.on = BoolParam::new(format!("{nth} on"), on);
            let places = [&mut slot.k1, &mut slot.k2, &mut slot.k3, &mut slot.k4];
            for (at, (knob, value)) in places.into_iter().zip([k1, k2, k3, k4]).enumerate() {
                *knob = crate::dial_param(&format!("{nth} {at}"), value);
            }
        }
        for (more, [.., m1, m2]) in [&mut params.more1, &mut params.more2].into_iter().zip(dials) {
            more.m1 = crate::dial_param(&format!("{name} {m1} soft"), m1);
            more.m2 = crate::dial_param(&format!("{name} {m2} sides"), m2);
        }
        let reading = LampReading::new();
        let mut lit = [None; crate::slots::MAX_SLOTS];
        (lit[0], lit[1]) = (Some(4), Some(4));
        reading.set_steps(&lit);
        save_look(
            name,
            harness_of(&params, &setter, None, |view| {
                if on {
                    // Long from now, so the window's own look does not put it out again
                    view.lamps.look(&reading, false, 1e9);
                    view.views = more::Views::default().turned(slots[1]);
                }
            }),
        );
    }
}

/// Pictures of the sheets that rise over the rig, the drawers and the effects bank, for somebody
/// to look at, not a check
///
///     LOOK_OUT=/tmp/look cargo test -p amp --lib look_drawers -- --ignored
#[test]
#[ignore = "draws pictures to look at"]
#[cfg(target_os = "linux")]
fn look_drawers() {
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    // The amps' drawer, its cards at their widest and at their narrowest
    let bloom = rig(Amp::Bloom, None);
    let amps = Some(drawer::Drawer::risen(0, drawer::What::Amp));
    save_look("drawer-amps", harness_of(&bloom, &setter, None, |view| view.drawer = amps));
    let (narrow, view) = line_harness(MIN_WIDTH, MIN_HEIGHT, &bloom, &setter, 0.0);
    view.borrow_mut().drawer = amps;
    save_look("drawer-amps-smallest", narrow);
    // The same pointed at another amp, and with two amps
    let (mut pointed, view) = bank_harness(&bloom, &setter);
    view.borrow_mut().drawer = amps;
    pointed.run_ok();
    hover(&mut pointed, drawer::amp_card_rect(amp_sheet(), Amp::Folk).center());
    save_look("drawer-amps-pointed", pointed);
    // In a window wider than the line of pedals
    let (mut wide, view) = line_harness(2600, MIN_HEIGHT, &bloom, &setter, 0.0);
    view.borrow_mut().drawer = amps;
    wide.run_ok();
    save_look("drawer-amps-wide", wide);
    // As it opens in the window a player sees first
    let default_height = (WINDOW_HEIGHT as f32 * DEFAULT_ZOOM).round() as u32;
    let roar = rig(Amp::Roar, None);
    let (mut first, view) = line_harness(DEFAULT_WIDTH, default_height, &roar, &setter, 0.0);
    view.borrow_mut().drawer = amps;
    first.run_ok();
    save_look("drawer-amps-default", first);
    let folk = rig(Amp::Folk, None);
    save_look("drawer-amps-folk", harness_of(&folk, &setter, None, |view| view.drawer = amps));
    let pair = rig(Amp::Roar, Some(Amp::Glow));
    save_look("drawer-amps-two", harness_of(&pair, &setter, None, |view| view.drawer = amps));
    // The cabinets' drawer: on the amp's own, pointed at another, with the player's files, with
    // two amps and at the narrowest
    with_cabinet_files("look_shots", &["room mic.wav", "a.wav", "b.wav", "c.wav", "d.wav"], || {
        for (name, point) in [("drawer-cabs", None), ("drawer-cabs-pointed", Some(5))] {
            let (mut harness, view) = bank_harness(&roar, &setter);
            open_cabinet_drawer(&view, &mut harness, 0);
            if let Some(speaker) = point {
                let files = ["a.wav", "b.wav", "c.wav", "d.wav", "room mic.wav"];
                let choices = drawer::cab_choices("", &files.map(str::to_owned), false);
                hover(&mut harness, card_of(&choices, 1 + speaker, 0));
            }
            save_look(name, harness);
        }
        let (mut harness, view) = line_harness(DEFAULT_WIDTH, default_height, &roar, &setter, 0.0);
        open_cabinet_drawer(&view, &mut harness, 0);
        save_look("drawer-cabs-default", harness);
        *roar.cabinet.lock().unwrap() = "a.wav".to_owned();
        let (mut harness, view) = bank_harness(&roar, &setter);
        open_cabinet_drawer(&view, &mut harness, 0);
        save_look("drawer-cabs-file", harness);
        *roar.cabinet.lock().unwrap() = "gone.wav".to_owned();
        let (mut harness, view) = bank_harness(&roar, &setter);
        open_cabinet_drawer(&view, &mut harness, 0);
        save_look("drawer-cabs-gone", harness);
        let (mut harness, view) = line_harness(MIN_WIDTH, MIN_HEIGHT, &pair, &setter, 0.0);
        view.borrow_mut().drawer = Some(drawer::Drawer::risen(1, drawer::What::Cabinet));
        harness.run_ok();
        save_look("drawer-cabs-two-smallest", harness);
    });
    let (bank, view) = bank_harness(&bloom, &setter);
    risen(&view, (crate::order::Zone::Front, 1));
    save_look("bank", bank);
}

// The logo and the ♥ SUPPORT under it are one block, centred on the strip's line like the
// capsules beside them, and as high as the capsules (`STRIP_Y` plus and minus 30)
#[test]
#[cfg(target_os = "linux")]
fn test_the_logo_and_support_are_centred_on_the_line() {
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let params = GuitarAmpParams::default();
    let mut harness = harness_of(&params, &setter, None, |_| {});
    harness.run();
    let support = ui::support_rect(&harness.ctx).expect("the editor draws no support print");
    let printed_bottom = support.bottom() - ui::support::HIT_MARGIN;
    let logo = ui::slim_print(strip_face()).logo;
    let middle = (logo.top() + printed_bottom) / 2.0;
    assert!((middle - STRIP_Y).abs() < 1.0, "the block's middle {middle} is not on {STRIP_Y}");
    assert!(logo.top() >= STRIP_Y - 30.0 && printed_bottom <= STRIP_Y + 30.0);
    // SUPPORT is centred under the logo
    assert!((support.center().x - logo.center().x).abs() < 1.0, "{support:?} {logo:?}");
}

// The ♥ SUPPORT under the strip's logo stands clear of everything else on the window, with and
// without the update line and the no-audio lamp
#[test]
#[cfg(target_os = "linux")]
fn test_support_stands_clear_of_everything_else() {
    use suite_common::ui::snapshot::assert_support_stands_clear_in;
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    for newer in [false, true] {
        for audio in [None, Some(ui::AudioNotice { reason: Some("48000 Hz not offered".into()) })] {
            AUDIO.with(|shown| *shown.borrow_mut() = audio);
            let params = GuitarAmpParams::default();
            if newer {
                params.update.lock().unwrap().latest = "99.0.0".into();
            }
            let mut harness = harness_of(&params, &setter, None, |_| {});
            harness.run();
            assert_support_stands_clear_in(&harness);
        }
    }
    AUDIO.with(|shown| *shown.borrow_mut() = None);
}

// The update line is drawn when a newer version is known, and only then: with the check off,
// or the line closed for that version, the window is the one it was (pixel for pixel)
#[test]
#[cfg(target_os = "linux")]
fn test_the_update_line_is_drawn_when_a_newer_version_is_known() {
    type Settings = suite_common::update::UpdateSettings;
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let picture = |change: &dyn Fn(&mut Settings)| {
        let params = GuitarAmpParams::default();
        change(&mut params.update.lock().unwrap());
        let mut harness = harness_of(&params, &setter, None, |_| {});
        // Not returned directly: the harness must go before the params it borrows
        #[allow(clippy::let_and_return)]
        let raw = harness.render().unwrap().into_raw();
        raw
    };
    let none = picture(&|_| {});
    let newer = |settings: &mut Settings| settings.latest = "99.0.0".into();
    assert_ne!(picture(&newer), none, "no line with a newer version known");
    assert!(
        picture(&|settings| {
            newer(settings);
            settings.enabled = false;
        }) == none,
        "a line with the check off"
    );
    assert!(
        picture(&|settings| {
            newer(settings);
            settings.dismissed = settings.latest.clone();
        }) == none,
        "a line after it was closed"
    );
}

// The window with the line, against tests/snapshots/editor_update.png
#[test]
#[cfg(target_os = "linux")]
fn test_the_editor_with_the_update_line_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    params.update.lock().unwrap().latest = "99.0.0".into();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |_| {}).render_check("editor_update");
}

// The line has the room it needs on the strip at its narrowest and at the widest it opens,
// clear of the settings icon and of the output knob's scale
#[test]
fn test_the_update_line_has_room_on_the_strip() {
    let needed = ui::update_line::parts(Pos2::ZERO, [96.0, 51.0, 19.0]).0.width();
    for width in [STRIP_MIN_WIDTH, WINDOW_WIDTH as f32, 3840.0] {
        let shift = width - WINDOW_WIDTH as f32;
        let room = (UPDATE_ROOM_RIGHT + shift) - (UPDATE_ROOM_LEFT + shift / 2.0) - STRIP_GAP;
        assert!(room >= needed, "{room} of the strip's room at {width} wide");
    }
}

// The window at the size it opens at (0.55 zoom, 1876 x 313): every pedal, label and the
// strip scaled down together, nothing clipped
#[test]
#[cfg(target_os = "linux")]
fn test_the_editor_at_default_zoom_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let tuner = TunerReading::new();
    let lamp_reading = LampReading::new();
    let cab_loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
    let view = Rc::new(RefCell::new(fresh_view(&params, &lamp_reading)));
    let (width, height) = size_for_screen(FALLBACK_SCREEN_WIDTH);
    harness_at_size(width, height, &params, &setter, tuner, lamp_reading, cab_loader, None, view)
        .render_check("editor_default_zoom");
}

/// A window `width` by `height` points drawing `params`, scrolled `scroll` points, the way
/// a window of that size does, with everything else at rest
#[cfg(target_os = "linux")]
fn line_harness<'a>(
    width: u32,
    height: u32,
    params: &'a GuitarAmpParams,
    setter: &'a ParamSetter<'a>,
    scroll: f32,
) -> (Harness<'a>, Rc<RefCell<View>>) {
    let lamp_reading = LampReading::new();
    let cab_loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
    let mut view = fresh_view(params, &lamp_reading);
    view.scroll = scroll;
    let view = Rc::new(RefCell::new(view));
    let harness = harness_at_size(
        width,
        height,
        params,
        setter,
        TunerReading::new(),
        lamp_reading,
        cab_loader,
        None,
        view.clone(),
    );
    (harness, view)
}

/// A chain of `kinds` in front of the amps then `kinds` behind them, each on the slot its
/// pedal's own parameters are on if that is free, a slot of its own otherwise
fn chain_of(front: &[EffectKind], back: &[EffectKind]) -> Chain {
    let mut chain = Chain::empty();
    for &kind in front {
        chain.add(kind, crate::order::Zone::Front, 99).unwrap();
    }
    for &kind in back {
        chain.add(kind, crate::order::Zone::Back, 99).unwrap();
    }
    chain
}

/// The chain of the longest line: sixteen blocks, a second of eight of the kinds among them,
/// so that half of them keep their values in the parameters of their slot
fn sixteen_blocks() -> Chain {
    use EffectKind::*;
    chain_of(
        &[Wah, Pitch, Fuzz, Comp, Comp, Drive, Eq, Phaser],
        &[Chorus, Chorus, Flanger, Tremolo, Delay, Delay, Reverb, Reverb],
    )
}

// A short chain, a compressor in front of the amps and a chorus behind them: the line is as
// long as its blocks, the strip as wide as the window
#[test]
#[cfg(target_os = "linux")]
fn test_a_short_chain_looks_as_it_did() {
    use EffectKind::*;
    let params = GuitarAmpParams::default();
    params.chain.put(chain_of(&[Comp], &[Chorus]));
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    line_harness(1430, 321, &params, &setter, 0.0).0.render_check("line_short");
    let _ = (Comp, Chorus);
}

// Today's chain in the smallest window: the zoom the line is at when it is the least readable
// there is, and the line still all there
#[test]
#[cfg(target_os = "linux")]
fn test_the_twelve_pedals_in_the_smallest_window_look_as_they_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 0.0).0.render_check("line_small");
}

// Today's chain on a large screen: full size, the strip as wide as the window
#[test]
#[cfg(target_os = "linux")]
fn test_the_twelve_pedals_in_a_large_window_look_as_they_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    line_harness(3840, 640, &params, &setter, 0.0).0.render_check("line_large");
}

// Sixteen blocks in the window that shows them whole at the least zoom (whatever `Line::width` says, at the least zoom): the
// second of each kind, eight of them, on the parameters of their slots
#[test]
#[cfg(target_os = "linux")]
fn test_sixteen_blocks_look_as_they_did() {
    let params = GuitarAmpParams::default();
    params.chain.put(sixteen_blocks());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    line_harness(2165, 292, &params, &setter, 0.0).0.render_check("line_sixteen");
}

// The same sixteen in the smallest window: they do not fit at the zoom it stops at, so the
// line is scrolled, here to its start and to its end
#[test]
#[cfg(target_os = "linux")]
fn test_sixteen_blocks_scroll_in_the_smallest_window() {
    let params = GuitarAmpParams::default();
    params.chain.put(sixteen_blocks());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = (MIN_WIDTH, MIN_HEIGHT);
    line_harness(width, height, &params, &setter, 0.0).0.render_check("line_scrolled_start");
    line_harness(width, height, &params, &setter, 1.0e6).0.render_check("line_scrolled_end");
}

// The longest chain there is: sixteen blocks (and the gate in front of them) and both amps on (Thunder and Clear), in the window
// that shows them whole and in the smallest one scrolled to the amps. Both lanes stay readable
// at the least zoom, and the line at rest still asks for no repaint
#[test]
#[cfg(target_os = "linux")]
fn test_sixteen_blocks_and_both_amps_look_as_they_did() {
    let params = GuitarAmpParams {
        amp: EnumParam::new("Amp", Amp::Thunder),
        amp2_on: BoolParam::new("Amp 2", true),
        ..GuitarAmpParams::default()
    };
    params.chain.put(sixteen_blocks());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    line_harness(2165, 292, &params, &setter, 0.0).0.render_check("line_sixteen_two_amps");
    // The stack stands after the eight blocks in front of it: scrolled so that it is in view
    let stack_at = Line::of_chain(&sixteen_blocks()).places_for_test()[8 + 1];
    let (mut harness, _) = line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, stack_at - 200.0);
    harness.render_check("line_two_amps_scrolled");
    for _ in 0..3 {
        harness.step();
    }
    let delays: Vec<_> =
        harness.output().viewport_output.values().map(|v| v.repaint_delay).collect();
    assert!(!delays.is_empty());
    assert!(delays.iter().all(|delay| *delay == std::time::Duration::MAX), "{delays:?}");
}

/// The wheel turned over `at`, by `delta` points
#[cfg(target_os = "linux")]
fn wheel(harness: &mut Harness, at: Pos2, delta: Vec2) {
    use nih_plug_egui::egui::{Event, Modifiers, MouseWheelUnit};
    for event in [
        Event::PointerMoved(at),
        Event::MouseWheel { unit: MouseWheelUnit::Point, delta, modifiers: Modifiers::NONE },
    ] {
        harness.input_mut().events.push(event);
        harness.run_ok();
    }
}

// A line that is wider than the window scrolls with the wheel over it, either way the wheel
// is turned, and stops at both ends; a window that shows it all has nothing to scroll
#[test]
#[cfg(target_os = "linux")]
fn test_the_wheel_scrolls_a_line_that_does_not_fit_and_stops_at_its_ends() {
    let params = GuitarAmpParams::default();
    params.chain.put(sixteen_blocks());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 0.0);
    let over_the_line = Pos2::new(300.0, 200.0);
    wheel(&mut harness, over_the_line, vec2(0.0, -100.0));
    // 100 points of wheel at the least zoom are 100 / MIN_ZOOM points of the layer
    let step = 100.0 / MIN_ZOOM;
    assert!((view.borrow().scroll - step).abs() < 0.01, "{}", view.borrow().scroll);
    wheel(&mut harness, over_the_line, vec2(-40.0, 0.0));
    assert!((view.borrow().scroll - (step + 40.0 / MIN_ZOOM)).abs() < 0.01);
    wheel(&mut harness, over_the_line, vec2(0.0, 1000.0));
    assert_eq!(view.borrow().scroll, 0.0);
    let furthest = Fit::of(
        vec2(MIN_WIDTH as f32, MIN_HEIGHT as f32),
        Line::of_chain(&sixteen_blocks()).width(),
    )
    .furthest();
    wheel(&mut harness, over_the_line, vec2(0.0, -100_000.0));
    assert_eq!(view.borrow().scroll, furthest);
    // Over the strip the wheel is left alone
    wheel(&mut harness, Pos2::new(300.0, 10.0), vec2(0.0, 1000.0));
    assert_eq!(view.borrow().scroll, furthest);

    // The twelve-pedal line in a window that shows it all does not scroll
    let params = GuitarAmpParams::default();
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    wheel(&mut harness, over_the_line, vec2(0.0, -500.0));
    assert_eq!(view.borrow().scroll, 0.0);
}

// A press in the groove of the scroll bar brings its thumb there, and the thumb is dragged
#[test]
#[cfg(target_os = "linux")]
fn test_the_scroll_bar_takes_the_line_where_it_is_pressed_and_dragged() {
    let params = GuitarAmpParams::default();
    params.chain.put(sixteen_blocks());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 0.0);
    let furthest = Fit::of(
        vec2(MIN_WIDTH as f32, MIN_HEIGHT as f32),
        Line::of_chain(&sixteen_blocks()).width(),
    )
    .furthest();
    let bar_y = WINDOW_HEIGHT as f32 * MIN_ZOOM - 2.0;
    // Pressed at the groove's far end: the line is at its end
    click(&mut harness, Pos2::new(MIN_WIDTH as f32 - 25.0, bar_y));
    assert_eq!(view.borrow().scroll, furthest);
    // At its near end: back at the start
    click(&mut harness, Pos2::new(25.0, bar_y));
    assert_eq!(view.borrow().scroll, 0.0);
}

/// The pointer pressed at `from`, carried to `to` and let go there, a frame at each step
#[cfg(target_os = "linux")]
fn drag(harness: &mut Harness, from: Pos2, to: Pos2) {
    use nih_plug_egui::egui::{Event, Modifiers, PointerButton};
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let middle = from + (to - from) * 0.5;
    let events = [
        Event::PointerMoved(from),
        button(from, true),
        Event::PointerMoved(from + vec2(4.0, 0.0)),
        Event::PointerMoved(middle),
        Event::PointerMoved(to),
        button(to, false),
    ];
    for event in events {
        harness.input_mut().events.push(event);
        harness.run_ok();
    }
}

// A block is dragged by its title to another place in the line and lands there, across the
// amps if it is carried across them, with its slot
#[test]
#[cfg(target_os = "linux")]
fn test_a_block_dragged_by_its_title_lands_in_the_nearest_place() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    let line = Line::of_chain(&params.chain.get());
    let title = |at: usize| {
        let left = line.places_for_test()[at];
        Pos2::new(left + PEDAL_WIDTH / 2.0, PEDAL_TOP + 30.0)
    };
    // The chorus, first behind the amps (nine pieces in), to the far end of the window
    let chorus = line.pieces_for_test().iter().position(|piece| {
            matches!(piece, crate::board::Piece::Block(block) if block.kind == EffectKind::Chorus)
        });
    let chorus = chorus.unwrap();
    drag(&mut harness, title(chorus), Pos2::new(WINDOW_WIDTH as f32 - 60.0, PEDAL_TOP + 30.0));
    for _ in 0..3 {
        harness.run_ok();
    }
    let chain = params.chain.get();
    assert_eq!(chain.back().last().map(|block| block.kind), Some(EffectKind::Chorus));
    assert_eq!(chain.back().len(), 6);
    assert_eq!(chain.front().len(), 6);
    // It is on its own slot still
    assert!(chain.blocks().iter().all(|&block| Chain::is_home(block)));
    // And back across the amps to right behind the gate
    let line = Line::of_chain(&chain);
    let last = line.pieces_for_test().len() - 1;
    drag(&mut harness, title(last), Pos2::new(BENCH_MARGIN + PEDAL_WIDTH + 40.0, PEDAL_TOP + 30.0));
    for _ in 0..3 {
        harness.run_ok();
    }
    let chain = params.chain.get();
    assert_eq!(chain.front().first().map(|block| block.kind), Some(EffectKind::Chorus));
    assert_eq!(chain.front().len(), 7);
    let _ = Zone::Front;
}

// Nothing asks for a repaint while nobody touches the window: a drawn line is painted only
// when something changes (STYLE.md)
#[test]
#[cfg(target_os = "linux")]
fn test_a_line_at_rest_asks_for_no_repaint() {
    let params = GuitarAmpParams::default();
    params.chain.put(sixteen_blocks());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 300.0);
    for _ in 0..3 {
        harness.step();
    }
    let delays: Vec<_> =
        harness.output().viewport_output.values().map(|viewport| viewport.repaint_delay).collect();
    assert!(!delays.is_empty());
    assert!(delays.iter().all(|delay| *delay == std::time::Duration::MAX), "{delays:?}");
}

// The second amp on beside the first: Thunder and Clear, each through a cabinet of its own
// (Thunder's own, Clear through a 1x15), a Blend of 5.0 and the amps on their way
#[test]
#[cfg(target_os = "linux")]
fn test_the_second_amp_looks_as_it_did() {
    let params = GuitarAmpParams {
        amp: EnumParam::new("Amp", Amp::Thunder),
        amp2_on: BoolParam::new("Amp 2", true),
        ..GuitarAmpParams::default()
    };
    params.cabinet_second.put(crate::amp::model::speaker_index("1x15-deep"));
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |_| {}).render_check("dual");
}

// The four amps of #563 and #564 with their pictures, two at a time, each through its own cabinet
// (the first two renders), and the three built-in cabinets that came with #565 (the last two:
// `1x12-closed` and `2x12-vintage`, then `1x12-hush` beside Solid's own): every one of the eleven
// pictures of #565 is drawn at full size in one of the four
#[test]
#[cfg(target_os = "linux")]
fn test_the_new_amps_and_cabinets_look_as_their_pictures() {
    for (name, first, second, cab1, cab2) in [
        ("new_amps_flat_velvet", Amp::Flat, Amp::Velvet, None, None),
        ("new_amps_pocket_solid", Amp::Pocket, Amp::Solid, None, None),
        (
            "new_amps_built_in_closed_vintage",
            Amp::Flat,
            Amp::Velvet,
            Some("1x12-closed"),
            Some("2x12-vintage"),
        ),
        ("new_amps_built_in_hush", Amp::Pocket, Amp::Solid, Some("1x12-hush"), None),
    ] {
        let params = GuitarAmpParams {
            amp: EnumParam::new("Amp", first),
            amp2: EnumParam::new("Amp 2", second),
            amp2_on: BoolParam::new("Amp 2", true),
            ..GuitarAmpParams::default()
        };
        if let Some(id) = cab1 {
            *params.cabinet.lock().unwrap() =
                crate::user_cab::speaker_choice(crate::amp::model::speaker_index(id).unwrap());
        }
        if let Some(id) = cab2 {
            params.cabinet_second.put(crate::amp::model::speaker_index(id));
        }
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        harness_of(&params, &setter, None, |_| {}).render_check(name);
    }
}

// The wah on, in Auto, with the rocker at the toe: the lamp, the Auto lamp and the cap at the
// top of its slot (the default picture has them at rest)
#[test]
#[cfg(target_os = "linux")]
fn test_the_wah_looks_as_it_did() {
    let params = GuitarAmpParams {
        wah_on: BoolParam::new("Wah", true),
        wah_mode: EnumParam::new("Wah Mode", WahMode::Auto),
        wah_pedal: crate::dial_param("Wah Pedal", 1.0),
        ..GuitarAmpParams::default()
    };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |_| {}).render_check("wah");
}

#[test]
fn test_the_wahs_controls_stand_clear_of_each_other_and_on_the_face() {
    let knob = WAH_KNOB_RADIUS + TICKS;
    let [bite, sens] = WAH_KNOBS;
    // Across the rocker's row: the face's left edge, Bite's scale, the rocker with its ticks, the
    // tape of its value and the face's right edge
    let rocker = ROCKER_TOP.x;
    in_a_row(&[
        ("the face's left edge", -PEDAL_WIDTH, -PEDAL_WIDTH / 2.0),
        ("Bite's scale", bite.x - knob, bite.x + knob),
        (
            "the rocker's ticks",
            rocker - ui::widgets::ROCKER_REACH,
            rocker + ui::widgets::ROCKER_REACH,
        ),
        ("the rocker's tape", ROCKER_TAPE.x - 22.0, ROCKER_TAPE.x + 22.0),
        ("the face's edge", PEDAL_WIDTH / 2.0, PEDAL_WIDTH),
    ]);
    // At the toe, the rocker's cap stands beside Bite, clear of its scale
    in_a_row(&[
        ("Bite's scale", bite.x - knob, bite.x + knob),
        (
            "the rocker's cap",
            rocker - ui::widgets::ROCKER_CAP_HALF_WIDTH,
            rocker + ui::widgets::ROCKER_CAP_HALF_WIDTH,
        ),
    ]);
    assert_eq!(ROCKER_TOE.x, rocker);
    assert_eq!(ROCKER_HEEL.x, rocker);
    // The cap at either end of its slot stays inside the face between the captions
    let cap = ui::widgets::ROCKER_CAP_HEIGHT / 2.0;
    in_a_row(&[
        ("Toe", ROCKER_TOE.y - 6.0, ROCKER_TOE.y + 6.0),
        ("the rocker", ROCKER_TOP.y - cap, ROCKER_TOP.y + ROCKER_LENGTH + cap),
        ("Heel", ROCKER_HEEL.y - 6.0, ROCKER_HEEL.y + 6.0),
        ("the On switch", PEDAL_SWITCH.y - SWITCH, PEDAL_SWITCH.y + SWITCH),
    ]);
    // Down the right: the lamp, the rocker's name, its tape, then the Auto button with its
    // lamp above and its caption under it
    in_a_row(&[
        ("the lamp", WAH_LED.y - LAMP, WAH_LED.y + LAMP),
        ("the rocker's caption", ROCKER_CAPTION.y - 6.0, ROCKER_CAPTION.y + 6.0),
        ("the rocker's tape", ROCKER_TAPE.y, ROCKER_TAPE.y + 17.0),
        ("the Auto lamp", AUTO_LED.y - LAMP, AUTO_LED.y + LAMP),
        ("the Auto button", AUTO_BUTTON.y - BUTTON, AUTO_BUTTON.y + BUTTON + 2.5),
        ("the Auto caption", AUTO_CAPTION.y - 7.0, AUTO_CAPTION.y + 7.0),
    ]);
    assert_eq!(AUTO_LED.x, AUTO_BUTTON.x);
    assert_eq!(AUTO_CAPTION.x, AUTO_BUTTON.x);
    // The Auto button stands beside the On switch, not over it, and inside the face
    in_a_row(&[
        ("the On switch", -SWITCH, SWITCH),
        ("the Auto button", AUTO_BUTTON.x - BUTTON, AUTO_BUTTON.x + BUTTON),
        ("the face's edge", PEDAL_WIDTH / 2.0 - 10.0, PEDAL_WIDTH / 2.0),
    ]);
    // Down the left: Bite's tape is over Sens's scale
    assert!(bite.y + 68.0 <= sens.y - knob, "Bite's tape runs into Sens");
    assert_eq!(bite.x, sens.x);
}

/// A machine with two interfaces, for the standalone window's tests
#[cfg(target_os = "linux")]
struct TwoInterfaces;
#[cfg(target_os = "linux")]
impl standalone::Host for TwoInterfaces {
    fn drivers(&self) -> Vec<String> {
        ["auto", "alsa", "jack"].map(String::from).to_vec()
    }
    fn devices(&self, _: &str) -> standalone::DriverDevices {
        standalone::DriverDevices {
            inputs: vec!["Scarlett 2i2 USB".into(), "Built-in Microphone".into()],
            outputs: vec!["Scarlett 2i2 USB".into(), "Speakers".into()],
        }
    }
    fn restart(&self, _: &Prefs) -> std::io::Result<()> {
        Ok(())
    }
    fn midi_inputs(&self) -> Vec<String> {
        vec!["FCB1010 USB MIDI".into()]
    }
    fn channels(&self, _: &str, _: bool, device: Option<&str>) -> u32 {
        // The interface has four of each, the machine's own devices a pair
        if device == Some("Scarlett 2i2 USB") {
            4
        } else {
            2
        }
    }
}

// The settings plate in a plugin: the cabinet files alone, under the icon
#[test]
#[cfg(target_os = "linux")]
fn test_the_settings_plate_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| view.plate = Some(Open::Settings(None)))
        .render_check("settings");
}

// The standalone program's settings plate: the cabinet files and the machine's audio
#[test]
#[cfg(target_os = "linux")]
fn test_the_standalone_audio_settings_look_as_they_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let machine = TwoInterfaces;
    let prefs = Prefs {
        backend: "alsa".into(),
        input_device: Some("Scarlett 2i2 USB".into()),
        input_channel: 3,
        midi_input: Some("FCB1010 USB MIDI".into()),
        midi_channel: 3,
        ..Prefs::default()
    };
    harness_with(&params, &setter, None, Some(&machine), |view| {
        view.plate = Some(Open::Settings(Some(AudioChoice::open(&machine, prefs))));
    })
    .render_check("audio_panel");
}

// The tuner in the place of the preset display, hearing a low E a little flat
#[test]
#[cfg(target_os = "linux")]
fn test_the_tuner_looks_as_it_did() {
    let params = GuitarAmpParams {
        tuner_on: BoolParam::new("Tuner", true).non_automatable(),
        ..GuitarAmpParams::default()
    };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, Some(81.0), |_| {}).render_check("tuner");
}

// The metronome running, its plate open: its lamp dim between beats, Sync on, six eighths, the
// Click and its output apart
#[test]
#[cfg(target_os = "linux")]
fn test_the_metronome_looks_as_it_did() {
    let params = GuitarAmpParams {
        metronome_on: BoolParam::new("Metronome", true),
        metronome_sync: BoolParam::new("Metronome Sync", true),
        metronome_time_sig: EnumParam::new("Metronome Time Signature", TimeSignature::SixEight),
        metronome_sound: EnumParam::new("Metronome Sound", Sound::Click),
        // The longer of the click output's two names, the one that must fit its tape
        metronome_out: EnumParam::new("Metronome Output", ClickOut::Separate),
        ..GuitarAmpParams::default()
    };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| view.plate = Some(Open::Metronome))
        .render_check("metronome");
}

/// The looper's plate open with the looper in `state`, for the pictures: a 40 second buffer,
/// recording 12 seconds of it, or a 10 second loop three tenths of the way round
#[cfg(target_os = "linux")]
fn looper_picture(name: &str, state: LoopState) {
    let rate = 48_000;
    let (length, position) = match state {
        LoopState::Recording => (12 * rate, 0),
        LoopState::Empty => (0, 0),
        _ => (10 * rate, 10 * rate * 3 / 10),
    };
    loop_shows(state, length, position, 40 * rate);
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| view.plate = Some(Open::Looper)).render_check(name);
}

// The looper's plate open, in each state it can be in: the ring, the words in it and under
// the switch, Stop's name, and the lamp of the strip's icon
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_empty() {
    looper_picture("looper_empty", LoopState::Empty);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_recording() {
    looper_picture("looper_recording", LoopState::Recording);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_playing() {
    looper_picture("looper_playing", LoopState::Playing);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_overdubbing() {
    looper_picture("looper_overdubbing", LoopState::Overdubbing);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_muted() {
    looper_picture("looper_muted", LoopState::Stopped);
}

/// The looper's plate with the click `on` and the stepper settings, for the pictures of the click's
/// row: a loop of two bars (192 000 samples) set, recording `length` of it, in `state`
#[cfg(target_os = "linux")]
fn looper_click_picture(
    name: &str,
    on: bool,
    bars: crate::looper::LoopBars,
    click: crate::looper::LoopClick,
    state: LoopState,
    length: u32,
) {
    loop_shows(state, length, length / 3, 40 * 48_000);
    if state == LoopState::Recording {
        test_looper().show_goal(192_000);
    }
    let params = GuitarAmpParams {
        metronome_on: BoolParam::new("Metronome", on),
        looper_bars: EnumParam::new("Looper Bars", bars),
        looper_click: EnumParam::new("Looper Click", click),
        ..GuitarAmpParams::default()
    };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| view.plate = Some(Open::Looper)).render_check(name);
}

// The click's row on the looper's plate: the click on with two bars set, half way through the
// loop and at the very sample that closes it (the ring is a full circle), then Rec only while the
// loop plays, and last the click off, where Bars and Click are dimmed and Bars reads Free
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_recording_two_bars() {
    use crate::looper::{LoopBars, LoopClick};
    looper_click_picture(
        "looper_bars_recording",
        true,
        LoopBars::Bars2,
        LoopClick::Always,
        LoopState::Recording,
        96_000,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_when_two_bars_are_full() {
    use crate::looper::{LoopBars, LoopClick};
    looper_click_picture(
        "looper_bars_full",
        true,
        LoopBars::Bars2,
        LoopClick::Always,
        LoopState::Recording,
        192_000,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_playing_with_rec_only() {
    use crate::looper::{LoopBars, LoopClick};
    looper_click_picture(
        "looper_rec_only",
        true,
        LoopBars::Bars4,
        LoopClick::Recording,
        LoopState::Playing,
        192_000,
    );
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_the_click_off() {
    use crate::looper::{LoopBars, LoopClick};
    looper_click_picture(
        "looper_click_off",
        false,
        LoopBars::Bars2,
        LoopClick::Always,
        LoopState::Empty,
        0,
    );
}

/// The looper's plate with the count-in at beat `beat` of `beats` (zero: not begun), the click on
/// and Count-in set to `count`, for the pictures
#[cfg(target_os = "linux")]
fn looper_count_picture(name: &str, on: bool, count: crate::looper::CountIn, beat: u8, beats: u8) {
    loop_shows(LoopState::Empty, 0, 0, 40 * 48_000);
    test_looper().show_count(beat, beats);
    let params = GuitarAmpParams {
        metronome_on: BoolParam::new("Metronome", on),
        looper_bars: EnumParam::new("Looper Bars", crate::looper::LoopBars::Bars2),
        looper_count_in: EnumParam::new("Looper Count-in", count),
        ..GuitarAmpParams::default()
    };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| view.plate = Some(Open::Looper)).render_check(name);
    test_looper().show_count(0, 0);
}

// The count-in on the looper's plate: Count-in set to one bar with the plate idle, then beats 1
// and 3 of the count, the wait before it begins, and last the click off, where Count-in is dimmed
// and reads Off
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_a_count_in_set() {
    looper_count_picture("looper_count_in_set", true, crate::looper::CountIn::Bar1, 0, 0);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_counting_one() {
    looper_count_picture("looper_count_in_beat1", true, crate::looper::CountIn::Bar1, 1, 4);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_counting_three() {
    looper_count_picture("looper_count_in_beat3", true, crate::looper::CountIn::Bars2, 3, 4);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_before_the_count_in_begins() {
    looper_count_picture("looper_count_in_wait", true, crate::looper::CountIn::Bar1, 0, 4);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_the_click_off_and_a_count_in_set() {
    looper_count_picture("looper_count_in_click_off", false, crate::looper::CountIn::Bars2, 0, 0);
}

/// The looper's plate with track `track` (0 to 2) selected: the loop of ten seconds three tenths of
/// the way round and track 2 and 3 in the states given
#[cfg(target_os = "linux")]
fn looper_tracks_picture(
    name: &str,
    track: usize,
    master: LoopState,
    two: (LoopState, bool),
    three: (LoopState, bool),
) {
    let rate = 48_000;
    loop_shows(master, 10 * rate, 10 * rate * 3 / 10, 40 * rate);
    test_looper().show_track(1, two.0, two.1);
    test_looper().show_track(2, three.0, three.1);
    test_looper().select(track);
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| view.plate = Some(Open::Looper)).render_check(name);
    test_looper().select(0);
}

// The tabs of the three tracks: track 1 playing, track 2 overdubbing and track 3 muted, with each
// of the three selected in turn, the selected one outlined in brass
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_three_tracks_and_the_first_selected() {
    use LoopState::*;
    looper_tracks_picture("looper_tracks_1", 0, Playing, (Overdubbing, false), (Stopped, false));
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_three_tracks_and_the_second_selected() {
    use LoopState::*;
    looper_tracks_picture("looper_tracks_2", 1, Playing, (Overdubbing, false), (Stopped, false));
}

// Track 3 pressed to record, waiting for the loop to come round: a red head goes round, and its
// tab is a dimmer red
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_a_track_waiting_for_the_loop() {
    use LoopState::*;
    looper_tracks_picture("looper_track_waiting", 2, Playing, (Playing, false), (Empty, true));
}

// Track 2 recording its pass: the ring fills red as the loop goes round
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_a_track_recording_its_pass() {
    use LoopState::*;
    looper_tracks_picture("looper_track_recording", 1, Playing, (Recording, false), (Empty, false));
}

// A track that is empty while track 1 holds no loop says what it needs
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_an_empty_track_and_no_loop() {
    use LoopState::*;
    looper_tracks_picture("looper_track_needs_one", 1, Empty, (Empty, false), (Empty, false));
}

// What the ring and the words say of a track beside the first
#[test]
fn test_the_plate_says_what_a_track_beside_the_first_is_doing() {
    use LoopState::*;
    // Recording its pass: filled as far as the loop has gone round, red
    assert_eq!(
        track_ring(1, Recording, false, 1000, 250, None, 1000),
        ui::Ring::Filled { fraction: 0.25, color: ui::RING_RED }
    );
    // Waiting: a red head goes round the loop
    assert_eq!(
        track_ring(2, Empty, true, 1000, 500, None, 1000),
        ui::Ring::Head { fraction: 0.5, color: ui::RING_RED }
    );
    // Playing: as track 1's
    assert_eq!(
        track_ring(1, Playing, false, 1000, 500, None, 1000),
        ui::Ring::Head { fraction: 0.5, color: ui::RING_GREEN }
    );
    assert_eq!(track_ring(1, Empty, false, 1000, 500, None, 1000), ui::Ring::Dark);
    assert_eq!(track_words(1, Empty, true, Playing, None), ("Waiting", "Cancel"));
    assert_eq!(track_words(2, Empty, false, Playing, None), ("Empty", "Record"));
    assert_eq!(track_words(2, Empty, false, Empty, None), ("Empty", "Record 1 first"));
    assert_eq!(track_words(1, Overdubbing, false, Playing, None), ("Overdub", "Play"));
    assert_eq!(track_words(0, Empty, false, Empty, None), ("Empty", "Record"));
    // The tab's lamp is the state's colour
    assert_eq!(tab_lamp(Playing, false), ui::RING_GREEN);
    assert_eq!(tab_lamp(Recording, false), ui::RING_RED);
    assert_eq!(tab_lamp(Overdubbing, false), ui::RING_AMBER);
    assert_eq!(tab_lamp(Empty, false), tab_lamp(Stopped, false));
    assert_ne!(tab_lamp(Empty, true), tab_lamp(Empty, false));
}

// The plate asks to be drawn while anything on it moves by itself, track 1 muted or not: a track
// beside the first that waits, records or plays goes on when track 1 is muted, and a muted loop
// alone moves nothing
#[test]
fn test_the_looper_plate_asks_for_a_repaint_while_any_track_moves() {
    use LoopState::*;
    let control = LooperControl::default();
    assert!(!looper_moves(&control));
    control.show(Stopped, 480_000, 0, 2_880_000);
    assert!(!looper_moves(&control), "a muted loop alone moves nothing");
    control.show_track(1, Empty, true);
    assert!(looper_moves(&control), "track 2 waits");
    control.show_track(1, Recording, false);
    assert!(looper_moves(&control), "track 2 records");
    control.show_track(1, Empty, false);
    control.show_track(2, Playing, false);
    assert!(looper_moves(&control), "track 3 plays while track 1 is muted");
    control.show_track(2, Stopped, false);
    assert!(!looper_moves(&control));
    control.show(Playing, 480_000, 0, 2_880_000);
    assert!(looper_moves(&control));
}

// A tab selects its track, and the plate's buttons and Level knob then act on that track
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_plates_tabs_choose_the_track_its_buttons_and_level_act_on() {
    let params = GuitarAmpParams::default();
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let plate = Pos2::new(LOOPER_X - ui::icons::ICON_REACH, PLATE_TOP);
    let (mut harness, _) =
        harness_shared(&params, &setter, None, None, |view| view.plate = Some(Open::Looper));
    let control = test_looper();
    loop_shows(LoopState::Playing, 480_000, 0, 2_880_000);
    assert_eq!(control.selected(), 0);
    click(&mut harness, plate + vec2(LOOPER_TABS[2], LOOPER_TAB_Y));
    assert_eq!(control.selected(), 2);
    click(&mut harness, plate + LOOPER_RING);
    click(&mut harness, plate + vec2(LOOPER_BUTTONS_X, LOOPER_STOP[1]));
    click(&mut harness, plate + vec2(LOOPER_BUTTONS_X, LOOPER_CLEAR[1]));
    assert_eq!(control.pending(2), (1, true, true), "track 3's own buttons");
    assert_eq!(control.pending(0), (0, false, false), "track 1 is left alone");
    assert_eq!(control.pending(1), (0, false, false));
    click(&mut harness, plate + vec2(LOOPER_TABS[1], LOOPER_TAB_Y));
    assert_eq!(control.selected(), 1);
    click(&mut harness, plate + LOOPER_RING);
    assert_eq!(control.pending(1).0, 1);
    control.select(0);
}

// The ring is a full circle at the sample that closes a set length, against the set length and
// not the buffer
#[test]
fn test_the_ring_is_a_full_circle_when_the_set_length_is_reached() {
    // Two bars of 96000 in a 60 second buffer: half way is half a circle, the end is all of it
    assert_eq!(
        loop_ring(LoopState::Recording, 96_000, 0, 192_000, None),
        ui::Ring::Filled { fraction: 0.5, color: ui::RING_RED }
    );
    assert_eq!(
        loop_ring(LoopState::Recording, 192_000, 0, 192_000, None),
        ui::Ring::Filled { fraction: 1.0, color: ui::RING_RED }
    );
    // With no length set it fills against the buffer, as it did
    let control = LooperControl::default();
    control.show(LoopState::Recording, 0, 0, 2_880_000);
    assert_eq!(control.fills_against(), 2_880_000);
    control.show_goal(192_000);
    assert_eq!(control.fills_against(), 192_000);
}

// The click's row changes the metronome's own parameters, so the looper's plate and the
// metronome's agree; Bars and Click are the looper's, and are dead while the click is off
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_plates_click_row_sets_the_metronomes_own_parameters() {
    let plate = Pos2::new(LOOPER_X - ui::icons::ICON_REACH, PLATE_TOP);
    let row = |x: f32| plate + vec2(x, LOOPER_ROW_Y);
    let next = |x: f32, width: f32| row(x) + vec2(reach(width) - 2.0, 0.0);
    let run = |on: bool, act: &dyn Fn(&mut Harness)| {
        let params = GuitarAmpParams {
            metronome_on: BoolParam::new("Metronome", on),
            ..GuitarAmpParams::default()
        };
        let host = crate::user_presets::tests::Host::default();
        let setter = ParamSetter::new(&host);
        let (mut harness, _) =
            harness_shared(&params, &setter, None, None, |view| view.plate = Some(Open::Looper));
        act(&mut harness);
        let told = host.told.lock().unwrap();
        let sets =
            |ptr: ParamPtr| told.iter().filter(|(kind, p)| *kind == 's' && *p == ptr).count();
        (
            sets(params.metronome_on.as_ptr()),
            sets(params.metronome_bpm.as_ptr()),
            sets(params.looper_bars.as_ptr()),
            sets(params.looper_click.as_ptr()),
            sets(params.looper_count_in.as_ptr()),
        )
    };
    let side = |x: f32, width: f32| plate + vec2(x + reach(width) - 2.0, LOOPER_SIDE_Y);
    // The switch and the tempo's buttons are the metronome's, on or off
    assert_eq!(run(true, &|h| click(h, row(LOOPER_METRO_X))), (1, 0, 0, 0, 0));
    assert_eq!(run(false, &|h| click(h, row(LOOPER_METRO_X))), (1, 0, 0, 0, 0));
    assert_eq!(
        run(true, &|h| click(h, next(LOOPER_TEMPO_X, TEMPO_WIDTH))),
        (0, 1, 0, 0, 0),
        "tempo up"
    );
    // Bars, Click and Count-in answer while the click is on, and not while it is off
    let bars = |h: &mut Harness| click(h, side(LOOPER_BARS_X, LOOPER_BARS_WIDTH));
    let way = |h: &mut Harness| click(h, next(LOOPER_CLICK_X, LOOPER_CLICK_WIDTH));
    let count = |h: &mut Harness| click(h, side(LOOPER_COUNT_X, LOOPER_COUNT_WIDTH));
    assert_eq!(run(true, &bars), (0, 0, 1, 0, 0));
    assert_eq!(run(true, &way), (0, 0, 0, 1, 0));
    assert_eq!(run(true, &count), (0, 0, 0, 0, 1));
    assert_eq!(run(false, &bars), (0, 0, 0, 0, 0));
    assert_eq!(run(false, &way), (0, 0, 0, 0, 0));
    assert_eq!(run(false, &count), (0, 0, 0, 0, 0));
}

// While a count-in plays the ring lights its beats in amber, a quarter to a beat of four, and the
// plate counts them; before the count-in begins (waiting for the host's downbeat) it says so
#[test]
fn test_the_plate_counts_a_count_in_beat_by_beat() {
    use LoopState::Empty;
    for beat in 1..=4 {
        assert_eq!(
            loop_ring(Empty, 0, 0, 100, Some((beat, 4))),
            ui::Ring::Filled { fraction: beat as f32 / 4.0, color: ui::RING_AMBER }
        );
    }
    let words: Vec<_> = (1..=4).map(|beat| loop_words(Empty, Some((beat, 4))).0).collect();
    assert_eq!(words, ["Count 1", "Count 2", "Count 3", "Count 4"]);
    assert_eq!(loop_words(Empty, Some((0, 4))).0, "Count in");
    assert_eq!(loop_words(Empty, Some((2, 4))).1, "Cancel");
    // Once recording the count is over
    assert_eq!(loop_words(Empty, None), ("Empty", "Record"));
    assert_eq!(loop_ring(Empty, 0, 0, 100, None), ui::Ring::Dark);
    assert_eq!(
        loop_ring(LoopState::Recording, 10, 0, 100, Some((3, 4))),
        ui::Ring::Filled { fraction: 0.1, color: ui::RING_RED }
    );
}

// The plate's buttons are the looper's commands: the big switch presses, Stop stops, Clear
// clears, and the strip icon's own switch presses as the big one does
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_plates_buttons_and_the_icons_switch_send_the_commands() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let plate = Pos2::new(LOOPER_X - ui::icons::ICON_REACH, PLATE_TOP);
    let (mut harness, _) =
        harness_shared(&params, &setter, None, None, |view| view.plate = Some(Open::Looper));
    let control = test_looper();
    assert_eq!(control.pending(0), (0, false, false));
    click(&mut harness, plate + LOOPER_RING);
    assert_eq!(control.pending(0), (1, false, false), "the big switch");
    click(&mut harness, plate + vec2(LOOPER_BUTTONS_X, LOOPER_STOP[1]));
    assert_eq!(control.pending(0), (1, true, false), "Stop");
    click(&mut harness, plate + vec2(LOOPER_BUTTONS_X, LOOPER_CLEAR[1]));
    assert_eq!(control.pending(0), (1, true, true), "Clear");
    // The strip's switch is the same press (and, being outside the plate, closes it)
    click(&mut harness, Pos2::new(LOOPER_X + ui::icons::SWITCH_DX, STRIP_Y));
    assert_eq!(control.pending(0).0, 2, "the icon's switch");
}

/// The looper's plate playing, track 1 selected, with the Undo/Redo button in `take` and Reverse
/// `reversed`, for the pictures
#[cfg(target_os = "linux")]
fn looper_buttons_picture(name: &str, take: crate::looper::Take, reversed: bool) {
    let rate = 48_000;
    loop_shows(LoopState::Playing, 10 * rate, 10 * rate * 3 / 10, 40 * rate);
    test_looper().show_buttons(0, take, reversed);
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| view.plate = Some(Open::Looper)).render_check(name);
    test_looper().show_buttons(0, crate::looper::Take::None, false);
}

// Undo, Redo and Reverse (#611): nothing to take back (Undo dimmed), an overdub to take back,
// one taken back (Redo) and Reverse lit
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_undo_dimmed() {
    looper_buttons_picture("looper_undo_dimmed", crate::looper::Take::None, false);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_undo_lit() {
    looper_buttons_picture("looper_undo", crate::looper::Take::Undo, false);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_redo_and_reverse_lit() {
    looper_buttons_picture("looper_redo_reversed", crate::looper::Take::Redo, true);
}

// A click on Undo / Redo and on Reverse sends the command for the selected track; Undo has no
// effect while there is nothing to take back
#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_plates_undo_and_reverse_send_their_commands_for_the_selected_track() {
    use crate::looper::Take;
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let plate = Pos2::new(LOOPER_X - ui::icons::ICON_REACH, PLATE_TOP);
    let (mut harness, _) =
        harness_shared(&params, &setter, None, None, |view| view.plate = Some(Open::Looper));
    let control = test_looper();
    assert_eq!(control.pending_buttons(0), (false, false));
    click(&mut harness, plate + LOOPER_UNDO);
    assert_eq!(
        control.pending_buttons(0),
        (false, false),
        "Undo is dimmed with nothing to take back"
    );
    click(&mut harness, plate + LOOPER_REVERSE);
    assert_eq!(control.pending_buttons(0), (false, true), "Reverse");
    control.show_buttons(0, Take::Undo, false);
    click(&mut harness, plate + LOOPER_UNDO);
    assert_eq!(control.pending_buttons(0), (true, true), "Undo");
    // Track 3 selected: the commands are its own
    control.select(2);
    control.show_buttons(2, Take::Redo, false);
    click(&mut harness, plate + LOOPER_UNDO);
    click(&mut harness, plate + LOOPER_REVERSE);
    assert_eq!(control.pending_buttons(2), (true, true), "Redo and Reverse of track 3");
    control.select(0);
    control.show_buttons(0, Take::None, false);
    control.show_buttons(2, Take::None, false);
    assert_eq!(undo_word(Take::Redo), "Redo");
    assert_eq!(undo_word(Take::Undo), "Undo");
    assert_eq!(undo_word(Take::None), "Undo");
}

// What the plate says of each state: the ring, the two words and Stop's name
#[test]
fn test_the_looper_plate_says_what_the_loop_is_doing_and_what_a_press_does_next() {
    use LoopState::*;
    let all = [Empty, Recording, Playing, Overdubbing, Stopped];
    // A press walks Record, Play, Overdub and back to Play
    let next: Vec<_> = all.iter().map(|&state| loop_words(state, None).1).collect();
    assert_eq!(next, ["Record", "Play", "Overdub", "Play", "Play"]);
    assert_eq!(stop_word(Playing), "Mute");
    assert_eq!(stop_word(Overdubbing), "Mute");
    assert_eq!(stop_word(Stopped), "Resume");
    assert_eq!(stop_word(Empty), "Stop");
    // Nothing burns when there is nothing to hear; a recording fills against the buffer
    assert_eq!(loop_ring(Empty, 0, 0, 100, None), ui::Ring::Dark);
    assert_eq!(loop_ring(Stopped, 50, 10, 100, None), ui::Ring::Dark);
    assert_eq!(
        loop_ring(Recording, 25, 0, 100, None),
        ui::Ring::Filled { fraction: 0.25, color: ui::RING_RED }
    );
    // A loop that plays has its head where its position is, in its length
    assert_eq!(
        loop_ring(Playing, 100, 50, 400, None),
        ui::Ring::Head { fraction: 0.5, color: ui::RING_GREEN }
    );
    assert_eq!(
        loop_ring(Overdubbing, 100, 25, 400, None),
        ui::Ring::Head { fraction: 0.25, color: ui::RING_AMBER }
    );
    // No length, no capacity: no dividing by nothing
    assert_eq!(
        loop_ring(Playing, 0, 0, 0, None),
        ui::Ring::Head { fraction: 0.0, color: ui::RING_GREEN }
    );
    // The strip's lamp: only a loop that sounds or records lights it
    assert_eq!(loop_lamp(Empty), Beat::Dark);
    assert_eq!(loop_lamp(Stopped), Beat::Dark);
    assert_ne!(loop_lamp(Recording), loop_lamp(Playing));
    assert_ne!(loop_lamp(Playing), loop_lamp(Overdubbing));
}

/// Every pair of parts that runs into each other (2 points apart counts) and every part
/// over the plate's edge, one line each, so a layout change is mended in one run
fn overlaps(parts: &[(&str, Rect)], plate: Rect) -> Vec<String> {
    let mut faults = Vec::new();
    for (index, (name, rect)) in parts.iter().enumerate() {
        for (other, other_rect) in &parts[index + 1..] {
            if rect.expand(2.0).intersects(*other_rect) {
                faults.push(format!("{name} runs into {other}"));
            }
        }
        if !plate.shrink(6.0).contains_rect(*rect) {
            faults.push(format!("{name} is over the plate's edge"));
        }
    }
    faults
}

// Nothing on the looper's plate runs into anything else or over the plate's edge: the ring
// with its lamps and the switch in it, the buttons with their captions, the knob
#[test]
fn test_the_looper_plate_stands_clear_of_itself_and_of_its_edges() {
    let ring_reach = LOOPER_RING_RADIUS + ui::ring::RING_LAMP_RADIUS;
    // A caption's half extents were measured at 13 pt: they grow with the text's size
    let caption_half = |half_width: f32| vec2(half_width, 7.0) * (LOOPER_TEXT_SIZE / 13.0);
    let around = |at: Vec2, half: Vec2| Rect::from_center_size(at.to_pos2(), 2.0 * half);
    let parts = [
        ("the ring", around(LOOPER_RING, Vec2::splat(ring_reach))),
        ("the stop caption", around(vec2(LOOPER_BUTTONS_X, LOOPER_STOP[0]), caption_half(24.0))),
        ("the stop button", around(vec2(LOOPER_BUTTONS_X, LOOPER_STOP[1]), Vec2::splat(BUTTON))),
        ("the clear caption", around(vec2(LOOPER_BUTTONS_X, LOOPER_CLEAR[0]), caption_half(24.0))),
        ("the clear button", around(vec2(LOOPER_BUTTONS_X, LOOPER_CLEAR[1]), Vec2::splat(BUTTON))),
        (
            "the level knob and its tape",
            Rect::from_min_max(
                (LOOPER_LEVEL - Vec2::splat(LOOPER_LEVEL_RADIUS + TICKS)).to_pos2(),
                (LOOPER_LEVEL + vec2(LOOPER_LEVEL_RADIUS + TICKS, LOOPER_LEVEL_RADIUS + 54.0))
                    .to_pos2(),
            ),
        ),
    ];
    // The click's row: its lamp and button, the tempo with its buttons, the two steppers with
    // theirs, each with its caption over it
    let row = |x: f32| vec2(x, LOOPER_ROW_Y);
    let caption = |x: f32| vec2(x, LOOPER_ROW_CAPTION_Y);
    let stepper_box = |x: f32, width: f32| around(row(x), vec2(reach(width) + BUTTON, 11.0));
    let row_parts = [
        ("the metro lamp", around(row(LOOPER_METRO_LED_X), Vec2::splat(LAMP))),
        ("the metro button", around(row(LOOPER_METRO_X), Vec2::splat(BUTTON))),
        ("the metro caption", around(caption(LOOPER_METRO_X), caption_half(26.0))),
        ("the tempo", stepper_box(LOOPER_TEMPO_X, TEMPO_WIDTH)),
        ("the tempo caption", around(caption(LOOPER_TEMPO_X), caption_half(26.0))),
        ("the click stepper", stepper_box(LOOPER_CLICK_X, LOOPER_CLICK_WIDTH)),
        ("the click caption", around(caption(LOOPER_CLICK_X), caption_half(24.0))),
    ];
    // Bars under the Level knob and the Count-in under Clear, a caption over each
    let side = |x: f32| vec2(x, LOOPER_SIDE_Y);
    let side_caption = |x: f32| vec2(x, LOOPER_SIDE_CAPTION_Y);
    let side_parts = [
        (
            "the bars stepper",
            around(side(LOOPER_BARS_X), vec2(reach(LOOPER_BARS_WIDTH) + BUTTON, 11.0)),
        ),
        ("the bars caption", around(side_caption(LOOPER_BARS_X), caption_half(24.0))),
        (
            "the count-in stepper",
            around(side(LOOPER_COUNT_X), vec2(reach(LOOPER_COUNT_WIDTH) + BUTTON, 11.0)),
        ),
        ("the count-in caption", around(side_caption(LOOPER_COUNT_X), caption_half(34.0))),
    ];
    // Undo / Redo and Reverse (#611), a caption over each and Reverse's lamp beside it
    let undo_parts = [
        (
            "the undo caption",
            around(LOOPER_UNDO + vec2(0.0, LOOPER_CAPTION_DY), caption_half(18.0)),
        ),
        ("the undo button", around(LOOPER_UNDO, Vec2::splat(BUTTON))),
        (
            "the reverse caption",
            around(LOOPER_REVERSE + vec2(0.0, LOOPER_CAPTION_DY), caption_half(28.0)),
        ),
        ("the reverse button", around(LOOPER_REVERSE, Vec2::splat(BUTTON))),
        (
            "the reverse lamp",
            around(LOOPER_REVERSE + vec2(LOOPER_REVERSE_LED_DX, 0.0), Vec2::splat(LAMP)),
        ),
    ];
    let parts: Vec<_> =
        parts.into_iter().chain(row_parts).chain(side_parts).chain(undo_parts).collect();
    let plate = Rect::from_min_size(Pos2::ZERO, vec2(LOOPER_WIDTH, LOOPER_HEIGHT));
    // The ring is round, but its box is square: the box's corners are empty, and Undo and Reverse
    // stand in the one below the ring, so a box against them is no collision. The circle itself is
    // held clear of them below, so this exemption hides no overlap with the lamps
    let faults: Vec<_> = overlaps(&parts, plate)
        .into_iter()
        .filter(|fault| {
            !(fault.starts_with("the ring runs into the re")
                || fault.starts_with("the ring runs into the un"))
        })
        .collect();
    assert!(faults.is_empty(), "the looper plate's parts collide:\n{}", faults.join("\n"));
    for (name, rect) in
        parts.iter().filter(|(name, _)| name.contains("undo") || name.contains("reverse"))
    {
        let nearest = LOOPER_RING.to_pos2().clamp(rect.min, rect.max);
        let gap = nearest.distance(LOOPER_RING.to_pos2()) - ring_reach;
        assert!(gap >= 2.0, "{name} is {gap} from the ring's lamps");
    }
    // The state's word is in the ring over the switch, the next action's under it, both inside
    // the ring's lamps; its half height was 7 at 12 pt and grows with LOOPER_STATE_SIZE
    const STATE_HALF: f32 = 7.0 * (LOOPER_STATE_SIZE / 12.0);
    const { assert!(-LOOPER_STATE_DY > 37.0 && LOOPER_NEXT_DY > 37.0) };
    const { assert!(-LOOPER_STATE_DY + STATE_HALF < LOOPER_RING_RADIUS - 3.6) };
    const { assert!(LOOPER_NEXT_DY + STATE_HALF < LOOPER_RING_RADIUS - 3.6) };
    // The title is above the ring
    assert!(LOOPER_RING.y - ring_reach > ui::plate::PLATE_TITLE_HEIGHT - 4.0);
}

/// The presets folder of a test: one that is not there, so the banks are the two every player
/// has, whatever is on this machine
#[cfg(target_os = "linux")]
fn no_presets_folder() {
    let nowhere = std::env::temp_dir().join("hojt-snapshot-no-presets");
    std::env::set_var(user_presets::FOLDER_ENV, &nowhere);
    assert!(!nowhere.exists(), "{nowhere:?} is there: the list would show its banks");
}

/// The preset plate on the factory bank
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // its tests draw, and run on Linux alone
fn presets_open(view: &mut View) {
    view.plate = Some(Open::Presets(Menu {
        listed: user_presets::FACTORY.to_owned(),
        files: Vec::new(),
        naming: None,
    }));
}

// The preset plate open on the factory bank, under the display, with its foot
#[test]
#[cfg(target_os = "linux")]
fn test_the_preset_menu_looks_as_it_did() {
    let _folder = FOLDER_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    no_presets_folder();
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, presets_open).render_check("preset_menu");
}

/// How far a stepper's buttons stand out from the middle of its tape
fn reach(width: f32) -> f32 {
    width / 2.0 + 22.0
}

// A stepper's button and a small footswitch, half across; how far a knob's ticks reach
// out from its rim, and how far a lamp of a meter or a signal lamp reaches from its middle
const BUTTON: f32 = 11.0;
const SWITCH: f32 = 25.0;
const TICKS: f32 = 13.0;
const LAMP: f32 = 11.0;

/// From left to right, the room each control of a row takes along it: each one must end before the
/// next begins
fn in_a_row(row: &[(&str, f32, f32)]) {
    for pair in row.windows(2) {
        let ((a, _, a_right), (b, b_left, _)) = (pair[0], pair[1]);
        assert!(a_right + 4.0 < b_left, "{a} runs into {b}");
    }
}

/// The strip's face, in window points: the strip runs to the window's edges (as `slim_strip` is
/// given it), from the top of the window to the lower edge of the plate
fn strip_face() -> Rect {
    strip_face_shifted(0.0)
}

/// The face of a strip `shift` points wider than the default
fn strip_face_shifted(shift: f32) -> Rect {
    Rect::from_min_max(
        Pos2::ZERO,
        Pos2::new(WINDOW_WIDTH as f32 + shift, BENCH_MARGIN + SLIM_STRIP_HEIGHT),
    )
}

/// The strips of the widths a window may give it: the narrowest, today's, a very wide one
fn strip_shifts() -> [f32; 3] {
    [STRIP_MIN_WIDTH - WINDOW_WIDTH as f32, 0.0, 2600.0]
}

/// What stands on the strip, and the room each part takes, in points from the window's top
/// left corner, from the left to the right of the strip: the print of `ui::slim_strip` (the
/// logo) and every control. The strip is `shift` points wider than the default: what is at its
/// right end moves with it, and what is in the middle half as far
fn strip_parts_shifted(shift: f32) -> Vec<(&'static str, Rect)> {
    let print = ui::slim_print(strip_face_shifted(shift));
    let (right, middle) = (vec2(shift, 0.0), vec2(shift / 2.0, 0.0));
    let around = |at: Vec2, half: Vec2| Rect::from_center_size(at.to_pos2(), 2.0 * half);
    let meter =
        |at: Vec2| around(at, vec2(METER_WIDTH / 2.0, ui::widgets::WIDE_METER_HEIGHT / 2.0 + 2.0));
    let caption =
        |at: Vec2, width: f32| around(vec2(at.x, METER_CAPTION_Y), vec2(width / 2.0, 7.0));
    let knob = |at: Vec2| around(at, Vec2::splat(KNOB_REACH));
    let icon = |x: f32, switch: bool| {
        Rect::from_min_max(
            Pos2::new(x - ui::icons::ICON_REACH, STRIP_Y - ui::icons::ICON_SIZE / 2.0),
            Pos2::new(
                x + if switch { ui::icons::SWITCH_REACH } else { ui::icons::ICON_REACH },
                STRIP_Y + ui::icons::ICON_SIZE / 2.0,
            ),
        )
    };
    vec![
        ("the input meter", meter(INPUT_METER)),
        ("the input meter's caption", caption(INPUT_METER, 52.0)),
        ("the Input knob", knob(INPUT_KNOB)),
        (
            "the preset display",
            around(vec2(PRESET_X, STRIP_Y), vec2(PRESET_WIDTH / 2.0, LED_HEIGHT / 2.0)),
        ),
        ("the metronome", icon(METRONOME_X + middle.x, true)),
        ("the looper", icon(LOOPER_X + middle.x, true)),
        ("the tuner", icon(TUNER_X + middle.x, true)),
        ("the settings", icon(SETTINGS_X + middle.x, false)),
        ("the no-audio lamp", ui::audio_lamp::rect((AUDIO_LAMP + middle).to_pos2())),
        ("the Width caption", around(WIDTH_CAPTION + right, vec2(WIDTH_CAPTION_WIDTH / 2.0, 7.0))),
        ("the Width knob", knob(WIDTH_KNOB + right)),
        ("the output knob", knob(OUTPUT_KNOB + right)),
        ("the output meter", meter(OUTPUT_METER + right)),
        ("the output meter's caption", caption(OUTPUT_METER + right, 62.0)),
        ("the clip lamp", around(CLIP_LAMP + right, Vec2::splat(LAMP))),
        ("the clip lamp's caption", around(CLIP_LAMP + CLIP_CAPTION + right, vec2(24.0, 7.0))),
        ("the logo", print.logo),
    ]
}

#[test]
fn test_nothing_on_the_strip_overlaps_and_it_reads_from_the_left_to_the_right() {
    for shift in strip_shifts() {
        nothing_overlaps_on_a_strip_wider_by(shift);
    }
}

fn nothing_overlaps_on_a_strip_wider_by(shift: f32) {
    let parts = strip_parts_shifted(shift);
    for (index, (name, rect)) in parts.iter().enumerate() {
        for (other, other_rect) in &parts[index + 1..] {
            assert!(
                !rect.expand(2.0).intersects(*other_rect),
                "{name} {rect:?} runs into {other} {other_rect:?}"
            );
        }
    }
    // The signal runs from left to right: what comes in, the preset, the icons, what goes out
    let at = |name: &str| parts.iter().find(|part| part.0 == name).unwrap().1.center().x;
    let order = [
        "the input meter",
        "the Input knob",
        "the preset display",
        "the metronome",
        "the looper",
        "the tuner",
        "the settings",
        "the Width caption",
        "the Width knob",
        "the output knob",
        "the output meter",
        "the clip lamp",
        "the logo",
    ];
    for pair in order.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{} is not left of {}", pair[0], pair[1]);
    }
    // Room to spare between the groups, as many points before the icons as after them
    let room = |from: &str, to: &str| {
        let find = |name: &str| parts.iter().find(|part| part.0 == name).unwrap().1;
        find(to).left() - find(from).right()
    };
    let (before, after) =
        (room("the preset display", "the metronome"), room("the settings", "the Width caption"));
    assert!((before - after).abs() < 0.5 && before > 40.0, "{before} {after} at {shift}");
}

#[test]
fn test_nothing_on_the_strip_reaches_its_edges_or_the_line_under_it() {
    for shift in strip_shifts() {
        let face = strip_face_shifted(shift);
        for (name, rect) in strip_parts_shifted(shift) {
            assert!(
                face.shrink(2.0).contains_rect(rect),
                "{name} {rect:?} is not on the strip's face {face:?} wider by {shift}"
            );
        }
    }
    // The strip is slim, and the line starts under it, a bench margin away from it
    assert_eq!(STRIP_HEIGHT, 82.0);
    const {
        assert!(STACK_TOP >= BENCH_MARGIN + STRIP_HEIGHT + BENCH_MARGIN);
    }
    // The plates open under the strip, never over its controls
    const { assert!(PLATE_TOP > BENCH_MARGIN + STRIP_HEIGHT) };
    // The controls end where the print begins
    let logo = ui::slim_print(strip_face()).logo;
    assert!((PRINT_LEFT - logo.left()).abs() < 0.01);
    // The center line: every row of controls is on it, as the icons are
    assert_eq!(STRIP_Y, INPUT_KNOB.y);
    assert_eq!(STRIP_Y, OUTPUT_KNOB.y);
    assert_eq!(STRIP_Y, WIDTH_KNOB.y);
}

#[test]
fn test_the_strip_holds_the_preset_display_the_tuner_takes_the_place_of() {
    // The tuner's display is the preset display's size, in its place
    assert_eq!(led_width(PRESET_CHARS), PRESET_WIDTH);
    // What the display says is cut two characters short of its end, for the marker
    const { assert!(PRESET_CHARS > BANK_SHOWN_CHARS + 3 + USER_NAME_CHARS + 1 - 3) };
}

// The input and the output are made alike: a meter with its caption over it, a knob beside it
#[test]
fn test_the_input_and_the_output_are_made_alike() {
    assert_eq!(INPUT_METER.y, OUTPUT_METER.y);
    assert_eq!(INPUT_KNOB.y, OUTPUT_KNOB.y);
    // The input's knob is right of its meter, the output's left of its meter
    const { assert!(INPUT_KNOB.x > INPUT_METER.x && OUTPUT_KNOB.x < OUTPUT_METER.x) };
    let gap = |meter: Vec2, knob: Vec2| (meter.x - knob.x).abs() - METER_REACH - KNOB_REACH;
    assert_eq!(gap(INPUT_METER, INPUT_KNOB), gap(OUTPUT_METER, OUTPUT_KNOB));
}

#[test]
fn test_the_icons_stand_a_pitch_apart_between_the_preset_display_and_the_output() {
    // The room left is shared: as much before the icons as after them
    let before = METRONOME_X - ui::icons::ICON_REACH - PRESET_END;
    let after = OUTPUT_LEFT - (SETTINGS_X + ui::icons::ICON_REACH);
    assert!((before - after).abs() < 0.01 && before > 40.0, "{before} {after}");
    assert_eq!(LOOPER_X - METRONOME_X, ICON_PITCH);
    assert_eq!(TUNER_X - LOOPER_X, SETTINGS_X - TUNER_X);
    assert_eq!(TUNER_X - LOOPER_X, ICON_PITCH);
    // An icon with a switch reaches the next icon's room, no further
    const { assert!(METRONOME_X + ui::icons::SWITCH_REACH + 4.0 < LOOPER_X - ui::icons::ICON_REACH) };
    const { assert!(LOOPER_X + ui::icons::SWITCH_REACH + 4.0 < TUNER_X - ui::icons::ICON_REACH) };
    const { assert!(TUNER_X + ui::icons::SWITCH_REACH + 4.0 < SETTINGS_X - ui::icons::ICON_REACH) };
}

/// The plate each of the three opens, where it stands in the window
fn plate_rects() -> [(&'static str, Rect, Rect); 4] {
    // The plate as the drop panel sizes it, with a full ten rows in its columns
    let rows = vec![Row::default(); ui::widgets::DROP_ROWS];
    let preset_plate = ui::widgets::drop_panel_size(&preset_columns(&rows, &rows), FOOT_HEIGHT);
    let below = |left: f32, width: f32, height: f32| {
        Rect::from_min_size(Pos2::new(left, PLATE_TOP), vec2(width, height))
    };
    [
        (
            "the preset plate",
            below(PRESET_X - preset_plate.x / 2.0, preset_plate.x, preset_plate.y),
            Rect::from_center_size(Pos2::new(PRESET_X, STRIP_Y), vec2(PRESET_WIDTH, LED_HEIGHT)),
        ),
        (
            "the metronome's plate",
            below(METRONOME_X - ui::icons::ICON_REACH, METRONOME_WIDTH, METRONOME_HEIGHT),
            Rect::from_center_size(
                Pos2::new(METRONOME_X, STRIP_Y),
                Vec2::splat(ui::icons::ICON_SIZE),
            ),
        ),
        (
            "the looper's plate",
            below(LOOPER_X - ui::icons::ICON_REACH, LOOPER_WIDTH, LOOPER_HEIGHT),
            Rect::from_center_size(Pos2::new(LOOPER_X, STRIP_Y), Vec2::splat(ui::icons::ICON_SIZE)),
        ),
        (
            "the settings plate",
            below(
                SETTINGS_X + ui::icons::ICON_REACH - SETTINGS_WIDTH,
                SETTINGS_WIDTH,
                settings_height(11),
            ),
            Rect::from_center_size(
                Pos2::new(SETTINGS_X, STRIP_Y),
                Vec2::splat(ui::icons::ICON_SIZE),
            ),
        ),
    ]
}

#[test]
fn test_each_plate_opens_under_the_control_that_opens_it_and_inside_the_window() {
    let window = Rect::from_min_size(Pos2::ZERO, vec2(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32));
    for (name, plate, opener) in plate_rects() {
        assert!(window.contains_rect(plate), "{name} {plate:?} is out of the window");
        // Under the strip, and its opener is over it, not in its way
        assert!(plate.top() > BENCH_MARGIN + STRIP_HEIGHT, "{name}");
        assert!(opener.bottom() < plate.top(), "{name}");
        // Its edge lines up with the opener's: the display's left edge, or under the icon
        assert!(
            plate.left() <= opener.center().x && opener.center().x <= plate.right(),
            "{name} is not under its opener"
        );
    }
}

#[test]
fn test_the_preset_plates_foot_holds_the_name_the_folder_and_save_apart() {
    // The foot is as wide as the plate inside its padding
    let none: [Row; 0] = [];
    let foot = ui::widgets::drop_panel_size(&preset_columns(&none, &none), FOOT_HEIGHT).x
        - 2.0 * ui::widgets::DROP_PADDING;
    let save = foot - FOOT_SAVE_REACH + 3.0;
    let folder = save - FOOT_BUTTON_SPREAD;
    in_a_row(&[
        ("the name display", 0.0, led_width(FOOT_CHARS)),
        ("the Folder button", folder - BUTTON, folder + BUTTON),
        ("the Save button", save - BUTTON, save + BUTTON),
        ("the plate's edge", foot, foot),
    ]);
    // Their captions are under them and clear of each other
    in_a_row(&[
        ("the Folder caption", folder - 20.0, folder + 20.0),
        ("the Save caption", save - 15.0, save + 15.0),
    ]);
    // The display and the buttons with their captions fit the foot's height
    const { assert!(FOOT_NAME_Y + LED_HEIGHT / 2.0 < FOOT_HEIGHT) };
    const { assert!(FOOT_BUTTON_Y + FOOT_CAPTION_DY + 7.0 < FOOT_HEIGHT) };
    // A name typed fits the display, with the caret
    const { assert!(NEW_PRESET_CHARS < FOOT_CHARS) };
}

/// The preset plate's two columns with `presets` rows in the second
fn preset_columns<'a>(banks: &'a [Row], presets: &'a [Row]) -> [Column<'a>; 2] {
    [
        Column { title: "Bank", key: "banks", width: DROP_BANK_WIDTH, rows: banks },
        Column { title: "Preset", key: "presets", width: DROP_PRESET_WIDTH, rows: presets },
    ]
}

// #705: the plate shows ten rows before it scrolls, a shorter list makes it shorter, and a longer
// one no taller
#[test]
fn test_the_preset_plate_shows_ten_rows_before_it_scrolls() {
    assert_eq!(ui::widgets::DROP_ROWS, 10);
    assert!(PRESETS.len() > ui::widgets::DROP_ROWS, "the factory bank must scroll");
    let rows = |count: usize| vec![Row::default(); count];
    let banks = bank_rows(&[user_presets::FACTORY.to_owned()], user_presets::FACTORY, None);
    let height = |count: usize| {
        ui::widgets::drop_panel_size(&preset_columns(&banks, &rows(count)), FOOT_HEIGHT).y
    };
    // Ten rows of 30 and nine gaps of 8, the caption (22), the padding (14 twice) and the foot
    assert_eq!(height(10), 10.0 * 30.0 + 9.0 * 8.0 + 22.0 + 2.0 * 14.0 + FOOT_HEIGHT);
    assert_eq!(height(10), 482.0);
    assert_eq!(height(PRESETS.len()), height(10), "more rows scroll, the plate stays as it is");
    assert_eq!(height(11), height(10));
    assert!(height(7) < height(10), "a shorter list is a shorter plate");
}

// #705: a preset name of the longest length the list shows lays out within its row, with the text
// inset in front of it (the chrome bar stands outside the tape, in its own lane)
#[test]
#[cfg(target_os = "linux")]
fn test_a_preset_name_of_the_longest_length_fits_its_row() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let harness = harness_of(&params, &setter, None, presets_open);
    let painter = nih_plug_egui::egui::Painter::new(
        harness.ctx.clone(),
        nih_plug_egui::egui::LayerId::background(),
        Rect::EVERYTHING,
    );
    // The widest letter of the mono face, as many of them as a preset name may have
    let worst = "W".repeat(DROP_PRESET_CHARS);
    let (width, inset) = ui::widgets::drop_text_width(&painter, &worst);
    assert!(width + inset <= DROP_PRESET_WIDTH, "{width} + {inset} is over {DROP_PRESET_WIDTH}");
    let (width, inset) = ui::widgets::drop_text_width(&painter, &"W".repeat(DROP_BANK_CHARS));
    assert!(width + inset <= DROP_BANK_WIDTH, "{width} + {inset} is over {DROP_BANK_WIDTH}");
    // The longest name that can be typed for a new preset is shown whole in a row
    const { assert!(NEW_PRESET_CHARS <= DROP_PRESET_CHARS) };
}

#[test]
fn test_the_metronomes_plate_stands_clear_of_itself_and_of_its_edges() {
    let stepper_reach = |width: f32| width / 2.0 + STEPPER_REACH;
    in_a_row(&[
        ("the plate's edge", 0.0, METRONOME_PAD - 8.0),
        ("the tempo", TEMPO_X - stepper_reach(TEMPO_WIDTH), TEMPO_X + stepper_reach(TEMPO_WIDTH)),
        ("Tap", TAP_X - SAVE_REACH, TAP_X + SAVE_REACH),
        ("the steppers", STEPPERS_X - COLUMN_WIDTH / 2.0, STEPPERS_X + COLUMN_WIDTH / 2.0),
        ("the volume", CLICK_VOLUME.x - CLICK_REACH, CLICK_VOLUME.x + CLICK_REACH),
        ("Sync", METRONOME_SYNC_X - SAVE_REACH, METRONOME_SYNC_X + SAVE_REACH),
        ("the plate's edge", METRONOME_WIDTH - METRONOME_PAD + 8.0, METRONOME_WIDTH),
    ]);
    // The narrower stepper is inside the column the wider one makes
    const { assert!(SIGNATURE_WIDTH < SOUND_WIDTH) };
    // Under the sound, the meter and the click's output side by side, clear of each other
    // and inside the column, which the sound's stepper is centred over
    in_a_row(&[
        (
            "the meter",
            SIGNATURE_X - stepper_reach(SIGNATURE_WIDTH),
            SIGNATURE_X + stepper_reach(SIGNATURE_WIDTH),
        ),
        (
            "the click's output",
            CLICK_OUT_X - stepper_reach(OUT_WIDTH),
            CLICK_OUT_X + stepper_reach(OUT_WIDTH),
        ),
    ]);
    assert!(SIGNATURE_X - stepper_reach(SIGNATURE_WIDTH) >= STEPPERS_X - COLUMN_WIDTH / 2.0 - 0.01);
    assert!(CLICK_OUT_X + stepper_reach(OUT_WIDTH) <= STEPPERS_X + COLUMN_WIDTH / 2.0 + 0.01);
    // Top to bottom in the column: the title, then caption, tape, caption, tape, each clear
    // of the next, all on the plate
    let tape = 11.0;
    let caption = 7.0;
    let column = [
        ui::plate::PLATE_TITLE_HEIGHT,
        SOUND_CAPTION_Y - caption,
        SOUND_CAPTION_Y + caption,
        SOUND_Y - tape,
        SOUND_Y + tape,
        SIGNATURE_CAPTION_Y - caption,
        SIGNATURE_CAPTION_Y + caption,
        SIGNATURE_Y - tape,
        SIGNATURE_Y + tape,
    ];
    assert!(column.windows(2).all(|pair| pair[0] < pair[1]), "{column:?}");
    assert!(column[8] + 8.0 < METRONOME_HEIGHT);
    // The tempo's display and its caption, and Tap, on the same rows as the sound's caption
    assert_eq!(TEMPO_CAPTION_Y, SOUND_CAPTION_Y);
    const { assert!(TEMPO_CAPTION_Y + 7.0 < TEMPO_Y - LED_HEIGHT / 2.0) };
    const { assert!(TEMPO_Y + LED_HEIGHT / 2.0 < METRONOME_HEIGHT) };
    // The volume knob, with its caption and its tape, ends on the plate
    let tape_bottom = CLICK_VOLUME.y + CLICK_RADIUS + 18.0 + 15.0 + 2.0 + 16.0;
    assert!(tape_bottom + 4.0 < METRONOME_HEIGHT, "{tape_bottom}");
    // The Sync button under its LED under its caption, on the plate
    let [caption, led, button] = SYNC_STACK;
    assert!(caption + 8.0 < led - 12.0 && led + 12.0 < button - BUTTON - 2.0);
    assert!(button + BUTTON < METRONOME_HEIGHT);
}

#[test]
fn test_the_settings_plate_holds_every_row_the_note_and_the_buttons() {
    // A row's stepper reaches its buttons past its tape, and all of it is on the plate
    let row = SETTINGS_PAD
        + SETTINGS_CAPTION_WIDTH
        + SETTINGS_OVERHANG
        + SETTINGS_TAPE_WIDTH
        + SETTINGS_OVERHANG;
    assert!(row + SETTINGS_PAD <= SETTINGS_WIDTH + 0.01);
    // The audio's ten rows and the cabinet's, the note and the buttons grow the plate
    let (plugin, standalone) = (settings_height(1), settings_height(11));
    assert!(plugin < standalone);
    assert_eq!(standalone - plugin, 10.0 * SETTINGS_ROW_HEIGHT);
    // The longest cabinet name fits the tape
    assert!(SETTINGS_CAB_CHARS as f32 * 8.5 < SETTINGS_TAPE_WIDTH);
    // The plate is on the window under the icon, with room under it for the pedals' titles
    assert!(PLATE_TOP + standalone < WINDOW_HEIGHT as f32);
}

#[test]
fn test_a_stepper_goes_round_its_list() {
    use TimeSignature::*;
    assert_eq!(neighbour(&TimeSignature::ALL, SixEight, Step::Next), TwoFour);
    assert_eq!(neighbour(&TimeSignature::ALL, TwoFour, Step::Previous), SixEight);
    assert_eq!(neighbour(&Sound::ALL, Sound::Beep, Step::Next), Sound::Click);
}

// One plate at a time, by the shape of the view: a field holds the plate that is open, so
// opening one is closing the other
#[test]
fn test_opening_a_plate_closes_the_one_that_was_open() {
    let params = GuitarAmpParams::default();
    let mut view = fresh_view(&params, &LampReading::new());
    assert!(view.plate.is_none());
    for which in
        [Plates::Presets, Plates::Metronome, Plates::Looper, Plates::Settings, Plates::Metronome]
    {
        let open = |which| {
            move || match which {
                Plates::Presets => Open::Presets(Menu {
                    listed: user_presets::FACTORY.to_owned(),
                    files: Vec::new(),
                    naming: None,
                }),
                Plates::Metronome => Open::Metronome,
                Plates::Looper => Open::Looper,
                Plates::Settings => Open::Settings(None),
            }
        };
        view.toggle_plate(which, None, open(which));
        // It is the plate that is open, and no other
        for other in [Plates::Presets, Plates::Metronome, Plates::Looper, Plates::Settings] {
            assert_eq!(view.is_open(other), other == which, "{other:?} after {which:?}");
        }
    }
    // Its own icon again closes it
    view.toggle_plate(Plates::Metronome, None, || Open::Metronome);
    assert!(view.plate.is_none());
    // A name being typed does not outlast the plate it was typed on
    view.saving = Some("Big".to_owned());
    view.close_plate(None);
    assert!(view.saving.is_none());
}

/// Where the icon of `plate` is, in window points
#[cfg(target_os = "linux")]
fn opener(plate: Plates) -> Pos2 {
    match plate {
        Plates::Presets => Pos2::new(PRESET_X, STRIP_Y),
        Plates::Metronome => Pos2::new(METRONOME_X, STRIP_Y),
        Plates::Looper => Pos2::new(LOOPER_X, STRIP_Y),
        Plates::Settings => Pos2::new(SETTINGS_X, STRIP_Y),
    }
}

// The same by clicks in the window: an icon opens its plate and the plate that was open is
// gone, the same icon closes it, and so do a click outside and escape
#[test]
#[cfg(target_os = "linux")]
fn test_no_plate_opens_beside_another() {
    let _folder = FOLDER_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    no_presets_folder();
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = harness_shared(&params, &setter, None, None, |_| {});
    let open = |view: &Rc<RefCell<View>>| -> Vec<Plates> {
        [Plates::Presets, Plates::Metronome, Plates::Looper, Plates::Settings]
            .into_iter()
            .filter(|&plate| view.borrow().is_open(plate))
            .collect()
    };
    assert!(open(&view).is_empty());
    for plate in [
        Plates::Metronome,
        Plates::Looper,
        Plates::Settings,
        Plates::Presets,
        Plates::Metronome,
        Plates::Presets,
    ] {
        click(&mut harness, opener(plate));
        assert_eq!(open(&view), [plate], "after a click on the icon of {plate:?}");
    }
    // The icon of the plate that is open closes it
    click(&mut harness, opener(Plates::Presets));
    assert!(open(&view).is_empty());
    // A click outside it closes it: on the bench between the strip and the line
    click(&mut harness, opener(Plates::Metronome));
    assert_eq!(open(&view), [Plates::Metronome]);
    click(&mut harness, Pos2::new(3.0, 300.0));
    assert!(open(&view).is_empty(), "a click outside left {:?}", open(&view));
    // And so does escape
    click(&mut harness, opener(Plates::Settings));
    assert_eq!(open(&view), [Plates::Settings]);
    harness.press_key(nih_plug_egui::egui::Key::Escape);
    harness.run_ok();
    assert!(open(&view).is_empty(), "escape left {:?}", open(&view));
}

// A click inside a plate is the plate's: it neither closes it nor opens another
#[test]
#[cfg(target_os = "linux")]
fn test_a_click_on_a_plate_leaves_it_open() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) =
        harness_shared(&params, &setter, None, None, |view| view.plate = Some(Open::Metronome));
    // On its title, where there is no control
    click(&mut harness, Pos2::new(METRONOME_X + 60.0, PLATE_TOP + 19.0));
    assert!(view.borrow().is_open(Plates::Metronome));
}

/// A folder for a test of its own, made empty, which the presets are kept in while `body` runs
#[cfg(target_os = "linux")]
fn with_presets_in(name: &str, body: impl FnOnce(&std::path::Path)) {
    let _folder = FOLDER_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = crate::user_cab::tests::test_dir(name);
    std::env::set_var(user_presets::FOLDER_ENV, &dir);
    body(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

// #264: a name for a new preset may hold spaces. Save is pressed, the name is typed in the
// plate's foot with its space as the host hands it over, and enter keeps it
#[test]
#[cfg(target_os = "linux")]
fn test_a_new_preset_is_saved_under_a_name_with_spaces() {
    use nih_plug_egui::egui::Key;
    with_presets_in("editor-names-with-spaces", |dir| {
        let params = GuitarAmpParams::default();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = harness_shared(&params, &setter, None, None, |view| {
            presets_open(view);
            view.saving = Some(String::new());
        });
        // A space that came as text
        type_text(&mut harness, "Big");
        type_text(&mut harness, " ");
        type_text(&mut harness, "Mud");
        assert_eq!(view.borrow().saving.as_deref(), Some("Big Mud"));
        harness.press_key(Key::Enter);
        harness.run_ok();
        assert!(view.borrow().saving.is_none());
        let saved = crate::user_cab::list_with_extension(dir, user_presets::EXTENSION);
        assert_eq!(saved, ["Big Mud.preset"]);
        // The list of the bank has it, with the space
        assert_eq!(view.borrow().bank.files, ["Big Mud.preset"]);
    });
}

// The same for a host that takes the space bar for itself and only tells the window the key
// was pressed, with no character: the name still has its space
#[test]
#[cfg(target_os = "linux")]
fn test_a_space_the_host_hands_over_as_a_key_press_is_in_the_name() {
    use nih_plug_egui::egui::Key;
    with_presets_in("editor-names-space-key", |dir| {
        let params = GuitarAmpParams::default();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = harness_shared(&params, &setter, None, None, |view| {
            presets_open(view);
            view.saving = Some(String::new());
        });
        type_text(&mut harness, "Big");
        harness.press_key(Key::Space);
        harness.run_ok();
        type_text(&mut harness, "Mud");
        assert_eq!(view.borrow().saving.as_deref(), Some("Big Mud"));
        harness.press_key(Key::Enter);
        harness.run_ok();
        let saved = crate::user_cab::list_with_extension(dir, user_presets::EXTENSION);
        assert_eq!(saved, ["Big Mud.preset"]);
    });
}

// A name is kept as typed when the Save button is pressed a second time: names with spaces
// are written under file names with spaces, and read back as they were typed
#[test]
fn test_a_name_with_spaces_makes_a_file_with_spaces() {
    let taken = vec!["Big Mud.preset".to_owned()];
    assert_eq!(user_presets::named_file_name("Big Mud", &[]).as_deref(), Some("Big Mud.preset"));
    // A name that is taken gets a number, after its space
    assert_eq!(
        user_presets::named_file_name("Big Mud", &taken).as_deref(),
        Some("Big Mud 2.preset")
    );
    // The spaces at its ends are not part of it, those inside are
    assert_eq!(
        user_presets::named_file_name("  Big  Mud ", &[]).as_deref(),
        Some("Big  Mud.preset")
    );
    assert_eq!(user_presets::display_name("Big Mud.preset", 17), "BIG MUD");
}

#[test]
fn test_the_delays_sync_button_stands_clear_of_the_knobs_and_on_the_face() {
    let knob = TRIO_RADIUS + TICKS;
    let mix = TRIO_KNOBS[2];
    // Across, right of the Mix knob's scale and its tape, inside the face
    for (name, y) in [("caption", SYNC_CAPTION.y), ("LED", SYNC_LED.y), ("button", SYNC_BUTTON.y)] {
        if (y - mix.y).abs() < knob + 4.0 {
            in_a_row(&[
                ("the Mix knob", mix.x - knob, mix.x + knob),
                (name, SYNC_LED.x - 20.0, SYNC_LED.x + 20.0),
                ("the face's edge", PEDAL_WIDTH / 2.0, PEDAL_WIDTH),
            ]);
        }
    }
    in_a_row(&[
        ("the Mix knob's tape", mix.x - 24.0, mix.x + 24.0),
        ("the Sync button", SYNC_BUTTON.x - BUTTON, SYNC_BUTTON.x + BUTTON),
        ("the face's edge", PEDAL_WIDTH / 2.0, PEDAL_WIDTH),
    ]);
    assert_eq!(SYNC_CAPTION.x, SYNC_BUTTON.x);
    assert_eq!(SYNC_LED.x, SYNC_BUTTON.x);
    // From top to bottom: the Repeat knob's tape, the caption, the LED, the button, and
    // the On switch's place
    let repeat_tape_bottom = TRIO_KNOBS[1].y + TRIO_RADIUS + 18.0 + 15.0 + 2.0 + 16.0;
    in_a_row(&[
        ("the Repeat knob's tape", 0.0, repeat_tape_bottom),
        ("the Sync caption", SYNC_CAPTION.y - 7.0, SYNC_CAPTION.y + 7.0),
        ("the Sync LED", SYNC_LED.y - LAMP, SYNC_LED.y + LAMP),
        ("the Sync button", SYNC_BUTTON.y - BUTTON, SYNC_BUTTON.y + BUTTON + 2.5),
        ("the On switch", PEDAL_SWITCH.y - SWITCH, PEDAL_SWITCH.y + SWITCH),
    ]);
}

#[test]
fn test_the_tremolos_sync_button_stands_clear_of_the_knobs_and_on_the_face() {
    let knob = SLIM_KNOB_RADIUS + TICKS;
    let (first, depth) = (SLIM_KNOBS[0], SLIM_KNOBS[1]);
    assert_eq!(TREM_SYNC_CAPTION.x, TREM_SYNC_BUTTON.x);
    assert_eq!(TREM_SYNC_LED.x, TREM_SYNC_BUTTON.x);
    // Across, right of the Depth knob's scale and its tape, inside the face
    for (name, y) in
        [("caption", TREM_SYNC_CAPTION.y), ("LED", TREM_SYNC_LED.y), ("button", TREM_SYNC_BUTTON.y)]
    {
        if (y - depth.y).abs() < knob + 24.0 {
            in_a_row(&[
                ("the Depth knob", depth.x - 24.0, depth.x + 24.0),
                (name, TREM_SYNC_LED.x - 20.0, TREM_SYNC_LED.x + 20.0),
                ("the face's edge", PEDAL_WIDTH / 2.0, PEDAL_WIDTH),
            ]);
        }
    }
    // From top to bottom: the Rate knob's tape, the caption, the LED, the button, the switch
    let rate_tape_bottom = first.y + SLIM_KNOB_RADIUS + 18.0 + 15.0 + 2.0 + 16.0;
    in_a_row(&[
        ("the Rate knob's tape", 0.0, rate_tape_bottom),
        ("the Sync caption", TREM_SYNC_CAPTION.y - 7.0, TREM_SYNC_CAPTION.y + 7.0),
        ("the Sync LED", TREM_SYNC_LED.y - LAMP, TREM_SYNC_LED.y + LAMP),
        ("the Sync button", TREM_SYNC_BUTTON.y - BUTTON, TREM_SYNC_BUTTON.y + BUTTON + 2.5),
        ("the On switch", SLIM_SWITCH.y - SWITCH, SLIM_SWITCH.y + SWITCH),
    ]);
}

/// Where the top centre of the Tremolo that is `key` (the pedal's own, or a slot's number) is, in
/// the window's points, from where its Sync button is drawn
#[cfg(target_os = "linux")]
fn tremolo_top(harness: &Harness, key: &str) -> Pos2 {
    let button = harness.ctx.read_response(Id::new(("push-button", format!("trem-sync-{key}"))));
    screen(
        harness,
        button.expect("a Tremolo with its Sync button").rect.center() - TREM_SYNC_BUTTON,
    )
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_tremolos_sync_button_and_note_knob_work_on_the_pedal_and_on_a_slot() {
    use crate::user_presets::tests::Host;
    let chain = chain_of(&[EffectKind::Tremolo, EffectKind::Tremolo], &[]);
    let slot = chain
        .blocks()
        .iter()
        .find(|&&block| block.kind == EffectKind::Tremolo && !Chain::is_home(block))
        .unwrap()
        .slot;
    assert_eq!(slot, 0, "the duplicate stands on the first slot");
    // Sync starts Off, and a click turns it on, through the host: the pedal's own, then the slot's
    for synced in [false, true] {
        let mut params = GuitarAmpParams::default();
        if synced {
            // The host here sets nothing, so the parameters start where a project had them
            params.trem_sync = BoolParam::new("Tremolo Sync", true);
            params.slot1.k3 = crate::dial_param("Slot 1 Knob 3", 1.0);
        }
        params.chain.put(chain);
        let host = Host::default();
        let setter = ParamSetter::new(&host);
        let (mut harness, _) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
        let touched = |ptr: ParamPtr| host.set.lock().unwrap().iter().any(|&(set, _)| set == ptr);
        let own_key = "own".to_owned();
        let slot_key = slot.to_string();
        let sources = [
            (
                own_key,
                params.trem_sync.as_ptr(),
                params.trem_rate.as_ptr(),
                params.trem_note.as_ptr(),
            ),
            (
                slot_key,
                params.slot1.k3.as_ptr(),
                params.slot1.k1.as_ptr(),
                params.slot1.k4.as_ptr(),
            ),
        ];
        for (key, sync, rate, note) in sources {
            let top = tremolo_top(&harness, &key);
            if !synced {
                let button = top + TREM_SYNC_BUTTON;
                click(&mut harness, button);
                assert!(touched(sync), "{key}: the Sync button did not turn Sync");
            } else {
                // With Sync on, the first knob turns the note, not the rate
                let knob = top + SLIM_KNOBS[0];
                drag(&mut harness, knob, knob + vec2(0.0, -30.0));
                assert!(touched(note), "{key}: the Rate knob did not turn the note");
                assert!(!touched(rate), "{key}: the Rate knob turned the rate");
            }
        }
    }
}

// The Tremolo with Sync on (#604), on the pedal that stands on its own parameters and on a duplicate
// on a slot: the Rate knob shows the note on its tape and the lamp over the button is lit
#[test]
#[cfg(target_os = "linux")]
fn test_the_tremolo_with_sync_on_looks_as_it_did_on_the_pedal_and_on_a_slot() {
    let mut params =
        GuitarAmpParams { trem_sync: BoolParam::new("Tremolo Sync", true), ..Default::default() };
    params.slot1.k3 = crate::dial_param("Slot 1 Knob 3", 1.0);
    params.chain.put(chain_of(&[EffectKind::Tremolo, EffectKind::Tremolo], &[]));
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, _) = line_harness(width, height, &params, &setter, 0.0);
    harness.run_ok();
    harness.render_check("tremolo_sync_on");
}

#[test]
fn test_the_delays_tap_stands_where_the_more_icon_is_mirrored_and_clear_of_sync() {
    assert_eq!(TAP_CAPTION.x, TAP_BUTTON.x);
    // The caption is under the More plate's foot, so it shows with the plate open too
    let plate_bottom = more::plate_rect(Pos2::ZERO).bottom();
    assert!(TAP_CAPTION.y - 7.0 > plate_bottom, "{} against {plate_bottom}", TAP_CAPTION.y);
    // From top to bottom, on the right of the face: the Sync button, the Tap caption, the Tap
    // button, the face's foot
    in_a_row(&[
        ("the Sync button", SYNC_BUTTON.y - BUTTON, SYNC_BUTTON.y + BUTTON + 2.5),
        ("the Tap caption", TAP_CAPTION.y - 7.0, TAP_CAPTION.y + 7.0),
        ("the Tap button", TAP_BUTTON.y - BUTTON, TAP_BUTTON.y + BUTTON + 2.5),
    ]);
    // Across, between the footswitch and the face's edge
    in_a_row(&[
        ("the On switch", -SWITCH, SWITCH),
        ("the Tap button", TAP_BUTTON.x - BUTTON, TAP_BUTTON.x + BUTTON),
        ("the face's edge", PEDAL_WIDTH / 2.0, PEDAL_WIDTH),
    ]);
}

/// Where the top centre of the Delay that is `key` (the pedal's own, or a slot's number) is, in
/// the window's points, from where its Tap button is drawn
#[cfg(target_os = "linux")]
fn delay_top(harness: &Harness, key: &str) -> Pos2 {
    let button = harness.ctx.read_response(Id::new(("push-button", format!("delay-tap-{key}"))));
    let button = button.expect("a Delay with its Tap button");
    // A hit area of at least 21 points at full zoom, as the More icon's is
    assert!(button.rect.size().min_elem() >= 21.0, "{:?}", button.rect);
    screen(harness, button.rect.center() - TAP_BUTTON)
}

/// Taps the Delay `key` at each of `times` (seconds on the window's clock) and gives what the
/// host was asked to set on `time`, last first, as plain ms
#[cfg(target_os = "linux")]
fn tap_delay(
    params: &GuitarAmpParams,
    key: &str,
    times: &[f64],
    time: fn(&GuitarAmpParams) -> ParamPtr,
) -> Vec<f32> {
    use crate::user_presets::tests::Host;
    let host = Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, params, &setter, 0.0);
    let top = delay_top(&harness, key);
    for &at in times {
        harness.input_mut().time = Some(at);
        click(&mut harness, top + TAP_BUTTON);
    }
    let want = time(params);
    let set = host.set.lock().unwrap();
    let normalized: Vec<f32> =
        set.iter().filter(|&&(ptr, _)| ptr == want).map(|&(_, value)| value).collect();
    normalized.iter().rev().map(|&value| params.delay_time.preview_plain(value)).collect()
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_delays_tap_sets_the_time_on_the_pedal_and_on_a_slot() {
    let chain = chain_of(&[EffectKind::Delay, EffectKind::Delay], &[]);
    let slot = chain
        .blocks()
        .iter()
        .find(|&&block| block.kind == EffectKind::Delay && !Chain::is_home(block))
        .unwrap()
        .slot;
    let slot_key = slot.to_string();
    let own = |params: &GuitarAmpParams| params.delay_time.as_ptr();
    let slots = |params: &GuitarAmpParams| params.slot1.k1.as_ptr();
    assert_eq!(slot, 0, "the duplicate stands on the first slot");
    for (key, time) in [("own", own as fn(&_) -> _), (slot_key.as_str(), slots as fn(&_) -> _)] {
        // Sync off: two taps half a second apart are 120 bpm, a quarter note is 500 ms
        let params = GuitarAmpParams::default();
        params.chain.put(chain);
        let got = tap_delay(&params, key, &[10.0, 10.5], time);
        assert_eq!(got.len(), 1, "{key}: one tap sets nothing, two set the time once");
        assert!((got[0] - 500.0).abs() < 0.5, "{key}: {got:?}");
        // A pause of over two seconds starts over: the second tap is the first of a new count
        let got = tap_delay(&params, key, &[10.0, 12.5], time);
        assert!(got.is_empty(), "{key}: a pause did not start over: {got:?}");

        // Sync on, 1/8: 250 ms. The host here sets nothing, so the parameters start where a
        // project had them
        let mut params = GuitarAmpParams {
            delay_sync: BoolParam::new("Delay Sync", true),
            delay_note: EnumParam::new("Delay Note", suite_common::dsp::NoteValue::Eighth),
            ..Default::default()
        };
        params.slot1.k4 = crate::dial_param("Slot 1 Knob 4", 1.0);
        params.slot1.k5 = crate::dial_param(
            "Slot 1 Knob 5",
            params.delay_note.preview_normalized(suite_common::dsp::NoteValue::Eighth),
        );
        params.chain.put(chain);
        let got = tap_delay(&params, key, &[10.0, 10.5], time);
        assert_eq!(got.len(), 1, "{key}: {got:?}");
        assert!((got[0] - 250.0).abs() < 0.5, "{key}: {got:?}");
    }
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_delays_tap_leaves_the_metronomes_tempo_alone() {
    use crate::user_presets::tests::Host;
    let params = GuitarAmpParams::default();
    params.chain.put(chain_of(&[EffectKind::Delay], &[]));
    let host = Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    let top = delay_top(&harness, "own");
    for at in [1.0, 1.5, 2.0] {
        harness.input_mut().time = Some(at);
        click(&mut harness, top + TAP_BUTTON);
    }
    let set = host.set.lock().unwrap();
    assert!(!set.iter().any(|&(ptr, _)| ptr == params.metronome_bpm.as_ptr()));
    assert!(set.iter().any(|&(ptr, _)| ptr == params.delay_time.as_ptr()));
    // The metronome's own taps are where they were
    assert_eq!(format!("{:?}", view.borrow().beat.taps), format!("{:?}", TapTempo::default()));
}

/// The faces of every amp's head in the lane it stands in (the first or the second)
fn heads() -> impl Iterator<Item = (Amp, Rect, ui::HeadFaces)> {
    let head = Rect::from_min_size(Pos2::new(0.0, STACK_TOP), vec2(LANE_HEAD_WIDTH, LANE_HEIGHT));
    Amp::ALL.into_iter().map(move |amp| (amp, head, ui::head_faces(head, &looks::look(amp).head)))
}

// The jack's nut, and the pilot lamp in its bezel, half across
const JACK: f32 = 8.0;
const PILOT: f32 = 10.0;

#[test]
fn test_the_lanes_fill_the_stack_and_stand_on_the_floor_with_the_pedals() {
    const {
        assert!(STACK_TOP + LANE_HEIGHT + TOP_BOARD_HEIGHT + MIX_BAR_HEIGHT < PEDAL_TOP);
    }
    assert_eq!(PEDAL_TOP + PEDAL_HEIGHT + 36.0, WINDOW_HEIGHT as f32);
    // Head and cabinet stand side by side on the console, clear of each other
    let cab_left = LANE_HEAD_WIDTH + LANE_CAB_GAP;
    in_a_row(&[
        ("the head", 0.0, LANE_HEAD_WIDTH),
        ("the cabinet", cab_left, cab_left + LANE_CAB_WIDTH),
    ]);
}

#[test]
fn test_the_head_panel_holds_the_jack_the_dials_and_the_lamp_in_a_row() {
    for (amp, head, faces) in heads() {
        let corner = faces.panel.left_top();
        let jack = corner + vec2(LANE_JACK_X, DIAL_Y);
        // The cable and the socket go where the panel has it, or where the picture does
        let plugged = head_jack(head, &looks::look(amp).head);
        if looks::look(amp).head.baked_layout.is_none() {
            assert_eq!(plugged, jack, "{amp:?}");
        } else {
            assert!(head.contains(plugged), "{amp:?}");
        }
        let jewel = faces.panel.right() - ui::amp::JEWEL_INSET;
        let row = [
            ("the panel's edge", 0.0, faces.panel.left()),
            ("the jack", jack.x - JACK, jack.x + JACK),
        ];
        let mut dial_rooms = Vec::new();
        for (index, label) in DIALS.iter().enumerate() {
            let at = lane_dials(faces.panel)[index];
            let room = ui::panel_knob_rect(at, LANE_DIAL_RADIUS);
            // Its scale, caption and tape all on the panel
            assert!(faces.panel.contains_rect(room), "{amp:?}: {label} is off the panel");
            dial_rooms.push((label, at, room));
        }
        in_a_row(&[
            row[0],
            row[1],
            (dial_rooms[0].0, dial_rooms[0].2.left(), dial_rooms[0].2.right()),
        ]);
        for pair in dial_rooms.windows(2) {
            let ((a, a_at, _), (b, b_at, _)) = (pair[0], pair[1]);
            assert!(
                a_at.x + LANE_DIAL_RADIUS + 4.0 < b_at.x - LANE_DIAL_RADIUS,
                "{a} runs into {b}"
            );
        }
        in_a_row(&[
            (dial_rooms[5].0, dial_rooms[5].2.left(), dial_rooms[5].2.right()),
            ("the pilot lamp", jewel - PILOT, jewel + PILOT),
            ("the panel's edge", faces.panel.right(), LANE_HEAD_WIDTH),
        ]);
        // The jack's caption over the jack, on the panel
        let first = lane_dials(faces.panel)[0];
        let caption = ui::panel_caption(first, LANE_DIAL_RADIUS).y;
        assert!(caption + 7.0 < corner.y + DIAL_Y - JACK);
        assert!(caption - 7.0 > faces.panel.top(), "{amp:?}");
    }
}

#[test]
fn test_the_line_under_the_dials_holds_the_name_and_stays_on_the_panel() {
    for (amp, _, faces) in heads() {
        let baseline = faces.panel.height() - 12.0;
        let name_x = LANE_JACK_X + 22.0;
        // Across: the lane name tucked beside the jack, inside the panel
        in_a_row(&[
            ("the panel's edge", 0.0, 0.0),
            ("the name", name_x - 16.0, name_x + 16.0),
            ("the panel's edge", faces.panel.width(), faces.panel.width()),
        ]);
        // Down: below the jack, inside the panel
        assert!(DIAL_Y + JACK < baseline - 6.5, "{amp:?}: the name is under the jack");
        assert!(baseline + 6.5 < faces.panel.height(), "{amp:?}: the name is off the panel");
    }
}

#[test]
fn test_the_cabinets_are_210_wide_and_the_stack_is_790() {
    const {
        assert!(LANE_HEAD_WIDTH > PEDAL_WIDTH);
    }
    const {
        assert!(LANE_HEIGHT > PEDAL_HEIGHT);
    }
    assert_eq!(LANE_CAB_WIDTH, 294.0);
    assert_eq!(MIX_BAR_WIDTH, 1340.0);
    assert_eq!(WINDOW_WIDTH, 2760);
}

#[test]
fn test_each_cabinet_nameplate_lies_on_its_cabinet_clear_of_the_head_the_plate_and_the_cable() {
    for second in [false, true] {
        let pair_w = LANE_HEAD_WIDTH + LANE_CAB_GAP + LANE_CAB_WIDTH;
        let origin = Pos2::new(if second { pair_w + AMP_PAIR_GAP } else { 0.0 }, 0.0);
        let cab_height = LANE_CAB_HEIGHT;
        let cab = Rect::from_min_size(
            origin + vec2(LANE_HEAD_WIDTH + LANE_CAB_GAP, LANE_HEIGHT - cab_height),
            vec2(LANE_CAB_WIDTH, cab_height),
        );
        let at = Pos2::new(cab.center().x, cab.bottom() - CAB_PLATE_FOOT);
        let plate =
            Rect::from_center_size(at, vec2(CAB_PLATE_WIDTH, ui::widgets::NAMEPLATE_HEIGHT));
        let button = Rect::from_center_size(
            at + vec2(ui::nameplate_opener_reach(CAB_PLATE_WIDTH), 0.0),
            vec2(2.0 * BUTTON, 2.0 * BUTTON),
        );
        assert!(cab.contains_rect(plate), "the plate is on the cabinet");
        assert!(cab.shrink(4.0).contains_rect(button), "the button is on the cabinet");
        assert!(plate.left() > origin.x + LANE_HEAD_WIDTH);
    }
}

#[test]
fn test_the_plate_holds_the_fader_and_what_the_cabinets_share_in_order() {
    const {
        assert!(MIX_BAR_WIDTH >= 1340.0);
    }
    const {
        assert!(MIX_BAR_HEIGHT >= 142.0);
    }
    // Split-Island Modular Pod Console in Dual mode (1340 x 142):
    // Pods: [154, 344, 240, 226, 272] with 20pt outer margin & 16pt gaps
    in_a_row(&[
        ("amps", 20.0, 174.0),
        ("blend", 190.0, 534.0),
        ("mic+res", 550.0, 790.0),
        ("mic_type", 806.0, 1032.0),
        ("cabs+out", 1048.0, MIX_BAR_WIDTH - 20.0),
    ]);
    // Vertical clearance for compact Mic/Res knobs (reach = 24pt) inside 126pt pod
    let cy = MIX_BAR_HEIGHT / 2.0;
    let header_bot = cy - 32.5;
    let knob_top = cy - 24.0;
    let knob_bot = cy + 17.0;
    let pill_top = cy + 26.5;
    assert!(header_bot + 6.0 <= knob_top);
    assert!(knob_bot + 6.0 <= pill_top);
}

#[test]
fn test_the_nameplate_and_its_button_sit_on_the_grille_clear_of_the_handle() {
    for (amp, head, faces) in heads() {
        let nameplate = faces.grille.center();
        let plate =
            Rect::from_center_size(nameplate, vec2(NAMEPLATE_WIDTH, ui::widgets::NAMEPLATE_HEIGHT));
        assert!(faces.grille.contains_rect(plate), "{amp:?}: {plate:?}");
        // One button at the plate's right
        let button = Rect::from_center_size(
            nameplate + vec2(ui::nameplate_opener_reach(NAMEPLATE_WIDTH), 0.0),
            vec2(2.0 * BUTTON, 2.0 * BUTTON),
        );
        assert!(button.left() > plate.right(), "{amp:?}");
        // Inside the grille, away from its edge and the piping round it
        assert!(faces.grille.shrink(4.0).contains_rect(button), "{amp:?}: {button:?}");
        // The handle stands on the box, over the grille
        assert!(button.top() > head.top() + ui::amp::HANDLE_HEIGHT + 4.0, "{amp:?}");
    }
}

#[test]
fn test_the_list_holds_every_bank_and_the_row_that_makes_one() {
    let banks = vec![user_presets::FACTORY.to_owned(), user_presets::MINE.to_owned()];
    let rows = bank_rows(&banks, user_presets::MINE, None);
    let texts: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
    assert_eq!(texts, ["FACTORY", "MINE", NEW_BANK_ROW]);
    // The bank that is listed is the lit one, and nothing else
    assert_eq!(rows.iter().filter(|row| row.lit).count(), 1);
    assert!(rows[1].lit);
    // While a bank is being named, its row holds what is typed, with the caret at its end
    let naming = bank_rows(&banks, user_presets::MINE, Some("Jaz"));
    assert_eq!(naming[2].text, "Jaz");
    assert_eq!(naming[2].caret, Some((3, 3)));
    assert!(naming[2].lit);
}

#[test]
fn test_the_list_holds_the_presets_of_the_bank_it_lists_with_the_one_loaded_lit() {
    // The factory bank: every built-in preset, the one loaded lit
    let rows = preset_rows(None, Loaded::Factory(3));
    assert_eq!(rows.len(), PRESETS.len());
    assert_eq!(rows[3].text, PRESETS[3].name);
    assert_eq!(rows.iter().filter(|row| row.lit).count(), 1);
    assert!(rows[3].lit);

    // A bank of the player's: its files, without the extension and in capitals
    let files = vec!["Smooth.preset".to_owned(), "Tåge 2.preset".to_owned()];
    let rows = preset_rows(Some(&files), Loaded::File("Tåge 2.preset"));
    assert_eq!(rows[0].text, "SMOOTH");
    assert!(!rows[0].lit && rows[1].lit);

    // Nothing is lit while the sound came out of another bank
    let rows = preset_rows(Some(&files), Loaded::Nothing);
    assert!(rows.iter().all(|row| !row.lit && !row.dim));
    // A bank with nothing in it says so, and that row is not picked
    let empty = preset_rows(Some(&[]), Loaded::Nothing);
    assert_eq!(empty.len(), 1);
    assert!(empty[0].dim);
}

#[test]
fn test_mic_stepper_goes_round_the_list_both_ways() {
    let mut mic = MicType::ALL[0];
    for expected in
        [MicType::Ribbon, MicType::Condenser, MicType::Close, MicType::Air, MicType::Dynamic]
    {
        mic = neighbour_mic(mic, Step::Next);
        assert_eq!(mic, expected);
    }
    for one in MicType::ALL {
        assert_eq!(neighbour_mic(neighbour_mic(one, Step::Previous), Step::Next), one);
    }
}

#[test]
fn test_default_window_scales_with_screen_and_fits_inside_each_screen() {
    assert_eq!(size_for_screen(3840), (WINDOW_WIDTH, WINDOW_HEIGHT));
    for screen_w in [1366, 1536, 1920, 2560, 2752, 3440, 3840] {
        let (width, height) = size_for_screen(screen_w);
        assert!(
            (MIN_WIDTH..=WINDOW_WIDTH).contains(&width),
            "width {width} for screen {screen_w} is outside {MIN_WIDTH}..={WINDOW_WIDTH}"
        );
        assert!(
            (MIN_HEIGHT..=WINDOW_HEIGHT).contains(&height),
            "height {height} for screen {screen_w} is outside {MIN_HEIGHT}..={WINDOW_HEIGHT}"
        );
        if screen_w >= MIN_WIDTH + SCREEN_MARGIN {
            assert!(
                width + SCREEN_MARGIN <= screen_w,
                "width {width} leaves less than {SCREEN_MARGIN} px on a {screen_w} px screen"
            );
        }
    }
    let (width, height) = default_state().size();
    assert!((MIN_WIDTH..=WINDOW_WIDTH).contains(&width));
    assert!((MIN_HEIGHT..=WINDOW_HEIGHT).contains(&height));
}

/// A window of `width` by `height` points for a line `line` wide
fn fit(width: f32, height: f32, line: f32) -> Fit {
    Fit::of(vec2(width, height), line)
}

#[test]
fn test_the_zoom_fits_the_layer_in_the_window_and_stays_between_its_limits() {
    let default_line = WINDOW_WIDTH as f32;
    let (ow, oh) = size_for_screen(1920);
    let opening = fit(ow as f32, oh as f32, default_line);
    assert!((opening.zoom - DEFAULT_ZOOM).abs() < 0.001);
    assert_eq!(opening.furthest(), 0.0);
    assert_eq!(opening.layer, default_line);
    // Wider than the line needs: no bigger than full size, the strip as wide as the window
    let wide = fit(5000.0, 1200.0, default_line);
    assert_eq!(wide.zoom, MAX_ZOOM);
    assert_eq!(wide.strip_width(), 5000.0);
    assert_eq!(wide.furthest(), 0.0);
    // A window as wide as the line wants but too low for it: the height decides
    let low = fit(3000.0, 600.0, default_line);
    assert!((low.zoom - 600.0 / WINDOW_HEIGHT as f32).abs() < 0.001);
    assert!(low.visible > default_line);
    // Nothing is scaled below the minimum, nor made above the maximum
    for width in [100.0, 1301.0, 1500.0, 2400.0, 4000.0, 9000.0] {
        for height in [50.0, 234.0, 584.0, 2000.0] {
            for line in [default_line / 2.0, default_line, 3484.0, 9000.0] {
                let fit = fit(width, height, line);
                assert!((MIN_ZOOM..=MAX_ZOOM).contains(&fit.zoom), "{fit:?}");
                assert!(fit.strip_width() >= STRIP_MIN_WIDTH);
                assert!(fit.layer >= line.min(STRIP_MIN_WIDTH.max(line)));
            }
        }
    }
}

#[test]
fn test_a_line_too_long_for_the_minimum_zoom_scrolls_and_shorter_ones_do_not() {
    // Sixteen blocks and a gate, the center divider and the gaps: 3484 points
    let long = Line::of_chain(&full_chain_of_sixteen()).width();
    assert_eq!(long, 3484.0);
    let fits = fit((long * MIN_ZOOM).ceil(), (WINDOW_HEIGHT as f32 * MIN_ZOOM).ceil(), long);
    assert!((fits.zoom - MIN_ZOOM).abs() < 0.001, "{fits:?}");
    assert_eq!(fits.furthest(), 0.0, "{fits:?}");
    // Narrower than minimum zoom allows: scrolled instead
    let scrolls = fit(1500.0, (WINDOW_HEIGHT as f32 * MIN_ZOOM).ceil(), long);
    assert_eq!(scrolls.zoom, MIN_ZOOM);
    assert!((scrolls.furthest() - (long - 1500.0 / MIN_ZOOM)).abs() < 0.01);
    assert!(scrolls.furthest() > 0.0);
    // The default-width line scrolls only below minimum zoom * WINDOW_WIDTH
    assert_eq!(
        fit(
            (WINDOW_WIDTH as f32 * MIN_ZOOM).ceil(),
            (WINDOW_HEIGHT as f32 * MIN_ZOOM).ceil(),
            WINDOW_WIDTH as f32
        )
        .furthest(),
        0.0
    );
    assert!(
        fit(1200.0, (WINDOW_HEIGHT as f32 * MIN_ZOOM).ceil(), WINDOW_WIDTH as f32).furthest() > 0.0
    );
    // The strip is what the window shows, never less than its controls need
    assert!(scrolls.strip_width() >= STRIP_MIN_WIDTH);
    // The window's smallest size shows a whole strip
    let smallest = fit(MIN_WIDTH as f32, MIN_HEIGHT as f32, long);
    assert!(smallest.visible >= STRIP_MIN_WIDTH, "{smallest:?}");
    // The strip's places are those of the default width where the layer is that wide
    assert_eq!(fit(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32, WINDOW_WIDTH as f32).shift(), 0.0);
}

// Sixteen blocks, eight on each side, with no more than `MAX_PER_KIND` of a kind
fn full_chain_of_sixteen() -> Chain {
    sixteen_blocks()
}

// The effects bank (#272): the plus in a gap, the sheet that rises, the card dragged into a
// gap, the cross on a block, the empty chain and the full one

/// The pointer moved to `at` (window points at full size), and a frame drawn
#[cfg(target_os = "linux")]
fn hover(harness: &mut Harness, at: Pos2) {
    use nih_plug_egui::egui::Event;
    harness.input_mut().events.push(Event::PointerMoved(at));
    harness.run_ok();
    harness.run_ok();
}

/// The button pressed at `at`, the pointer carried to `to`, and not let go
#[cfg(target_os = "linux")]
fn carry(harness: &mut Harness, from: Pos2, to: Pos2) {
    use nih_plug_egui::egui::{Event, Modifiers, PointerButton};
    let press = Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    for event in [
        Event::PointerMoved(from),
        press,
        Event::PointerMoved(from + vec2(6.0, -6.0)),
        Event::PointerMoved(from + (to - from) * 0.5),
        Event::PointerMoved(to),
    ] {
        harness.input_mut().events.push(event);
        harness.run_ok();
    }
    harness.run_ok();
}

/// The button let go at `at`
#[cfg(target_os = "linux")]
fn release(harness: &mut Harness, at: Pos2) {
    use nih_plug_egui::egui::{Event, Modifiers, PointerButton};
    harness.input_mut().events.push(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run_ok();
    harness.run_ok();
}

#[cfg(target_os = "linux")]
fn press_escape(harness: &mut Harness) {
    use nih_plug_egui::egui::{Event, Key, Modifiers};
    harness.input_mut().events.push(Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    harness.run_ok();
}

/// The bank open from `from`, risen: as it is a moment after a plus was clicked
#[cfg(target_os = "linux")]
fn risen(view: &Rc<RefCell<View>>, from: (crate::order::Zone, usize)) {
    let mut sheet = crate::bank::Sheet::opened(from, -10.0, None);
    sheet.fresh = false;
    view.borrow_mut().effects = Some(sheet);
}

/// The effects most of the bank's frames are made with: seven of them, the rest not in the
/// chain
fn half_chain() -> Chain {
    use EffectKind::*;
    chain_of(&[Fuzz, Comp, Drive, Phaser], &[Chorus, Delay, Reverb])
}

/// Where the plus of gap `place` of `zone` stands, in window points at full size
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // its tests draw, and run on Linux alone
fn gap_plus(chain: &Chain, zone: crate::order::Zone, place: usize) -> Pos2 {
    let gap = Line::of_chain(chain)
        .gaps()
        .into_iter()
        .find(|gap| gap.zone == zone && gap.place == place)
        .unwrap();
    Pos2::new(gap.x + board_offset(chain), PEDAL_TOP + ui::PLUG_Y)
}

/// How far the board is moved right to stand in the middle of a window `WINDOW_WIDTH` wide:
/// a line narrower than the window is centred in it (`board::board`)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // its tests draw, and run on Linux alone
fn board_offset(chain: &Chain) -> f32 {
    let line = Line::of_chain(chain);
    let fit = Fit::of(vec2(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32), line.width());
    ((fit.visible - line.width()) / 2.0).max(0.0)
}

#[cfg(target_os = "linux")]
fn bank_harness<'a>(
    params: &'a GuitarAmpParams,
    setter: &'a ParamSetter<'a>,
) -> (Harness<'a>, Rc<RefCell<View>>) {
    line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, params, setter, 0.0)
}

// The pointer over a gap shows its plus and where it would add; a click on the plus raises the
// bank, which stays open for that gap
#[test]
#[cfg(target_os = "linux")]
fn test_a_gap_shows_its_plus_under_the_pointer_and_the_plus_opens_the_bank() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    // Between the drive and the phaser
    let plus = gap_plus(&params.chain.get(), Zone::Front, 3);
    hover(&mut harness, plus + vec2(0.0, -40.0));
    harness.render_check("bank_hover_gap");
    assert!(view.borrow().effects.is_none());
    click(&mut harness, plus);
    let opened = view.borrow().effects.clone().expect("the plus opens the bank");
    assert_eq!(opened.from, (Zone::Front, 3));
    // The click that opened it did not close it again
    harness.run_ok();
    assert!(view.borrow().effects.is_some());
    // It stays where the pointer left; the gap it adds to keeps its plus
    hover(&mut harness, Pos2::new(300.0, 100.0));
    assert!(view.borrow().effects.is_some());
}

// The pointer over a block outlines it and shows the cross on its corner
#[test]
#[cfg(target_os = "linux")]
fn test_a_block_under_the_pointer_shows_its_cross() {
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = bank_harness(&params, &setter);
    let line = Line::of_chain(&params.chain.get());
    // The comp, second of the pieces in front of the amps
    let comp = line.places_for_test()[2] + board_offset(&params.chain.get());
    hover(&mut harness, Pos2::new(comp + PEDAL_WIDTH / 2.0, PEDAL_TOP + 120.0));
    harness.render_check("bank_hover_block");
}

// The cross takes the block out with its settings kept, raises the bank with the note, and
// Undo puts it back where it stood
#[test]
#[cfg(target_os = "linux")]
fn test_the_cross_takes_a_block_out_and_undo_puts_it_back() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let line = Line::of_chain(&params.chain.get());
    let comp = line.places_for_test()[2] + board_offset(&params.chain.get());
    let corner = Pos2::new(comp + PEDAL_WIDTH - 24.0, PEDAL_TOP + 24.0);
    hover(&mut harness, Pos2::new(comp + PEDAL_WIDTH / 2.0, PEDAL_TOP + 120.0));
    click(&mut harness, corner);
    let chain = params.chain.get();
    assert_eq!(chain.blocks().len(), 6);
    assert!(!chain.blocks().iter().any(|block| block.kind == EffectKind::Comp));
    let kept = view.borrow().effects.as_ref().and_then(|sheet| sheet.kept);
    assert_eq!(
        kept,
        Some(crate::bank::Kept { kind: EffectKind::Comp, zone: Zone::Front, place: 1 })
    );
    // Risen: the sheet and its note in a picture
    view.borrow_mut().effects.as_mut().unwrap().since = -10.0;
    view.borrow_mut().effects.as_mut().unwrap().fresh = false;
    hover(&mut harness, Pos2::new(1600.0, 60.0));
    harness.render_check("bank_taken_out");

    // Undo, on the note's right
    let sheet = crate::bank::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32);
    click(&mut harness, crate::bank::undo_rect(sheet).center());
    let chain = params.chain.get();
    assert_eq!(chain.blocks().len(), 7);
    assert_eq!(chain.front()[1].kind, EffectKind::Comp);
    assert!(view.borrow().effects.as_ref().is_some_and(|sheet| sheet.kept.is_none()));
}

// The sheet covers what is under it: the layer under the pointer is the sheet's, a click on
// its empty metal reaches nothing below, and a click on a card adds that effect where the
// bank was opened from
#[test]
#[cfg(target_os = "linux")]
fn test_the_sheet_covers_the_line_and_a_click_on_a_card_adds_the_effect() {
    use crate::order::Zone;
    use nih_plug_egui::egui::Order;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    risen(&view, (Zone::Front, 3));
    harness.run_ok();
    harness.run_ok();
    harness.render_check("bank_open");
    let top = WINDOW_HEIGHT as f32 - crate::bank::SHEET_HEIGHT;
    let order_at =
        |harness: &Harness, at: Pos2| harness.ctx.layer_id_at(at).map(|layer| layer.order);
    assert_eq!(order_at(&harness, Pos2::new(400.0, top + 100.0)), Some(Order::Foreground));
    // The foot switch of a pedal is under the sheet
    assert_eq!(order_at(&harness, Pos2::new(400.0, PEDAL_TOP + 273.0)), Some(Order::Foreground));
    assert_ne!(order_at(&harness, Pos2::new(400.0, top - 40.0)), Some(Order::Foreground));
    // A click on the bare metal between two cards, over a foot switch
    let sheet = crate::bank::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32);
    let between = crate::bank::card_rect(sheet, 3).right() + 3.0;
    click(&mut harness, Pos2::new(between, top + 100.0));
    assert!(view.borrow().effects.is_some(), "a click on the sheet leaves it open");
    assert_eq!(params.chain.get().blocks().len(), 7);

    // The first card is the pitch shifter: not in the chain, so it takes the slot of its own
    let sheet = crate::bank::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32);
    click(&mut harness, crate::bank::card_rect(sheet, 0).center());
    let chain = params.chain.get();
    assert_eq!(chain.blocks().len(), 8);
    assert_eq!(chain.front()[3].kind, EffectKind::Pitch);
    assert!(Chain::is_home(chain.front()[3]));
    // The gap it adds to moves on past it, so the next card follows it
    assert_eq!(view.borrow().effects.as_ref().map(|sheet| sheet.from), Some((Zone::Front, 4)));
}

// Each card of the bank is a small copy of its pedal, in its own paint with its art and knobs:
// not a flat block of colour, and no two alike
#[test]
#[cfg(target_os = "linux")]
fn test_every_card_of_the_bank_draws_its_pedal_in_its_own_paint() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    risen(&view, (Zone::Front, 3));
    harness.run_ok();
    harness.run_ok();
    let image = harness.render().unwrap();
    let ppp = image.width() as f32 / WINDOW_WIDTH as f32;
    let sheet = crate::bank::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32);
    // What the miniature on each card holds: how many distinct colours, and the mean of them
    let looks: Vec<(usize, [f32; 3])> = (0..crate::bank::CARDS.len())
        .map(|index| {
            let mini = crate::bank::mini_rect(crate::bank::card_rect(sheet, index));
            let (mut colours, mut sum, mut n) =
                (std::collections::HashSet::new(), [0.0_f32; 3], 0.0);
            for y in (mini.top() * ppp) as u32..(mini.bottom() * ppp) as u32 {
                for x in (mini.left() * ppp) as u32..(mini.right() * ppp) as u32 {
                    let pixel = image.get_pixel(x, y).0;
                    colours.insert(pixel);
                    for (total, channel) in sum.iter_mut().zip(pixel) {
                        *total += f32::from(channel);
                    }
                    n += 1.0;
                }
            }
            (colours.len(), sum.map(|total| total / n))
        })
        .collect();
    for (index, (colours, _)) in looks.iter().enumerate() {
        assert!(*colours > 200, "card {index} is flat: {colours} colours");
    }
    for a in 0..looks.len() {
        for b in a + 1..looks.len() {
            let apart: f32 = looks[a].1.iter().zip(looks[b].1).map(|(x, y)| (x - y).abs()).sum();
            assert!(apart > 4.0, "cards {a} and {b} look alike: {apart}");
        }
    }
}

// A card dragged out of the sheet opens a place in the nearest gap and lands there when it is
// let go over the line; let go over the sheet it lands nowhere
#[test]
#[cfg(target_os = "linux")]
fn test_a_card_dragged_into_a_gap_opens_a_place_and_lands_there() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    risen(&view, (Zone::Front, 3));
    harness.run_ok();
    let sheet = crate::bank::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32);
    let card = crate::bank::CARDS.iter().position(|&kind| kind == EffectKind::Flanger).unwrap();
    let flanger = crate::bank::card_rect(sheet, card).center();
    let target = Pos2::new(gap_plus(&params.chain.get(), Zone::Front, 2).x, PEDAL_TOP + 40.0);
    carry(&mut harness, flanger, target);
    harness.render_check("bank_dragging");
    let dragged = view.borrow().effects.as_ref().and_then(|sheet| sheet.drag);
    assert!(dragged.is_some_and(|drag| drag.kind != EffectKind::Gate));
    release(&mut harness, target);
    for _ in 0..4 {
        harness.run_ok();
    }
    let chain = params.chain.get();
    assert_eq!(chain.blocks().len(), 8, "{:?}", chain.blocks());
    assert!(view.borrow().effects.as_ref().is_some_and(|sheet| sheet.drag.is_none()));
    let kinds: Vec<_> = chain.front().iter().map(|block| block.kind).collect();
    assert_eq!(kinds.len(), 5);
    assert_eq!(kinds[2], dragged.unwrap().kind);

    // Let go over the sheet: nothing is added
    carry(&mut harness, flanger, flanger + vec2(300.0, 20.0));
    release(&mut harness, flanger + vec2(300.0, 20.0));
    assert_eq!(params.chain.get().blocks().len(), 8);
}

// Escape, a click outside and the sheet's handle close it; a plate takes its place and the
// other way round, so one is open at a time; typed text does not close it
#[test]
#[cfg(target_os = "linux")]
fn test_the_sheet_closes_on_escape_a_click_outside_and_its_handle() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let top = WINDOW_HEIGHT as f32 - crate::bank::SHEET_HEIGHT;

    risen(&view, (Zone::Front, 3));
    harness.run_ok();
    type_text(&mut harness, "abc");
    assert!(view.borrow().effects.is_some());
    press_escape(&mut harness);
    assert!(view.borrow().effects.is_none());

    risen(&view, (Zone::Front, 3));
    harness.run_ok();
    click(&mut harness, Pos2::new(1500.0, 40.0));
    assert!(view.borrow().effects.is_none());

    risen(&view, (Zone::Front, 3));
    harness.run_ok();
    click(&mut harness, Pos2::new(WINDOW_WIDTH as f32 / 2.0, top + 11.0));
    assert!(view.borrow().effects.is_none());

    // The sheet's own Close
    risen(&view, (Zone::Front, 3));
    harness.run_ok();
    click(
        &mut harness,
        crate::bank::close_rect(crate::bank::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32))
            .center(),
    );
    assert!(view.borrow().effects.is_none());

    // Opening a plate takes the sheet down
    risen(&view, (Zone::Front, 3));
    harness.run_ok();
    click(&mut harness, Pos2::new(SETTINGS_X, STRIP_Y));
    assert!(view.borrow().effects.is_none());
    assert!(view.borrow().is_open(Plates::Settings));
    // And the sheet takes the plate down
    let plus = gap_plus(&params.chain.get(), Zone::Front, 3);
    hover(&mut harness, plus + vec2(0.0, -40.0));
    click(&mut harness, plus);
    assert!(view.borrow().effects.is_some());
    assert!(view.borrow().plate.is_none());
}

// The bank is a sheet with no text field: typed text is neither taken nor does it close the
// sheet, and the place text does go (the preset name) still takes it once the sheet is down
#[test]
#[cfg(target_os = "linux")]
fn test_typed_text_still_works_with_the_bank_in_the_window() {
    use crate::order::Zone;
    with_presets_in("editor-typing-with-the-bank", |_| {
        let params = GuitarAmpParams::default();
        params.chain.put(half_chain());
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        risen(&view, (Zone::Front, 3));
        harness.run_ok();
        type_text(&mut harness, "Big Mud");
        assert!(view.borrow().effects.is_some(), "typing does not close the sheet");
        assert!(!harness.ctx.wants_keyboard_input(), "the sheet takes no keyboard focus");
        assert_eq!(params.chain.get().blocks().len(), 7);
        // A plate opens under its icon, takes the sheet down, and then takes the typing
        click(&mut harness, Pos2::new(PRESET_X, STRIP_Y));
        assert!(view.borrow().effects.is_none());
        assert!(view.borrow().is_open(Plates::Presets));
        view.borrow_mut().saving = Some(String::new());
        type_text(&mut harness, "Big");
        type_text(&mut harness, " ");
        type_text(&mut harness, "Mud");
        assert_eq!(view.borrow().saving.as_deref(), Some("Big Mud"));
    });
}

// The pointer over the amps shows the plus that adds one while the chain has fewer lanes than
// the engine has (here one of two; with two of two nothing is offered, and amp 1 has no cross)
#[test]
#[cfg(target_os = "linux")]
fn test_the_amps_show_a_plus_while_the_engine_has_room_for_another() {
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    assert_eq!(params.chain.get().amps(), 1);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = bank_harness(&params, &setter);
    let center_x = WINDOW_WIDTH as f32 / 2.0;
    let over_amp = Pos2::new(center_x, STACK_TOP + 100.0);
    hover(&mut harness, over_amp);
    harness.render_check("bank_hover_amp");
    // Its plus, near the stack's foot
    let plus = Pos2::new(center_x - 80.0, STACK_TOP + STACK_HEIGHT - 18.0);
    click(&mut harness, plus);
    assert_eq!(params.chain.get().amps(), 2);
    // Two of two: the pointer over the amps offers nothing
    hover(&mut harness, over_amp);
    click(&mut harness, plus);
    assert_eq!(params.chain.get().amps(), 2);
    let mut chain = params.chain.get();
    assert!(!chain.remove_amp(0), "amp 1 cannot be taken out");
}

// The line at rest with a chain of seven, the bank down
#[test]
#[cfg(target_os = "linux")]
fn test_the_line_at_rest_with_the_bank_down_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    bank_harness(&params, &setter).0.render_check("bank_rest");
}

// The print on a card reads as well as on the pedal it stands for
#[test]
fn test_the_print_on_every_card_reads_as_well_as_on_a_pedal() {
    for kind in crate::bank::CARDS {
        let ground = crate::bank::card_ground(kind);
        let read = theme::contrast(theme::SILK, ground);
        assert!(read >= theme::least_contrast(), "{kind:?}: {read}");
    }
}

// A chain with no blocks is a dashed place on each side of the amps, each with a plus; a
// card dropped on one lands there
#[test]
#[cfg(target_os = "linux")]
fn test_an_empty_chain_invites_the_first_effect() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    params.chain.put(Chain::empty());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    harness.render_check("bank_empty");
    let line = Line::of_chain(&params.chain.get());
    let slots: Vec<_> = line.gaps().into_iter().filter(|gap| gap.slot).collect();
    assert_eq!(slots.len(), 2);
    // The plus of the first
    click(
        &mut harness,
        Pos2::new(
            slots[0].x + board_offset(&params.chain.get()),
            PEDAL_TOP + PEDAL_HEIGHT / 2.0 - 40.0,
        ),
    );
    assert_eq!(view.borrow().effects.as_ref().map(|sheet| sheet.from), Some((Zone::Front, 0)));
    view.borrow_mut().effects.as_mut().unwrap().fresh = false;
    harness.run_ok();
    // A card clicked lands in front of the amps
    view.borrow_mut().effects.as_mut().unwrap().since = -10.0;
    harness.run_ok();
    // The fuzz, fourth card
    let sheet = crate::bank::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32);
    click(&mut harness, crate::bank::card_rect(sheet, 3).center());
    let chain = params.chain.get();
    assert_eq!(chain.blocks().len(), 1);
    assert_eq!(chain.front().len(), 1);
    assert_eq!(chain.front()[0].kind, EffectKind::Fuzz);
}

// Sixteen blocks: the plus is not offered, and the line says why
#[test]
#[cfg(target_os = "linux")]
fn test_sixteen_blocks_offer_no_plus_and_say_why() {
    let params = GuitarAmpParams::default();
    params.chain.put(sixteen_blocks());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(2165, 292, &params, &setter, 0.0);
    let plus = gap_plus(&params.chain.get(), crate::order::Zone::Front, 3) * MIN_ZOOM;
    hover(&mut harness, plus + vec2(0.0, -20.0));
    harness.render_check("bank_full");
    click(&mut harness, plus);
    assert!(view.borrow().effects.is_none());
}

// An open sheet, a gap with its plus and a window at rest ask for no repaint: the sheet's
// rise is the only thing that moves, and it is over once it has risen
#[test]
#[cfg(target_os = "linux")]
fn test_an_open_sheet_at_rest_asks_for_no_repaint() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    risen(&view, (Zone::Front, 3));
    // Past the sheet's own fade in
    for _ in 0..20 {
        harness.step();
    }
    let delays: Vec<_> =
        harness.output().viewport_output.values().map(|viewport| viewport.repaint_delay).collect();
    assert!(!delays.is_empty());
    assert!(delays.iter().all(|delay| *delay == std::time::Duration::MAX), "{delays:?}");
}

// The line the chain makes and the gaps it has: one after the gate, one after each block,
// one on either side of the stack's neighbours, one at the end; a card lands in the nearest
#[test]
fn test_the_gaps_of_a_line_and_the_one_a_card_lands_in() {
    use crate::order::Zone;
    let chain = half_chain();
    let line = Line::of_chain(&chain);
    let gaps = line.gaps();
    // gate + 4 blocks in front, the stack, 3 blocks behind: eight pieces, a gap after each
    assert_eq!(gaps.len(), 9);
    assert_eq!((gaps[0].zone, gaps[0].place), (Zone::Front, 0));
    assert_eq!((gaps[4].zone, gaps[4].place), (Zone::Front, 4));
    assert_eq!((gaps[5].zone, gaps[5].place), (Zone::Back, 0));
    assert_eq!((gaps[8].zone, gaps[8].place), (Zone::Back, 3));
    for pair in gaps.windows(2) {
        assert!(pair[0].x < pair[1].x);
    }
    let nearest = |x: f32| line.drop_target(EffectKind::Delay, x).map(|gap| (gap.zone, gap.place));
    assert_eq!(nearest(gaps[2].x + 5.0), Some((Zone::Front, 2)));
    assert_eq!(nearest(-100.0), Some((Zone::Front, 0)));
    assert_eq!(nearest(1.0e6), Some((Zone::Back, 3)));
    // The last gap stays inside the layer
    assert!(gaps[8].x + suite_common::ui::PLUS_RADIUS < line.width());
    // An empty chain has a place on each side of the amps and no other gap
    let empty = Line::of_chain(&Chain::empty());
    let slots = empty.gaps();
    assert_eq!(slots.len(), 2);
    assert!(slots.iter().all(|gap| gap.slot && gap.place == 0));
    assert_eq!(slots[0].zone, Zone::Front);
    assert_eq!(slots[1].zone, Zone::Back);
}

// The no-audio lamp is drawn when the audio is the dummy backend, and only then: with the audio
// running (or in a DAW, which has no status) the window is the one it was (pixel for pixel)
#[test]
#[cfg(target_os = "linux")]
fn test_the_no_audio_lamp_is_drawn_when_the_audio_is_the_dummy() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let picture = |notice: Option<ui::AudioNotice>| {
        AUDIO.with(|audio| *audio.borrow_mut() = notice);
        let mut harness = harness_of(&params, &setter, None, |_| {});
        #[allow(clippy::let_and_return)]
        let raw = harness.render().unwrap().into_raw();
        AUDIO.with(|audio| *audio.borrow_mut() = None);
        raw
    };
    let none = picture(None);
    let named = ui::AudioNotice { reason: Some("48000 Hz not offered".into()) };
    assert_ne!(picture(Some(named)), none, "no lamp on the dummy backend");
    assert_ne!(
        picture(Some(ui::AudioNotice { reason: None })),
        none,
        "no lamp for a dummy backend that was asked for"
    );
    assert!(picture(ui::notice_for(Some(ui::HostAudio::Running))) == none, "a lamp with audio");
}

// The window with the lamp, against tests/snapshots/editor_no_audio.png
#[test]
#[cfg(target_os = "linux")]
fn test_the_editor_with_the_no_audio_lamp_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    AUDIO.with(|audio| {
        *audio.borrow_mut() = Some(ui::AudioNotice { reason: Some("48000 Hz not offered".into()) })
    });
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let mut harness = harness_of(&params, &setter, None, |_| {});
    harness.render_check("editor_no_audio");
    AUDIO.with(|audio| *audio.borrow_mut() = None);
}

// The narrowest strip (2600 points, the window at its smallest) with the lamp on, where the update
// line has no room beside it, and with the audio there, where it has: against
// tests/snapshots/line_small_no_audio.png and line_small_audio.png
#[test]
#[cfg(target_os = "linux")]
fn test_the_narrowest_strip_with_and_without_the_no_audio_lamp_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    for (name, notice) in [
        (
            "line_small_no_audio",
            Some(ui::AudioNotice { reason: Some("48000 Hz not offered".into()) }),
        ),
        ("line_small_audio", None),
    ] {
        AUDIO.with(|audio| *audio.borrow_mut() = notice);
        let (mut harness, _) = line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 0.0);
        harness.render_check(name);
        AUDIO.with(|audio| *audio.borrow_mut() = None);
    }
}

// A click on the lamp opens the Audio panel on the settings plate, in the standalone program,
// and does not close it when it is open
#[test]
#[cfg(target_os = "linux")]
fn test_the_no_audio_lamp_opens_the_audio_panel() {
    let params = GuitarAmpParams::default();
    AUDIO.with(|audio| *audio.borrow_mut() = Some(ui::AudioNotice { reason: None }));
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let machine = TwoInterfaces;
    let (mut harness, view) = harness_shared(&params, &setter, None, Some(&machine), |_| {});
    harness.run_ok();
    assert!(view.borrow().plate.is_none());
    let lamp = AUDIO_LAMP + vec2(0.0, 6.0);
    click(&mut harness, Pos2::new(lamp.x, lamp.y));
    assert!(view.borrow().is_open(Plates::Settings));
    assert!(matches!(view.borrow().plate, Some(Open::Settings(Some(_)))), "the audio panel");
    // Not shut by a second click
    click(&mut harness, Pos2::new(lamp.x, lamp.y));
    AUDIO.with(|audio| *audio.borrow_mut() = None);
    assert!(view.borrow().is_open(Plates::Settings));
}

// The lamp has its room on the strip at its narrowest and at the widest it opens, clear of the
// settings icon, and the update line, where it is drawn beside it, stands clear of the lamp and
// of the output knob's scale. The update line is the one that gives way: on the narrowest strips
// it is not drawn while the lamp is, and everywhere without the lamp it is as it was
#[test]
fn test_the_no_audio_lamp_and_the_update_line_have_room_on_the_strip() {
    let needed = ui::update_line::parts(Pos2::ZERO, [96.0, 51.0, 19.0]).0.width();
    for width in [STRIP_MIN_WIDTH, WINDOW_WIDTH as f32, 3840.0] {
        let shift = width - WINDOW_WIDTH as f32;
        assert!(update_line_fits(shift, false), "the update line as it was at {width} wide");
        let lamp = ui::audio_lamp::rect((AUDIO_LAMP + vec2(shift / 2.0, 0.0)).to_pos2());
        assert!(lamp.left() >= UPDATE_ROOM_LEFT + shift / 2.0, "the lamp clear of the icon");
        if update_line_fits(shift, true) {
            let line = update_line_at(shift, true);
            let tape_left = line.x - needed / 2.0;
            assert!(lamp.right() + 4.0 <= tape_left, "{} to {tape_left} at {width}", lamp.right());
            assert!(line.x + needed / 2.0 <= UPDATE_ROOM_RIGHT + shift - STRIP_GAP / 2.0);
        }
    }
    assert!(!update_line_fits(STRIP_MIN_WIDTH - WINDOW_WIDTH as f32, true));
    assert!(update_line_fits(3840.0 - WINDOW_WIDTH as f32, true), "both at the widest");
}

/// Where each lane's cabinet stands in the line at the full size: its rectangle and its
/// nameplate's middle
#[cfg(target_os = "linux")]
fn cabinet_places(params: &GuitarAmpParams) -> [(Rect, Pos2); 2] {
    let two = params.amp2_on.value();
    let center_x = WINDOW_WIDTH as f32 / 2.0;
    let pair_w = LANE_HEAD_WIDTH + LANE_CAB_GAP + LANE_CAB_WIDTH;
    let total_w = if two { 2.0 * pair_w + AMP_PAIR_GAP } else { pair_w };
    let start_x = center_x - total_w / 2.0;
    [0, 1].map(|lane| {
        let origin = Pos2::new(start_x + lane as f32 * (pair_w + AMP_PAIR_GAP), STACK_TOP);
        let cab = Rect::from_min_size(
            origin + vec2(LANE_HEAD_WIDTH + LANE_CAB_GAP, LANE_HEIGHT - LANE_CAB_HEIGHT),
            vec2(LANE_CAB_WIDTH, LANE_CAB_HEIGHT),
        );
        (cab, Pos2::new(cab.center().x, cab.bottom() - CAB_PLATE_FOOT))
    })
}

/// Two clicks at `at`, a frame apart (well inside egui's double-click delay): a double-click
#[cfg(target_os = "linux")]
fn double_click(harness: &mut Harness, at: Pos2) {
    use nih_plug_egui::egui::{Event, Modifiers, PointerButton};
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    hover(harness, at);
    // Let earlier clicks go stale: a third click inside the delay is a triple, not a double
    harness.run_steps(60);
    for pressed in [true, false, true, false] {
        harness.input_mut().events.push(button(pressed));
        harness.run_ok();
    }
}

// The amps' drawer (#447): a double-click on a head, or its nameplate's button, raises a sheet with
// a miniature head of each amp; a click on one picks it for that lane

/// Where each lane's head stands in the line at the full size
#[cfg(target_os = "linux")]
fn head_places(params: &GuitarAmpParams) -> [Rect; 2] {
    let two = params.amp2_on.value();
    let center_x = WINDOW_WIDTH as f32 / 2.0;
    let pair_w = LANE_HEAD_WIDTH + LANE_CAB_GAP + LANE_CAB_WIDTH;
    let total_w = if two { 2.0 * pair_w + AMP_PAIR_GAP } else { pair_w };
    let start_x = center_x - total_w / 2.0;
    [0, 1].map(|lane| {
        let amp = if lane == 1 { params.amp2.value() } else { params.amp.value() };
        let hb = looks::look(amp)
            .head
            .artwork
            .map(ui::artwork::sprite_opaque_bounds)
            .unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let head_drop = (1.0 - hb[3]) * LANE_HEIGHT + 1.0;
        Rect::from_min_size(
            Pos2::new(start_x + lane as f32 * (pair_w + AMP_PAIR_GAP), STACK_TOP + head_drop),
            vec2(LANE_HEAD_WIDTH, LANE_HEIGHT),
        )
    })
}

#[cfg(target_os = "linux")]
fn amp_sheet() -> Rect {
    drawer::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32)
}

#[cfg(target_os = "linux")]
fn drawer_lane(view: &Rc<RefCell<View>>) -> Option<usize> {
    view.borrow().drawer.map(|open| open.lane)
}

#[test]
#[cfg(target_os = "linux")]
fn test_a_double_click_on_the_grille_opens_the_amp_drawer_for_that_lane_and_one_on_a_dial_does_not()
{
    let params =
        GuitarAmpParams { amp2_on: BoolParam::new("Amp 2", true), ..GuitarAmpParams::default() };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let [first, second] = head_places(&params);
    let faces = ui::head_faces(first, &looks::look(params.amp.value()).head);
    // On a dial: nothing opens
    let dial = first_dial(first, params.amp.value());
    double_click(&mut harness, dial);
    assert_eq!(drawer_lane(&view), None);
    // On the grille, clear of the nameplate: the first lane's
    double_click(&mut harness, faces.grille.left_center() + vec2(30.0, 0.0));
    assert_eq!(drawer_lane(&view), Some(0));
    // A double-click on the second lane's grille opens that lane's
    view.borrow_mut().drawer = None;
    harness.run_ok();
    let faces = ui::head_faces(second, &looks::look(params.amp2.value()).head);
    double_click(&mut harness, faces.grille.left_center() + vec2(30.0, 0.0));
    assert_eq!(drawer_lane(&view), Some(1));
    // The button on its nameplate does too
    view.borrow_mut().drawer = None;
    harness.run_ok();
    let button = faces.grille.center() + vec2(ui::nameplate_opener_reach(NAMEPLATE_WIDTH), 0.0);
    click(&mut harness, button);
    assert_eq!(drawer_lane(&view), Some(1));
}

/// A host that keeps what the editor sets, in order
#[cfg(target_os = "linux")]
#[derive(Default)]
struct RecordHost {
    sets: std::sync::Mutex<Vec<(ParamPtr, f32)>>,
}

#[cfg(target_os = "linux")]
impl GuiContext for RecordHost {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn request_resize(&self) -> bool {
        false
    }
    unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
        self.sets.lock().unwrap().push((param, normalized));
    }
    unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
    fn get_state(&self) -> PluginState {
        unreachable!()
    }
    fn set_state(&self, _: PluginState) {}
}

#[test]
fn test_one_amp_stands_in_the_middle_of_the_stack_and_two_fill_it() {
    let pair_w = LANE_HEAD_WIDTH + LANE_CAB_GAP + LANE_CAB_WIDTH;
    assert!(2.0 * pair_w + AMP_PAIR_GAP < WINDOW_WIDTH as f32);
    assert_eq!(lane_top(false, 0), 0.0);
    assert_eq!(lane_top(true, 1), 0.0);
}

/// The middle of the Amps icon, in window points
#[cfg(target_os = "linux")]
fn amps_icon_at(params: &GuitarAmpParams) -> Pos2 {
    let bar_left = WINDOW_WIDTH as f32 / 2.0 - MIX_BAR_WIDTH / 2.0;
    let bar_top = STACK_TOP + LANE_HEIGHT + TOP_BOARD_HEIGHT + PANEL_GAP;
    let mix_bar =
        Rect::from_min_size(Pos2::new(bar_left, bar_top), vec2(MIX_BAR_WIDTH, MIX_BAR_HEIGHT));
    mix::amps_icon_rect(mix_bar, params.amp2_on.value()).center()
}

// The Width knob on the strip (#612) turns Width, and only Width: dragged up it goes up from Off
#[test]
#[cfg(target_os = "linux")]
fn test_the_width_knob_on_the_strip_turns_width() {
    let params = GuitarAmpParams::default();
    let host = RecordHost::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = bank_harness(&params, &setter);
    let knob = WIDTH_KNOB.to_pos2();
    drag(&mut harness, knob, knob - vec2(0.0, 60.0));
    let sets = host.sets.lock().unwrap().clone();
    assert!(!sets.is_empty());
    assert!(sets.iter().all(|(param, _)| *param == params.width.as_ptr()), "{sets:?}");
    assert!(sets.last().unwrap().1 > 0.0, "{sets:?}");
}

// The icon is the second amp's switch: a click flips `amp2_on`, both ways, and sets nothing else
#[test]
#[cfg(target_os = "linux")]
fn test_a_click_on_the_amps_icon_switches_the_second_amp_both_ways() {
    for was in [false, true] {
        let params =
            GuitarAmpParams { amp2_on: BoolParam::new("Amp 2", was), ..GuitarAmpParams::default() };
        let host = RecordHost::default();
        let setter = ParamSetter::new(&host);
        let (mut harness, _) = bank_harness(&params, &setter);
        click(&mut harness, amps_icon_at(&params));
        let sets = host.sets.lock().unwrap().clone();
        let now = if was { 0.0 } else { 1.0 };
        assert_eq!(sets, vec![(params.amp2_on.as_ptr(), now)], "from {was}");
    }
}

/// Where the first dial of a head stands, as its baked face lays it out
#[cfg(target_os = "linux")]
fn first_dial(head: Rect, amp: Amp) -> Pos2 {
    let layout = looks::look(amp).head.baked_layout.expect("a head with a picture");
    let (sx, sy) = (LANE_HEAD_WIDTH / 420.0, LANE_HEIGHT / 236.0);
    head.left_top() + vec2(layout.knob_x[0] * sx, layout.knob_y * sy)
}

/// The colour of the window's pixel at a point (full size)
#[cfg(target_os = "linux")]
fn pixel_at(image: &nih_plug_egui::egui::ColorImage, at: Pos2) -> Color32 {
    let ppp = image.width() as f32 / WINDOW_WIDTH as f32;
    image[((at.x * ppp) as usize, (at.y * ppp) as usize)]
}

// The jacks and the cables' ends are where the layout says in both modes: the input jack of each
// lane in view (the nut's middle is dark chrome), a cable running into the first, the plate's
// output jack, and with one amp no nut under the first lane where the second one stands
#[test]
#[cfg(target_os = "linux")]
fn test_the_jacks_and_the_cables_stand_where_the_layout_says_in_both_modes() {
    for two in [false, true] {
        let params =
            GuitarAmpParams { amp2_on: BoolParam::new("Amp 2", two), ..GuitarAmpParams::default() };
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, _) = bank_harness(&params, &setter);
        let image = harness.render().unwrap();
        let image = nih_plug_egui::egui::ColorImage::from_rgba_unmultiplied(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        );
        let heads = head_places(&params);
        let input_for = |p: &GuitarAmpParams, h: Rect, lane: usize| {
            let amp = if lane == 1 { p.amp2.value() } else { p.amp.value() };
            let style = &looks::look(amp).head;
            if let Some(layout) = style.baked_layout {
                let (sx, sy) = (LANE_HEAD_WIDTH / 420.0, LANE_HEIGHT / 236.0);
                h.left_top() + vec2(layout.jack[0] * sx, layout.jack[1] * sy)
            } else {
                let faces = ui::head_faces(h, style);
                faces.panel.left_top() + vec2(LANE_JACK_X, DIAL_Y)
            }
        };
        let near = |a: Color32, b: Color32, tol: i32| {
            (a.r() as i32 - b.r() as i32).abs() <= tol
                && (a.g() as i32 - b.g() as i32).abs() <= tol
                && (a.b() as i32 - b.b() as i32).abs() <= tol
        };
        let steel_plug = Color32::from_rgb(204, 186, 158);
        let cable_core = Color32::from_rgb(56, 50, 45);
        let input = |lane: usize| input_for(&params, heads[lane], lane);
        let plugged = |at: Pos2| near(pixel_at(&image, at), steel_plug, 4);
        assert!(plugged(input(0)), "two {two}: the first head's input jack");
        // The cable that comes in from the pedals ends at the last jack in view
        let last = input(usize::from(two));
        let cabled = (-26..-12).any(|dx| {
            (-1..=1)
                .any(|dy| near(pixel_at(&image, last + vec2(dx as f32, dy as f32)), cable_core, 35))
        });
        assert!(cabled, "two {two}: a cable runs into the jack at {last:?}");
        // The second head's jack is there with two amps only
        if two {
            assert!(plugged(input(1)), "the second head's input jack");
        } else {
            // Where the second head's jack stands with two amps is empty: no plug, no cable
            let two_params = GuitarAmpParams {
                amp2_on: BoolParam::new("Amp 2", true),
                ..GuitarAmpParams::default()
            };
            let empty = input_for(&two_params, head_places(&two_params)[1], 1);
            assert!(!plugged(empty), "no second jack with one amp at {empty:?}");
            assert!(!near(pixel_at(&image, empty), cable_core, 12));
        }
    }
}

// The Blend fader is on the plate with two amps and answers a click there; with one it is not
// drawn and the same click sets nothing
#[test]
#[cfg(target_os = "linux")]
fn test_the_blend_fader_is_there_with_two_amps_and_gone_with_one() {
    for two in [false, true] {
        let params =
            GuitarAmpParams { amp2_on: BoolParam::new("Amp 2", two), ..GuitarAmpParams::default() };
        let host = RecordHost::default();
        let setter = ParamSetter::new(&host);
        let (mut harness, _) = bank_harness(&params, &setter);
        let center_x = WINDOW_WIDTH as f32 / 2.0;
        let bar_top = STACK_TOP + LANE_HEIGHT + TOP_BOARD_HEIGHT + PANEL_GAP;
        let mix_bar = Rect::from_min_size(
            Pos2::new(center_x - MIX_BAR_WIDTH / 2.0, bar_top),
            vec2(MIX_BAR_WIDTH, MIX_BAR_HEIGHT),
        );
        let slot = Pos2::new(mix_bar.left() + 340.0, mix_bar.center().y + 6.0);
        drag(&mut harness, slot, slot + vec2(20.0, 0.0));
        let sets = host.sets.lock().unwrap().clone();
        let blend = sets.iter().any(|(param, _)| *param == params.amp_blend.as_ptr());
        assert_eq!(blend, two, "two {two}: {sets:?}");
    }
}

// With one amp the second head is not there to answer a double-click, and the first stands
// in the middle; with two the second answers where it stands
#[test]
#[cfg(target_os = "linux")]
fn test_with_one_amp_only_the_first_lane_answers_and_stands_in_the_middle() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let [first, _] = head_places(&params);
    let pair_w = LANE_HEAD_WIDTH + LANE_CAB_GAP + LANE_CAB_WIDTH;
    assert!((first.left() + pair_w / 2.0 - WINDOW_WIDTH as f32 / 2.0).abs() < 1.0, "{first:?}");
    // Where the second head stands with two amps: nothing opens
    let two_params =
        GuitarAmpParams { amp2_on: BoolParam::new("Amp 2", true), ..GuitarAmpParams::default() };
    // (its right part: with one amp the first pair's cabinet stands under its middle)
    let second_home = head_places(&two_params)[1].right_center() - vec2(40.0, 0.0);
    double_click(&mut harness, second_home);
    assert_eq!(drawer_lane(&view), None);
    let faces = ui::head_faces(first, &looks::look(params.amp.value()).head);
    double_click(&mut harness, faces.grille.left_center() + vec2(30.0, 0.0));
    assert_eq!(drawer_lane(&view), Some(0));
}

#[test]
#[cfg(target_os = "linux")]
fn test_a_click_on_each_card_picks_that_amp_for_that_lane_and_leaves_the_other_alone() {
    for lane in 0..2 {
        let params = GuitarAmpParams::default();
        let host = RecordHost::default();
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        view.borrow_mut().drawer = Some(drawer::Drawer::risen(lane, drawer::What::Amp));
        harness.run_ok();
        let (own, other) =
            if lane == 0 { (&params.amp, &params.amp2) } else { (&params.amp2, &params.amp) };
        for amp in Amp::ALL {
            host.sets.lock().unwrap().clear();
            click(&mut harness, drawer::amp_card_rect(amp_sheet(), amp).center());
            let sets = host.sets.lock().unwrap().clone();
            // Picking the amp that plays already sets nothing; any other sets this lane's amp
            if own.value() == amp {
                assert!(sets.is_empty(), "lane {lane}, {amp:?}");
            } else {
                assert!(
                    sets.contains(&(own.as_ptr(), own.preview_normalized(amp))),
                    "lane {lane}, {amp:?}"
                );
            }
            assert!(sets.iter().all(|(param, _)| *param != other.as_ptr()), "lane {lane}");
            // It stays open, so the next can be tried
            assert_eq!(drawer_lane(&view), Some(lane));
        }
    }
}

#[test]
fn test_the_cards_say_which_lane_plays_each_amp_and_outline_the_one_of_their_lane() {
    let params =
        GuitarAmpParams { amp: EnumParam::new("Amp", Amp::Thunder), ..GuitarAmpParams::default() };
    let (one, two) = (params.amp.value(), params.amp2.value());
    let cards = drawer::amp_cards(&params, 0);
    assert_eq!(cards.len(), Amp::ALL.len());
    for (card, amp) in cards.iter().zip(Amp::ALL) {
        assert_eq!(card.name, amp.model().name);
        assert_eq!(card.lit, amp == one);
        assert_eq!(card.marks.contains(&"On Amp 1".to_owned()), amp == one);
        assert_eq!(card.marks.contains(&"On Amp 2".to_owned()), amp == two);
    }
    // The same amp on both lanes says both
    if one == two {
        assert_eq!(cards[one.index()].marks.len(), 2);
    }
    let lit = |lane| drawer::amp_cards(&params, lane).iter().position(|card| card.lit);
    assert_eq!(lit(0), Some(one.index()));
    assert_eq!(lit(1), Some(two.index()));
}

// A miniature head is drawn in the look of its amp
#[test]
fn test_a_miniature_head_has_the_look_of_its_amp() {
    for (index, amp) in Amp::ALL.into_iter().enumerate() {
        assert!(std::ptr::eq(drawer::amp_face(index), &looks::look(amp).head));
    }
}

// A picture has the knobs and the nameplate in it. On a head drawn by code they are painted: the
// amp's name on the grille and a knob at each dial's place
#[test]
fn test_a_miniature_without_a_picture_has_its_name_and_its_knobs() {
    use nih_plug_egui::egui::{CentralPanel, Context, RawInput, Shape};
    let ctx = Context::default();
    suite_common::ui::install(&ctx);
    let _ = ctx.run(RawInput::default(), |_| {});
    for (index, amp) in Amp::ALL.into_iter().enumerate() {
        let style = drawer::amp_face(index);
        if style.artwork.is_some() {
            continue;
        }
        let face = Rect::from_min_size(Pos2::ZERO, vec2(LANE_HEAD_WIDTH, LANE_HEIGHT));
        let drawn = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| drawer::paint_amp(ui, index, face));
        });
        let faces = ui::head_faces(face, style);
        let name = drawn.shapes.iter().any(|shape| match &shape.shape {
            Shape::Text(text) => {
                text.galley.text() == amp.model().name.to_uppercase()
                    && faces.grille.contains_rect(text.visual_bounding_rect())
            }
            _ => false,
        });
        assert!(name, "{amp:?} has no name on its grille");
        for at in lane_dials(faces.panel) {
            // Something no larger than a knob that covers the place: the panel is larger
            let room = Rect::from_center_size(at, Vec2::splat(4.0 * LANE_DIAL_RADIUS));
            let knob = drawn.shapes.iter().any(|shape| {
                let rect = shape.shape.visual_bounding_rect();
                room.contains_rect(rect) && rect.contains(at)
            });
            assert!(knob, "{amp:?} has no knob at {at:?}");
        }
    }
}

// Every card and the panel lie on the sheet, apart from each other and clear of Close, in the
// window as it is and at its narrowest, and the sheet leaves the first lane's head in view
#[test]
fn test_every_amp_card_and_the_panel_lie_on_the_sheet_apart_and_clear_of_close() {
    for width in [STRIP_MIN_WIDTH, WINDOW_WIDTH as f32, 3600.0] {
        let sheet = drawer::risen_rect(width, WINDOW_HEIGHT as f32);
        let on = drawer::contents_rect(sheet);
        let mut rects: Vec<Rect> =
            Amp::ALL.iter().map(|&amp| drawer::amp_card_rect(on, amp)).collect();
        rects.push(drawer::panel_rect(on, drawer::What::Amp, 0));
        assert_drawer_layout(sheet, &rects);
        let panel = rects[rects.len() - 1];
        for index in 0..3 {
            assert!(panel.contains_rect(drawer::also_try_rect(panel, index)), "{index}");
        }
    }
    // The first lane's head is still in view above the sheet
    let top = WINDOW_HEIGHT as f32 - drawer::SHEET_HEIGHT;
    assert!(top > STACK_TOP + LANE_HEIGHT * 0.5, "{top}");
}

/// `rects` lie on `sheet`, apart from each other and clear of Close
fn assert_drawer_layout(sheet: Rect, rects: &[Rect]) {
    let close = crate::bank::close_rect(sheet);
    for (index, rect) in rects.iter().enumerate() {
        assert!(sheet.contains_rect(*rect), "{index}: {rect:?} off {sheet:?}");
        assert!(!rect.intersects(close), "{index}: {rect:?} under Close");
        for other in &rects[index + 1..] {
            assert!(!rect.intersects(*other), "{index}: {rect:?} over {other:?}");
        }
    }
}

// The columns are the groups of the guide's table: how each amp is described and played
#[test]
fn test_the_amps_stand_in_the_columns_of_their_groups() {
    use crate::guide::Group;
    let sheet = drawer::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32);
    let span = |group: Group| {
        crate::guide::AMPS
            .iter()
            .filter(|told| told.group == group)
            .map(|told| drawer::amp_card_rect(sheet, told.amp))
            .fold(Rect::NOTHING, Rect::union)
    };
    let columns = Group::ALL.map(span);
    assert!(columns.windows(2).all(|pair| pair[0].right() < pair[1].left()), "{columns:?}");
    // The two amps that make an electric guitar sound acoustic have one of their own
    let acoustic: Vec<Amp> = crate::guide::AMPS
        .iter()
        .filter(|told| told.group == Group::Acoustic)
        .map(|told| told.amp)
        .collect();
    assert_eq!(acoustic, [Amp::Wood, Amp::Folk]);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_drawer_the_bank_and_a_plate_are_never_open_together() {
    use crate::order::Zone;
    let params = GuitarAmpParams::default();
    params.chain.put(half_chain());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let [first, _] = head_places(&params);
    let faces = ui::head_faces(first, &looks::look(params.amp.value()).head);
    double_click(&mut harness, faces.grille.left_center() + vec2(30.0, 0.0));
    assert_eq!(drawer_lane(&view), Some(0));
    // A plate takes it down
    click(&mut harness, Pos2::new(SETTINGS_X, STRIP_Y));
    assert!(view.borrow().drawer.is_none());
    assert!(view.borrow().is_open(Plates::Settings));
    // The drawer takes the plate down
    double_click(&mut harness, faces.grille.left_center() + vec2(30.0, 0.0));
    assert_eq!(drawer_lane(&view), Some(0));
    assert!(view.borrow().plate.is_none());
    // The bank takes the drawer down
    view.borrow_mut().effects = Some(crate::bank::Sheet::opened((Zone::Front, 3), 0.0, None));
    harness.run_ok();
    assert!(view.borrow().effects.is_some());
    assert!(view.borrow().drawer.is_none());
    // And the drawer takes the bank down
    view.borrow_mut().effects = None;
    harness.run_ok();
    double_click(&mut harness, faces.grille.left_center() + vec2(30.0, 0.0));
    assert!(view.borrow().drawer.is_some());
    assert!(view.borrow().effects.is_none());
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_amp_drawer_closes_on_escape_close_a_click_outside_and_a_second_double_click() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let open = |view: &Rc<RefCell<View>>, harness: &mut Harness| {
        view.borrow_mut().drawer = Some(drawer::Drawer::risen(0, drawer::What::Amp));
        harness.run_ok();
    };
    open(&view, &mut harness);
    press_escape(&mut harness);
    assert!(view.borrow().drawer.is_none());
    open(&view, &mut harness);
    click(&mut harness, Pos2::new(1500.0, 40.0));
    assert!(view.borrow().drawer.is_none());
    open(&view, &mut harness);
    click(&mut harness, crate::bank::close_rect(amp_sheet()).center());
    assert!(view.borrow().drawer.is_none());
    // A click on the sheet's bare metal leaves it open
    open(&view, &mut harness);
    let between = drawer::amp_card_rect(amp_sheet(), Amp::Clear).right() + 3.0;
    click(&mut harness, Pos2::new(between, amp_sheet().top() + 120.0));
    assert!(view.borrow().drawer.is_some(), "a click on the bare metal leaves it open");
    // The second double-click on the head it opened for closes it
    let [first, _] = head_places(&params);
    let faces = ui::head_faces(first, &looks::look(params.amp.value()).head);
    let at = faces.grille.left_center() + vec2(30.0, 0.0);
    open(&view, &mut harness);
    click(&mut harness, at);
    assert!(view.borrow().drawer.is_some(), "one click on the head leaves it open");
    double_click(&mut harness, at);
    assert!(view.borrow().drawer.is_none());
}

#[test]
#[cfg(target_os = "linux")]
fn test_an_open_amp_drawer_at_rest_asks_for_no_repaint() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(0, drawer::What::Amp));
    for _ in 0..20 {
        harness.step();
    }
    let delays: Vec<_> =
        harness.output().viewport_output.values().map(|viewport| viewport.repaint_delay).collect();
    assert!(!delays.is_empty());
    assert!(delays.iter().all(|delay| *delay == std::time::Duration::MAX), "{delays:?}");
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_amp_drawer_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(0, drawer::What::Amp));
    harness.run_ok();
    harness.run_ok();
    harness.render_check("amp_drawer");
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_amp_drawer_for_the_second_lane_looks_as_it_did() {
    let params = GuitarAmpParams {
        amp2_on: BoolParam::new("Amp 2", true),
        amp2: EnumParam::new("Amp 2", Amp::Thunder),
        ..GuitarAmpParams::default()
    };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(1, drawer::What::Amp));
    harness.run_ok();
    harness.run_ok();
    harness.render_check("amp_drawer_second");
}

/// Whether the window has `text` painted on it
#[cfg(target_os = "linux")]
fn paints(harness: &Harness, text: &str) -> bool {
    painted(harness, text) > 0
}

/// How many times the window has `text` painted on it
#[cfg(target_os = "linux")]
fn painted(harness: &Harness, text: &str) -> usize {
    use nih_plug_egui::egui::Shape;
    let is_text = |shape: &Shape| matches!(shape, Shape::Text(it) if it.galley.text() == text);
    harness.output().shapes.iter().filter(|clipped| is_text(&clipped.shape)).count()
}

// The panel reads about the card under the pointer, and about the one playing when the pointer is
// on none; pointing sets nothing
#[test]
#[cfg(target_os = "linux")]
fn test_pointing_at_a_card_changes_the_panel_and_not_the_sound() {
    let params = GuitarAmpParams::default();
    let host = RecordHost::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(0, drawer::What::Amp));
    harness.run_ok();
    let playing = crate::guide::amp(params.amp.value()).sentence;
    assert!(paints(&harness, playing));
    for amp in Amp::ALL {
        hover(&mut harness, drawer::amp_card_rect(amp_sheet(), amp).center());
        assert!(paints(&harness, crate::guide::amp(amp).sentence), "{amp:?}");
        assert!(host.sets.lock().unwrap().is_empty(), "{amp:?}");
    }
    hover(&mut harness, Pos2::new(300.0, 100.0));
    assert!(paints(&harness, playing));

    open_cabinet_drawer(&view, &mut harness, 0);
    let choices = drawer::cab_choices("", &[], false);
    for (index, choice) in choices.iter().enumerate() {
        let drawer::CabChoice::Speaker(speaker) = choice else {
            continue;
        };
        hover(&mut harness, card_of(&choices, index, 0));
        let id = crate::amp::model::SPEAKERS[*speaker].id;
        assert!(paints(&harness, crate::guide::cab(id).unwrap().sentence), "{id}");
        assert_eq!(*params.cabinet.lock().unwrap(), "");
        assert_eq!(params.cabinet_second.get(), None);
    }
}

#[test]
#[cfg(target_os = "linux")]
fn test_a_click_on_a_cabinet_to_try_plays_it_on_that_lane_alone() {
    for lane in 0..2 {
        let params = GuitarAmpParams::default();
        let host = RecordHost::default();
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        view.borrow_mut().drawer = Some(drawer::Drawer::risen(lane, drawer::What::Amp));
        harness.run_ok();
        let amp = if lane == 0 { params.amp.value() } else { params.amp2.value() };
        let panel = drawer::panel_rect(amp_sheet(), drawer::What::Amp, lane);
        for (index, id) in crate::guide::amp(amp).also_try.into_iter().enumerate() {
            click(&mut harness, drawer::also_try_rect(panel, index).center());
            let speaker = crate::amp::model::speaker_index(id).unwrap();
            let first = params.cabinet.lock().unwrap().clone();
            if lane == 0 {
                assert_eq!(first, crate::user_cab::speaker_choice(speaker));
                assert_eq!(params.cabinet_second.get(), None);
            } else {
                assert_eq!(params.cabinet_second.get(), Some(speaker));
                assert_eq!(first, "");
            }
        }
        assert!(host.sets.lock().unwrap().is_empty(), "the amp stays");
        assert_eq!(drawer_lane(&view), Some(lane));
    }
}

/// What is printed under a tone curve and nowhere else
#[cfg(target_os = "linux")]
const CURVE_PRINT: &str = "10 kHz";

/// Whether the tone curve has its legend: another cabinet's curve is behind it
#[cfg(target_os = "linux")]
fn compares(harness: &Harness) -> bool {
    assert!(paints(harness, CURVE_PRINT), "the panel has no tone curve");
    let legend = paints(harness, "playing now");
    assert_eq!(legend, paints(harness, "this cabinet"));
    legend
}

// With a file playing, or reading about the cabinet that plays, there is no curve behind the one
// that is read about, and no legend that speaks of one
#[test]
#[cfg(target_os = "linux")]
fn test_the_tone_curve_has_a_legend_only_when_there_is_another_behind_it() {
    with_cabinet_files("drawer_behind", &["alpha.wav"], || {
        let params = GuitarAmpParams::default();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        let choices = drawer::cab_choices("", &["alpha.wav".to_owned()], false);
        // The amp's own is card 0, the first built-in cabinet card 1
        let first = crate::user_cab::speaker_choice(0);
        for (chosen, card, behind) in [
            ("", 1, true),
            ("", 0, false),
            (first.as_str(), 1, false),
            (first.as_str(), 0, true),
            ("alpha.wav", 1, false),
        ] {
            *params.cabinet.lock().unwrap() = chosen.to_owned();
            open_cabinet_drawer(&view, &mut harness, 0);
            hover(&mut harness, card_of(&choices, card, 0));
            assert_eq!(compares(&harness), behind, "{chosen:?}, card {card}");
        }
        // A file has no curve, and the panel says so
        let file = choices.iter().position(|each| matches!(each, drawer::CabChoice::File(_)));
        hover(&mut harness, card_of(&choices, file.unwrap(), 0));
        assert!(paints(&harness, "No tone curve for a file of your own"));
        assert!(!paints(&harness, CURVE_PRINT));
    });
}

// A chosen file that is not there has the amp's own cabinet play: the curve of its card and that
// of the amp's own are both the cabinet that plays, with no other behind them
#[test]
#[cfg(target_os = "linux")]
fn test_a_missing_file_has_the_own_cabinet_read_as_the_one_playing() {
    with_cabinet_files("drawer_missing", &[], || {
        let params = GuitarAmpParams::default();
        *params.cabinet.lock().unwrap() = "gone.wav".to_owned();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
        let dir = drawer::TEST_FOLDER.with(|folder| folder.borrow().clone()).unwrap();
        loader.load_from(&params.cabinet, Some(&dir));
        assert_eq!(loader.status(), CabStatus::Missing);
        let lamps = LampReading::new();
        let view = Rc::new(RefCell::new(fresh_view(&params, &lamps)));
        let mut harness = harness_at_size(
            WINDOW_WIDTH,
            WINDOW_HEIGHT,
            &params,
            &setter,
            TunerReading::new(),
            lamps,
            loader,
            None,
            view.clone(),
        );
        open_cabinet_drawer(&view, &mut harness, 0);
        let choices = drawer::cab_choices("gone.wav", &[], false);
        let own = choices.iter().position(|each| *each == drawer::CabChoice::Own).unwrap();
        hover(&mut harness, card_of(&choices, own, 0));
        assert!(!compares(&harness));
        // A built-in cabinet still has the one that plays behind it
        hover(&mut harness, card_of(&choices, own + 1, 0));
        assert!(compares(&harness));
    });
}

// Pointing at another card has the meters and the curve go to their new places, over frames the
// drawer asks for itself, and then nothing is painted again
#[test]
#[cfg(target_os = "linux")]
fn test_the_meters_and_the_curve_move_to_another_card_and_then_rest() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(0, drawer::What::Amp));
    harness.run_ok();
    let over = drawer::amp_card_rect(amp_sheet(), Amp::Thunder).center();
    harness.input_mut().events.push(nih_plug_egui::egui::Event::PointerMoved(over));
    let delay = |harness: &Harness| {
        harness.output().viewport_output.values().map(|viewport| viewport.repaint_delay).min()
    };
    harness.step();
    assert_eq!(delay(&harness), Some(std::time::Duration::ZERO), "it does not move");
    for _ in 0..20 {
        harness.step();
    }
    assert_eq!(delay(&harness), Some(std::time::Duration::MAX), "it does not come to rest");
}

// A tone curve's line, its width included, stays in its box, for every cabinet
#[test]
fn test_every_tone_curve_stays_in_its_box() {
    let area = Rect::from_min_size(Pos2::new(10.0, 20.0), vec2(428.0, 108.0));
    let speakers = crate::amp::model::SPEAKERS.iter().map(|speaker| &speaker.cab);
    for model in Amp::ALL.into_iter().map(|amp| &amp.model().cab).chain(speakers) {
        for at in drawer::curve(model, area) {
            assert!(area.shrink(2.0).contains(at), "{at:?}");
        }
    }
}

// A miniature of a pictured head has a knob at each place its picture has one for
#[test]
fn test_a_miniature_of_a_pictured_head_has_its_knobs() {
    use nih_plug_egui::egui::{CentralPanel, Context, RawInput};
    let ctx = Context::default();
    suite_common::ui::install(&ctx);
    let _ = ctx.run(RawInput::default(), |_| {});
    for (index, amp) in Amp::ALL.into_iter().enumerate() {
        let Some(layout) = drawer::amp_face(index).baked_layout else {
            continue;
        };
        let face = Rect::from_min_size(Pos2::ZERO, vec2(LANE_HEAD_WIDTH, LANE_HEIGHT));
        let drawn = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| drawer::paint_amp(ui, index, face));
        });
        for x in layout.knob_x {
            let scale = vec2(LANE_HEAD_WIDTH / 420.0, LANE_HEIGHT / 236.0);
            let at = face.min + vec2(x, layout.knob_y) * scale;
            let room = Rect::from_center_size(at, Vec2::splat(6.0 * layout.knob_radius * scale.x));
            let knob = drawn.shapes.iter().any(|shape| {
                let rect = shape.shape.visual_bounding_rect();
                room.contains_rect(rect) && rect.contains(at)
            });
            assert!(knob, "{amp:?} has no knob at {at:?}");
        }
    }
}

// The head says how to open the drawer when the pointer rests on it
#[test]
#[cfg(target_os = "linux")]
fn test_the_head_says_double_click_to_choose_when_the_pointer_rests_on_it() {
    use nih_plug_egui::egui::Order;
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, _) = bank_harness(&params, &setter);
    let [first, _] = head_places(&params);
    let faces = ui::head_faces(first, &looks::look(params.amp.value()).head);
    let at = faces.grille.left_center() + vec2(30.0, 0.0);
    hover(&mut harness, at);
    harness.run_steps(60);
    let tip = harness.ctx.memory(|memory| {
        memory.areas().visible_layer_ids().iter().any(|layer| layer.order == Order::Tooltip)
    });
    assert!(tip, "a tooltip stands by the pointer");
}

// The cabinets' drawer (#448): a double-click on a cabinet, or its nameplate's button, raises the
// same sheet with a miniature of each cabinet that can be picked for that lane

/// One notch of the wheel over the middle of the cabinet sheet: negative brings later rows up
#[cfg(target_os = "linux")]
fn wheel_over_sheet(harness: &mut Harness, delta: f32) {
    use nih_plug_egui::egui::{Event, Modifiers, MouseWheelUnit};
    harness.input_mut().events.push(Event::PointerMoved(cab_sheet().center()));
    harness.input_mut().events.push(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, delta),
        modifiers: Modifiers::NONE,
    });
    harness.run_ok();
    harness.run_ok();
}

#[cfg(target_os = "linux")]
fn cab_sheet() -> Rect {
    drawer::risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32)
}

/// The middle of card `index` of `choices` with the files moved `row` rows
#[cfg(target_os = "linux")]
fn card_of(choices: &[drawer::CabChoice], index: usize, row: usize) -> Pos2 {
    drawer::cab_card_rect(cab_sheet(), choices, index, row).expect("the card is in view").center()
}

/// The cabinets' drawer open for `lane`, risen, with `files` in the folder it reads
#[cfg(target_os = "linux")]
fn open_cabinet_drawer(view: &Rc<RefCell<View>>, harness: &mut Harness, lane: usize) {
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(lane, drawer::What::Cabinet));
    harness.run_ok();
    harness.run_ok();
}

/// A folder of `names` as empty WAV files, for the drawer to list while `body` runs
#[cfg(target_os = "linux")]
fn with_cabinet_files(name: &str, names: &[&str], body: impl FnOnce()) {
    let dir = crate::user_cab::tests::test_dir(name);
    for file in names {
        std::fs::write(dir.join(file), b"").unwrap();
    }
    drawer::TEST_FOLDER.with(|folder| *folder.borrow_mut() = Some(dir.clone()));
    body();
    drawer::TEST_FOLDER.with(|folder| *folder.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(target_os = "linux")]
fn test_a_double_click_on_a_cabinet_or_its_nameplate_button_opens_its_drawer_and_not_the_amps() {
    let params =
        GuitarAmpParams { amp2_on: BoolParam::new("Amp 2", true), ..GuitarAmpParams::default() };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let [(first, first_plate), (second, second_plate)] = cabinet_places(&params);
    let kind = |view: &Rc<RefCell<View>>| view.borrow().drawer.map(|open| (open.lane, open.what));
    assert_eq!(kind(&view), None);
    double_click(&mut harness, Pos2::new(first.center().x, first.top() + 40.0));
    assert_eq!(kind(&view), Some((0, drawer::What::Cabinet)));
    view.borrow_mut().drawer = None;
    harness.run_ok();
    double_click(&mut harness, Pos2::new(second.center().x, second.top() + 40.0));
    assert_eq!(kind(&view), Some((1, drawer::What::Cabinet)));
    // The button on the nameplate opens it with one click, the first lane's as well
    view.borrow_mut().drawer = None;
    harness.run_ok();
    let reach = ui::nameplate_opener_reach(CAB_PLATE_WIDTH);
    click(&mut harness, first_plate + vec2(reach, 0.0));
    assert_eq!(kind(&view), Some((0, drawer::What::Cabinet)));
    view.borrow_mut().drawer = None;
    harness.run_ok();
    click(&mut harness, second_plate + vec2(reach, 0.0));
    assert_eq!(kind(&view), Some((1, drawer::What::Cabinet)));
    // The plate's middle takes no click
    view.borrow_mut().drawer = None;
    harness.run_ok();
    click(&mut harness, first_plate);
    assert_eq!(kind(&view), None);
}

#[test]
fn test_the_cabinet_choices_are_own_every_speaker_in_order_the_files_and_the_folder() {
    let files = ["alpha.wav".to_owned(), "beta.wav".to_owned()];
    let choices = drawer::cab_choices("", &files, false);
    let speakers = crate::amp::model::SPEAKERS.len();
    assert_eq!(choices.len(), 1 + speakers + 2 + 1);
    assert_eq!(choices[0], drawer::CabChoice::Own);
    for speaker in 0..speakers {
        assert_eq!(choices[1 + speaker], drawer::CabChoice::Speaker(speaker));
    }
    assert_eq!(choices[1 + speakers], drawer::CabChoice::File("alpha.wav".to_owned()));
    assert_eq!(choices[2 + speakers], drawer::CabChoice::File("beta.wav".to_owned()));
    assert_eq!(choices.last(), Some(&drawer::CabChoice::Folder));
    // The second lane has no files and no folder
    let second = drawer::cab_choices("", &files, true);
    assert_eq!(second.len(), 1 + speakers);
    assert!(second.iter().all(|choice| !matches!(
        choice,
        drawer::CabChoice::File(_) | drawer::CabChoice::Folder | drawer::CabChoice::Lost(_)
    )));
    // What is chosen and not there is a first card
    for gone in ["gone.wav", "speaker:8x10-huge"] {
        let lost = drawer::cab_choices(gone, &files, false);
        assert_eq!(lost[0], drawer::CabChoice::Lost(gone.to_owned()));
        assert_eq!(lost.len(), choices.len() + 1);
    }
    // A file that is there, and a built-in cabinet, are not lost
    for here in ["beta.wav", "speaker:4x12-mid"] {
        assert_eq!(drawer::cab_choices(here, &files, false).len(), choices.len(), "{here}");
    }
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_cabinet_drawer_lists_the_files_the_loader_lists_for_the_first_lane_only() {
    with_cabinet_files("drawer_two_files", &["room.wav", "Alpha.wav", "notes.txt"], || {
        let params = GuitarAmpParams::default();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        let speakers = crate::amp::model::SPEAKERS.len();
        for (lane, expected) in [(0, 1 + speakers + 2 + 1), (1, 1 + speakers)] {
            open_cabinet_drawer(&view, &mut harness, lane);
            let dir = drawer::TEST_FOLDER.with(|folder| folder.borrow().clone()).unwrap();
            let files = crate::user_cab::list(&dir);
            assert_eq!(files, ["Alpha.wav", "room.wav"]);
            let choices =
                drawer::cab_choices("", &if lane == 0 { files } else { vec![] }, lane == 1);
            assert_eq!(choices.len(), expected, "lane {lane}");
        }
    });
}

#[test]
#[cfg(target_os = "linux")]
fn test_a_click_on_a_cabinet_card_sets_the_choice_as_the_stepper_did() {
    with_cabinet_files("drawer_pick", &["alpha.wav", "beta.wav"], || {
        let params = GuitarAmpParams::default();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        let files = ["alpha.wav".to_owned(), "beta.wav".to_owned()];
        let first = drawer::cab_choices("", &files, false);
        let speakers = crate::amp::model::SPEAKERS.len();
        let at = |index: usize| card_of(&first, index, 0);
        open_cabinet_drawer(&view, &mut harness, 0);
        // The first built-in cabinet, then a file, then the amp's own again
        click(&mut harness, at(1));
        assert_eq!(*params.cabinet.lock().unwrap(), crate::user_cab::speaker_choice(0));
        click(&mut harness, at(1 + speakers + 1));
        assert_eq!(*params.cabinet.lock().unwrap(), "beta.wav");
        click(&mut harness, at(0));
        assert_eq!(*params.cabinet.lock().unwrap(), "");
        // The drawer stayed open for the next
        assert_eq!(drawer_lane(&view), Some(0));
        // The second lane: a built-in cabinet, and the first lane's choice does not move
        open_cabinet_drawer(&view, &mut harness, 1);
        let second = drawer::cab_choices("", &[], true);
        click(&mut harness, card_of(&second, 3, 0));
        assert_eq!(params.cabinet_second.get(), Some(2));
        assert_eq!(*params.cabinet.lock().unwrap(), "");
        click(&mut harness, at(0));
        assert_eq!(params.cabinet_second.get(), None);
    });
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_cabinet_card_marks_follow_the_lanes_and_outline_the_one_that_plays() {
    let loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
    let files = ["alpha.wav".to_owned()];
    let playing = [crate::user_cab::speaker_choice(1), String::new()];
    let choices = drawer::cab_choices(&playing[0], &files, false);
    let cards = drawer::cab_cards(&choices, &playing, 0, Amp::Roar, &loader);
    let card = |choice: drawer::CabChoice| {
        &cards[choices.iter().position(|each| *each == choice).unwrap()]
    };
    assert!(card(drawer::CabChoice::Speaker(1)).lit);
    assert_eq!(card(drawer::CabChoice::Speaker(1)).marks, ["On Amp 1"]);
    assert!(!card(drawer::CabChoice::Own).lit);
    // The second amp plays its own, which is not the one this lane's card pictures
    assert!(card(drawer::CabChoice::Own).marks.is_empty());
    assert!(card(drawer::CabChoice::Folder).marks.is_empty());
    assert!(!card(drawer::CabChoice::Folder).lit);
    // The second lane outlines its own
    let second =
        drawer::cab_cards(&drawer::cab_choices("", &[], true), &playing, 1, Amp::Clear, &loader);
    assert!(second[0].lit);
    assert_eq!(second.iter().filter(|card| card.lit).count(), 1);
}

#[test]
#[cfg(target_os = "linux")]
fn test_open_folder_is_the_only_thing_that_opens_the_folder() {
    use std::sync::atomic::Ordering::Relaxed;
    with_cabinet_files("drawer_folder", &[], || {
        let params = GuitarAmpParams::default();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        let [(cab, plate), _] = cabinet_places(&params);
        let opened = || crate::user_cab::FOLDER_OPENED.load(Relaxed);
        let before = opened();
        // A double-click on the cabinet opens the drawer, not the folder
        double_click(&mut harness, Pos2::new(cab.center().x, cab.top() + 40.0));
        assert_eq!(drawer_lane(&view), Some(0));
        assert_eq!(opened(), before);
        view.borrow_mut().drawer = None;
        harness.run_ok();
        click(&mut harness, plate + vec2(ui::nameplate_opener_reach(CAB_PLATE_WIDTH), 0.0));
        assert_eq!(opened(), before);
        // A click on a cabinet card picks it and does not either
        click(&mut harness, card_of(&drawer::cab_choices("", &[], false), 0, 0));
        assert_eq!(opened(), before);
        // The folder's own card does, once, and the choice stays
        let speakers = crate::amp::model::SPEAKERS.len();
        let choices = drawer::cab_choices("", &[], false);
        click(&mut harness, card_of(&choices, 1 + speakers, 0));
        assert_eq!(opened(), before + 1);
        assert_eq!(*params.cabinet.lock().unwrap(), "");
    });
}

#[test]
#[cfg(target_os = "linux")]
fn test_a_choice_that_is_not_there_is_a_first_card_that_picking_does_not_change() {
    with_cabinet_files("drawer_lost", &["alpha.wav"], || {
        let params = GuitarAmpParams::default();
        *params.cabinet.lock().unwrap() = "gone.wav".to_owned();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        open_cabinet_drawer(&view, &mut harness, 0);
        let loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
        let choices = drawer::cab_choices("gone.wav", &["alpha.wav".to_owned()], false);
        let playing = ["gone.wav".to_owned(), String::new()];
        let cards = drawer::cab_cards(&choices, &playing, 0, Amp::Roar, &loader);
        assert!(cards[0].name.starts_with('?'), "{}", cards[0].name);
        // It does not play, and the amp's own, which does, is the one that is lit
        let lit = |card: &drawer::Card| (card.missing, card.lit, card.marks.len());
        assert_eq!(lit(&cards[0]), (true, false, 0));
        assert_eq!((&choices[1], lit(&cards[1])), (&drawer::CabChoice::Own, (false, true, 1)));
        assert_eq!(cards.iter().filter(|card| card.lit).count(), 1);
        // With the pointer on none the panel says so, with the curve of what plays
        hover(&mut harness, Pos2::new(300.0, 100.0));
        let own = format!("{}'s own cabinet", params.amp.value().model().name);
        assert!(paints(&harness, &format!("This file is not in your folder. {own} plays.")));
        assert!(paints(&harness, &format!("Tone of {own}").to_uppercase()));
        // It looks as the amp's own
        let amp = params.amp.value();
        assert!(std::ptr::eq(
            drawer::cab_face(&choices[0], amp, CabStatus::Fine),
            looks::cab_look(amp, "", CabStatus::Fine)
        ));
        click(&mut harness, card_of(&choices, 0, 0));
        assert_eq!(*params.cabinet.lock().unwrap(), "gone.wav");
        harness.render_check("cabinet_drawer_lost");
    });
}

#[test]
#[cfg(target_os = "linux")]
fn test_more_cabinet_files_than_show_scroll_with_the_wheel() {
    let names: Vec<String> = (1..=20).map(|n| format!("take {n:02}.wav")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    with_cabinet_files("drawer_scroll", &refs, || {
        let params = GuitarAmpParams::default();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        open_cabinet_drawer(&view, &mut harness, 0);
        let choices = drawer::cab_choices("", &names, false);
        let last = drawer::last_file_row(&choices);
        assert_eq!(last, names.len() - drawer::FILE_ROWS);
        let row = |view: &Rc<RefCell<View>>| view.borrow().drawer.unwrap().row;
        assert_eq!(row(&view), 0);
        wheel_over_sheet(&mut harness, -1.0);
        assert_eq!(row(&view), 1);
        harness.render_check("cabinet_drawer_scrolled");
        // The first file on view now is the second one
        let first_file = choices
            .iter()
            .position(|each| *each == drawer::CabChoice::File("take 02.wav".to_owned()));
        click(&mut harness, card_of(&choices, first_file.unwrap(), 1));
        assert_eq!(*params.cabinet.lock().unwrap(), "take 02.wav");
        // Never past the last row, and back up again
        for _ in 0..30 {
            wheel_over_sheet(&mut harness, -1.0);
        }
        assert_eq!(row(&view), last);
        for _ in 0..30 {
            wheel_over_sheet(&mut harness, 1.0);
        }
        assert_eq!(row(&view), 0);
    });
}

// Every cabinet card and the panel lie on the sheet, apart from each other and clear of Close,
// for each lane, with files and a choice that is not there, wherever the files are scrolled to;
// the sheet leaves the first lane's cabinet in view above it
#[test]
fn test_every_cabinet_card_and_the_panel_lie_on_the_sheet_apart_and_clear_of_close() {
    let files: Vec<String> = (1..=7).map(|n| format!("take {n}.wav")).collect();
    for (chosen, second) in [("", false), ("gone.wav", false), ("", true)] {
        let choices = drawer::cab_choices(chosen, &files, second);
        for width in [STRIP_MIN_WIDTH, WINDOW_WIDTH as f32, 3600.0] {
            let sheet = drawer::risen_rect(width, WINDOW_HEIGHT as f32);
            let on = drawer::contents_rect(sheet);
            for row in 0..=drawer::last_file_row(&choices) {
                let mut rects: Vec<Rect> = (0..choices.len())
                    .filter_map(|index| drawer::cab_card_rect(on, &choices, index, row))
                    .collect();
                // Only files can be out of view
                let files_shown = if second { 0 } else { drawer::FILE_ROWS };
                let pictured = 1 + crate::amp::model::SPEAKERS.len();
                let folder = usize::from(!second);
                assert_eq!(rects.len(), pictured + folder + files_shown);
                rects.push(drawer::panel_rect(on, drawer::What::Cabinet, usize::from(second)));
                assert_drawer_layout(sheet, &rects);
            }
        }
    }
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_cabinet_drawer_closes_on_escape_close_and_a_second_double_click_on_the_cabinet() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    open_cabinet_drawer(&view, &mut harness, 0);
    press_escape(&mut harness);
    assert!(view.borrow().drawer.is_none());
    open_cabinet_drawer(&view, &mut harness, 0);
    click(&mut harness, crate::bank::close_rect(cab_sheet()).center());
    assert!(view.borrow().drawer.is_none());
    open_cabinet_drawer(&view, &mut harness, 0);
    click(&mut harness, Pos2::new(1500.0, 40.0));
    assert!(view.borrow().drawer.is_none());
    let [(cab, _), _] = cabinet_places(&params);
    let at = Pos2::new(cab.center().x, cab.top() + 4.0);
    open_cabinet_drawer(&view, &mut harness, 0);
    click(&mut harness, at);
    assert!(view.borrow().drawer.is_some(), "one click on the cabinet leaves it open");
    double_click(&mut harness, at);
    assert!(view.borrow().drawer.is_none());
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_drawer_the_bank_and_a_plate_are_never_open_together_for_cabinets_too() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    let [(cab, _), _] = cabinet_places(&params);
    let at = Pos2::new(cab.center().x, cab.top() + 10.0);
    double_click(&mut harness, at);
    assert!(view.borrow().drawer.is_some());
    click(&mut harness, Pos2::new(SETTINGS_X, STRIP_Y));
    assert!(view.borrow().drawer.is_none());
    assert!(view.borrow().is_open(Plates::Settings));
    // The plate stands over the cabinet's upper part: the lower part is clear of it
    double_click(&mut harness, spot_below_settings_plate(cab, 1));
    assert!(view.borrow().drawer.is_some());
    assert!(view.borrow().plate.is_none());
}

/// A spot on `cab` that the settings plate with `rows` rows (the test's harness is a DAW's: 1) does not
/// cover: a little under the plate's own bottom, which follows `settings_height`, so a taller
/// plate moves it instead of covering a spot taken as an offset from the cabinet's bottom
#[cfg(target_os = "linux")]
fn spot_below_settings_plate(cab: Rect, rows: usize) -> Pos2 {
    Pos2::new(cab.center().x, PLATE_TOP + settings_height(rows) + SETTINGS_PAD)
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_spot_below_the_settings_plate_is_on_the_cabinet_for_every_plate() {
    let params = GuitarAmpParams::default();
    let [(cab, _), _] = cabinet_places(&params);
    // A DAW's plate (the cabinet's row alone): the standalone's eleven rows reach past the
    // cabinet by design, and its window never shows a cabinet's drawer under that plate
    let rows = 1;
    let spot = spot_below_settings_plate(cab, rows);
    assert!(
        cab.contains(spot),
        "with {rows} rows the settings plate reaches {} and the cabinet ends at {}: \
         no spot of the cabinet is left clear of it",
        PLATE_TOP + settings_height(rows),
        cab.bottom()
    );
    assert!(spot.y > PLATE_TOP + settings_height(rows));
}

#[test]
#[cfg(target_os = "linux")]
fn test_an_open_cabinet_drawer_at_rest_asks_for_no_repaint() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(0, drawer::What::Cabinet));
    for _ in 0..20 {
        harness.step();
    }
    let delays: Vec<_> =
        harness.output().viewport_output.values().map(|viewport| viewport.repaint_delay).collect();
    assert!(!delays.is_empty());
    assert!(delays.iter().all(|delay| *delay == std::time::Duration::MAX), "{delays:?}");
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_cabinet_drawer_looks_as_it_did() {
    with_cabinet_files("drawer_snapshot", &["alpha.wav", "room mic.wav"], || {
        let params = GuitarAmpParams::default();
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = bank_harness(&params, &setter);
        open_cabinet_drawer(&view, &mut harness, 0);
        harness.render_check("cabinet_drawer");
    });
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_cabinet_drawer_for_the_second_lane_looks_as_it_did() {
    let params = GuitarAmpParams {
        amp2_on: BoolParam::new("Amp 2", true),
        amp2: EnumParam::new("Amp 2", Amp::Thunder),
        ..GuitarAmpParams::default()
    };
    params.cabinet_second.put(crate::amp::model::speaker_index("4x12-mid"));
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = bank_harness(&params, &setter);
    open_cabinet_drawer(&view, &mut harness, 1);
    harness.render_check("cabinet_drawer_second");
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_amp_drawer_at_the_default_window_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let height = (WINDOW_HEIGHT as f32 * DEFAULT_ZOOM).round() as u32;
    let (mut harness, view) = line_harness(DEFAULT_WIDTH, height, &params, &setter, 0.0);
    view.borrow_mut().drawer = Some(drawer::Drawer::risen(0, drawer::What::Amp));
    harness.run_ok();
    harness.run_ok();
    harness.render_check("amp_drawer_default_window");
}

// A window smaller than the design layer scales it down; the sheet of a drawer and of the bank
// is drawn in the layer's points all the same, whole, with its cards and miniatures inside it
#[test]
#[cfg(target_os = "linux")]
fn test_the_cabinet_drawer_at_the_default_window_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let height = (WINDOW_HEIGHT as f32 * DEFAULT_ZOOM).round() as u32;
    let (mut harness, view) = line_harness(DEFAULT_WIDTH, height, &params, &setter, 0.0);
    with_cabinet_files("drawer-default-window", &["a.wav", "b.wav"], || {
        open_cabinet_drawer(&view, &mut harness, 0);
        harness.render_check("cabinet_drawer_default_window");
    });
}

/// A `PresetDisplay` on `params`, loading through `host`, for the tests of a MIDI program change
fn with_display<R>(
    params: &GuitarAmpParams,
    host: &crate::user_presets::tests::Host,
    body: impl FnOnce(&PresetDisplay, &mut View) -> R,
) -> R {
    let setter = ParamSetter::new(host);
    let cab_loader = CabLoader::new(Arc::new(crate::cab_stage::CabStage::new()), 48_000.0);
    let display =
        PresetDisplay { params, setter: &setter, cab_loader: &cab_loader, load_cabinet: &|| {} };
    body(&display, &mut fresh_view(params, &LampReading::new()))
}

// #479: a program change n loads factory preset n of the bank showing as one edit, with the very
// edits a click on its row makes, and a number past the end of the bank loads nothing
#[test]
fn test_a_program_change_loads_the_preset_a_click_loads_as_one_edit() {
    use crate::user_presets::tests::{as_one_edit, Host};
    for number in 0..PRESETS.len() {
        let params = GuitarAmpParams::default();
        let (by_midi, by_click) = (Host::default(), Host::default());
        assert!(with_display(&params, &by_midi, |display, view| display.load_program(number, view)));
        assert_eq!(params.preset.load(Ordering::Relaxed), number as u32);
        with_display(&params, &by_click, |display, _| display.load_factory(number));
        let (told, clicked) = (by_midi.told.lock().unwrap(), by_click.told.lock().unwrap());
        assert!(as_one_edit(&told), "{number}: one undo gesture");
        assert_eq!(*told, *clicked, "{number}: the same edits as a click");
    }
}

#[test]
fn test_a_program_change_past_the_end_of_the_bank_is_ignored() {
    use crate::user_presets::tests::Host;
    let params = GuitarAmpParams::default();
    let host = Host::default();
    params.preset.store(3, Ordering::Relaxed);
    for number in [PRESETS.len(), PRESETS.len() + 1, 127] {
        assert!(!with_display(&params, &host, |display, view| display.load_program(number, view)));
    }
    assert!(host.told.lock().unwrap().is_empty(), "nothing was set");
    assert_eq!(params.preset.load(Ordering::Relaxed), 3);
}

// The bank showing is the player's own: program n is the nth file of the plate's list
#[test]
#[cfg(target_os = "linux")]
fn test_a_program_change_picks_from_the_bank_showing() {
    use crate::user_presets::tests::{as_one_edit, Host};
    with_presets_in("editor-program-change-bank", |dir| {
        let params = GuitarAmpParams::default();
        for file in ["B.preset", "A.preset"] {
            user_presets::save(&params, dir, file).unwrap();
        }
        "/".clone_into(&mut params.preset_bank.lock().unwrap());
        let host = Host::default();
        // In the plate's order A comes first, then B; a third does not exist
        assert!(with_display(&params, &host, |display, view| display.load_program(1, view)));
        assert_eq!(*params.user_preset.lock().unwrap(), "B.preset");
        assert!(as_one_edit(&host.told.lock().unwrap()));
        assert!(with_display(&params, &host, |display, view| display.load_program(0, view)));
        assert_eq!(*params.user_preset.lock().unwrap(), "A.preset");
        host.told.lock().unwrap().clear();
        assert!(!with_display(&params, &host, |display, view| display.load_program(2, view)));
        assert!(host.told.lock().unwrap().is_empty());
        assert_eq!(*params.user_preset.lock().unwrap(), "A.preset");
        // The factory presets are not what program 0 means while this bank shows
        assert_eq!(params.preset.load(Ordering::Relaxed), 0);
    });
}

// The window drains the queue in the frame it is painted in, and that loads the preset
#[test]
#[cfg(target_os = "linux")]
fn test_the_window_loads_a_program_change_that_waits_in_its_inbox() {
    use crate::midi::Program;
    let params = GuitarAmpParams::default();
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, _view) = harness_shared(&params, &setter, None, None, |_| {});
    harness.run_ok();
    assert!(host.told.lock().unwrap().is_empty());
    assert!(test_midi().put(Program { channel: 5, number: 2 }));
    harness.run_ok();
    assert_eq!(params.preset.load(Ordering::Relaxed), 2);
    assert!(!host.told.lock().unwrap().is_empty());
    assert!(test_midi().is_empty());
}

/// Where the MIDI learn button of the standalone's settings plate is, in the window
#[cfg(target_os = "linux")]
fn learn_button() -> Pos2 {
    learn_button_below(11)
}

/// Where it is under `rows` rows: 11 in the standalone, 1 (the cabinet's) in a DAW
#[cfg(target_os = "linux")]
fn learn_button_below(rows: usize) -> Pos2 {
    let plate = Pos2::new(SETTINGS_X + ui::icons::ICON_REACH - SETTINGS_WIDTH, PLATE_TOP);
    Pos2::new(
        plate.x + SETTINGS_WIDTH / 2.0,
        plate.y
            + SETTINGS_PAD
            + ui::plate::PLATE_TITLE_HEIGHT
            + rows as f32 * SETTINGS_ROW_HEIGHT
            + SETTINGS_NOTE_HEIGHT
            + 16.0,
    )
}

/// A click of the secondary button at `at`
#[cfg(target_os = "linux")]
fn right_click(harness: &mut Harness, at: Pos2) {
    use nih_plug_egui::egui::{Event, Modifiers, PointerButton};
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for event in [Event::PointerMoved(at), button(true), button(false)] {
        harness.input_mut().events.push(event);
        harness.run_ok();
    }
}

#[cfg(target_os = "linux")]
fn control_change(cc: u8, value: f32) {
    use nih_plug::prelude::NoteEvent;
    test_midi().take(&NoteEvent::MidiCC { timing: 0, channel: 0, cc, value });
}

// #479: Learn on the settings plate closes it, a click on a knob picks the knob, the next control
// change binds to it and moves it from then on, and a right-click on the knob forgets it
#[test]
#[cfg(target_os = "linux")]
fn test_learn_binds_a_knob_to_the_next_control_change_and_a_right_click_forgets_it() {
    let params = GuitarAmpParams::default();
    let host = RecordHost::default();
    let setter = ParamSetter::new(&host);
    let machine = TwoInterfaces;
    let (mut harness, view) = harness_shared(&params, &setter, None, Some(&machine), |view| {
        view.plate = Some(Open::Settings(Some(AudioChoice::open(&machine, Prefs::default()))));
    });
    harness.run_ok();
    click(&mut harness, learn_button());
    assert!(view.borrow().plate.is_none(), "the plate closes so the knobs can be reached");
    assert_eq!(view.borrow().midi_map.learn, crate::midi_map::Learn::Waiting);
    assert_eq!(view.borrow().note.map(|(note, _)| note), Some("LEARN: CLICK A KNOB"));
    // A control change with no knob picked binds nothing
    control_change(20, 0.5);
    harness.run_ok();
    assert!(view.borrow().midi_map.bindings.is_empty());
    assert!(host.sets.lock().unwrap().is_empty());
    let knob = Pos2::new(INPUT_KNOB.x, INPUT_KNOB.y);
    click(&mut harness, knob);
    assert_eq!(view.borrow().midi_map.learn, crate::midi_map::Learn::Armed("in_gain".into()));
    assert_eq!(view.borrow().note.map(|(note, _)| note), Some("MOVE THE PEDAL"));
    // (a press on a knob sets it to where it stands, as it always did)
    host.sets.lock().unwrap().clear();
    control_change(20, 0.5);
    harness.run_ok();
    assert_eq!(view.borrow().midi_map.bindings.param_of(20), Some("in_gain"));
    assert_eq!(view.borrow().midi_map.learn, crate::midi_map::Learn::Off);
    assert_eq!(view.borrow().note.map(|(note, _)| note), Some("LEARNED"));
    // From then on the pedal sweeps the knob from one end to the other
    for value in [0.0, 1.0] {
        control_change(20, value);
        harness.run_ok();
    }
    let sets = host.sets.lock().unwrap().clone();
    assert!(sets.iter().all(|(param, _)| *param == params.in_gain.as_ptr()));
    let values: Vec<f32> = sets.iter().map(|(_, value)| *value).collect();
    assert_eq!(values.len(), 3);
    assert!((values[0] - 0.5).abs() < 1e-4 && values[1] == 0.0 && values[2] == 1.0, "{values:?}");
    // A right-click forgets it
    right_click(&mut harness, knob);
    assert!(view.borrow().midi_map.bindings.is_empty());
    assert_eq!(view.borrow().note.map(|(note, _)| note), Some("FORGOTTEN"));
    let before = host.sets.lock().unwrap().len();
    control_change(20, 0.25);
    harness.run_ok();
    assert_eq!(host.sets.lock().unwrap().len(), before);
}

// #479, in a DAW: the settings plate has MIDI learn alone, a bound pedal is kept in the settings
// file and the next window opens on it
#[test]
#[cfg(target_os = "linux")]
fn test_learn_works_in_a_daw_and_keeps_its_bindings_in_the_settings_file() {
    let dir = std::env::temp_dir().join(format!("hojt-daw-learn-{}", std::process::id()));
    let file = dir.join(standalone::FILE);
    let _ = std::fs::remove_dir_all(&dir);
    standalone::DAW_FILE.with(|slot| *slot.borrow_mut() = Some(file.clone()));
    assert!(standalone::daw_bindings().is_empty(), "no file yet");
    let params = GuitarAmpParams::default();
    let host = RecordHost::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = harness_shared(&params, &setter, None, None, |view| {
        view.plate = Some(Open::Settings(None));
    });
    harness.run_ok();
    click(&mut harness, learn_button_below(1));
    assert!(view.borrow().plate.is_none(), "the plate closes so the knobs can be reached");
    assert_eq!(view.borrow().midi_map.learn, crate::midi_map::Learn::Waiting);
    click(&mut harness, Pos2::new(INPUT_KNOB.x, INPUT_KNOB.y));
    control_change(20, 0.5);
    harness.run_ok();
    assert_eq!(view.borrow().midi_map.bindings.param_of(20), Some("in_gain"));
    assert_eq!(standalone::daw_bindings().param_of(20), Some("in_gain"));
    // Only the bindings are written: the file is the standalone's, with its other choices
    assert_eq!(
        standalone::Prefs::load(&file),
        standalone::Prefs {
            midi_bindings: standalone::daw_bindings(),
            ..standalone::Prefs::default()
        }
    );
    standalone::DAW_FILE.with(|slot| *slot.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&dir);
}

// #508: a settings file that cannot be read is left as it is; the binding lives in the window
#[test]
#[cfg(target_os = "linux")]
fn test_learn_in_a_daw_leaves_a_corrupt_settings_file_alone() {
    let dir = std::env::temp_dir().join(format!("hojt-daw-corrupt-{}", std::process::id()));
    let file = dir.join(standalone::FILE);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, "not json {").unwrap();
    standalone::DAW_FILE.with(|slot| *slot.borrow_mut() = Some(file.clone()));
    let params = GuitarAmpParams::default();
    let host = RecordHost::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = harness_shared(&params, &setter, None, None, |view| {
        view.plate = Some(Open::Settings(None));
    });
    harness.run_ok();
    click(&mut harness, learn_button_below(1));
    click(&mut harness, Pos2::new(INPUT_KNOB.x, INPUT_KNOB.y));
    control_change(20, 0.5);
    harness.run_ok();
    assert_eq!(view.borrow().midi_map.bindings.param_of(20), Some("in_gain"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "not json {");
    // The bound knob still moves for the rest of the window's life
    let before = host.sets.lock().unwrap().len();
    control_change(20, 0.75);
    harness.run_ok();
    assert!(host.sets.lock().unwrap().len() > before);
    standalone::DAW_FILE.with(|slot| *slot.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&dir);
}

// The Learn button a second time ends learn, and so does Escape; the display stops saying so
#[test]
#[cfg(target_os = "linux")]
fn test_learn_ends_with_the_button_or_escape() {
    use nih_plug_egui::egui::{Event, Key, Modifiers};
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = harness_shared(&params, &setter, None, None, |view| {
        view.midi_map.toggle_learn();
    });
    harness.run_ok();
    assert_eq!(view.borrow().note.map(|(note, _)| note), Some("LEARN: CLICK A KNOB"));
    harness.input_mut().events.push(Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    harness.run_ok();
    harness.run_ok();
    assert!(!view.borrow().midi_map.is_learning());
    assert!(view.borrow().note.is_none());
}

// A knob bound to a controller follows it with no learn on, in the standalone
#[test]
#[cfg(target_os = "linux")]
fn test_a_bound_knob_follows_its_controller_and_a_footswitch_toggles_its_pedal() {
    let params = GuitarAmpParams::default();
    let host = RecordHost::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, _view) = harness_shared(&params, &setter, None, None, |view| {
        let bindings = crate::midi_map::Bindings::decode("7:out_level;64:delay_on");
        view.midi_map = MidiMap::new(bindings, &params);
    });
    harness.run_ok();
    control_change(7, 0.75);
    control_change(64, 1.0);
    harness.run_ok();
    let sets = host.sets.lock().unwrap().clone();
    let of = |ptr| sets.iter().find(|(set, _)| *set == ptr).map(|(_, value)| *value);
    assert!((of(params.out_level.as_ptr()).unwrap() - 0.75).abs() < 1e-4, "{sets:?}");
    assert_eq!(of(params.delay_on.as_ptr()), Some(1.0));
    assert_eq!(sets.len(), 2);
}

// #479: the settings plate with its three buttons, the knob that waits for a controller ringed
// bright and the one that has one ringed dim, and what the display says
#[test]
#[cfg(target_os = "linux")]
fn test_a_knob_waiting_for_a_controller_looks_as_it_did() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| {
        view.midi_map =
            MidiMap::new(crate::midi_map::Bindings::decode("7:out_level;11:delay_mix"), &params);
        view.midi_map.learn = crate::midi_map::Learn::Armed("in_gain".into());
        assert_eq!(view.midi_map.bound().len(), 2);
        assert!(view
            .midi_map
            .bound()
            .contains(&suite_common::ui::learn::address(params.out_level.as_ptr())));
    })
    .render_check("learn_waiting");
}

// The More side of a pedal (#480). No shipped pedal has a More list yet, so these tests give a
// kind one (`list_drive_and_comp`) and draw the whole of the pattern with it: the icon, the plate
// with its knobs, the miniature

/// Puts the lists of a Drive (three controls) and a Comp (two) in the windows of this test, and
/// takes them out again when it is dropped
#[cfg(target_os = "linux")]
struct ListedKinds;

#[cfg(target_os = "linux")]
impl Drop for ListedKinds {
    fn drop(&mut self) {
        MORE.with(|lists| lists.set(more::SHIPPED));
    }
}

#[cfg(target_os = "linux")]
fn list_drive_and_comp() -> ListedKinds {
    fn count(kind: EffectKind) -> usize {
        match kind {
            EffectKind::Drive => 3,
            EffectKind::Comp => 2,
            _ => 0,
        }
    }
    fn caption(kind: EffectKind, index: usize) -> &'static str {
        match (kind, index) {
            (EffectKind::Drive, 0) => "Voicing",
            (EffectKind::Drive, 1) => "Cut",
            (EffectKind::Drive, 2) => "Edge",
            (EffectKind::Comp, 0) => "Attack",
            (EffectKind::Comp, 1) => "Ratio",
            _ => "More",
        }
    }
    fn steps(_: EffectKind, _: usize) -> &'static [&'static str] {
        &[]
    }
    MORE.with(|lists| lists.set(more::MoreLists { count, caption, steps }));
    ListedKinds
}

/// The window of a zoom: the size at which the line is drawn at that zoom
#[cfg(target_os = "linux")]
fn window_at_zoom(zoom: f32) -> (u32, u32) {
    ((STRIP_MIN_WIDTH * zoom) as u32 + 1, (WINDOW_HEIGHT as f32 * zoom) as u32 + 1)
}

/// A Drive and a Comp, and then a second of each: of each kind one stands on a slot of its
/// own and the other on its pedal's own parameters (the Drive's More is its voicing, the Comp's
/// its Blend). Returns the chain and the slots of the two that stand on a slot of their own
#[cfg(target_os = "linux")]
fn two_of_each() -> (Chain, u8, u8) {
    use EffectKind::*;
    let chain = chain_of(&[Drive, Drive, Comp, Comp], &[]);
    let slot_of = |kind| {
        chain
            .blocks()
            .iter()
            .find(|&&block| block.kind == kind && !Chain::is_home(block))
            .unwrap()
            .slot
    };
    let slots = (slot_of(Drive), slot_of(Comp));
    (chain, slots.0, slots.1)
}

/// Where the pedal on `slot` has its top centre, in the window's points at the zoom it is
/// drawn at, from where its icon is drawn (None when it has no icon)
#[cfg(target_os = "linux")]
fn pedal_top(harness: &Harness, slot: u8) -> Option<Pos2> {
    let icon = harness.ctx.read_response(Id::new(("more-icon", slot)))?;
    Some(screen(harness, icon.rect.center() - more::MORE_ICON))
}

/// A point of the rig's layer in the window's points
#[cfg(target_os = "linux")]
fn screen(harness: &Harness, at: Pos2) -> Pos2 {
    harness.ctx.layer_transform_to_global(ui::rig_layer()).map_or(at, |to_window| to_window * at)
}

#[test]
#[cfg(target_os = "linux")]
fn test_a_pedal_with_no_more_list_has_no_icon() {
    let params = GuitarAmpParams::default();
    params.chain.put(sixteen_blocks());
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (harness, _) = line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 0.0);
    let chain = params.chain.get();
    assert_eq!(chain.blocks().len(), crate::slots::MAX_SLOTS);
    for block in chain.blocks() {
        let has = block.kind.more_count() > 0;
        assert_eq!(pedal_top(&harness, block.slot).is_some(), has, "{:?}", block.kind);
        assert!(harness.ctx.read_response(Id::new(("more-plate", block.slot))).is_none());
    }
}

// With a list the icon is on the pedal, on a slot's and on the one that stands on its own
// parameters, which both kinds have (the Drive's voicing, the Comp's Blend)
#[test]
#[cfg(target_os = "linux")]
fn test_a_pedal_with_a_more_list_has_the_icon() {
    let _lists = list_drive_and_comp();
    let params = GuitarAmpParams::default();
    let (chain, ..) = two_of_each();
    let blocks = chain.blocks().to_vec();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (harness, _) = line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 0.0);
    for block in blocks {
        assert!(pedal_top(&harness, block.slot).is_some(), "{block:?}");
    }
}

// How far under its middle the tape of a knob of `radius` ends, as the knob's own paint lays it out
fn tape_reach(radius: f32) -> f32 {
    use nih_plug_egui::egui::{CentralPanel, Context, RawInput};
    let ctx = Context::default();
    suite_common::ui::install(&ctx);
    // The fonts take effect from the next frame on
    let _ = ctx.run(RawInput::default(), |_| {});
    let mut reach = 0.0;
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            reach = suite_common::ui::knob_caption_reach(ui.painter(), radius, "Voicing", "10.0");
        });
    });
    reach
}

// The Width caption (#612), as `print_label` lays it out, fits the room the strip gives it
#[test]
fn test_the_width_caption_fits_its_room_on_the_strip() {
    use nih_plug_egui::egui::{CentralPanel, Context, RawInput};
    let ctx = Context::default();
    suite_common::ui::install(&ctx);
    let _ = ctx.run(RawInput::default(), |_| {});
    let mut drawn = Rect::NOTHING;
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            drawn = ui::print_label(
                ui.painter(),
                WIDTH_CAPTION.to_pos2(),
                "Width",
                METER_CAPTION_SIZE,
                Color32::WHITE,
            );
        });
    });
    assert!(drawn.width() <= WIDTH_CAPTION_WIDTH, "{drawn:?}");
    assert!(drawn.height() <= 16.0, "{drawn:?}");
    // And it keeps a gap to the knob's ticks
    assert!(drawn.right() + 4.0 < WIDTH_KNOB.x - KNOB_REACH, "{drawn:?}");
}

// The icon's hit area is inside its pedal and wide enough at the zooms the window may have
#[test]
fn test_the_more_icons_hit_area_stays_inside_the_pedal_at_minimum_zoom() {
    let pedal = Rect::from_min_size(Pos2::ZERO, vec2(PEDAL_WIDTH, PEDAL_HEIGHT));
    let top = pedal.center_top();
    let hit = more::icon_hit(top);
    assert!(pedal.contains_rect(hit), "{hit:?} is not inside {pedal:?}");
    for zoom in [0.5, MIN_ZOOM, 1.0] {
        let pixels = hit.width() * zoom;
        assert!(pixels >= 21.0 && hit.height() * zoom >= 21.0, "{pixels} pixels at {zoom}");
    }
    // Clear of the footswitch beside it, and under the plate
    assert!(hit.right() <= top.x - SWITCH, "the hit area reaches the footswitch");
    assert!(hit.top() >= more::plate_rect(top).bottom(), "the hit area is under the plate");
    // The plate is inside the face and over no part of the switch's row
    assert!(pedal.contains_rect(more::plate_rect(top)));
    assert!(more::plate_rect(top).bottom() <= top.y + PEDAL_SWITCH.y - SWITCH);
    // Under the tapes of a trio's upper knobs
    let trio_tape = top.y + TRIO_KNOBS[0].y + tape_reach(TRIO_RADIUS);
    assert!(more::plate_rect(top).top() >= trio_tape, "the plate covers a trio's tape");
}

// Every knob of a plate has the room of its scale and its tape on the plate, whatever it holds
#[test]
fn test_the_knobs_of_the_plate_stand_on_it() {
    let plate = more::plate_rect(Pos2::ZERO);
    let pedal =
        Rect::from_min_size(Pos2::new(-PEDAL_WIDTH / 2.0, 0.0), vec2(PEDAL_WIDTH, PEDAL_HEIGHT));
    let reach = more::MORE_KNOB_RADIUS + TICKS;
    let tape = tape_reach(more::MORE_KNOB_RADIUS);
    for count in 1..=more::MORE_PLATE_KNOBS {
        let places = more::knob_places(count);
        assert_eq!(places.len(), count);
        for (index, place) in places.iter().enumerate() {
            let scale = Rect::from_center_size(Pos2::ZERO + *place, Vec2::splat(2.0 * reach));
            assert!(plate.contains_rect(scale), "{count} knobs: the scale of knob {index}");
            assert!(place.y + tape <= plate.bottom(), "the tape runs off the plate");
            assert!(pedal.contains_rect(scale), "the scale of knob {index} leaves the face");
            if index > 0 {
                assert!(place.x - places[index - 1].x >= 2.0 * reach - 8.0, "{count}: too close");
            }
        }
    }
}

// Every pedal opens on its face, and a pedal's view does not outlive its place in the chain
#[test]
fn test_the_views_open_on_the_face_and_end_with_the_block() {
    use EffectKind::*;
    let none = more::Views::default();
    assert!((0..crate::slots::MAX_SLOTS as u8).all(|slot| none.of(slot) == more::PedalView::Face));
    let chain = chain_of(&[Drive, Drive], &[Comp]);
    let slots: Vec<u8> = chain.blocks().iter().map(|block| block.slot).collect();
    let turned = none.turned(slots[1]);
    assert_eq!(turned.of(slots[1]), more::PedalView::More);
    assert_eq!(turned.of(slots[0]), more::PedalView::Face);
    assert_eq!(turned.turned(slots[1]), none, "a second click turns it back");
    assert_eq!(turned.kept_for(&chain), turned);
    let mut shorter = chain;
    shorter.remove(slots[1]);
    assert_eq!(
        turned.kept_for(&shorter),
        none,
        "a pedal taken out opens on its face when it returns"
    );
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_more_icon_raises_the_plate_and_takes_it_down_again() {
    let _lists = list_drive_and_comp();
    let params = GuitarAmpParams::default();
    let (chain, drive, comp) = two_of_each();
    params.chain.put(chain);
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    assert_eq!(view.borrow().views, more::Views::default(), "the window opens on every face");
    let icon = |harness: &Harness, slot| {
        let rect = harness.ctx.read_response(Id::new(("more-icon", slot))).unwrap().rect;
        screen(harness, rect.center())
    };
    let plate = |harness: &Harness, slot| {
        harness.ctx.read_response(Id::new(("more-plate", slot))).is_some()
    };
    assert!(!plate(&harness, drive));

    let at = icon(&harness, drive);
    click(&mut harness, at);
    assert_eq!(view.borrow().views.of(drive), more::PedalView::More);
    assert_eq!(view.borrow().views.of(comp), more::PedalView::Face, "only that pedal turns");
    assert!(plate(&harness, drive), "the plate is drawn in the frame the click asked for");
    assert!(!plate(&harness, comp));

    // The plate's knobs answer; the face's knob under it does not
    let top = pedal_top(&harness, drive).unwrap();
    let level = params.slot(drive as usize).k3.as_ptr();
    let voicing = params.more_of_slot(drive as usize).m1.as_ptr();
    let touched = |ptr: ParamPtr| host.set.lock().unwrap().iter().any(|&(set, _)| set == ptr);
    let [first, ..] = more::knob_places(3)[..] else { unreachable!() };
    drag(&mut harness, top + first, top + first + vec2(0.0, -30.0));
    assert!(touched(voicing), "the More knob did not turn");
    drag(&mut harness, top + TRIO_KNOBS[2], top + TRIO_KNOBS[2] + vec2(0.0, -30.0));
    assert!(!touched(level), "the Level knob answered under the plate");

    let at = icon(&harness, drive);
    click(&mut harness, at);
    assert_eq!(view.borrow().views.of(drive), more::PedalView::Face);
    assert!(!plate(&harness, drive));
    drag(&mut harness, top + TRIO_KNOBS[2], top + TRIO_KNOBS[2] + vec2(0.0, -30.0));
    assert!(touched(level), "the Level knob is back with the plate down");
}

// A pedal taken out while it shows its More side opens on its face when it returns
#[test]
#[cfg(target_os = "linux")]
fn test_a_window_forgets_the_view_of_a_pedal_that_left_the_line() {
    let _lists = list_drive_and_comp();
    let params = GuitarAmpParams::default();
    let (chain, drive, _) = two_of_each();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(drive);
    harness.run_ok();
    assert_eq!(view.borrow().views.of(drive), more::PedalView::More);
    let mut shorter = chain;
    shorter.remove(drive);
    params.chain.put(shorter);
    harness.run_ok();
    assert_eq!(view.borrow().views, more::Views::default());
}

// The pedals on their faces, two of them with the icon: the icon is the only addition
#[test]
#[cfg(target_os = "linux")]
fn test_a_pedal_with_a_more_list_looks_as_it_did_on_its_face() {
    let _lists = list_drive_and_comp();
    let params = GuitarAmpParams::default();
    params.chain.put(two_of_each().0);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    line_harness(width, height, &params, &setter, 0.0).0.render_check("more_face");
}

// The same with the Drive's More side showing: the plate over the lower face, the knobs above
// it and the footswitch in sight, the Comp beside it on its face
#[test]
#[cfg(target_os = "linux")]
fn test_a_pedal_with_a_more_list_looks_as_it_did_on_its_more_view() {
    let _lists = list_drive_and_comp();
    let params = GuitarAmpParams::default();
    let (chain, drive, comp) = two_of_each();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(drive).turned(comp);
    harness.run_ok();
    harness.render_check("more_view");
}

// The line at the least zoom the window has, with a More side showing: the plate still reads
#[test]
#[cfg(target_os = "linux")]
fn test_the_line_at_minimum_zoom_looks_as_it_did_with_a_more_view_open() {
    let _lists = list_drive_and_comp();
    let params = GuitarAmpParams::default();
    let (chain, drive, _) = two_of_each();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(MIN_WIDTH, MIN_HEIGHT, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(drive);
    harness.run_ok();
    harness.render_check("more_view_min_zoom");
}

// The effects bank's card shows the face, with the icon where the kind has a list, unlit
#[test]
#[cfg(target_os = "linux")]
fn test_a_miniature_with_a_more_list_looks_as_it_did() {
    let size = vec2(PEDAL_WIDTH, PEDAL_HEIGHT);
    let mut harness = pedal_harness(340, 200, move |ctx| {
        nih_plug_egui::egui::CentralPanel::default().show(ctx, |ui| {
            for (index, (kind, more)) in
                [(EffectKind::Drive, 3), (EffectKind::Comp, 2), (EffectKind::Delay, 0)]
                    .into_iter()
                    .enumerate()
            {
                let at = Pos2::new(20.0 + 100.0 * index as f32, 20.0);
                ui::miniature(
                    ui,
                    Rect::from_min_size(at, size * 0.5),
                    size,
                    ("mini", index),
                    |ui, face| {
                        paint_miniature_listed(ui, face, kind, index == 0, more);
                    },
                );
            }
        });
    });
    harness.run_ok();
    harness.render_check("more_miniature");
}

// The Drive's voicing end to end, with the lists the plugin ships: the icon on the pedal on its own
// parameters and on one on a slot of its own, a plate of three positions that set the pedal's
// `drive_voicing` or the slot's More 1 to the same normalized values, and the chosen one lit
#[test]
#[cfg(target_os = "linux")]
fn test_the_drives_more_plate_sets_its_voicing_on_the_pedal_and_on_a_slot() {
    use crate::drive::DriveVoicing;
    let params = GuitarAmpParams::default();
    let (chain, drive, _) = two_of_each();
    let own = chain
        .blocks()
        .iter()
        .find(|&&block| block.kind == EffectKind::Drive && Chain::is_home(block))
        .unwrap()
        .slot;
    params.chain.put(chain);
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(drive).turned(own);
    harness.run_ok();
    let voicing = params.drive_voicing.as_ptr();
    let more_1 = params.more_of_slot(drive as usize).m1.as_ptr();
    for (slot, ptr) in [(own, voicing), (drive, more_1)] {
        let top = pedal_top(&harness, slot).unwrap();
        for (index, wanted) in [(1, 0.5), (2, 1.0), (0, 0.0)] {
            host.set.lock().unwrap().clear();
            click(&mut harness, top + more::step_button(index, 3));
            let set = host.set.lock().unwrap().clone();
            assert_eq!(set, vec![(ptr, wanted)], "slot {slot}, position {index}");
        }
    }
    // The same normalized value is the same voicing on both
    assert_eq!(params.drive_voicing.preview_plain(0.5), DriveVoicing::Hard);
}

// The buttons of a row stand on the plate, clear of each other, the labels under them on it too
#[test]
fn test_the_positions_of_a_row_stand_on_the_plate() {
    let plate = more::plate_rect(Pos2::ZERO);
    for count in 2..=more::MORE_STEPS_MAX {
        let places: Vec<Vec2> = (0..count).map(|index| more::step_button(index, count)).collect();
        for place in &places {
            assert!(plate.contains(Pos2::ZERO + *place + vec2(-20.0, 0.0)));
            assert!(plate.contains(Pos2::ZERO + *place + vec2(20.0, 30.0)), "the label");
        }
        for pair in places.windows(2) {
            assert!(pair[1].x - pair[0].x >= 48.0, "{count}: buttons too close");
        }
        for (index, step) in (0..count).enumerate() {
            let value = more::step_value(step, count);
            assert_eq!(more::step_of(value, count), index);
        }
    }
}

// The Drive's More view as shipped: Voicing over Soft, Hard and Asym, the chosen one (Soft, from before) lit
#[test]
#[cfg(target_os = "linux")]
fn test_the_drives_more_view_shows_its_three_positions() {
    let params = GuitarAmpParams::default();
    let (chain, drive, _) = two_of_each();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(drive);
    harness.run_ok();
    harness.render_check("more_drive_voicing");
}

// The EQ's More side (#482): Low cut and High cut, on the pedal that stands on its own
// parameters and on a duplicate on a slot, with the lists the plugin ships
#[cfg(target_os = "linux")]
fn two_eqs() -> (Chain, u8, u8) {
    let chain = chain_of(&[EffectKind::Eq, EffectKind::Eq], &[]);
    let slot_of = |home: bool| {
        chain
            .blocks()
            .iter()
            .find(|&&block| block.kind == EffectKind::Eq && Chain::is_home(block) == home)
            .unwrap()
            .slot
    };
    let slots = (slot_of(true), slot_of(false));
    (chain, slots.0, slots.1)
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_eqs_more_plate_turns_the_pedals_own_cuts_and_a_duplicates_more_values() {
    let params = GuitarAmpParams::default();
    let (chain, home, duplicate) = two_eqs();
    params.chain.put(chain);
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    assert!(pedal_top(&harness, home).is_some() && pedal_top(&harness, duplicate).is_some());
    let touched = |ptr: ParamPtr| host.set.lock().unwrap().iter().any(|&(set, _)| set == ptr);
    let places = more::knob_places(2);
    let own = [params.eq_low_cut.as_ptr(), params.eq_high_cut.as_ptr()];
    let slot_more = [
        params.more_of_slot(duplicate as usize).m1.as_ptr(),
        params.more_of_slot(duplicate as usize).m2.as_ptr(),
    ];
    for (slot, wanted) in [(home, own), (duplicate, slot_more)] {
        let at = pedal_top(&harness, slot).unwrap() + more::MORE_ICON;
        let at = screen(&harness, at);
        click(&mut harness, at);
        assert_eq!(view.borrow().views.of(slot), more::PedalView::More);
        let top = pedal_top(&harness, slot).unwrap();
        for (index, ptr) in wanted.into_iter().enumerate() {
            drag(&mut harness, top + places[index], top + places[index] + vec2(0.0, -30.0));
            assert!(touched(ptr), "slot {slot}: knob {index} did not turn its parameter");
        }
    }
    // Nothing but the cuts was turned
    assert!(!touched(params.eq_low.as_ptr()));
}

// The More view of the EQ with both cuts Off: the two knobs, each reading Off, on the pedal that
// stands on its own parameters and on a duplicate. (A parameter can only be set through a host,
// so a set cut is not drawn here: `test_the_eq_cuts_are_dials_that_start_off` holds what a set
// one reads)
#[test]
#[cfg(target_os = "linux")]
fn test_the_eqs_more_view_looks_as_it_did_with_the_cuts_off() {
    let params = GuitarAmpParams::default();
    let (chain, home, duplicate) = two_eqs();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(home).turned(duplicate);
    harness.run_ok();
    harness.render_check("more_eq_off");
}

// The Delay's More side (#602): Low cut, High cut and Ducker, on the pedal that stands on its own
// parameters and on a duplicate on a slot, with the lists the plugin ships
#[cfg(target_os = "linux")]
fn two_delays() -> (Chain, u8, u8) {
    let chain = chain_of(&[EffectKind::Delay, EffectKind::Delay], &[]);
    let slot_of = |home: bool| {
        chain
            .blocks()
            .iter()
            .find(|&&block| block.kind == EffectKind::Delay && Chain::is_home(block) == home)
            .unwrap()
            .slot
    };
    let slots = (slot_of(true), slot_of(false));
    (chain, slots.0, slots.1)
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_delays_more_plate_turns_the_pedals_own_dials_and_a_duplicates_more_values() {
    let params = GuitarAmpParams::default();
    let (chain, home, duplicate) = two_delays();
    params.chain.put(chain);
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    assert!(pedal_top(&harness, home).is_some() && pedal_top(&harness, duplicate).is_some());
    let touched = |ptr: ParamPtr| host.set.lock().unwrap().iter().any(|&(set, _)| set == ptr);
    let places = more::knob_places(3);
    let own =
        [params.delay_low_cut.as_ptr(), params.delay_high_cut.as_ptr(), params.delay_duck.as_ptr()];
    let more_of = params.more_of_slot(duplicate as usize);
    let slot_more = [more_of.m1.as_ptr(), more_of.m2.as_ptr(), more_of.m3.as_ptr()];
    for (slot, wanted) in [(home, own), (duplicate, slot_more)] {
        let at = pedal_top(&harness, slot).unwrap() + more::MORE_ICON;
        let at = screen(&harness, at);
        click(&mut harness, at);
        assert_eq!(view.borrow().views.of(slot), more::PedalView::More);
        let top = pedal_top(&harness, slot).unwrap();
        for (index, ptr) in wanted.into_iter().enumerate() {
            drag(&mut harness, top + places[index], top + places[index] + vec2(0.0, -30.0));
            assert!(touched(ptr), "slot {slot}: knob {index} did not turn its parameter");
        }
    }
    // Nothing but the three dials was turned
    assert!(!touched(params.delay_time.as_ptr()) && !touched(params.delay_mix.as_ptr()));
}

// The More view of the Delay with the three dials Off, on the pedal that stands on its own
// parameters and on a duplicate: the plate covers the Sync button and the Mix knob
#[test]
#[cfg(target_os = "linux")]
fn test_the_delays_more_view_looks_as_it_did_with_the_dials_off() {
    let params = GuitarAmpParams::default();
    let (chain, home, duplicate) = two_delays();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(home).turned(duplicate);
    harness.run_ok();
    harness.render_check("more_delay_off");
}

// The Reverb's More side (#603): Pre-delay, Low cut and High cut, on the pedal that stands on its
// own parameters and on a duplicate on a slot, with the lists the plugin ships
#[cfg(target_os = "linux")]
fn two_reverbs() -> (Chain, u8, u8) {
    let chain = chain_of(&[EffectKind::Reverb, EffectKind::Reverb], &[]);
    let slot_of = |home: bool| {
        chain
            .blocks()
            .iter()
            .find(|&&block| block.kind == EffectKind::Reverb && Chain::is_home(block) == home)
            .unwrap()
            .slot
    };
    let slots = (slot_of(true), slot_of(false));
    (chain, slots.0, slots.1)
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_reverbs_more_plate_turns_the_pedals_own_dials_and_a_duplicates_more_values() {
    let params = GuitarAmpParams::default();
    let (chain, home, duplicate) = two_reverbs();
    params.chain.put(chain);
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    assert!(pedal_top(&harness, home).is_some() && pedal_top(&harness, duplicate).is_some());
    let touched = |ptr: ParamPtr| host.set.lock().unwrap().iter().any(|&(set, _)| set == ptr);
    let places = more::knob_places(3);
    let own = [
        params.reverb_pre_delay.as_ptr(),
        params.reverb_low_cut.as_ptr(),
        params.reverb_high_cut.as_ptr(),
    ];
    let more_of = params.more_of_slot(duplicate as usize);
    let slot_more = [more_of.m1.as_ptr(), more_of.m2.as_ptr(), more_of.m3.as_ptr()];
    for (slot, wanted) in [(home, own), (duplicate, slot_more)] {
        let at = pedal_top(&harness, slot).unwrap() + more::MORE_ICON;
        let at = screen(&harness, at);
        click(&mut harness, at);
        assert_eq!(view.borrow().views.of(slot), more::PedalView::More);
        let top = pedal_top(&harness, slot).unwrap();
        for (index, ptr) in wanted.into_iter().enumerate() {
            drag(&mut harness, top + places[index], top + places[index] + vec2(0.0, -30.0));
            assert!(touched(ptr), "slot {slot}: knob {index} did not turn its parameter");
        }
    }
    // Nothing but the three dials was turned
    assert!(!touched(params.reverb_decay.as_ptr()) && !touched(params.reverb_mix.as_ptr()));
}

// The More view of the Reverb with the three dials Off, on the pedal that stands on its own
// parameters and on a duplicate: the plate covers the Decay and Mix knobs
#[test]
#[cfg(target_os = "linux")]
fn test_the_reverbs_more_view_looks_as_it_did_with_the_dials_off() {
    let params = GuitarAmpParams::default();
    let (chain, home, duplicate) = two_reverbs();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(home).turned(duplicate);
    harness.run_ok();
    harness.render_check("more_reverb_off");
}

// The Comp's More side (#730): Blend, on the pedal that stands on its own parameters and on a
// duplicate on a slot, with the lists the plugin ships
#[cfg(target_os = "linux")]
fn two_comps() -> (Chain, u8, u8) {
    let chain = chain_of(&[EffectKind::Comp, EffectKind::Comp], &[]);
    let slot_of = |home: bool| {
        chain
            .blocks()
            .iter()
            .find(|&&block| block.kind == EffectKind::Comp && Chain::is_home(block) == home)
            .unwrap()
            .slot
    };
    let slots = (slot_of(true), slot_of(false));
    (chain, slots.0, slots.1)
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_comps_more_plate_turns_the_pedals_own_blend_and_a_duplicates_more_value() {
    let params = GuitarAmpParams::default();
    let (chain, home, duplicate) = two_comps();
    params.chain.put(chain);
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    assert!(pedal_top(&harness, home).is_some() && pedal_top(&harness, duplicate).is_some());
    let touched = |ptr: ParamPtr| host.set.lock().unwrap().iter().any(|&(set, _)| set == ptr);
    let [knob] = more::knob_places(1)[..] else { unreachable!() };
    let slot_blend = params.more_of_slot(duplicate as usize).m1.as_ptr();
    for (slot, wanted) in [(home, params.comp_blend.as_ptr()), (duplicate, slot_blend)] {
        let at = pedal_top(&harness, slot).unwrap() + more::MORE_ICON;
        let at = screen(&harness, at);
        click(&mut harness, at);
        assert_eq!(view.borrow().views.of(slot), more::PedalView::More);
        let top = pedal_top(&harness, slot).unwrap();
        drag(&mut harness, top + knob, top + knob + vec2(0.0, -30.0));
        assert!(touched(wanted), "slot {slot}: the knob did not turn Blend");
    }
    assert!(!touched(params.comp_sustain.as_ptr()) && !touched(params.comp_level.as_ptr()));
}

// The More view of the Comp with Blend Off, on the pedal that stands on its own parameters and on
// a duplicate: the plate covers the Level knob, Sustain stays in sight
#[test]
#[cfg(target_os = "linux")]
fn test_the_comps_more_view_looks_as_it_did_with_blend_off() {
    let params = GuitarAmpParams::default();
    let (chain, home, duplicate) = two_comps();
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(home).turned(duplicate);
    harness.run_ok();
    harness.render_check("more_comp_off");
}

// Tight of the Distortion and of the Buzzsaw, which have no slot of their own: Off all the way down
// as the Comp's Blend is, and a dial over it
#[test]
#[cfg(target_os = "linux")]
fn test_tight_on_the_distortions_more_plate_is_told_as_off() {
    for kind in [EffectKind::Distortion, EffectKind::Buzzsaw] {
        let params = GuitarAmpParams::default();
        let chain = chain_of(&[kind], &[]);
        let slot = chain.front()[0].slot;
        params.chain.put(chain);
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
        let (off, zero) = (painted(&harness, "OFF"), painted(&harness, "0.0"));
        view.borrow_mut().views = more::Views::default().turned(slot);
        harness.run_ok();
        assert!(paints(&harness, "TIGHT"), "{kind:?}: no Tight");
        assert_eq!(painted(&harness, "OFF"), off + 1, "{kind:?}");
        assert_eq!(painted(&harness, "0.0"), zero, "{kind:?}");
    }
}

// The Slicer's tapes say the rhythm and the step by name, and Soft and Sides are told as Off all
// the way down
#[test]
#[cfg(target_os = "linux")]
fn test_the_slicers_dials_are_told_by_name() {
    for (pattern, speed, told) in [
        (0.5, 0.5, ["EVEN", "1/16"]),
        (0.0, 0.25, ["HALVES", "1/8 T"]),
        (1.0, 1.0, ["BUILD", "1/32"]),
    ] {
        let mut params = GuitarAmpParams::default();
        let chain = chain_of(&[EffectKind::Slicer], &[]);
        let slot = chain.front()[0].slot;
        assert_eq!(slot, 0);
        params.chain.put(chain);
        params.slot1.k1 = crate::dial_param("pattern", pattern);
        params.slot1.k2 = crate::dial_param("speed", speed);
        let host = NoHost;
        let setter = ParamSetter::new(&host);
        let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
        for name in told {
            assert!(paints(&harness, name), "{name}");
        }
        let (off, zero) = (painted(&harness, "OFF"), painted(&harness, "0.0"));
        view.borrow_mut().views = more::Views::default().turned(slot);
        harness.run_ok();
        assert!(paints(&harness, "SOFT") && paints(&harness, "SIDES"));
        assert_eq!(painted(&harness, "OFF"), off + 2);
        assert_eq!(painted(&harness, "0.0"), zero);
    }
}

// The Slicer's glass is drawn on its pedal, over an open More side too, and the note that plays is
// lit in it: of the sixteen notes of Even one, of Halves the one that is held for half the round
#[test]
#[cfg(target_os = "linux")]
fn test_the_slicers_glass_lights_the_note_that_plays() {
    use nih_plug_egui::egui::Shape;
    // How much of the rhythm is drawn in a colour, in columns of the glass
    let drawn = |harness: &Harness, color| {
        let of = |shape: &Shape| match shape {
            Shape::Mesh(mesh) => mesh.vertices.iter().filter(|it| it.color == color).count() / 4,
            _ => 0,
        };
        harness.output().shapes.iter().map(|clipped| of(&clipped.shape)).sum::<usize>()
    };
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    for (pattern, share) in [(0.5, 16), (0.0, 2)] {
        let mut params = GuitarAmpParams::default();
        let chain = chain_of(&[EffectKind::Slicer], &[]);
        let slot = chain.front()[0].slot;
        params.chain.put(chain);
        params.slot1.k1 = crate::dial_param("pattern", pattern);
        let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
        let all = drawn(&harness, slices::DARK);
        assert!(all > 0 && drawn(&harness, slices::LIT) == 0, "{all} columns");

        let reading = LampReading::new();
        let mut lit = [None; crate::slots::MAX_SLOTS];
        lit[slot as usize] = Some(0);
        reading.set_steps(&lit);
        // Long from now, so the window's own look does not put it out again
        view.borrow_mut().lamps.look(&reading, false, 1e9);
        for more in [false, true] {
            if more {
                view.borrow_mut().views = more::Views::default().turned(slot);
            }
            harness.run_ok();
            let (dark, lit) = (drawn(&harness, slices::DARK), drawn(&harness, slices::LIT));
            assert_eq!((dark + lit, lit), (all, all / share), "{pattern}, More open: {more}");
        }
    }
    // No other pedal has one
    let params = GuitarAmpParams::default();
    params.chain.put(chain_of(&[EffectKind::Tremolo], &[]));
    let (harness, _) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    assert_eq!(drawn(&harness, slices::DARK), 0);
}

// The gate that is always first has a More side too: the icon opens a plate of three knobs (Hum,
// Listen, Floor) that turn the gate's own parameters, and the plate comes down again with the icon.
// The window opens on the face, and a gate on a slot of its own keeps its own view
#[test]
#[cfg(target_os = "linux")]
fn test_the_gate_that_is_always_first_has_a_more_side_with_hum_listen_and_floor() {
    let params = GuitarAmpParams::default();
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    let gate = more::GATE_SLOT;
    let top = pedal_top(&harness, gate).expect("the gate has the icon");
    assert_eq!(view.borrow().views.of(gate), more::PedalView::Face);

    click(&mut harness, top + more::MORE_ICON);
    assert_eq!(view.borrow().views.of(gate), more::PedalView::More);
    harness.run_ok();

    let touched = |ptr: ParamPtr| host.set.lock().unwrap().iter().any(|&(set, _)| set == ptr);
    let places = more::knob_places(3);
    assert_eq!(places.len(), 3);
    for (place, param) in
        places.iter().zip([&params.gate_hum, &params.gate_listen, &params.gate_floor])
    {
        drag(&mut harness, top + *place, top + *place + vec2(0.0, -30.0));
        assert!(touched(param.as_ptr()), "{} did not turn", param.name());
    }

    click(&mut harness, top + more::MORE_ICON);
    assert_eq!(view.borrow().views.of(gate), more::PedalView::Face);
}

// The gate's More view with the three dials as they start: Off, Off and Full
#[test]
#[cfg(target_os = "linux")]
fn test_the_gates_more_view_looks_as_it_did_with_the_dials_off() {
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(more::GATE_SLOT);
    harness.run_ok();
    harness.render_check("more_gate_off");
}

// The Fuzz's voicing end to end (#483), with the lists the plugin ships: a plate of three positions
// that set the pedal's `fuzz_voicing` or the slot's More 1 to the same normalized values, and the
// More view with Smooth lit
#[test]
#[cfg(target_os = "linux")]
fn test_the_fuzzs_more_plate_sets_its_voicing_on_the_pedal_and_on_a_slot() {
    use crate::fuzz::FuzzVoicing;
    let params = GuitarAmpParams::default();
    let chain = chain_of(&[EffectKind::Fuzz, EffectKind::Fuzz], &[]);
    let slot_of = |home: bool| {
        chain
            .blocks()
            .iter()
            .find(|&&block| block.kind == EffectKind::Fuzz && Chain::is_home(block) == home)
            .unwrap()
            .slot
    };
    let (own, duplicate) = (slot_of(true), slot_of(false));
    params.chain.put(chain);
    let host = crate::user_presets::tests::Host::default();
    let setter = ParamSetter::new(&host);
    let (mut harness, view) = line_harness(WINDOW_WIDTH, WINDOW_HEIGHT, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(duplicate).turned(own);
    harness.run_ok();
    let voicing = params.fuzz_voicing.as_ptr();
    let more_1 = params.more_of_slot(duplicate as usize).m1.as_ptr();
    for (slot, ptr) in [(own, voicing), (duplicate, more_1)] {
        let top = pedal_top(&harness, slot).unwrap();
        for (index, wanted) in [(1, 0.5), (2, 1.0), (0, 0.0)] {
            host.set.lock().unwrap().clear();
            click(&mut harness, top + more::step_button(index, 3));
            let set = host.set.lock().unwrap().clone();
            assert_eq!(set, vec![(ptr, wanted)], "slot {slot}, position {index}");
        }
    }
    assert_eq!(params.fuzz_voicing.preview_plain(0.5), FuzzVoicing::Gated);
    assert_eq!(params.fuzz_voicing.preview_plain(1.0), FuzzVoicing::WideOpen);
}

// The Fuzz's More view as shipped: Voicing over Smooth, Gated and Wide open, Smooth lit
#[test]
#[cfg(target_os = "linux")]
fn test_the_fuzzs_more_view_shows_its_three_positions() {
    let params = GuitarAmpParams::default();
    let chain = chain_of(&[EffectKind::Fuzz], &[]);
    let fuzz = chain.blocks()[0].slot;
    params.chain.put(chain);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (width, height) = window_at_zoom(0.8);
    let (mut harness, view) = line_harness(width, height, &params, &setter, 0.0);
    view.borrow_mut().views = more::Views::default().turned(fuzz);
    harness.run_ok();
    harness.render_check("more_fuzz_voicing");
}

// #589: the recording preset of the looper. The host here writes down what it is told and sets
// nothing (as in the MIDI tests), so "the rig comes back" is checked as the edits the restore
// makes being the very edits of loading the sound that was captured, and the strip's bank and
// preset, which the plugin keeps itself, being as they were
use crate::looper_preset::{Markers, RecPreset};
use crate::user_presets::tests::Host as Told;
use crate::user_presets::UserPreset;

/// A rig with a sound of its own (a second amp's choice and a knob away from the defaults), a
/// factory preset showing, a cabinet file and a bank
fn jam_rig() -> GuitarAmpParams {
    let params = GuitarAmpParams {
        amp: EnumParam::new("Amp", Amp::Thunder),
        delay_mix: FloatParam::new("Delay Mix", 37.0, FloatRange::Linear { min: 0.0, max: 100.0 }),
        ..GuitarAmpParams::default()
    };
    params.preset.store(2, Ordering::Relaxed);
    "custom.wav".clone_into(&mut params.cabinet.lock().unwrap());
    "/Mine".clone_into(&mut params.preset_bank.lock().unwrap());
    params
}

/// The edits loading `sound` makes, for comparing with what a restore did
fn edits_of_loading(params: &GuitarAmpParams, sound: &UserPreset) -> Vec<(char, ParamPtr)> {
    let host = Told::default();
    sound.load(params, &ParamSetter::new(&host));
    let told = host.told.lock().unwrap().clone();
    told
}

/// Presses Record on a looper in `control` with a `PresetDisplay` on `params` and `host`
fn press_record(params: &GuitarAmpParams, host: &Told, control: &LooperControl) {
    with_display(params, host, |display, view| display.press_looper(control, 0, view));
}

fn follow(params: &GuitarAmpParams, host: &Told, control: &LooperControl) {
    with_display(params, host, |display, view| {
        display.follow_looper(control, view, &Context::default());
    });
}

fn jam_is_held(params: &GuitarAmpParams) -> bool {
    params.looper_jam.lock().unwrap().is_some()
}

// Pressing Record with a recording preset chosen puts it on the rig at once, as one edit, before
// the loop records (the press is only counted yet), and the rig the player had is held
#[test]
fn test_record_puts_the_recording_preset_on_the_rig() {
    let params = jam_rig();
    rec_with(&params, RecPreset::Factory(5));
    let (host, control) = (Told::default(), LooperControl::default());
    press_record(&params, &host, &control);
    assert_eq!(params.preset.load(Ordering::Relaxed), 5);
    assert!(crate::user_presets::tests::as_one_edit(&host.told.lock().unwrap()));
    assert!(jam_is_held(&params));
    assert_eq!(control.pending(0).0, 1, "the press still reached the looper");
}

fn rec_with(params: &GuitarAmpParams, choice: RecPreset) {
    choice.store(params);
}

// Same as rig is today's behaviour: nothing is set, nothing is held
#[test]
fn test_same_as_rig_leaves_the_rig_and_the_undo_history_alone() {
    let params = jam_rig();
    let (host, control) = (Told::default(), LooperControl::default());
    let before = (UserPreset::capture(&params), Markers::of(&params));
    press_record(&params, &host, &control);
    control.show(LoopState::Recording, 100, 0, 1000);
    follow(&params, &host, &control);
    control.show(LoopState::Playing, 100, 0, 1000);
    follow(&params, &host, &control);
    assert!(host.told.lock().unwrap().is_empty(), "no edit for the host's undo history");
    assert_eq!(before, (UserPreset::capture(&params), Markers::of(&params)));
    assert!(!jam_is_held(&params));
}

// The recording ends in each of the ways it can: the loop plays, or it is cleared or stopped
// before it was ever a loop. Each puts back the sound that was there, unsaved edit, chain and
// cabinet in it, and the strip's bank and preset
#[test]
fn test_the_rig_comes_back_when_the_recording_ends_or_is_cancelled() {
    for (name, after) in [("play", LoopState::Playing), ("cleared", LoopState::Empty)] {
        let params = jam_rig();
        let jam = UserPreset::capture(&params);
        let markers = Markers::of(&params);
        rec_with(&params, RecPreset::Factory(7));
        let (host, control) = (Told::default(), LooperControl::default());
        press_record(&params, &host, &control);
        control.show(LoopState::Recording, 100, 0, 1000);
        follow(&params, &host, &control);
        assert_eq!(params.preset.load(Ordering::Relaxed), 7, "{name}: still the recording tone");
        assert!(jam_is_held(&params), "{name}");
        host.told.lock().unwrap().clear();
        control.show(after, 100, 0, 1000);
        follow(&params, &host, &control);
        assert_eq!(*host.told.lock().unwrap(), edits_of_loading(&params, &jam), "{name}");
        assert!(crate::user_presets::tests::as_one_edit(&host.told.lock().unwrap()), "{name}");
        assert_eq!(Markers::of(&params), markers, "{name}");
        assert!(!jam_is_held(&params), "{name}");
    }
}

// The wait for a downbeat or a count-in is part of the recording: the recording tone is on the rig
// through it, and a second press that takes it back puts the sound back
#[test]
fn test_the_recording_tone_plays_through_the_wait_and_a_cancel_restores() {
    let params = jam_rig();
    let markers = Markers::of(&params);
    rec_with(&params, RecPreset::Factory(4));
    let (host, control) = (Told::default(), LooperControl::default());
    press_record(&params, &host, &control);
    control.show_waiting(true);
    follow(&params, &host, &control);
    assert_eq!(params.preset.load(Ordering::Relaxed), 4);
    assert!(jam_is_held(&params));
    // The second press takes the wait back: it does not switch again
    press_record(&params, &host, &control);
    control.show_waiting(false);
    follow(&params, &host, &control);
    assert_eq!(Markers::of(&params), markers);
    assert!(!jam_is_held(&params));
}

// A press that never shows in the looper (it has no buffer yet) does not leave the recording tone
#[test]
fn test_a_press_that_did_nothing_gives_the_rig_back_after_a_moment() {
    let params = jam_rig();
    let markers = Markers::of(&params);
    rec_with(&params, RecPreset::Factory(4));
    let (host, control) = (Told::default(), LooperControl::default());
    press_record(&params, &host, &control);
    follow(&params, &host, &control);
    assert!(jam_is_held(&params), "not at once: the press may not have reached the audio yet");
    let long_ago = std::time::Instant::now() - crate::looper_preset::GRACE * 2;
    params.looper_jam.lock().unwrap().as_mut().unwrap().since = long_ago;
    follow(&params, &host, &control);
    assert_eq!(Markers::of(&params), markers);
    assert!(!jam_is_held(&params));
}

// Overdub (a loop plays) and a press on another track keep the player's tone
#[test]
fn test_overdub_and_the_other_tracks_do_not_switch() {
    let params = jam_rig();
    rec_with(&params, RecPreset::Factory(4));
    let (host, control) = (Told::default(), LooperControl::default());
    control.show(LoopState::Playing, 100, 0, 1000);
    press_record(&params, &host, &control);
    control.show(LoopState::Empty, 0, 0, 1000);
    with_display(&params, &host, |display, view| display.press_looper(&control, 1, view));
    assert!(!jam_is_held(&params));
    assert!(host.told.lock().unwrap().is_empty());
}

// A preset picked by hand while recording is the player's choice: finishing does not undo it
#[test]
fn test_a_preset_picked_while_recording_is_not_undone() {
    let params = jam_rig();
    rec_with(&params, RecPreset::Factory(4));
    let (host, control) = (Told::default(), LooperControl::default());
    press_record(&params, &host, &control);
    control.show(LoopState::Recording, 100, 0, 1000);
    follow(&params, &host, &control);
    with_display(&params, &host, |display, _| display.load_factory(9));
    host.told.lock().unwrap().clear();
    control.show(LoopState::Playing, 100, 0, 1000);
    follow(&params, &host, &control);
    assert_eq!(params.preset.load(Ordering::Relaxed), 9);
    assert!(!jam_is_held(&params));
    assert!(host.told.lock().unwrap().is_empty(), "nothing was put back");
}

// The player's own presets, in the presets folder and in a bank of their own, are loaded and put
// back; a file that has gone is marked and leaves the rig alone
#[test]
#[cfg(target_os = "linux")]
fn test_a_recording_preset_of_the_players_own_and_one_that_is_gone() {
    with_presets_in("editor-looper-preset", |dir| {
        let params = jam_rig();
        user_presets::save(&params, dir, "Rhythm.preset").unwrap();
        std::fs::create_dir_all(dir.join("Songs")).unwrap();
        user_presets::save(&params, &dir.join("Songs"), "Verse.preset").unwrap();
        let jam = UserPreset::capture(&params);
        let markers = Markers::of(&params);
        let (host, control) = (Told::default(), LooperControl::default());
        for (bank, file) in [("/", "Rhythm.preset"), ("/Songs", "Verse.preset")] {
            let choice = RecPreset::User { bank: bank.into(), file: file.into() };
            assert!(!choice.is_missing());
            rec_with(&params, choice);
            control.show(LoopState::Empty, 0, 0, 1000);
            press_record(&params, &host, &control);
            assert_eq!(*params.user_preset.lock().unwrap(), file);
            assert_eq!(*params.preset_bank.lock().unwrap(), bank);
            control.show(LoopState::Recording, 100, 0, 1000);
            follow(&params, &host, &control);
            control.show(LoopState::Playing, 100, 0, 1000);
            follow(&params, &host, &control);
            assert_eq!(Markers::of(&params), markers, "{file}");
        }
        // The file is gone: the rig stays as it is, nothing is held, and the plate says so
        let gone = RecPreset::User { bank: "/".into(), file: "Missing.preset".into() };
        rec_with(&params, gone.clone());
        assert!(gone.is_missing());
        assert!(rec_text(&gone).contains(user_cab::MISSING_MARK));
        host.told.lock().unwrap().clear();
        control.show(LoopState::Empty, 0, 0, 1000);
        press_record(&params, &host, &control);
        assert!(host.told.lock().unwrap().is_empty());
        assert!(!jam_is_held(&params));
        assert_eq!(UserPreset::capture(&params), jam);
    });
}

/// The looper's plate with the Rec preset row, the choice `rec`, and the picker open or shut
#[cfg(target_os = "linux")]
fn rec_preset_picture(name: &str, rec: RecPreset, picker: bool) {
    loop_shows(LoopState::Empty, 0, 0, 40 * 48_000);
    let params = GuitarAmpParams::default();
    rec.store(&params);
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    harness_of(&params, &setter, None, |view| {
        view.plate = Some(if picker { Open::RecPreset(rec_menu(&params)) } else { Open::Looper });
    })
    .render_check(name);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_the_rec_preset_on_same_as_rig() {
    rec_preset_picture("looper_rec_preset_same", RecPreset::Same, false);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_a_rec_preset_chosen() {
    rec_preset_picture("looper_rec_preset_chosen", RecPreset::Factory(3), false);
}

#[test]
#[cfg(target_os = "linux")]
fn test_the_looper_looks_as_it_did_with_the_rec_preset_picker_open() {
    rec_preset_picture("looper_rec_preset_picker", RecPreset::Factory(3), true);
}

// Clicking the opener opens the picker and a second click shuts it
#[test]
#[cfg(target_os = "linux")]
fn test_the_opener_opens_and_shuts_the_rec_preset_picker() {
    loop_shows(LoopState::Empty, 0, 0, 40 * 48_000);
    let params = GuitarAmpParams::default();
    let host = NoHost;
    let setter = ParamSetter::new(&host);
    let (mut harness, view) =
        harness_shared(&params, &setter, None, None, |view| view.plate = Some(Open::Looper));
    harness.run_ok();
    let plate = Pos2::new(LOOPER_X - ui::icons::ICON_REACH, PLATE_TOP);
    let opener = plate + vec2(LOOPER_REC_X, LOOPER_REC_Y);
    click(&mut harness, opener);
    assert!(matches!(view.borrow().plate, Some(Open::RecPreset(_))), "the opener opens the list");
    click(&mut harness, opener);
    assert!(matches!(view.borrow().plate, Some(Open::Looper)), "and shuts it, the plate stays");
}

// A pick in the list: Same as rig, a factory preset, a player's preset, and a bank only lists
#[test]
fn test_a_pick_in_the_rec_preset_list_is_kept_with_the_project() {
    let params = GuitarAmpParams::default();
    let banks = vec![user_presets::FACTORY.to_owned(), user_presets::MINE.to_owned()];
    let mut menu = Menu { listed: String::new(), files: Vec::new(), naming: None };
    assert!(!apply_pick(&params, &mut menu, &banks, Some((BANK_COLUMN, 2))));
    assert_eq!(menu.listed, "/", "a bank is listed, not chosen");
    assert!(RecPreset::of(&params) == RecPreset::Same);
    menu.listed = String::new();
    assert!(apply_pick(&params, &mut menu, &banks, Some((1, 2))));
    assert_eq!(RecPreset::of(&params), RecPreset::Factory(2));
    assert_eq!(
        params.looper_preset.lock().unwrap().as_str(),
        format!("factory:{}", PRESETS[2].name)
    );
    assert!(apply_pick(&params, &mut menu, &banks, Some((BANK_COLUMN, 0))));
    assert_eq!(RecPreset::of(&params), RecPreset::Same);
    assert!(params.looper_preset.lock().unwrap().is_empty());
    menu.listed = "/".into();
    menu.files = vec!["A.preset".into()];
    assert!(apply_pick(&params, &mut menu, &banks, Some((1, 0))));
    assert_eq!(
        RecPreset::of(&params),
        RecPreset::User { bank: "/".into(), file: "A.preset".into() }
    );
    // A row that is not there picks nothing
    assert!(!apply_pick(&params, &mut menu, &banks, Some((1, 5))));
}
