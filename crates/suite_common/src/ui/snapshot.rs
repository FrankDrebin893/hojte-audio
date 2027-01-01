//! Draws an editor off screen into a picture, for its snapshot test.
//!
//! Each editor draws through one function, `draw`, which its plugin calls in the window and its
//! test calls here. [`pedal_harness`] runs that in a window of the editor's size with egui's
//! wgpu renderer, and `harness.snapshot("editor")` compares the picture with
//! `tests/snapshots/editor.png` of the plugin. When they differ the test fails and leaves
//! `editor.new.png` and `editor.diff.png` beside it; `UPDATE_SNAPSHOTS=1` takes the new one as
//! the reference, only after somebody has looked at it (`STYLE.md`, "After changing an editor").
//!
//! The references are drawn on Linux, with Mesa's software Vulkan driver (lavapipe, the
//! package `mesa-vulkan-drivers`): other systems draw the letters and edges a little
//! differently, so the harness and the snapshot tests are only built there (`NoHost` is built
//! everywhere). Only for tests: behind the `snapshot` feature, which the plugins name in their
//! dev-dependencies.

#[cfg(target_os = "linux")]
pub use self::harness::{pedal_harness, Harness, SnapshotOptions};
use nih_plug::context::PluginApi;
use nih_plug::prelude::*;
use nih_plug_egui::egui::Context;

/// A host that is never asked for anything: no input reaches the knobs, and its setter does
/// nothing, so a parameter set through it does not change. A test that needs a parameter moved
/// sets it on the params, or records what the editor sets (`RecordHost` in the amp's editor
/// tests).
pub struct NoHost;

impl GuiContext for NoHost {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn request_resize(&self) -> bool {
        false
    }
    unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
    unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {}
    unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
    fn get_state(&self) -> PluginState {
        unreachable!()
    }
    fn set_state(&self, _: PluginState) {}
}

/// A check that knows a newer version is out (99.0.0), without asking anyone, for the editors'
/// tests of the update line. Its settings are its own, so a test may close or turn it off
pub fn newer_version() -> crate::update::UpdateCheck {
    crate::update::UpdateCheck::resting(std::sync::Arc::new(std::sync::Mutex::new(
        crate::update::UpdateSettings { latest: "99.0.0".into(), ..Default::default() },
    )))
}

/// Hold the editor that `draw` paints in a window of `width` by `height` to its ♥ SUPPORT
/// (`ui::support`): drawn, on the window, and clear of everything else on it by a margin
pub fn assert_support_stands_clear(width: u32, height: u32, draw: impl Fn(&Context)) {
    use nih_plug_egui::egui::{Pos2, RawInput, Rect, Vec2};
    let ctx = Context::default();
    crate::ui::install(&ctx);
    let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(width as f32, height as f32));
    let mut shapes = Vec::new();
    // The fonts take effect from the second frame on
    for _ in 0..3 {
        let input = RawInput { screen_rect: Some(window), ..RawInput::default() };
        shapes = ctx.run(input, &draw).shapes;
    }
    support_stands_clear(&ctx, window, &shapes);
}

/// `assert_support_stands_clear` on the last frame a harness ran, for an editor whose window is
/// drawn only through one
#[cfg(target_os = "linux")]
pub fn assert_support_stands_clear_in(harness: &egui_kittest::Harness) {
    support_stands_clear(&harness.ctx, harness.ctx.screen_rect(), &harness.output().shapes);
}

/// Nobody can look at an editor in CI, so this goes by the boxes of what egui painted: a shape
/// inside the support print is its own, a shape that covers it all and is many times its size is
/// what it is printed on (the face, its art: a control drawn over it is not that large), so is a shadow (a fill less than half opaque with no outline, like the one under
/// the logo's plate), and any other shape that reaches into it touches it
fn support_stands_clear(
    ctx: &Context,
    window: nih_plug_egui::egui::Rect,
    shapes: &[nih_plug_egui::egui::epaint::ClippedShape],
) {
    use nih_plug_egui::egui::epaint::Shape;
    fn collect(shape: &Shape, out: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, out)),
            shape => out.push(shape.clone()),
        }
    }
    // How far everything else stays from the letters and their hit area
    const MARGIN: f32 = 2.0;
    // How many times as wide and as high as the print what it is printed on is, at least
    const GROUND: f32 = 4.0;
    let mut flat = Vec::new();
    shapes.iter().for_each(|clipped| collect(&clipped.shape, &mut flat));
    let support = crate::ui::support_rect(ctx).expect("the editor draws no support print");
    assert!(window.contains_rect(support), "the support print {support:?} is off the window");
    let zone = support.expand(MARGIN);
    for shape in &flat {
        let bounds = shape.visual_bounding_rect();
        let own = support.expand(0.5).contains_rect(bounds);
        let shadow = matches!(shape, Shape::Rect(rect)
            if rect.fill.a() < 128 && rect.stroke.is_empty());
        let ground = bounds.contains_rect(zone)
            && bounds.width() >= GROUND * zone.width()
            && bounds.height() >= GROUND * zone.height();
        let under = shadow || ground;
        assert!(
            !bounds.is_positive() || own || under || !bounds.intersects(zone),
            "the support print {support:?} touches {bounds:?} ({shape:?})"
        );
    }
}

#[cfg(target_os = "linux")]
mod harness {
    use nih_plug_egui::egui::Context;
    use std::cell::Cell;
    use std::panic::catch_unwind;
    use std::rc::Rc;

    pub use egui_kittest::SnapshotOptions;
    use std::ops::{Deref, DerefMut};
    use std::sync::{Mutex, MutexGuard};

    /// One editor is drawn at a time. The tests of a plugin run side by side, and with several
    /// of them drawing at once the software Vulkan driver crashed the whole test run on CI
    /// (SIGSEGV, no test named), more often the faster the tests around the drawing are
    static DRAWING: Mutex<()> = Mutex::new(());

    thread_local! {
        /// The harnesses alive in this thread and the turn they hold together, so that a test
        /// with two harnesses does not wait for itself
        static TURN: std::cell::RefCell<(usize, Option<MutexGuard<'static, ()>>)> =
            const { std::cell::RefCell::new((0, None)) };
    }

    /// egui_kittest's harness, holding this thread's turn to draw for as long as it lives
    pub struct Harness<'a>(Option<egui_kittest::Harness<'a>>);

    impl<'a> Deref for Harness<'a> {
        type Target = egui_kittest::Harness<'a>;
        fn deref(&self) -> &Self::Target {
            self.0.as_ref().expect("only taken when dropped")
        }
    }

    impl DerefMut for Harness<'_> {
        fn deref_mut(&mut self) -> &mut Self::Target {
            self.0.as_mut().expect("only taken when dropped")
        }
    }

    impl Drop for Harness<'_> {
        fn drop(&mut self) {
            // The renderer goes before the turn is given up
            self.0 = None;
            end_turn();
        }
    }

    fn take_turn() {
        TURN.with_borrow_mut(|(alive, turn)| {
            if *alive == 0 {
                // A test that failed while drawing leaves the lock poisoned; the next may still draw
                *turn = Some(DRAWING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
            }
            *alive += 1;
        });
    }

    fn end_turn() {
        TURN.with_borrow_mut(|(alive, turn)| {
            *alive -= 1;
            if *alive == 0 {
                *turn = None;
            }
        });
    }

    /// Gives the turn up when building a harness panics before there is one to drop
    struct TurnTaken;

    impl Drop for TurnTaken {
        fn drop(&mut self) {
            end_turn();
        }
    }

    /// How many frames the harness draws at most while it waits for egui to settle. An editor
    /// that asks for a repaint in every frame (the amp while it tunes) is drawn this many times
    const MAX_STEPS: u64 = 8;

    /// The time between two frames, in seconds: each frame is this much later than the one
    /// before, from 0, so what an editor reads from the clock is the same in every run
    const STEP_DT: f32 = 1.0 / 60.0;

    /// The widest texture egui may make. Its own default is 2048, which the amp's
    /// pictures are wider than (`artwork::RACK_STRIP` is 2760 pixels, `AMP_ROOM` 3600); a window on
    /// a graphics card offers more, and wgpu's default device limits are this
    const MAX_TEXTURE_SIDE: usize = 8192;

    /// A harness that draws `draw` in a window of `width` by `height` points, one pixel each,
    /// the way the plugin's window does, run until egui has settled. The fonts are installed
    /// first, in frames of their own, since egui only takes them from the next frame on
    ///
    /// # Panics
    ///
    /// When wgpu finds no adapter to draw with: on Linux, install `mesa-vulkan-drivers`
    pub fn pedal_harness<'a>(
        width: u32,
        height: u32,
        mut draw: impl FnMut(&Context) + 'a,
    ) -> Harness<'a> {
        take_turn();
        let turn = TurnTaken;
        let renderer =
            catch_unwind(egui_kittest::wgpu::WgpuTestRenderer::new).unwrap_or_else(|_| {
                panic!(
                    "wgpu found no adapter to draw the editor with. On Linux, install Mesa's \
                 software Vulkan driver: sudo apt-get install mesa-vulkan-drivers"
                )
            });
        // The harness draws as it is built, before its input can be set: nothing is drawn
        // until it has been
        let ready = Rc::new(Cell::new(false));
        let mut fonts_in = false;
        let mut harness = egui_kittest::Harness::builder()
            .with_size([width as f32, height as f32])
            .with_pixels_per_point(1.0)
            .with_step_dt(STEP_DT)
            .with_max_steps(MAX_STEPS)
            .renderer(renderer)
            .build({
                let ready = ready.clone();
                move |ctx| {
                    if !fonts_in {
                        crate::ui::install(ctx);
                        fonts_in = true;
                    } else if ready.get() {
                        draw(ctx);
                    }
                }
            });
        harness.input_mut().max_texture_side = Some(MAX_TEXTURE_SIDE);
        ready.set(true);
        harness.run_ok();
        // From here on the harness gives the turn up, when it is dropped
        std::mem::forget(turn);
        Harness(Some(harness))
    }
}
