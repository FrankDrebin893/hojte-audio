//! The picker drawer (#447, read first since #778): the sheet that rises from the bottom of the
//! window, as the effects bank does, with a compact card for each thing that can be picked for a
//! lane, in columns, and a large panel beside them. The panel reads about the card under the
//! pointer, and about the one playing when the pointer is on none: pointing changes the panel
//! and never the sound. A click on a card picks it. The amps' drawer groups its cards by how
//! each amp is described and played, the cabinets' (#448) by size, with the player's own files in
//! a last column that the wheel moves a row at a time. What is said about each is in `guide.rs`.
//!
//! What the drawer keeps from frame to frame is a `Drawer`, held by the editor's `View`: `None`
//! is closed. It is one more surface beside a plate and the bank, so one is open at a time (the
//! editor closes the others when one opens). The surface itself is `suite_common::ui::sheet`.
//!
//! The drawer stays open after a click, so one can be tried after another. It closes on its Close
//! button, on Escape, on a click outside it, or when the double-click that opens it is made again
//! on the head or cabinet it opened for.
//!
//! This file is where things stand, what a click does and what each card says. `drawer/card.rs`
//! draws the cards and the niches their pictures stand in, `drawer/panel.rs` the panel, and
//! `drawer/tone.rs` the meters and the tone curve on it.

use nih_plug_egui::egui::{vec2, CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2};
use suite_common::ui;

use crate::amp::model::{CabModel, SPEAKERS};
use crate::bank::close_rect;
use crate::cab_stage::{CabLoader, CabStatus};
use crate::guide::{self, Group, Size};
use crate::looks;
use crate::user_cab;
use crate::Amp;

mod card;
mod panel;
mod tone;

#[cfg(test)]
pub(crate) use tone::curve;

/// How long it takes to rise, in seconds
const RISE_S: f64 = 0.2;
/// The space between the sheet's edge and the window's
const INSET: f32 = 20.0;
/// How tall the sheet stands once it has risen: the first lane's head stays in view above it
pub(crate) const SHEET_HEIGHT: f32 = 576.0;
const PAD: f32 = 24.0;
const HEADING_Y: f32 = 73.0;

/// The amps' columns, one a group (`guide::Group`): how many cards each has beside each other
const AMP_COLUMN_CARDS: [usize; 4] = [1, 1, 1, 2];
/// The space between two cards of a column, and between two columns
const AMP_CARD_GAP: f32 = 12.0;
const AMP_COLUMN_GAP: f32 = 24.0;
const AMP_CARD: Vec2 = vec2(268.0, 70.0);
const AMP_CARDS_TOP: f32 = 92.0;
const AMP_ROW_PITCH: f32 = 80.0;
/// Where the amps' cards end, from the sheet's left edge
const AMP_LIST_RIGHT: f32 = amp_column(AMP_COLUMN_CARDS.len() - 1)[1];

/// How many cards a column has under each other before it goes on beside itself: as few as the
/// amps of its group leave room for
fn amp_column_rows(column: usize) -> usize {
    let amps = guide::AMPS.iter().filter(|each| each.group == Group::ALL[column]).count();
    amps.div_ceil(AMP_COLUMN_CARDS[column])
}

/// Where a column of the amps' drawer starts and ends, from the sheet's left edge
const fn amp_column(column: usize) -> [f32; 2] {
    let mut span = [0.0, PAD - AMP_COLUMN_GAP];
    let mut each = 0;
    while each <= column {
        let cards = AMP_COLUMN_CARDS[each] as f32;
        let left = span[1] + AMP_COLUMN_GAP;
        span = [left, left + cards * AMP_CARD.x + (cards - 1.0) * AMP_CARD_GAP];
        each += 1;
    }
    span
}

// The cabinets' columns: one a size, then full range with the amp's own, then the player's files
const CAB_COLUMN_PITCH: f32 = 270.0;
const CAB_CARD: Vec2 = vec2(258.0, 86.0);
const CAB_CARDS_TOP: f32 = 92.0;
const CAB_ROW_PITCH: f32 = 96.0;
const EXTRA_X: f32 = PAD + 4.0 * CAB_COLUMN_PITCH;
const EXTRA_WIDTH: f32 = 272.0;
const FILES_X: f32 = EXTRA_X + EXTRA_WIDTH + 12.0;
const FILES_WIDTH: f32 = 252.0;
/// How many of the player's files show under the card that opens their folder
pub(crate) const FILE_ROWS: usize = 4;
/// Where the cabinets' cards end, from the sheet's left edge: with the files and their scroll bar,
/// and for the second lane, which has none
const CAB_LIST_RIGHT: [f32; 2] = [FILES_X + FILES_WIDTH + 12.0, EXTRA_X + EXTRA_WIDTH];

/// The space between the cards and the panel, which has the rest of the sheet up to `PANEL_MAX`
const PANEL_GAP: f32 = 32.0;
const PANEL_MAX: f32 = 1700.0;

/// What a drawer picks
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    Amp,
    Cabinet,
}

/// The sheet once it has risen, in a window `width` by `height` points at full size
#[cfg(test)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // its tests draw, and run on Linux alone
pub(crate) fn risen_rect(width: f32, height: f32) -> Rect {
    Rect::from_min_max(Pos2::new(INSET, height - SHEET_HEIGHT), Pos2::new(width - INSET, height))
}

/// What a sheet filling `sheet` has its cards and its panel on: in a window so wide that the panel
/// is at its widest, the middle of it
pub(crate) fn contents_rect(sheet: Rect) -> Rect {
    let width = sheet.width().min(AMP_LIST_RIGHT + PANEL_GAP + PANEL_MAX + PAD);
    Rect::from_center_size(sheet.center(), vec2(width, sheet.height()))
}

/// The panel of the drawer of `lane` on a sheet filling `sheet`: beside the cards
pub(crate) fn panel_rect(sheet: Rect, what: What, lane: usize) -> Rect {
    let list_right = match what {
        What::Amp => AMP_LIST_RIGHT,
        What::Cabinet => CAB_LIST_RIGHT[lane.min(1)],
    };
    let left = sheet.left() + list_right + PANEL_GAP;
    Rect::from_min_max(
        Pos2::new(left, sheet.top() + 62.0),
        Pos2::new((sheet.right() - PAD).min(left + PANEL_MAX), sheet.bottom() - 14.0),
    )
}

/// Where the card of `amp` stands: in the column of its group, in the order of `guide::AMPS`
pub(crate) fn amp_card_rect(sheet: Rect, amp: Amp) -> Rect {
    let group = guide::amp(amp).group;
    let column = Group::ALL.iter().position(|each| *each == group).unwrap_or_default();
    let place = guide::AMPS
        .iter()
        .filter(|each| each.group == group)
        .position(|each| each.amp == amp)
        .unwrap_or_default();
    let (across, down) = (place / amp_column_rows(column), place % amp_column_rows(column));
    Rect::from_min_size(
        sheet.min
            + vec2(
                amp_column(column)[0] + across as f32 * (AMP_CARD.x + AMP_CARD_GAP),
                AMP_CARDS_TOP + down as f32 * AMP_ROW_PITCH,
            ),
        AMP_CARD,
    )
}

/// The player's files among `choices` (with a choice that is not there): the last column
fn file_choices(choices: &[CabChoice]) -> impl Iterator<Item = (usize, &CabChoice)> {
    choices
        .iter()
        .enumerate()
        .filter(|(_, choice)| matches!(choice, CabChoice::File(_) | CabChoice::Lost(_)))
}

/// The last row of the files that the wheel can bring to the top
pub(crate) fn last_file_row(choices: &[CabChoice]) -> usize {
    file_choices(choices).count().saturating_sub(FILE_ROWS)
}

/// Where card `index` of the cabinets' drawer stands with the files moved `row` rows up: `None`
/// for a file that is out of view
pub(crate) fn cab_card_rect(
    sheet: Rect,
    choices: &[CabChoice],
    index: usize,
    row: usize,
) -> Option<Rect> {
    let at = |x: f32, y: f32, size: Vec2| Rect::from_min_size(sheet.min + vec2(x, y), size);
    let extra = vec2(EXTRA_WIDTH, CAB_CARD.y);
    Some(match &choices[index] {
        CabChoice::Own => at(EXTRA_X, CAB_CARDS_TOP + CAB_ROW_PITCH, extra),
        CabChoice::Speaker(speaker) => {
            let id = SPEAKERS[*speaker].id;
            let size = guide::cab(id)?.size;
            let Some(column) = Size::COLUMNS.iter().position(|each| *each == size) else {
                return Some(at(EXTRA_X, CAB_CARDS_TOP, extra));
            };
            let place = guide::CABS
                .iter()
                .filter(|each| each.size == size)
                .position(|each| each.id == id)?;
            at(
                PAD + column as f32 * CAB_COLUMN_PITCH,
                CAB_CARDS_TOP + place as f32 * CAB_ROW_PITCH,
                CAB_CARD,
            )
        }
        CabChoice::Folder => at(FILES_X, CAB_CARDS_TOP, vec2(FILES_WIDTH, CAB_CARD.y)),
        CabChoice::File(_) | CabChoice::Lost(_) => {
            let place = file_choices(choices).position(|(each, _)| each == index)?;
            let shown = place.checked_sub(row).filter(|shown| *shown < FILE_ROWS)?;
            at(
                FILES_X,
                CAB_CARDS_TOP + (shown + 1) as f32 * CAB_ROW_PITCH,
                vec2(FILES_WIDTH, CAB_CARD.y),
            )
        }
    })
}

/// Where the card of the `index`th cabinet to try stands on the amps' panel: three in a row beside
/// the amp's picture, level with its foot
pub(crate) fn also_try_rect(panel: Rect, index: usize) -> Rect {
    const GAP: f32 = 12.0;
    const HEIGHT: f32 = 70.0;
    let left = panel::text_left(What::Amp, panel.width());
    let width = (panel.width() - left - 2.0 * GAP) / 3.0;
    let top = panel::niche_size(What::Amp, panel.width()).y - HEIGHT;
    Rect::from_min_size(
        panel.min + vec2(left + index as f32 * (width + GAP), top),
        vec2(width, HEIGHT),
    )
}

/// The drawer while it is open
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drawer {
    /// The lane it picks for: 0 is the first amp's, 1 the second's
    pub lane: usize,
    pub what: What,
    /// When it began to rise, in seconds of the window's clock
    since: f64,
    /// It was opened or moved in this frame, which the click that did it must not close
    pub fresh: bool,
    /// The row of the player's files at the top of what shows: the wheel moves it a row at a time
    pub row: usize,
}

impl Drawer {
    pub(crate) fn opened(lane: usize, what: What, now: f64) -> Drawer {
        Drawer { lane, what, since: now, fresh: true, row: 0 }
    }

    /// The same drawer, already risen: as it is a moment after it was opened
    #[cfg(test)]
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(crate) fn risen(lane: usize, what: What) -> Drawer {
        Drawer { lane, what, since: -10.0, fresh: false, row: 0 }
    }

    /// What tells this opening of the drawer from another
    fn opening(&self) -> Id {
        Id::new(("drawer-opening", self.lane, self.what as u8, self.since.to_bits()))
    }

    /// Where the sheet's top edge is, from the window's top, in a window `height` points high,
    /// `now` seconds in: it rises from below the window
    pub(crate) fn top(&self, height: f32, now: f64) -> f32 {
        height - SHEET_HEIGHT * rise(now - self.since)
    }
}

/// How far up the sheet is, 0 to 1, `elapsed` seconds after it began: it slows as it arrives
fn rise(elapsed: f64) -> f32 {
    let t = (elapsed / RISE_S).clamp(0.0, 1.0) as f32;
    1.0 - (1.0 - t) * (1.0 - t)
}

/// A card: what is pictured, named, and which lanes play it
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Card {
    pub name: String,
    /// The two or three words under the name
    pub words: String,
    /// One line for each lane it plays on (`On Amp 1`)
    pub marks: Vec<String>,
    /// It is what plays on the lane the drawer is for: lit in brass
    pub lit: bool,
    /// It is chosen and is not there, so the amp's own cabinet plays
    pub missing: bool,
    /// It does something and picks nothing: drawn as a button (`Open folder`)
    pub button: bool,
    /// Said when the pointer rests on it
    pub hint: Option<String>,
}

/// A picture of a head or a cabinet, as it stands in the rig
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pictured {
    /// Its size in the rig
    pub full: Vec2,
    /// What of that is seen, from its left and top edges, 0 to 1: a picture has air round it
    pub bounds: [f32; 4],
    /// Its picture, unless it is drawn by code
    pub art: Option<&'static [u8]>,
}

impl Pictured {
    fn of(art: Option<&'static [u8]>, pictured: Vec2, drawn: Vec2) -> Pictured {
        let bounds = art.map_or([0.0, 0.0, 1.0, 1.0], ui::artwork::sprite_opaque_bounds);
        Pictured { full: if art.is_some() { pictured } else { drawn }, bounds, art }
    }
}

/// One drawer's contents: what `show` draws
pub(crate) struct Listing<'a> {
    pub title: &'a str,
    pub note: &'a str,
    pub cards: &'a [Card],
    /// Where each card stands on the sheet with the files moved `row` rows, if it is in view
    pub place: &'a dyn Fn(Rect, usize, usize) -> Option<Rect>,
    /// The columns' headings, each with where its column starts and ends from the sheet's left edge
    pub headings: &'a [(&'a str, [f32; 2])],
    /// The last row the wheel can bring to the top
    pub last_row: usize,
    /// With two amps a card says which of them plays it
    pub marks: bool,
    /// The picture on card `index`
    pub picture: &'a dyn Fn(usize) -> Pictured,
    pub paint_face: &'a dyn Fn(&Ui, usize, Rect),
    /// Draws the panel about card `index`, and says which built-in cabinet was clicked on it
    pub panel: &'a dyn Fn(&mut Ui, Rect, usize) -> Option<usize>,
}

/// What was clicked in a drawer
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Clicked {
    pub card: Option<usize>,
    /// A cabinet to try, by its place in `SPEAKERS`
    pub speaker: Option<usize>,
}

/// Draws the drawer, if one is open, and says what was clicked on it. `window` is the layer's
/// top left corner and `visible` how much of the layer the window shows. `heads` are the places
/// whose double-click opens it (a click there is not a click outside)
pub(crate) fn show(
    ui: &mut Ui,
    window: Pos2,
    visible: f32,
    slot: &mut Option<Drawer>,
    listing: &Listing,
    heads: &[Rect],
    now: f64,
) -> Clicked {
    let mut clicked = Clicked::default();
    let Some(drawer) = slot.as_mut() else {
        return clicked;
    };
    let elapsed = now - drawer.since;
    if elapsed < RISE_S {
        ui.ctx().request_repaint();
    }
    let height = ui.max_rect().bottom() - window.y;
    let top = window.y + drawer.top(height, now);
    let rect = Rect::from_min_max(
        Pos2::new(window.x + INSET, top),
        Pos2::new(window.x + visible - INSET, top + SHEET_HEIGHT),
    );
    let fresh = std::mem::take(&mut drawer.fresh);
    let (lane, what) = (drawer.lane, drawer.what);
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let pointer = pointer
        .map(|at| ui.ctx().layer_transform_from_global(ui.layer_id()).map_or(at, |from| from * at));
    // The wheel over the sheet moves the files when there are more than it holds
    let wheel = ui.input(|input| input.raw_scroll_delta.y);
    if wheel != 0.0 && pointer.is_some_and(|at| rect.contains(at)) {
        drawer.row = if wheel < 0.0 { drawer.row + 1 } else { drawer.row.saturating_sub(1) };
        ui.ctx().request_repaint();
    }
    drawer.row = drawer.row.min(listing.last_row);
    let row = drawer.row;

    let mut closed = false;
    let close = ui::sheet(ui, rect, "drawer", fresh, |ui, rect| {
        let mark = ui::Mark::Cross;
        closed = ui::key_button(ui, close_rect(rect), "drawer-close", "Close", mark).clicked();
        let rect = contents_rect(rect);
        let at = rect.min + vec2(PAD, 32.0);
        ui::sheet_title(ui.painter(), at, listing.title, listing.note, 36.0);
        for (heading, [left, right]) in listing.headings {
            let at = rect.min + vec2(*left, HEADING_Y);
            card::print_column_heading(ui.painter(), at, heading, rect.left() + right);
        }
        if listing.last_row > 0 {
            paint_scroll_bar(ui, rect, row, listing.last_row);
        }
        // What the panel reads about: the card under the pointer, else the one that plays
        let mut pointed = None;
        for (index, card) in listing.cards.iter().enumerate() {
            let Some(at) = (listing.place)(rect, index, row) else {
                continue;
            };
            let response =
                ui.interact(at, Id::new(("drawer-card", what as u8, index)), Sense::click());
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                pointed = Some(index);
            }
            if response.clicked() {
                clicked.card = Some(index);
            }
            if card.button {
                let key = at.shrink2(vec2(0.0, 18.0));
                let state = ui::KeyState::of(&response);
                ui::paint_key(ui.painter(), key, &card.name, ui::Mark::Folder, state);
            } else {
                let picture = (listing.picture)(index);
                let on = card::pointed(ui, &response);
                let lanes = listing.marks.then_some(lane);
                let face = card::paint_card(ui, at, card, what, picture, on, lanes);
                if !card.missing {
                    let id = ("drawer-face", what as u8, lane, index);
                    ui::miniature(ui, face, picture.full, id, |ui, face| {
                        (listing.paint_face)(ui, index, face)
                    });
                }
            }
            if let Some(hint) = &card.hint {
                response.on_hover_text(hint);
            }
        }
        let about = pointed.or_else(|| rests_on(listing.cards));
        if let Some(about) = about {
            clicked.speaker = (listing.panel)(ui, panel_rect(rect, what, lane), about);
        }
    });
    // A click on the head the drawer opened from is the double-click that closes it, or the
    // first of it: not a click outside
    let on_head =
        pointer.is_some_and(|at| !rect.contains(at) && heads.iter().any(|head| head.contains(at)));
    if closed || close.escape || (close.outside && !on_head) {
        *slot = None;
        ui.ctx().request_repaint();
        return Clicked::default();
    }
    if clicked != Clicked::default() {
        ui.ctx().request_repaint();
    }
    clicked
}

/// The card the panel reads about when the pointer is on none: the one that plays, or what is
/// chosen and not there, which there is something to say about
fn rests_on(cards: &[Card]) -> Option<usize> {
    cards.iter().position(|card| card.missing).or_else(|| cards.iter().position(|card| card.lit))
}

/// A thin bar beside the files when there are more than show: where those on view stand
fn paint_scroll_bar(ui: &Ui, sheet: Rect, row: usize, last_row: usize) {
    let x = sheet.left() + FILES_X + FILES_WIDTH + 4.0;
    let track = Rect::from_min_max(
        Pos2::new(x, sheet.top() + CAB_CARDS_TOP + CAB_ROW_PITCH),
        Pos2::new(
            x + 4.0,
            sheet.top() + CAB_CARDS_TOP + FILE_ROWS as f32 * CAB_ROW_PITCH + CAB_CARD.y,
        ),
    );
    let rows = (last_row + FILE_ROWS) as f32;
    let thumb_height = track.height() * FILE_ROWS as f32 / rows;
    let top = track.top() + (track.height() - thumb_height) * row as f32 / last_row as f32;
    let painter = ui.painter();
    painter.rect_filled(track, 2.0, card::hairline());
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(track.left(), top), vec2(track.width(), thumb_height)),
        2.0,
        card::quiet(),
    );
}

/// The cabinet a choice stands for, as it is designed: `None` for a file, which has no curve.
/// `amp` is the lane's, whose own cabinet plays for a choice that is not there
fn cab_model(choice: &CabChoice, amp: Amp) -> Option<&'static CabModel> {
    match choice {
        CabChoice::Own | CabChoice::Lost(_) => Some(&amp.model().cab),
        CabChoice::Speaker(speaker) => Some(&SPEAKERS[*speaker].cab),
        CabChoice::File(_) | CabChoice::Folder => None,
    }
}

/// The cabinet that plays on a lane chosen as `chosen`: `None` when it is a file
fn playing_model(chosen: &str, amp: Amp, status: CabStatus) -> Option<&'static CabModel> {
    if let Some(speaker) = user_cab::speaker_of(chosen) {
        return Some(&SPEAKERS[speaker].cab);
    }
    let file = !chosen.is_empty() && !user_cab::is_speaker_choice(chosen);
    (!file || status != CabStatus::Fine).then_some(&amp.model().cab)
}

/// What a sentence says about a cabinet
fn cab_sentence(choice: &CabChoice, amp: Amp) -> String {
    match choice {
        CabChoice::Own => format!("The one made for {}. Start here.", amp.model().name),
        CabChoice::Speaker(speaker) => guide::cab(SPEAKERS[*speaker].id)
            .map_or_else(String::new, |told| told.sentence.to_owned()),
        CabChoice::File(_) => "A cabinet file from your own folder.".to_owned(),
        CabChoice::Lost(_) => {
            format!("This file is not in your folder. {}'s own cabinet plays.", amp.model().name)
        }
        CabChoice::Folder => String::new(),
    }
}

/// The cards of the amps' drawer for `lane`: one for each amp, in the order of `Amp::ALL`, the
/// one that plays on the lane lit and a mark for each lane an amp plays on
pub(super) fn amp_cards(params: &crate::GuitarAmpParams, lane: usize) -> Vec<Card> {
    let playing = [params.amp.value(), params.amp2.value()];
    Amp::ALL
        .iter()
        .map(|&amp| Card {
            name: amp.model().name.to_owned(),
            words: guide::amp(amp).words.to_owned(),
            marks: (0..2)
                .filter(|&each| playing[each] == amp)
                .map(|each| format!("On Amp {}", each + 1))
                .collect(),
            lit: playing[lane] == amp,
            missing: false,
            button: false,
            hint: None,
        })
        .collect()
}

/// The look of the head the miniature on card `index` of the amps' drawer is drawn in
pub(super) fn amp_face(index: usize) -> &'static suite_common::ui::HeadStyle {
    &crate::looks::look(crate::Amp::ALL[index]).head
}

/// The picture of amp `index`
fn amp_picture(index: usize) -> Pictured {
    let size = vec2(super::LANE_HEAD_WIDTH, super::LANE_HEIGHT);
    Pictured::of(amp_face(index).artwork, size, size)
}

/// The miniature of the head of amp `index` as it stands in its lane. A picture has the nameplate
/// and the panel's print in it and gets its knobs here, where its layout has them; a head drawn by
/// code gets both
pub(super) fn paint_amp(ui: &Ui, index: usize, face: Rect) {
    let style = amp_face(index);
    let faces = ui::amp_head(ui, face, style, true);
    if let Some(layout) = style.baked_layout {
        let cap = looks::look(Amp::ALL[index]).knobs;
        let scale = vec2(face.width() / 420.0, face.height() / 236.0);
        for x in layout.knob_x {
            let at = face.min + vec2(x, layout.knob_y) * scale;
            let radius = layout.knob_radius * scale.x;
            ui::widgets::knob_cap_and_pointer(ui.painter(), at, radius, 0.5, cap);
        }
    } else if style.artwork.is_none() {
        let amp = Amp::ALL[index];
        let painter = ui.painter();
        for at in super::lane_dials(faces.panel) {
            let cap = looks::look(amp).knobs;
            ui::widgets::knob_with(
                painter,
                at,
                super::LANE_DIAL_RADIUS,
                0.5,
                None,
                cap,
                style.print,
            );
        }
        let plate =
            Rect::from_center_size(faces.grille.center(), vec2(super::NAMEPLATE_WIDTH, 30.0));
        ui::amp::mounted_plate(painter, plate, style.panel);
        ui::print_label(painter, plate.center(), amp.model().name, 22.0, style.print);
    }
}

/// What plays on `lane`'s cabinet, as it is stored
fn chosen_of(pedals: &super::Pedals, lane: usize) -> String {
    if lane == 0 {
        pedals.chosen()
    } else {
        pedals.params.cabinet_second.choice()
    }
}

/// Picks a cabinet for `lane`, as a step of the old selector did. The card of the folder opens
/// it instead, and what is chosen and not there stays as it is until another is picked
fn pick_cabinet(pedals: &super::Pedals, lane: usize, choice: &CabChoice) {
    match choice {
        CabChoice::Folder => {
            if let Some(dir) = folder() {
                let _ = std::fs::create_dir_all(&dir);
                user_cab::open_folder(&dir);
            }
        }
        CabChoice::Lost(_) => {}
        choice if lane == 1 => pedals.params.cabinet_second.set_choice(&choice.stored()),
        choice => {
            let stored = choice.stored();
            let mut chosen =
                pedals.params.cabinet.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if *chosen != stored {
                *chosen = stored;
                drop(chosen);
                pedals.cab_loader.chosen();
                (pedals.load_cabinet)();
            }
        }
    }
}

/// The amps' drawer, if it is open. A click on a card picks the amp for the drawer's lane as a
/// step of the old selector did, through the dial memory; a click on a cabinet to try plays it
/// on the lane
pub(super) fn show_amps(
    ui: &mut Ui,
    window: Pos2,
    visible: f32,
    pedals: &super::Pedals,
    slot: &mut Option<Drawer>,
    now: f64,
) {
    let Some(open) = slot.filter(|open| open.what == What::Amp) else {
        return;
    };
    let (params, setter) = (pedals.params, pedals.setter);
    let cards = amp_cards(params, open.lane);
    let note =
        format!("For Amp {}. Point at one to read about it, click to play it.", open.lane + 1);
    let heads = pedals.heads.get();
    let playing = chosen_of(pedals, open.lane);
    let headings: Vec<(&str, [f32; 2])> = Group::ALL
        .iter()
        .enumerate()
        .map(|(column, group)| (group.title(), amp_column(column)))
        .collect();
    let listing = Listing {
        title: "AMPS",
        note: &note,
        cards: &cards,
        place: &|sheet, index, _| Some(amp_card_rect(sheet, Amp::ALL[index])),
        headings: &headings,
        last_row: 0,
        marks: params.amp2_on.value(),
        picture: &amp_picture,
        paint_face: &paint_amp,
        panel: &|ui, panel, index| {
            let (amp, plays) = (Amp::ALL[index], cards[index].lit);
            panel::amp_panel(ui, panel, amp, open.lane, plays, &playing, open.opening())
        },
    };
    let clicked = show(ui, window, visible, slot, &listing, &heads, now);
    if let Some(amp) = clicked.card.map(|index| Amp::ALL[index]) {
        if open.lane == 0 {
            crate::dial_memory::switch_amp(params, setter, amp);
        } else {
            crate::dial_memory::switch_second_amp(params, setter, amp);
        }
    }
    if let Some(speaker) = clicked.speaker {
        pick_cabinet(pedals, open.lane, &CabChoice::Speaker(speaker));
    }
}

/// One thing the cabinets' drawer can pick, in the order of its cards
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CabChoice {
    /// The amp's own cabinet
    Own,
    /// A built-in cabinet, by its place in `SPEAKERS`
    Speaker(usize),
    /// A file of the cabinets folder, by name
    File(String),
    /// What is chosen but is not there (a file that is gone, a cabinet of another build)
    Lost(String),
    /// The card that opens the cabinets folder
    Folder,
}

impl CabChoice {
    /// What the choice is stored as: the empty name for the amp's own
    pub(crate) fn stored(&self) -> String {
        match self {
            CabChoice::Own | CabChoice::Folder => String::new(),
            CabChoice::Speaker(speaker) => user_cab::speaker_choice(*speaker),
            CabChoice::File(name) | CabChoice::Lost(name) => name.clone(),
        }
    }
}

/// The cards' choices for a lane: a first one for what is chosen but not there (the first lane
/// only), the amp's own, the built-in cabinets in their order, and for the first lane the files
/// in `files` and the card that opens the folder. The second lane has no files
pub(crate) fn cab_choices(chosen: &str, files: &[String], second: bool) -> Vec<CabChoice> {
    let mut choices = Vec::new();
    let known = user_cab::speaker_of(chosen).is_some() || files.iter().any(|file| file == chosen);
    if !second && !chosen.is_empty() && !known {
        choices.push(CabChoice::Lost(chosen.to_owned()));
    }
    choices.push(CabChoice::Own);
    choices.extend((0..SPEAKERS.len()).map(CabChoice::Speaker));
    if !second {
        choices.extend(files.iter().cloned().map(CabChoice::File));
        choices.push(CabChoice::Folder);
    }
    choices
}

#[cfg(test)]
thread_local! {
    /// A folder a test has the drawer read the cabinets from, in place of the player's
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // its tests draw, and run on Linux alone
    pub(super) static TEST_FOLDER: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// The folder the player's cabinets are in
fn folder() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    if let Some(dir) = TEST_FOLDER.with(|folder| folder.borrow().clone()) {
        return Some(dir);
    }
    user_cab::cabinets_dir()
}

/// The longest name a card holds, in letters
const CARD_NAME_CHARS: usize = 12;

/// The cards of the cabinets' drawer for `lane`, one for each of `choices`: `playing` is what
/// each lane's cabinet is chosen as. The one that plays on the lane is lit, and a card says
/// which lanes play it. What is chosen and not there does not play: the amp's own does. A name is
/// as the cabinet's nameplate shows it
pub(crate) fn cab_cards(
    choices: &[CabChoice],
    playing: &[String; 2],
    lane: usize,
    amp: Amp,
    loader: &CabLoader,
) -> Vec<Card> {
    let lost = choices.iter().any(|choice| matches!(choice, CabChoice::Lost(_)));
    choices
        .iter()
        .map(|choice| {
            let stored = choice.stored();
            let is_folder = *choice == CabChoice::Folder;
            let missing = matches!(choice, CabChoice::Lost(_));
            // The amp's own cabinet plays for a file that is not there
            let replaces = *choice == CabChoice::Own && lost;
            let plays = |each: usize| {
                !is_folder && !missing && (playing[each] == stored || replaces && each == lane)
            };
            // Each lane's own cabinet is another: the card of the amp's own marks its lane alone
            let marked = |each: usize| plays(each) && (*choice != CabChoice::Own || each == lane);
            let name = match choice {
                CabChoice::Own => "Own cabinet".to_owned(),
                CabChoice::Speaker(speaker) => SPEAKERS[*speaker].name.to_owned(),
                CabChoice::File(name) if lane == 0 && plays(0) => {
                    loader.display_name(name, CARD_NAME_CHARS)
                }
                CabChoice::File(name) => user_cab::display_name(name, CARD_NAME_CHARS),
                CabChoice::Lost(name) => {
                    let shown = loader.display_name(name, CARD_NAME_CHARS);
                    if shown.starts_with(user_cab::MISSING_MARK) {
                        shown
                    } else {
                        format!("{}{shown}", user_cab::MISSING_MARK)
                    }
                }
                CabChoice::Folder => "Open folder".to_owned(),
            };
            let hint = is_folder.then(|| {
                folder().map_or_else(
                    || "There is no folder for cabinet files".to_owned(),
                    |dir| format!("Cabinet files go in {}", dir.display()),
                )
            });
            let words = match choice {
                CabChoice::Own => format!("made for {}", amp.model().name),
                CabChoice::Speaker(speaker) => guide::cab(SPEAKERS[*speaker].id)
                    .map_or_else(String::new, |told| told.words.to_owned()),
                CabChoice::File(_) => "your file".to_owned(),
                CabChoice::Lost(_) => "not there".to_owned(),
                CabChoice::Folder => String::new(),
            };
            Card {
                name,
                words,
                marks: (0..2)
                    .filter(|&each| marked(each))
                    .map(|each| format!("On Amp {}", each + 1))
                    .collect(),
                lit: plays(lane),
                missing,
                button: is_folder,
                hint,
            }
        })
        .collect()
}

/// The look of the cabinet the miniature of `choice` is drawn in. `amp` is the lane's amp, whose
/// own cabinet it is; `status` is what the loader says of the choice that is playing
pub(crate) fn cab_face(
    choice: &CabChoice,
    amp: crate::Amp,
    status: CabStatus,
) -> &'static suite_common::ui::CabStyle {
    match choice {
        CabChoice::Own | CabChoice::Folder => looks::cab_look(amp, "", CabStatus::Fine),
        CabChoice::Speaker(speaker) => {
            looks::cab_look(amp, &user_cab::speaker_choice(*speaker), CabStatus::Fine)
        }
        CabChoice::File(name) => looks::cab_look(amp, name, status),
        CabChoice::Lost(name) => looks::cab_look(amp, name, CabStatus::Missing),
    }
}

/// The picture of the cabinet of `choice`
fn cab_picture(choice: &CabChoice, amp: Amp, status: CabStatus) -> Pictured {
    Pictured::of(
        cab_face(choice, amp, status).artwork,
        vec2(super::LANE_CAB_WIDTH, super::LANE_CAB_HEIGHT),
        vec2(super::LANE_CAB_WIDTH, super::LANE_HEIGHT),
    )
}

/// The miniature of the cabinet of `choice`, with no plate on it: the card has its name
fn paint_cab(ui: &Ui, choice: &CabChoice, amp: Amp, status: CabStatus, face: Rect) {
    let mut style = *cab_face(choice, amp, status);
    style.plate_height = 0.0;
    ui::cabinet(ui, face, &style);
}

/// The cabinets' drawer, if it is open. A click on a card picks the cabinet for the drawer's
/// lane; the card of the folder opens it instead
pub(super) fn show_cabs(
    ui: &mut Ui,
    window: Pos2,
    visible: f32,
    pedals: &super::Pedals,
    slot: &mut Option<Drawer>,
    now: f64,
) {
    let Some(open) = slot.filter(|open| open.what == What::Cabinet) else {
        return;
    };
    let (params, loader) = (pedals.params, pedals.cab_loader);
    let second = open.lane == 1;
    let amps = [params.amp.value(), params.amp2.value()];
    let amp = amps[open.lane];
    let playing = [pedals.chosen(), params.cabinet_second.choice()];
    let files = if second {
        Vec::new()
    } else {
        folder().map(|dir| user_cab::list(&dir)).unwrap_or_default()
    };
    let choices = cab_choices(&playing[open.lane], &files, second);
    let cards = cab_cards(&choices, &playing, open.lane, amp, loader);
    let note = format!("For Amp {}. Point at one to compare it, click to play it.", open.lane + 1);
    let status = if second { CabStatus::Fine } else { loader.status() };
    let mut headings: Vec<(&str, [f32; 2])> = Size::COLUMNS
        .iter()
        .enumerate()
        .map(|(column, size)| {
            let left = PAD + column as f32 * CAB_COLUMN_PITCH;
            (size.title(), [left, left + CAB_CARD.x])
        })
        .collect();
    headings.push(("Other", [EXTRA_X, EXTRA_X + EXTRA_WIDTH]));
    if !second {
        headings.push(("Your files", [FILES_X, FILES_X + FILES_WIDTH]));
    }
    let now_playing = playing_model(&playing[open.lane], amp, status);
    let listing = Listing {
        title: "CABINETS",
        note: &note,
        cards: &cards,
        place: &|sheet, index, row| cab_card_rect(sheet, &choices, index, row),
        headings: &headings,
        last_row: last_file_row(&choices),
        marks: params.amp2_on.value(),
        picture: &|index| cab_picture(&choices[index], amp, status),
        paint_face: &|ui, index, face| paint_cab(ui, &choices[index], amp, status, face),
        panel: &|ui, panel, index| {
            // The folder's card is a button: the panel stays on what plays
            let index = match choices[index] {
                CabChoice::Folder => rests_on(&cards)?,
                _ => index,
            };
            let about = panel::CabAbout {
                choice: &choices[index],
                card: &cards[index],
                amp,
                lane: open.lane,
                status,
                playing: now_playing,
            };
            panel::cab_panel(ui, panel, &about, open.opening());
            None
        },
    };
    let cabs = pedals.cabs.get();
    let clicked = show(ui, window, visible, slot, &listing, &cabs, now);
    if let Some(choice) = clicked.card.map(|index| &choices[index]) {
        pick_cabinet(pedals, open.lane, choice);
    }
}
