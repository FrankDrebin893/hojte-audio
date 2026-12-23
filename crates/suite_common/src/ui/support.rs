//! The support print: a small ♥ SUPPORT printed by the logo badge, like the small print on a real
//! pedal, that opens the Ko-fi page (`SUPPORT_URL`) in the browser. Small and in the print's own
//! ink at rest, brighter and underlined under the pointer. `frame` prints it on every pedal and on the slim strip, so each
//! editor has it without code of its own.

use nih_plug_egui::egui::{
    vec2, Align2, Color32, CursorIcon, Id, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui,
};

use super::theme::{display, layout};
use crate::SUPPORT_URL;

/// The id the support print answers to, so a test can find where it stands
pub const SUPPORT_ID: &str = "hojte-support";
/// The size of its letters: the size of the strip's small captions
const TEXT_SIZE: f32 = 12.0;
/// The height of the printed letters (`display(TEXT_SIZE)`), so a strip can place the print
/// without laying out text (`test_support_height_is_the_height_of_its_galley`)
pub const SUPPORT_HEIGHT: f32 = 14.4;
const TEXT: &str = "SUPPORT";
const SPACING: f32 = 0.16;
// The heart, left of the word: its width, and the gap to the word
const HEART: f32 = 8.0;
const HEART_GAP: f32 = 3.0;
// How far toward white the ink goes under the pointer. At rest it is the ink itself, opaque like
// all print, so it reads on the art under it too
const HOT: f32 = 0.6;
/// How far the pointer may be from the letters and still hit it
pub const HIT_MARGIN: f32 = 2.0;

/// Print ♥ SUPPORT anchored at `pos` (as `anchor` says) in `ink`, and open the Ko-fi page on a
/// click. Returns its response: `rect` is the room it takes, the hit area included
pub fn support(ui: &Ui, pos: Pos2, anchor: Align2, ink: Color32) -> Response {
    support_with(ui, pos, anchor, ink, crate::update::open_url)
}

/// `support`, with what opens the page given: a test gives one that opens nothing
pub fn support_with(
    ui: &Ui,
    pos: Pos2,
    anchor: Align2,
    ink: Color32,
    open: impl FnOnce(&str),
) -> Response {
    let painter = ui.painter();
    let galley = layout(painter, TEXT, display(TEXT_SIZE), ink, SPACING);
    let text_size = galley.size();
    let size = vec2(HEART + HEART_GAP + text_size.x, text_size.y);
    let printed = anchor.anchor_size(pos, size);
    let response = ui
        .interact(printed.expand(HIT_MARGIN), Id::new(SUPPORT_ID), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hot = response.hovered();
    let color = if hot { ink.lerp_to_gamma(Color32::WHITE, HOT) } else { ink };
    let text_at = Pos2::new(printed.left() + HEART + HEART_GAP, printed.top());
    heart(painter, Pos2::new(printed.left() + HEART / 2.0, printed.center().y - 0.5), color);
    painter.galley_with_override_text_color(text_at, galley, color);
    if hot {
        let y = printed.bottom() - 1.0;
        painter.line_segment(
            [Pos2::new(text_at.x, y), Pos2::new(printed.right() - 1.0, y)],
            Stroke::new(1.0_f32, color),
        );
    }
    if response.clicked() {
        open(SUPPORT_URL);
    }
    response
}

/// A small filled heart, `HEART` wide, centred on `center`: two lobes and a point
fn heart(painter: &Painter, center: Pos2, color: Color32) {
    let lobe = HEART * 0.27;
    let top = center.y - HEART * 0.18;
    let apart = HEART / 2.0 - lobe;
    painter.circle_filled(Pos2::new(center.x - apart, top), lobe, color);
    painter.circle_filled(Pos2::new(center.x + apart, top), lobe, color);
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(center.x - HEART / 2.0 + 0.2, top + lobe * 0.35),
            Pos2::new(center.x + HEART / 2.0 - 0.2, top + lobe * 0.35),
            Pos2::new(center.x, center.y + HEART * 0.5),
        ],
        color,
        Stroke::NONE,
    ));
}

/// Where the support print stood in the last frame of `ctx`, if it was drawn: what a test of an
/// editor holds apart from everything else on it
pub fn support_rect(ctx: &nih_plug_egui::egui::Context) -> Option<Rect> {
    ctx.read_response(Id::new(SUPPORT_ID)).map(|response| response.rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::install;
    use nih_plug_egui::egui::{CentralPanel, Context, Event, PointerButton, RawInput};
    use std::cell::RefCell;

    fn frame(ctx: &Context, events: Vec<Event>, opened: &RefCell<Vec<String>>) -> Rect {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
            events,
            ..RawInput::default()
        };
        let mut rect = Rect::NOTHING;
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                rect = support_with(
                    ui,
                    Pos2::new(300.0, 100.0),
                    Align2::RIGHT_BOTTOM,
                    crate::ui::theme::SILK,
                    |url| opened.borrow_mut().push(url.to_owned()),
                )
                .rect;
            });
        });
        rect
    }

    // A click on the support print asks to open the Ko-fi page, and only a click does
    #[test]
    fn test_a_click_on_support_opens_the_kofi_page() {
        let ctx = Context::default();
        install(&ctx);
        let opened = RefCell::new(Vec::new());
        let rect = frame(&ctx, vec![], &opened);
        let rect2 = frame(&ctx, vec![], &opened);
        assert_eq!(rect, rect2, "it stands still from frame to frame");
        assert!(rect.width() > 30.0 && rect.height() > 8.0, "{rect:?}");
        assert!(rect.right() <= 300.0 + HIT_MARGIN && rect.bottom() <= 100.0 + HIT_MARGIN);
        let at = rect.center();
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&ctx, vec![Event::PointerMoved(at)], &opened);
        assert!(opened.borrow().is_empty(), "a hover opened the page");
        frame(&ctx, vec![press(true)], &opened);
        frame(&ctx, vec![press(false)], &opened);
        assert_eq!(*opened.borrow(), vec![SUPPORT_URL.to_owned()]);
        assert_eq!(support_rect(&ctx), Some(rect));
    }

    // A strip places the print by `SUPPORT_HEIGHT`: it is the height the letters take
    #[test]
    fn test_support_height_is_the_height_of_its_galley() {
        let ctx = Context::default();
        install(&ctx);
        let opened = RefCell::new(Vec::new());
        let rect = frame(&ctx, vec![], &opened);
        let printed = rect.height() - 2.0 * HIT_MARGIN;
        assert!((printed - SUPPORT_HEIGHT).abs() < 0.5, "{printed} against {SUPPORT_HEIGHT}");
    }

    #[test]
    fn test_support_opens_the_page_the_site_links_to() {
        assert_eq!(SUPPORT_URL, "https://ko-fi.com/hojte");
        let page = include_str!("../../../../site/index.html");
        assert!(page.contains(SUPPORT_URL), "the site's Donate key links elsewhere");
    }
}
