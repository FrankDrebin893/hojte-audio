//! What the pedals' drawer (`bank.rs`) is drawn with: its cards, and the panel that reads about one
//! pedal. Fitted and printed as the drawers of amps and cabinets are (`card.rs`, `tone.rs`), but a
//! pedal stands on the floor: its niche is cut from the floor in front of the rig's console.

use nih_plug_egui::egui::{
    vec2, Color32, CornerRadius, Id, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2,
};
use suite_common::ui::{self, artwork, theme};

use super::card::{
    along, paint_dark_lamp, paint_edge, paint_ground, paint_lamp, print_column_heading,
    print_heading, print_within, print_words, quiet, Standing, NICHE_ROUND, ROOM_MIDDLE,
    ROOM_SPREAD,
};
use super::tone::{self, Curves};
use crate::editor::{self, kind_look, PEDAL_HEIGHT, PEDAL_TOP, PEDAL_WIDTH};
use crate::guide;
use crate::slots::EffectKind;

const PEDAL: Vec2 = vec2(PEDAL_WIDTH, PEDAL_HEIGHT);
/// The warm light that falls on the floor round a pedal that plays
const LIGHT: Color32 = Color32::from_rgb(255, 226, 184);

/// How wide the niche of a card is against its height
const NICHE_SHAPE: f32 = 0.83;
/// Under this width a card has little room beside its niche
const NARROW: f32 = 250.0;
/// The widest the niche of such a card is
const NARROW_NICHE: f32 = 68.0;
/// The niche of the panel's large pedal, as high as the panel
const LARGE_WIDTH: f32 = 300.0;
const TEXT_LEFT: f32 = LARGE_WIDTH + 32.0;
const NAME_SIZE: f32 = 62.0;
const SENTENCE_SIZE: f32 = 25.0;
/// Where the heading over the row of dials stands, from the panel's top as all of these
const DIALS_HEADING_Y: f32 = 184.0;
/// Where the dials' names stand
const DIAL_NAME_Y: f32 = 214.0;
/// Where what each does stands
const DIAL_WORDS_Y: f32 = 238.0;
/// Where the glass begins
const GLASS_TOP: f32 = 263.0;
/// The mark before the More side's name
const DOTS_RADIUS: f32 = 10.0;
/// The widest a dial's place in the row gets
const DIAL_WIDTH: f32 = 236.0;

/// A card of the drawer
pub(crate) struct PedalCard {
    pub kind: EffectKind,
    pub stands: Standing,
    /// Each pedal of the kind in the chain, in order: whether it is switched on
    pub lamps: Vec<bool>,
    /// It cannot be picked now
    pub dead: bool,
    /// It is being dragged
    pub carried: bool,
    /// How much the pointer is on it, 0 to 1
    pub pointed: f32,
}

/// Draws `card` in `rect`: the pedal in its niche, its name and its words, and at the right end a
/// lamp for each one in the chain
pub(crate) fn paint_card(ui: &Ui, rect: Rect, card: &PedalCard) {
    let painter = ui.painter();
    let &PedalCard { kind, stands, ref lamps, dead, carried, pointed } = card;
    let title = kind_look(kind).title;
    paint_ground(painter, rect, stands, pointed);
    let most = if rect.width() < NARROW { NARROW_NICHE } else { f32::MAX };
    let wide = (rect.height() * NICHE_SHAPE).min(most);
    let niche = Rect::from_min_size(rect.min, vec2(wide, rect.height()));
    let light = match stands {
        Standing::Plain => 0.5 * pointed,
        _ => 1.0,
    };
    let share = vec2(0.68, 0.86);
    let face = paint_niche(painter, niche, NICHE_ROUND, share, light, along(title));
    paint_edge(painter, rect, stands, pointed);

    let x = rect.right() - 20.0;
    for (index, &on) in lamps.iter().enumerate() {
        let y = rect.center().y + (index as f32 - (lamps.len() - 1) as f32 / 2.0) * 20.0;
        if on {
            paint_lamp(painter, Pos2::new(x, y));
        } else {
            paint_dark_lamp(painter, Pos2::new(x, y));
        }
    }
    let right = if lamps.is_empty() { rect.right() - 12.0 } else { x - 12.0 };
    let span = [niche.right() + 13.0, right];
    print_words(painter, rect, span, [title, guide::pedal(kind).words], stands, pointed);
    if dead {
        painter.rect_filled(rect, NICHE_ROUND, ui::SHEET[0].gamma_multiply(0.3));
    }

    let lit = lamps.contains(&true);
    let dim = if dead || carried { 0.6 } else { 0.0 };
    ui::miniature(ui, face, PEDAL, ui.id().with(kind.id()), |ui, face| {
        // Without its title, which is beside it and would not read
        editor::paint_miniature(ui, face, kind, lit, false);
        ui.painter().rect_filled(face, 14.0, theme::PANEL.gamma_multiply(dim));
    });
}

/// The mark of a pedal's More side, as on its button (`more::paint_icon`)
fn paint_dots(painter: &Painter, center: Pos2) {
    painter.circle_filled(center, DOTS_RADIUS, Color32::from_black_alpha(125));
    painter.circle_stroke(center, DOTS_RADIUS, Stroke::new(1.2_f32, quiet()));
    for step in [-1.0, 0.0, 1.0] {
        painter.circle_filled(center + vec2(4.4 * step, 0.0), 1.6, theme::SILK);
    }
}

/// A piece of the floor in front of the console filling `niche`, as the rig above shows it, with
/// the shadows of a pedal in its middle that fills `share` of it. The floor is dark, so it is not
/// dimmed for what does not play, as the wall behind the amps is: `light` (0 to 1) falls on it for
/// what does. Returns where the pedal stands
fn paint_niche(
    painter: &Painter,
    niche: Rect,
    round: CornerRadius,
    share: Vec2,
    light: f32,
    along: f32,
) -> Rect {
    let fits = niche.size() * share / PEDAL;
    let scale = fits.x.min(fits.y);
    let middle =
        Pos2::new(ROOM_MIDDLE + (along - 0.5) * 2.0 * ROOM_SPREAD, PEDAL_TOP + PEDAL_HEIGHT / 2.0);
    let source = Rect::from_center_size(middle, niche.size() / scale);
    artwork::paint_part(painter, niche, round, artwork::AMP_ROOM, source, Color32::WHITE);
    painter.rect_filled(niche, round, LIGHT.gamma_multiply(0.17 * light));
    let face = Rect::from_center_size(niche.center(), PEDAL * scale);
    let inside = painter.with_clip_rect(niche.intersect(painter.clip_rect()));
    crate::board::stands_on_the_floor(&inside, face, scale);
    ui::raster::paint_shade(painter, niche, round, 0.25);
    let edge = Stroke::new(1.0_f32, Color32::from_black_alpha(120));
    painter.rect_stroke(niche, round, edge, StrokeKind::Inside);
    face
}

/// What the panel reads about
pub(crate) struct About {
    pub kind: EffectKind,
    /// What is said beside the group's name when the pedal is in the chain, and whether it is on
    pub status: Option<(String, bool)>,
}

/// The pedal large on the floor, what it is, what its dials do, and on the glass what it does to a
/// sound. `opening` tells one opening of the drawer from another
pub(crate) fn paint_panel(ui: &Ui, panel: Rect, about: &About, opening: Id) {
    let painter = ui.painter();
    let (kind, told) = (about.kind, guide::pedal(about.kind));
    let niche = panel.with_max_x(panel.left() + LARGE_WIDTH);
    let share = vec2(0.82, 0.86);
    let face = paint_niche(painter, niche, CornerRadius::same(8), share, 0.5, 0.5);
    let lit = about.status.as_ref().is_some_and(|(_, on)| *on);
    editor::paint_portrait(ui, face, kind, lit);

    let left = panel.left() + TEXT_LEFT;
    let room = panel.right() - left;
    let at = |y: f32| Pos2::new(left, panel.top() + y);
    let group = print_heading(painter, at(11.0), told.group.title());
    if let Some((status, on)) = &about.status {
        let lamp = Pos2::new(group.right() + 28.0, panel.top() + 10.0);
        let ink = if *on { ui::BRASS } else { quiet() };
        if *on {
            paint_lamp(painter, lamp);
        } else {
            paint_dark_lamp(painter, lamp);
        }
        print_within(painter, lamp + vec2(16.0, 0.0), status, theme::body(21.0), ink, room);
    }
    let name = kind_look(kind).title.to_uppercase();
    print_within(painter, at(57.0), &name, theme::display(NAME_SIZE), theme::SILK, room);
    let sentence = told.sentence.to_owned();
    let galley = painter.layout(sentence, theme::body(SENTENCE_SIZE), theme::SILK, room);
    painter.galley(at(89.0), galley, theme::SILK);

    print_column_heading(painter, at(DIALS_HEADING_Y), "Its controls", panel.right());
    let more = (!told.more.is_empty()).then_some(("More side", told.more));
    let dials: Vec<_> = told.dials.iter().copied().chain(more).collect();
    let width = (room / dials.len() as f32).min(DIAL_WIDTH);
    for (place, (name, words)) in dials.into_iter().enumerate() {
        let x = place as f32 * width;
        let (ink, font) = (theme::SILK, theme::display(22.0));
        let (name, room) = (name.to_uppercase(), width - 14.0);
        let mut name_at = at(DIAL_NAME_Y) + vec2(x, 0.0);
        if place == told.dials.len() {
            // The button that turns the pedal over has three dots on it and no name
            paint_dots(painter, name_at + vec2(DOTS_RADIUS, 0.0));
            name_at.x += 2.0 * DOTS_RADIUS + 8.0;
        }
        print_within(painter, name_at, &name, font, ink, room);
        let words_at = at(DIAL_WORDS_Y) + vec2(x, 0.0);
        print_within(painter, words_at, words, theme::body(20.0), quiet(), room);
    }

    let glass = Rect::from_min_max(at(GLASS_TOP), panel.max);
    tone::paint(ui, glass, &Curves::Pedal(kind), opening);
}
