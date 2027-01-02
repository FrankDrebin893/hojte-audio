//! What a drawer's sheet is fitted and printed with: its cards, the niche a card or the panel has
//! its picture standing in, its headings and its lamps. Only the drawing: where things stand and
//! what a click does is `drawer.rs`.

use nih_plug_egui::egui::{
    vec2, Align2, Color32, CornerRadius, FontId, Galley, Painter, Pos2, Rect, Response, Shadow,
    Stroke, StrokeKind, Ui, Vec2,
};
use std::sync::Arc;
use suite_common::ui::{self, artwork, theme};

use super::{Card, Pictured, What};
use crate::editor::{LANE_HEIGHT, STACK_TOP, TOP_BOARD_BEFORE, TOP_BOARD_BEHIND};
pub(super) use suite_common::ui::quiet_print as quiet;

const HEADING_SIZE: f32 = 22.0;
/// The space between a heading's letters, as a share of its size
const HEADING_TRACKING: f32 = 0.12;
const NAME_SIZE: f32 = 30.0;
const WORDS_SIZE: f32 = 20.0;
const RADIUS: f32 = 8.0;
/// How long a card takes to light up under the pointer, in seconds
const LIGHT_S: f32 = 0.1;
/// From the niche to the print beside it, from the print to the card's edge, and what a lamp takes of it
const BESIDE_NICHE: f32 = 13.0;
const RIGHT_EDGE: f32 = 12.0;
const LAMP_ROOM: f32 = 20.0;
/// The amber of a lamp that is lit: the jewel of what plays
const LAMP: Color32 = Color32::from_rgb(255, 190, 84);
/// The middle of the picture of the room, and how far along it a card's piece may be cut from,
/// so that no two cards have the same stain on the wall behind them
const ROOM_MIDDLE: f32 = 1800.0;
const ROOM_SPREAD: f32 = 420.0;

/// Print a line with its middle left at `at`, smaller where it would be wider than `room`
pub(super) fn print_within(
    painter: &Painter,
    at: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    room: f32,
) -> Rect {
    let galley = fitted(painter, text, font, color, room);
    let rect = Align2::LEFT_CENTER.anchor_size(at, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

fn fitted(painter: &Painter, text: &str, font: FontId, color: Color32, room: f32) -> Arc<Galley> {
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
    if galley.size().x <= room {
        return galley;
    }
    let size = (font.size * room / galley.size().x).floor();
    painter.layout_no_wrap(text.to_owned(), FontId::new(size, font.family), color)
}

/// A heading: tracked capitals in quiet silk. Returns what it covers
pub(super) fn print_heading(painter: &Painter, left_center: Pos2, text: &str) -> Rect {
    let (font, text) = (theme::display(HEADING_SIZE), text.to_uppercase());
    let anchor = Align2::LEFT_CENTER;
    theme::spaced_text(painter, left_center, anchor, &text, font, quiet(), HEADING_TRACKING)
}

/// A heading with a hairline from its end to `right`: a column's
pub(super) fn print_column_heading(painter: &Painter, left_center: Pos2, text: &str, right: f32) {
    let printed = print_heading(painter, left_center, text);
    let y = left_center.y - 1.0;
    painter.hline(printed.right() + 10.0..=right, y, Stroke::new(1.0_f32, hairline()));
}

/// The thin lines that part things on the sheet
pub(super) fn hairline() -> Color32 {
    theme::SILK.gamma_multiply(0.16)
}

/// A small amber jewel, lit: this is the one that plays
pub(super) fn paint_lamp(painter: &Painter, center: Pos2) {
    const LAMP_RADIUS: f32 = 5.0;
    let bulb = Rect::from_center_size(center, Vec2::splat(LAMP_RADIUS * 2.0));
    let glow = Shadow { offset: [0, 0], blur: 14, spread: 3, color: LAMP.gamma_multiply(0.55) };
    painter.add(glow.as_shape(bulb, LAMP_RADIUS));
    painter.circle_filled(center, LAMP_RADIUS + 1.5, Color32::from_black_alpha(150));
    painter.circle_filled(center, LAMP_RADIUS, LAMP);
    painter.circle_filled(center - vec2(1.4, 1.6), 1.7, Color32::from_rgb(255, 244, 216));
}

/// How much the pointer is on a card: 0 to 1, on its way from one to the other
pub(super) fn pointed(ui: &Ui, response: &Response) -> f32 {
    ui.ctx().animate_bool_with_time(response.id.with("lit"), response.hovered(), LIGHT_S)
}

/// How wide the niche of a card is
fn niche_width(what: What, card: Rect) -> f32 {
    match what {
        What::Amp => 96.0,
        // A narrower card has a narrower niche: the last columns', and those on the amps' panel
        What::Cabinet if card.width() < 230.0 => 58.0,
        What::Cabinet if card.width() < 255.0 => 72.0,
        What::Cabinet => 84.0,
    }
}

/// A card: the picture in its niche and beside it the name and its words. One that plays is tinted
/// and lined in brass, with a lamp. With two amps (`lane` is the one the drawer is for) it has a
/// disc with the number of each that plays it instead: full for the drawer's lane, a ring for the
/// other, whose card is lined thinner too. What is chosen and not there has a dashed line.
/// `pointed` is how much the pointer is on it. Returns where the picture stands, which is drawn in
/// a layer above this one
pub(super) fn paint_card(
    ui: &Ui,
    rect: Rect,
    card: &Card,
    what: What,
    picture: Pictured,
    pointed: f32,
    lane: Option<usize>,
) -> Rect {
    let painter = ui.painter();
    let other = lane.is_some() && !card.lit && !card.marks.is_empty();
    let fill = if card.lit {
        ui::BRASS.gamma_multiply(0.15 + 0.05 * pointed)
    } else if other {
        ui::BRASS.gamma_multiply(0.09 + 0.06 * pointed)
    } else {
        theme::SILK.gamma_multiply(0.06 + 0.07 * pointed)
    };
    painter.rect_filled(rect, RADIUS, fill);
    let niche = Rect::from_min_size(rect.min, vec2(niche_width(what, rect), rect.height()));
    let round = CornerRadius { nw: RADIUS as u8, sw: RADIUS as u8, ne: 0, se: 0 };
    let light = if card.lit || other { 1.0 } else { 0.66 + 0.22 * pointed };
    // Its name says which piece of the wall it has
    let along = card.name.bytes().fold(7_u32, |sum, byte| (sum * 31 + u32::from(byte)) % 101);
    // Nothing stands in the niche of what is not there
    let stands = Stands { picture, share: 0.82, seen: !card.missing };
    let face = paint_niche(painter, niche, round, stands, light, along as f32 / 100.0);
    if card.missing {
        ui::dashed_frame(painter, rect.shrink(0.5), theme::SILK.gamma_multiply(0.6));
    } else {
        let (width, line) = if card.lit {
            (2.0_f32, ui::BRASS)
        } else if other {
            (1.0, ui::BRASS.gamma_multiply(0.7))
        } else {
            (1.0, theme::SILK.gamma_multiply(0.12 + 0.36 * pointed))
        };
        painter.rect_stroke(rect, RADIUS, Stroke::new(width, line), StrokeKind::Inside);
    }

    // What says that it plays, at the right end
    let mut right = rect.right() - RIGHT_EDGE;
    if let Some(lane) = lane {
        for mark in card.marks.iter().rev() {
            let at = Pos2::new(right - 11.0, rect.center().y);
            let number = mark.trim_start_matches("On Amp ");
            let print = if number == (lane + 1).to_string() {
                painter.circle_filled(at, 11.0, ui::BRASS);
                theme::PANEL
            } else {
                painter.circle_stroke(at, 10.0, Stroke::new(2.0_f32, ui::BRASS));
                ui::BRASS
            };
            painter.text(at, Align2::CENTER_CENTER, number, theme::mono(18.0), print);
            right -= 27.0;
        }
        right -= if card.marks.is_empty() { 0.0 } else { 4.0 };
    } else if card.lit {
        paint_lamp(painter, Pos2::new(right - 6.0, rect.center().y));
        right -= LAMP_ROOM;
    }

    let left = niche.right() + BESIDE_NICHE;
    let room = right - left;
    let plays = card.lit || other;
    let words = theme::blend(quiet(), theme::SILK, if plays { 0.7 } else { 0.5 * pointed });
    let name = card.name.to_uppercase();
    let (name_at, words_at) = (rect.center().y - 11.0, rect.center().y + 15.0);
    let (name_font, words_font) = (theme::display(NAME_SIZE), theme::body(WORDS_SIZE));
    print_within(painter, Pos2::new(left, name_at), &name, name_font, theme::SILK, room);
    print_within(painter, Pos2::new(left, words_at), &card.words, words_font, words, room);
    face
}

/// What stands in a niche
#[derive(Clone, Copy)]
pub(super) struct Stands {
    pub picture: Pictured,
    /// How much of the niche's width, or of its height over the console, it fills
    pub share: f32,
    /// It is there, and throws a shadow
    pub seen: bool,
}

/// A piece of the rig's own room filling `niche`, with the console's top at its foot and the
/// shadows of what `stands` on it, as the rig above shows it. `light` dims the room (1 is as it is)
/// and `along` (0 to 1) picks the piece. Returns where the picture stands
pub(super) fn paint_niche(
    painter: &Painter,
    niche: Rect,
    round: CornerRadius,
    stands: Stands,
    light: f32,
    along: f32,
) -> Rect {
    let Stands { picture, share, seen } = stands;
    let [left, top, right, foot] = picture.bounds;
    let body = vec2((right - left) * picture.full.x, (foot - top) * picture.full.y);
    // The console's top shows to its front edge under what stands on it
    let board = |scale: f32| (TOP_BOARD_BEFORE + 4.0) * scale;
    let wide = niche.width() * (share + 0.06) / body.x;
    let high = niche.height() * share / (body.y + TOP_BOARD_BEFORE + 4.0);
    let scale = wide.min(high);
    let floor = niche.bottom() - board(scale);

    let size = niche.size() / scale;
    let middle = ROOM_MIDDLE + (along - 0.5) * 2.0 * ROOM_SPREAD;
    let room_floor = STACK_TOP + LANE_HEIGHT;
    let source = Rect::from_min_size(
        Pos2::new(middle - size.x / 2.0, room_floor - (floor - niche.top()) / scale),
        size,
    );
    let tint = Color32::from_gray((255.0 * light) as u8);
    artwork::paint_part(painter, niche, round, artwork::AMP_ROOM, source, tint);
    let vis = Rect::from_min_size(
        Pos2::new(niche.center().x - body.x * scale / 2.0, floor - body.y * scale),
        body * scale,
    );
    if seen {
        let inside = painter.with_clip_rect(niche.intersect(painter.clip_rect()));
        paint_shadows(&inside, vis, floor, scale);
    }
    ui::raster::paint_shade(painter, niche, round, 0.42);
    painter.rect_stroke(
        niche,
        round,
        Stroke::new(1.0_f32, Color32::from_black_alpha(120)),
        StrokeKind::Inside,
    );
    Rect::from_min_size(
        vis.min - vec2(left * picture.full.x, top * picture.full.y) * scale,
        picture.full * scale,
    )
}

/// The shadows of what is seen in `vis` with its feet at `floor`, on the wall and on the console:
/// those of the rig (`stands_on_the_console`), at `scale` of their size
fn paint_shadows(painter: &Painter, vis: Rect, floor: f32, scale: f32) {
    let clip = painter.clip_rect();
    let wall = painter.with_clip_rect(clip.with_max_y(floor - TOP_BOARD_BEHIND * scale + 1.0));
    let thrown = Shadow {
        offset: [(38.0 * scale) as i8, (42.0 * scale) as i8],
        blur: (64.0 * scale) as u8,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    let body = vis.with_min_y(vis.top() + vis.height() * 0.24);
    wall.add(thrown.as_shape(body, 14.0 * scale));
    let board = painter.with_clip_rect(clip.with_min_y(floor - TOP_BOARD_BEHIND * scale));
    let foot = Rect::from_x_y_ranges(
        vis.left() + 6.0 * scale..=vis.right() - 6.0 * scale,
        floor - 9.0 * scale..=floor,
    );
    artwork::paint_contact_shadow(
        &board,
        foot.translate(vec2(8.0, 3.0) * scale).expand(3.0 * scale),
        16.0 * scale,
        110,
    );
    artwork::paint_contact_shadow(&board, foot, 7.0 * scale, 150);
}

#[cfg(test)]
mod tests {
    use super::super::AMP_CARD;
    use super::*;
    use crate::guide;
    use nih_plug_egui::egui::{CentralPanel, Context, RawInput};

    // Words too long for the card are printed smaller, which is seen beside the other cards: an
    // amp's have room at their own size also while it plays and the card has its lamp
    #[test]
    fn test_the_words_on_an_amps_card_fit_beside_its_lamp() {
        let card = Rect::from_min_size(Pos2::ZERO, AMP_CARD);
        let print = BESIDE_NICHE + RIGHT_EDGE + LAMP_ROOM;
        let room = card.width() - niche_width(What::Amp, card) - print;
        let ctx = Context::default();
        ui::install(&ctx);
        // The fonts take effect from the next frame on
        let _ = ctx.run(RawInput::default(), |_| {});
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                for about in &guide::AMPS {
                    let (font, words) = (theme::body(WORDS_SIZE), about.words.to_owned());
                    let wide = ui.painter().layout_no_wrap(words, font, theme::SILK).size().x;
                    assert!(wide <= room, "{}: {wide:.0} of {room:.0}", about.words);
                }
            });
        });
    }
}
