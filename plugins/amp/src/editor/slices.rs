//! The little display on the Slicer: the rhythm as it is heard, drawn from the same `Shape` the
//! signal is multiplied by, so every note is as long, as loud and as soft there as the dials make
//! it. The note that plays is lit.

use crate::slicer::{floor_gain, Shape, SlicerSettings};
use nih_plug_egui::egui::{vec2, Color32, Mesh, Painter, Pos2, Rect, Shape as Drawn, Vec2};
use suite_common::ui;

/// The middle of the glass, from the pedal's top centre, and its size: between the two rows of
/// knobs, over the More plate, whose Soft dial it shows the work of
const GLASS_MIDDLE: Vec2 = vec2(0.0, 141.0);
const GLASS_SIZE: Vec2 = vec2(156.0, 15.0);

/// The knobs, in the order of the slot's: Pattern and Speed over the glass, Length and Depth
/// under it. Smaller than on the other pedals with four, which makes the room for it
pub(super) const KNOBS: [Vec2; 4] =
    [vec2(-45.0, 66.0), vec2(45.0, 66.0), vec2(-45.0, 179.0), vec2(45.0, 179.0)];
pub(super) const KNOB_RADIUS: f32 = 13.0;

/// Between the edge of the glass and the curve
const PAD: Vec2 = vec2(6.0, 2.5);

/// A note, and the one that plays
pub(super) const DARK: Color32 = Color32::from_rgb(150, 92, 84);
pub(super) const LIT: Color32 = Color32::from_rgb(255, 205, 150);

/// The tempo the curve is drawn for. Only the hard edges depend on it, and not to be seen
const DRAWN_AT_BPM: f64 = 120.0;

pub(super) fn glass(top: Pos2) -> Rect {
    Rect::from_center_size(top + GLASS_MIDDLE, GLASS_SIZE)
}

/// Draws the rhythm of a Slicer set as `settings` on the pedal whose top centre is `top`. `lit` is
/// the step the note that plays starts on
pub(super) fn paint(painter: &Painter, top: Pos2, settings: &SlicerSettings, lit: Option<u8>) {
    let glass = glass(top);
    ui::led::paint_window(painter, glass);
    let within = glass.shrink2(PAD);
    let shape = Shape::new(settings, DRAWN_AT_BPM);
    let floor = floor_gain(settings.depth);
    let lit = lit.map(|step| shape.note_from(step));
    // Sixteen steps or twelve, each of the same whole number of columns
    let columns = 288;
    let (wide, steps) = (within.width() / columns as f32, shape.steps() as f32);
    let mut mesh = Mesh::default();
    for column in 0..columns {
        let at = (column as f32 + 0.5) / columns as f32 * steps;
        let high = within.height() * shape.gain(at, floor);
        let playing = lit.as_ref().is_some_and(|note| note.contains(&(at as usize)));
        let left = within.left() + wide * column as f32;
        mesh.add_colored_rect(
            Rect::from_min_max(
                Pos2::new(left, within.bottom() - high),
                Pos2::new(left + wide, within.bottom()),
            ),
            if playing { LIT } else { DARK },
        );
    }
    painter.add(Drawn::mesh(mesh));
}
