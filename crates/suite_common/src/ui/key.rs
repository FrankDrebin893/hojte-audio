//! A satin key: the button of a sheet. It is made of the sheet's own metal, a shade lighter, with
//! its label printed on it and a small mark before the label, and it goes down when it is
//! pressed. For an action (Close, Undo, Open folder), never for a setting: it has no lamp.

use nih_plug_egui::egui::{
    vec2, Align2, Color32, CursorIcon, Id, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui,
};

use super::sheet::BRASS;
use super::theme::{blend, display, layout, CHROME_SHINE, SILK};

/// A key's metal at its top edge and at its foot
const KEY: [Color32; 2] = [Color32::from_rgb(76, 65, 54), Color32::from_rgb(52, 44, 37)];
const RADIUS: f32 = 7.0;
/// The label's size as a share of the key's height, and the largest it gets
const LABEL_SHARE: f32 = 0.58;
const LABEL_MAX: f32 = 25.0;
/// The space between its letters, as a share of its size
const TRACKING: f32 = 0.1;

/// The small drawing before a key's label
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Puts something away
    Cross,
    /// Takes something back
    Back,
    /// Opens a folder on the player's disk
    Folder,
}

/// What the pointer does with a key
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyState {
    pub hovered: bool,
    pub pressed: bool,
}

impl KeyState {
    pub fn of(response: &Response) -> KeyState {
        KeyState { hovered: response.hovered(), pressed: response.is_pointer_button_down_on() }
    }
}

/// A key filling `rect` with `mark` and `label` on it. Returns the click response
pub fn key_button(ui: &Ui, rect: Rect, id_source: &str, label: &str, mark: Mark) -> Response {
    let response = ui.interact(rect, Id::new(("key", id_source)), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    paint_key(ui.painter(), rect, label, mark, KeyState::of(&response));
    response
}

/// A key as `key_button` draws it, for a caller that has its own click
pub fn paint_key(painter: &Painter, rect: Rect, label: &str, mark: Mark, state: KeyState) {
    let KeyState { hovered, pressed } = state;
    painter.rect_filled(
        rect.translate(vec2(0.0, 2.5)).expand(1.0),
        RADIUS + 1.0,
        Color32::from_black_alpha(120),
    );
    let body = if pressed { rect.translate(vec2(0.0, 1.5)) } else { rect };
    let light = if hovered && !pressed { 0.14 } else { 0.0 };
    let [top, bottom] = KEY.map(|color| blend(color, SILK, light));
    let (top, bottom) = if pressed { (bottom, top) } else { (top, bottom) };
    super::raster::paint_satin(painter, body, RADIUS, top, bottom);
    // The upper edge catches the light
    painter.line_segment(
        [
            Pos2::new(body.left() + RADIUS, body.top() + 1.0),
            Pos2::new(body.right() - RADIUS, body.top() + 1.0),
        ],
        Stroke::new(1.0_f32, SILK.gamma_multiply(if pressed { 0.1 } else { 0.32 })),
    );
    let rim = if hovered { BRASS } else { Color32::from_black_alpha(150) };
    painter.rect_stroke(body, RADIUS, Stroke::new(1.0_f32, rim), StrokeKind::Outside);

    let print = if hovered { CHROME_SHINE } else { SILK };
    let size = (rect.height() * LABEL_SHARE).min(LABEL_MAX);
    let text = layout(painter, &label.to_uppercase(), display(size), print, TRACKING);
    // The last letter's tracking is not part of the word
    let word = text.size().x - size * TRACKING;
    let (reach, gap) = (size * 0.72, size * 0.5);
    let left = body.center().x - (reach + gap + word) / 2.0;
    paint_mark(painter, Pos2::new(left + reach / 2.0, body.center().y), reach, mark, print);
    // Bebas Neue's capitals stand a little above the middle of their line
    let at = Pos2::new(left + reach + gap, body.center().y + size * 0.05);
    painter.galley(Align2::LEFT_CENTER.anchor_size(at, text.size()).min, text, print);
}

/// `mark` centred on `center`, `side` points across
fn paint_mark(painter: &Painter, center: Pos2, side: f32, mark: Mark, color: Color32) {
    let stroke = Stroke::new((side * 0.15).max(1.4), color);
    let half = side / 2.0;
    let at = |x: f32, y: f32| center + vec2(x, y) * half;
    match mark {
        Mark::Cross => {
            let arm = 0.78;
            painter.line_segment([at(-arm, -arm), at(arm, arm)], stroke);
            painter.line_segment([at(-arm, arm), at(arm, -arm)], stroke);
        }
        Mark::Back => {
            painter.line_segment([at(-0.9, 0.0), at(0.95, 0.0)], stroke);
            painter
                .add(Shape::line(vec![at(-0.15, -0.75), at(-0.9, 0.0), at(-0.15, 0.75)], stroke));
        }
        Mark::Folder => {
            let outline = [
                at(-1.0, 0.8),
                at(-1.0, -0.75),
                at(-0.25, -0.75),
                at(0.05, -0.42),
                at(1.0, -0.42),
                at(1.0, 0.8),
            ];
            painter.add(Shape::closed_line(outline.to_vec(), stroke));
        }
    }
}
