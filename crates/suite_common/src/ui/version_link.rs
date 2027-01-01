//! The version link: which release or commit the build is, small print that opens its page.

use nih_plug_egui::egui::{vec2, Align2, CursorIcon, Id, Pos2, Rect, Sense, Stroke, Ui};

use super::theme::{layout, mono, SILK};
use crate::build_info::BuildInfo;
use crate::update::open_url;

const TEXT_SIZE: f32 = 10.0;
/// The least height of the part that takes a click (WCAG 2.2's 24 points, 2.5.8)
const HIT_HEIGHT: f32 = 24.0;
/// How much of the silk the print keeps until it is hovered
const DIM: f32 = 0.8;

/// Draws `build`'s line ending at `right_center`, underlined and clickable when the build has a
/// page to open. Returns where it was drawn
pub fn version_link(ui: &Ui, right_center: Pos2, build: &BuildInfo) -> Rect {
    let painter = ui.painter();
    let galley = layout(painter, &build.label(), mono(TEXT_SIZE), SILK, 0.04);
    let rect = Align2::RIGHT_CENTER.anchor_size(right_center, galley.size());
    let Some(url) = build.url() else {
        painter.galley_with_override_text_color(rect.min, galley, SILK.gamma_multiply(DIM));
        return rect;
    };
    let hit = Rect::from_center_size(rect.center(), vec2(rect.width(), HIT_HEIGHT));
    let response = ui.interact(hit, Id::new("version-link"), Sense::click()).on_hover_text(
        if build.release_tag.is_empty() {
            "Open this commit on GitHub"
        } else {
            "Open this release on GitHub"
        },
    );
    let color = if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        SILK
    } else {
        SILK.gamma_multiply(DIM)
    };
    painter.galley_with_override_text_color(rect.min, galley, color);
    let y = rect.bottom() - 1.0;
    painter.line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0_f32, color),
    );
    if response.clicked() {
        open_url(&url);
    }
    rect
}
