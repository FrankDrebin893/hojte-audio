//! The panel beside a drawer's cards, which reads about one of them: its picture large in a niche
//! of the rig's room, what it is, and under both the instrument (`tone.rs`).

use nih_plug_egui::egui::{vec2, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2};
use suite_common::ui::{self, artwork, theme};

use super::card::{
    paint_card, paint_lamp, paint_niche, pointed, print_column_heading, print_heading, Stands,
};
use super::tone::{self, Curves};
use super::{
    also_try_rect, amp_picture, cab_model, cab_picture, cab_sentence, paint_amp, paint_cab,
    CabChoice, Card, Pictured, What,
};
use crate::amp::model::{CabModel, SPEAKERS};
use crate::cab_stage::CabStatus;
use crate::guide;
use crate::user_cab;
use crate::Amp;

const NAME_SIZE: f32 = 62.0;
const SENTENCE_SIZE: f32 = 25.0;
/// The space between the picture's niche and the instrument under it
const GAP: f32 = 18.0;
const RADIUS: u8 = 8;

/// The niche of the picture on a panel `width` wide: an amp is wide, and leaves the tone curve less
/// of the panel
pub(super) fn niche_size(what: What, width: f32) -> Vec2 {
    match what {
        What::Amp => vec2((width * 0.38).min(470.0), 268.0),
        What::Cabinet => vec2(300.0, 228.0),
    }
}

/// Where the text beside the picture starts, from the left edge of a panel `width` wide
pub(super) fn text_left(what: What, width: f32) -> f32 {
    niche_size(what, width).x + 32.0
}

/// What is said at the top of a panel
struct About<'a> {
    /// The group it stands in
    group: &'a str,
    name: &'a str,
    sentence: &'a str,
    /// Said beside a lit lamp when it plays
    playing: Option<String>,
}

/// The picture in its niche with what is said about it beside it. Returns where the instrument
/// stands under them, and where the picture itself is to be drawn
fn paint_about(ui: &Ui, panel: Rect, what: What, picture: Pictured, about: &About) -> (Rect, Rect) {
    let painter = ui.painter();
    let niche = Rect::from_min_size(panel.min, niche_size(what, panel.width()));
    let round = CornerRadius::same(RADIUS);
    let stands = Stands { picture, share: 0.86, seen: true };
    let face = paint_niche(painter, niche, round, stands, 1.0, 0.5);
    if let Some(art) = picture.art {
        let floor = face.top() + picture.bounds[3] * face.height();
        let depth = (niche.bottom() - floor) * 0.7;
        artwork::paint_reflection(painter, face, art, floor, depth, 26);
    }

    let left = panel.left() + text_left(what, panel.width());
    let group = print_heading(painter, Pos2::new(left, panel.top() + 11.0), about.group);
    if let Some(playing) = &about.playing {
        let lamp = Pos2::new(group.right() + 28.0, panel.top() + 10.0);
        paint_lamp(painter, lamp);
        let at = lamp + vec2(16.0, 0.0);
        let align = nih_plug_egui::egui::Align2::LEFT_CENTER;
        painter.text(at, align, playing, theme::body(21.0), ui::BRASS);
    }
    let name = about.name.to_uppercase();
    let (at, room) = (Pos2::new(left, panel.top() + 57.0), panel.right() - left);
    super::card::print_within(painter, at, &name, theme::display(NAME_SIZE), theme::SILK, room);
    let sentence = about.sentence.to_owned();
    let galley = painter.layout(sentence, theme::body(SENTENCE_SIZE), theme::SILK, room);
    painter.galley(Pos2::new(left, panel.top() + 89.0), galley, theme::SILK);

    let glass = Rect::from_min_max(Pos2::new(panel.left(), niche.bottom() + GAP), panel.max);
    (glass, face)
}

/// The amps' panel: the amp, other cabinets to try (the one that plays on the lane lit), and on
/// the instrument its three meters and the tone curve of its own cabinet. `playing` is what the
/// lane's cabinet is chosen as and `plays` whether the amp plays on the lane. Returns the cabinet
/// to try that was clicked
pub(super) fn amp_panel(
    ui: &mut Ui,
    panel: Rect,
    amp: Amp,
    lane: usize,
    plays: bool,
    playing: &str,
    opening: Id,
) -> Option<usize> {
    let told = guide::amp(amp);
    let picture = amp_picture(amp.index());
    let about = About {
        group: told.gain.title(),
        name: amp.model().name,
        sentence: told.sentence,
        playing: plays.then(|| format!("playing on Amp {}", lane + 1)),
    };
    let (glass, face) = paint_about(ui, panel, What::Amp, picture, &about);
    ui::miniature(ui, face, picture.full, ("drawer-panel-amp", lane), |ui, face| {
        paint_amp(ui, amp.index(), face)
    });
    tone::paint(ui, glass, &Curves::Amp(told.meters, &amp.model().cab), opening);

    let first = also_try_rect(panel, 0);
    let heading = Pos2::new(first.left(), first.top() - 17.0);
    print_column_heading(ui.painter(), heading, "Cabinets to try", panel.right());
    let mut tried = None;
    for (index, id) in told.also_try.into_iter().enumerate() {
        let Some(speaker) = crate::amp::model::speaker_index(id) else {
            continue;
        };
        let at = also_try_rect(panel, index);
        let response = ui.interact(at, Id::new(("drawer-also", index)), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let choice = CabChoice::Speaker(speaker);
        let card = Card {
            name: SPEAKERS[speaker].name.to_owned(),
            words: guide::cab(id).map_or_else(String::new, |told| told.words.to_owned()),
            marks: Vec::new(),
            lit: playing == user_cab::speaker_choice(speaker),
            missing: false,
            button: false,
            hint: None,
        };
        let picture = cab_picture(&choice, amp, CabStatus::Fine);
        let on = pointed(ui, response.id, response.hovered());
        let face = paint_card(ui, at, &card, What::Cabinet, picture, on, None);
        ui::miniature(ui, face, picture.full, ("drawer-also", lane, index), |ui, face| {
            paint_cab(ui, &choice, amp, CabStatus::Fine, face)
        });
        if response.clicked() {
            tried = Some(speaker);
        }
    }
    tried
}

/// What the cabinets' panel reads about
pub(super) struct CabAbout<'a> {
    pub choice: &'a CabChoice,
    pub card: &'a Card,
    /// The amp of the lane, whose own cabinet the choice may be
    pub amp: Amp,
    pub lane: usize,
    pub status: CabStatus,
    /// The cabinet that plays on the lane, unless it is a file
    pub playing: Option<&'a CabModel>,
}

/// The cabinets' panel: the cabinet and, unless it is a file of the player's, its tone curve with
/// that of the cabinet playing now behind it
pub(super) fn cab_panel(ui: &mut Ui, panel: Rect, about: &CabAbout, opening: Id) {
    let &CabAbout { choice, card, amp, lane, status, playing } = about;
    let picture = cab_picture(choice, amp, status);
    let group = match choice {
        CabChoice::Own => format!("Made for {}", amp.model().name),
        CabChoice::Speaker(speaker) => guide::cab(SPEAKERS[*speaker].id)
            .map_or_else(String::new, |told| told.size.title().to_owned()),
        CabChoice::File(_) | CabChoice::Lost(_) | CabChoice::Folder => "Your file".to_owned(),
    };
    let sentence = cab_sentence(choice, amp);
    let said = About {
        group: &group,
        name: &card.name,
        sentence: &sentence,
        playing: card.lit.then(|| format!("playing on Amp {}", lane + 1)),
    };
    let (glass, face) = paint_about(ui, panel, What::Cabinet, picture, &said);
    ui::miniature(ui, face, picture.full, ("drawer-panel-cab", lane), |ui, face| {
        paint_cab(ui, choice, amp, status, face)
    });
    // What is not there has the curve of what plays in its place, the amp's own cabinet
    let heading = if card.missing {
        format!("Tone of {}'s own cabinet", amp.model().name)
    } else {
        "Tone".to_owned()
    };
    // Nothing is behind it when a file plays, nor behind the cabinet that plays itself
    let curves = match cab_model(choice, amp) {
        Some(model) => {
            Curves::Cabinet(&heading, model, playing.filter(|playing| *playing != model))
        }
        None => Curves::None,
    };
    tone::paint(ui, glass, &curves, opening);
}
