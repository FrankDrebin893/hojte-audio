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

use nih_plug_egui::egui::{
    vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Painter, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};
use suite_common::ui::{self, theme};

use crate::amp::model::{CabModel, FULL_RANGE_ID, SPEAKERS};
use crate::bank::{close_rect, sheet_button};
use crate::cab_stage::{CabLoader, CabStatus};
use crate::guide::{self, Gain, Size};
use crate::looks;
use crate::user_cab;
use crate::Amp;

/// How long it takes to rise, in seconds
const RISE_S: f64 = 0.2;
/// The space between the sheet's edge and the window's
const INSET: f32 = 20.0;
/// How tall the sheet stands once it has risen: the first lane's head stays in view above it
pub(crate) const SHEET_HEIGHT: f32 = 576.0;
const PAD: f32 = 24.0;
const HEADING_Y: f32 = 68.0;
const TITLE_SIZE: f32 = 32.0;
const NOTE_SIZE: f32 = 19.0;
const HEADING_SIZE: f32 = 26.0;
const NAME_SIZE: f32 = 30.0;
const WORDS_SIZE: f32 = 18.0;
const SENTENCE_SIZE: f32 = 22.0;
const PANEL_NAME_SIZE: f32 = 48.0;
const AXIS_SIZE: f32 = 18.0;

// The amps' columns: where each starts, how many cards one holds before it goes on beside itself
const AMP_COLUMN_X: [f32; 3] = [PAD, 380.0, 1060.0];
const AMP_COLUMN_ROWS: [usize; 3] = [6, 4, 6];
const AMP_CARD: Vec2 = vec2(324.0, 70.0);
const AMP_CARDS_TOP: f32 = 92.0;
const AMP_ROW_PITCH: f32 = 80.0;
const AMP_MINIATURE_WIDTH: f32 = 96.0;
/// Where the amps' cards end, from the sheet's left edge
const AMP_LIST_RIGHT: f32 = 1384.0;

// The cabinets' columns: one a size, then full range with the amp's own, then the player's files
const CAB_COLUMN_PITCH: f32 = 292.0;
const CAB_CARD: Vec2 = vec2(280.0, 74.0);
const CAB_CARDS_TOP: f32 = 100.0;
const CAB_ROW_PITCH: f32 = 84.0;
const CAB_MINIATURE_WIDTH: f32 = 52.0;
const EXTRA_X: f32 = 1192.0;
const EXTRA_WIDTH: f32 = 216.0;
const FILES_X: f32 = 1424.0;
const FILES_WIDTH: f32 = 232.0;
/// How many of the player's files show under the card that opens their folder
pub(crate) const FILE_ROWS: usize = 4;
/// Where the cabinets' cards and their scroll bar end, from the sheet's left edge
const CAB_LIST_RIGHT: f32 = FILES_X + FILES_WIDTH + 12.0;

/// The panel's width where there is room for it
const PANEL_WIDTH: f32 = 996.0;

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

/// The panel of a drawer on a sheet filling `sheet`: at its right edge, clear of the cards
pub(crate) fn panel_rect(sheet: Rect, what: What) -> Rect {
    let list_right = match what {
        What::Amp => AMP_LIST_RIGHT,
        What::Cabinet => CAB_LIST_RIGHT,
    };
    let left = (sheet.right() - PAD - PANEL_WIDTH).max(sheet.left() + list_right + 20.0);
    Rect::from_min_max(
        Pos2::new(left, sheet.top() + 56.0),
        Pos2::new(sheet.right() - PAD, sheet.bottom() - 12.0),
    )
}

/// Where the card of `amp` stands: in the column of its group, in the order of `guide::AMPS`
pub(crate) fn amp_card_rect(sheet: Rect, amp: Amp) -> Rect {
    let gain = guide::amp(amp).gain;
    let column = Gain::ALL.iter().position(|each| *each == gain).unwrap_or_default();
    let place = guide::AMPS
        .iter()
        .filter(|each| each.gain == gain)
        .position(|each| each.amp == amp)
        .unwrap_or_default();
    let (across, down) = (place / AMP_COLUMN_ROWS[column], place % AMP_COLUMN_ROWS[column]);
    Rect::from_min_size(
        sheet.min
            + vec2(
                AMP_COLUMN_X[column] + across as f32 * (AMP_CARD.x + 12.0),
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
        CabChoice::Own => at(EXTRA_X, CAB_CARDS_TOP + 92.0, vec2(EXTRA_WIDTH, 120.0)),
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

/// Where the button of the `index`th cabinet to try stands on the amps' panel
pub(crate) fn also_try_rect(panel: Rect, index: usize) -> Rect {
    Rect::from_min_size(panel.min + vec2(188.0 + index as f32 * 212.0, 444.0), vec2(200.0, 48.0))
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
    /// It is what plays on the lane the drawer is for: outlined in brass
    pub lit: bool,
    /// It does something and picks nothing: drawn as a button (`Open folder`)
    pub button: bool,
    /// Said when the pointer rests on it
    pub hint: Option<String>,
}

/// One drawer's contents: what `show` draws
pub(crate) struct Listing<'a> {
    pub title: &'a str,
    pub note: &'a str,
    pub cards: &'a [Card],
    /// Where each card stands on the sheet with the files moved `row` rows, if it is in view
    pub place: &'a dyn Fn(Rect, usize, usize) -> Option<Rect>,
    /// The columns' headings, each with where it starts from the sheet's left edge
    pub headings: &'a [(&'a str, f32)],
    /// The last row the wheel can bring to the top
    pub last_row: usize,
    /// With two amps a card says which of them plays it
    pub marks: bool,
    /// The miniature of card `index`: its size at full size, if the card has one
    pub face: &'a dyn Fn(usize) -> Option<Vec2>,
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
        let title_row = rect.top() + 32.0;
        let title = print(
            ui,
            Pos2::new(rect.left() + PAD, title_row),
            listing.title,
            theme::display(TITLE_SIZE),
            theme::SILK,
        );
        print(
            ui,
            Pos2::new(title.right() + 34.0, title_row + 1.0),
            listing.note,
            theme::mono(NOTE_SIZE),
            theme::SILK,
        );
        if sheet_button(ui, close_rect(rect), "drawer-close", "Close") {
            closed = true;
        }
        for (heading, x) in listing.headings {
            print_heading(ui, rect.min + vec2(*x, HEADING_Y), heading);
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
            let mut response =
                ui.interact(at, Id::new(("drawer-card", what as u8, index)), Sense::click());
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                pointed = Some(index);
            }
            if response.clicked() {
                clicked.card = Some(index);
            }
            if let Some(hint) = &card.hint {
                response = response.on_hover_text(hint);
            }
            let face = (listing.face)(index).map(|full| {
                let width = match what {
                    What::Amp => AMP_MINIATURE_WIDTH,
                    What::Cabinet => CAB_MINIATURE_WIDTH,
                };
                let size = vec2(width, width * full.y / full.x);
                let face = Rect::from_min_size(
                    Pos2::new(at.left() + 8.0, at.center().y - size.y / 2.0),
                    size,
                );
                (full, face)
            });
            paint_card(ui, at, card, face.map(|face| face.1), response.hovered(), listing.marks);
            if let Some((full, face)) = face {
                ui::miniature(
                    ui,
                    face,
                    full,
                    ("drawer-face", what as u8, lane, index),
                    |ui, face| (listing.paint_face)(ui, index, face),
                );
            }
        }
        let about = pointed.or_else(|| listing.cards.iter().position(|card| card.lit));
        let panel = panel_rect(rect, what);
        let painter = ui.painter();
        painter.rect_filled(panel, 12.0, theme::blend(theme::PANEL, theme::SILK, 0.07));
        painter.rect_stroke(
            panel,
            12.0,
            Stroke::new(2.0_f32, theme::CHROME_DARK),
            StrokeKind::Inside,
        );
        if let Some(about) = about {
            clicked.speaker = (listing.panel)(ui, panel, about);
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

/// Print from `left_center`, in one line
fn print(ui: &Ui, left_center: Pos2, text: &str, font: FontId, color: Color32) -> Rect {
    ui.painter().text(left_center, Align2::LEFT_CENTER, text, font, color)
}

/// A heading: brass capitals
fn print_heading(ui: &Ui, left_center: Pos2, text: &str) {
    print(ui, left_center, &text.to_uppercase(), theme::display(HEADING_SIZE), ui::BRASS);
}

/// A thin bar beside the files when there are more than show: where those on view stand
fn paint_scroll_bar(ui: &Ui, sheet: Rect, row: usize, last_row: usize) {
    let x = sheet.left() + FILES_X + FILES_WIDTH + 4.0;
    let track = Rect::from_min_max(
        Pos2::new(x, sheet.top() + CAB_CARDS_TOP + CAB_ROW_PITCH),
        Pos2::new(
            x + 6.0,
            sheet.top() + CAB_CARDS_TOP + FILE_ROWS as f32 * CAB_ROW_PITCH + CAB_CARD.y,
        ),
    );
    let rows = (last_row + FILE_ROWS) as f32;
    let thumb_height = track.height() * FILE_ROWS as f32 / rows;
    let top = track.top() + (track.height() - thumb_height) * row as f32 / last_row as f32;
    let painter = ui.painter();
    painter.rect_filled(track, 3.0, theme::SHADOW);
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(track.left(), top), vec2(track.width(), thumb_height)),
        3.0,
        ui::BRASS.gamma_multiply(0.7),
    );
}

/// A card: a plate with the miniature, if it has one, and beside it the name and its words. With
/// two amps a brass disc at the top right for each that plays it
fn paint_card(ui: &Ui, rect: Rect, card: &Card, face: Option<Rect>, hovered: bool, marks: bool) {
    let painter = ui.painter();
    if card.button {
        paint_button(painter, rect.shrink2(vec2(0.0, 12.0)), &card.name, hovered);
        return;
    }
    let radius = CornerRadius::same(12);
    let lift = if hovered { 0.12 } else { 0.07 };
    painter.rect_filled(rect, radius, theme::blend(theme::PANEL, theme::SILK, lift));
    let (width, color) = if card.lit {
        (5.0_f32, ui::BRASS)
    } else if hovered {
        (4.0, ui::BRASS.gamma_multiply(0.6))
    } else {
        (3.0, theme::CHROME_DARK)
    };
    painter.rect_stroke(rect, radius, Stroke::new(width, color), StrokeKind::Inside);
    let left = face.map_or(rect.left() + 16.0, |face| {
        // A light backing under the miniature, which is drawn in a layer above this one: a black
        // cabinet would not show on the dark card
        let backing = theme::blend(theme::PANEL, theme::SILK, 0.35);
        painter.rect_filled(face.expand(3.0), 6.0, backing);
        face.right() + 12.0
    });
    let name = card.name.to_uppercase();
    let (name_y, words_y) = (rect.center().y - 11.0, rect.center().y + 18.0);
    // The one tall card, the amp's own cabinet, has its print in its middle
    let (x, align) = if rect.height() > CAB_CARD.y {
        (rect.center().x, Align2::CENTER_CENTER)
    } else {
        (left, Align2::LEFT_CENTER)
    };
    let (name_font, words_font) = (theme::display(NAME_SIZE), theme::mono(WORDS_SIZE));
    painter.text(Pos2::new(x, name_y), align, name, name_font, theme::SILK);
    painter.text(Pos2::new(x, words_y), align, &card.words, words_font, ui::BRASS);
    if !marks {
        return;
    }
    let mut at = Pos2::new(rect.right() - 20.0, rect.top() + 20.0);
    for mark in card.marks.iter().rev() {
        painter.circle_filled(at, 11.0, ui::BRASS);
        let lane = mark.trim_start_matches("On Amp ");
        painter.text(at, Align2::CENTER_CENTER, lane, theme::mono(WORDS_SIZE), theme::PANEL);
        at.x -= 26.0;
    }
}

/// A chrome button with its label, as the sheet's Close is
fn paint_button(painter: &Painter, rect: Rect, label: &str, hovered: bool) {
    let fill = if hovered { theme::CHROME_SHINE } else { theme::CHROME_LIGHT };
    painter.rect_filled(rect, 5.0, fill);
    let edge = Stroke::new(2.0_f32, Color32::from_black_alpha(120));
    painter.rect_stroke(rect, 5.0, edge, StrokeKind::Inside);
    let label = label.to_uppercase();
    let font = theme::display(HEADING_SIZE);
    painter.text(rect.center(), Align2::CENTER_CENTER, label, font, theme::INK);
}

/// The name and the sentence at the top of a panel, from `left` on, and where they start
fn paint_about(ui: &Ui, panel: Rect, left: f32, name: &str, sentence: &str) {
    let name = name.to_uppercase();
    let at = Pos2::new(left, panel.top() + 44.0);
    print(ui, at, &name, theme::display(PANEL_NAME_SIZE), theme::SILK);
    let galley = ui.painter().layout(
        sentence.to_owned(),
        theme::mono(SENTENCE_SIZE),
        theme::SILK,
        panel.right() - left - PAD,
    );
    ui.painter().galley(Pos2::new(left, panel.top() + 84.0), galley, theme::SILK);
}

/// The lowest and highest frequency of a tone curve
const CURVE_HZ: [f32; 2] = [60.0, 10_000.0];
/// The level at a curve's top and at its foot
const CURVE_DB: [f32; 2] = [8.0, -30.0];
const CURVE_POINTS: usize = 64;

/// How far along a tone curve `freq_hz` stands, 0 to 1
fn curve_x(freq_hz: f32) -> f32 {
    (freq_hz / CURVE_HZ[0]).ln() / (CURVE_HZ[1] / CURVE_HZ[0]).ln()
}

/// The width of a tone curve's line
const CURVE_STROKE: f32 = 4.0;

/// The tone curve of a cabinet as it is designed, across `area`, far enough inside it that the
/// line drawn through the points stays in it
pub(crate) fn curve(model: &CabModel, area: Rect) -> Vec<Pos2> {
    let area = area.shrink(CURVE_STROKE);
    const RATE: f32 = 48_000.0;
    let ir = crate::cab::design_ir(model, RATE);
    (0..CURVE_POINTS)
        .map(|point| {
            let along = point as f32 / (CURVE_POINTS - 1) as f32;
            let freq_hz = CURVE_HZ[0] * (CURVE_HZ[1] / CURVE_HZ[0]).powf(along);
            let db = 20.0 * ir.magnitude(freq_hz, RATE).max(1e-6).log10();
            let down =
                (CURVE_DB[0] - db.clamp(CURVE_DB[1], CURVE_DB[0])) / (CURVE_DB[0] - CURVE_DB[1]);
            Pos2::new(area.left() + along * area.width(), area.top() + down * area.height())
        })
        .collect()
}

/// A dark window with the curve of `model` in brass, and of `behind` in grey behind it
fn paint_curve(ui: &Ui, area: Rect, model: &CabModel, behind: Option<&CabModel>) {
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, theme::blend(theme::PANEL, Color32::BLACK, 0.4));
    if let Some(behind) = behind {
        let grey = Stroke::new(CURVE_STROKE, theme::CHROME_DARK);
        painter.add(Shape::line(curve(behind, area), grey));
    }
    painter.add(Shape::line(curve(model, area), Stroke::new(CURVE_STROKE, ui::BRASS)));
}

/// The amps' panel: a large miniature, the name, a sentence, the three meters, the tone curve of
/// the amp's own cabinet and other cabinets to try, the one that plays on the lane outlined.
/// Returns the cabinet to try that was clicked
fn amp_panel(ui: &mut Ui, panel: Rect, amp: Amp, lane: usize, playing: &str) -> Option<usize> {
    let told = guide::amp(amp);
    let full = vec2(super::LANE_HEAD_WIDTH, super::LANE_HEIGHT);
    let face = Rect::from_min_size(panel.min + vec2(20.0, 20.0), full * (380.0 / full.x));
    ui::miniature(ui, face, full, ("drawer-panel-amp", lane), |ui, face| {
        paint_amp(ui, amp.index(), face)
    });
    paint_about(ui, panel, panel.left() + 424.0, amp.model().name, told.sentence);
    for (row, (label, value)) in told.meters.named().into_iter().enumerate() {
        let y = panel.top() + 276.0 + row as f32 * 40.0;
        print_heading(ui, Pos2::new(panel.left() + 28.0, y), label);
        for step in 0..10 {
            let at = Rect::from_min_size(
                Pos2::new(panel.left() + 152.0 + step as f32 * 30.0, y - 10.0),
                vec2(24.0, 20.0),
            );
            let color = if step < value {
                ui::BRASS
            } else {
                theme::blend(theme::PANEL, theme::SILK, 0.22)
            };
            ui.painter().rect_filled(at, 4.0, color);
        }
    }
    let curve_left = panel.left() + 524.0;
    print_heading(ui, Pos2::new(curve_left, panel.top() + 262.0), "Its cabinet: tone");
    let area = Rect::from_min_size(Pos2::new(curve_left, panel.top() + 286.0), vec2(428.0, 108.0));
    paint_curve(ui, area, &amp.model().cab, None);
    for (label, freq_hz) in [("low", 150.0), ("mid", 800.0), ("high", 4000.0)] {
        let at = Pos2::new(area.left() + curve_x(freq_hz) * area.width(), area.bottom() + 16.0);
        ui.painter().text(at, Align2::CENTER_CENTER, label, theme::mono(AXIS_SIZE), ui::BRASS);
    }
    print_heading(ui, Pos2::new(panel.left() + 28.0, panel.top() + 468.0), "Also try");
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
        let (width, color) = if playing == user_cab::speaker_choice(speaker) {
            (5.0_f32, ui::BRASS)
        } else if response.hovered() {
            (4.0, ui::BRASS.gamma_multiply(0.6))
        } else {
            (3.0, theme::CHROME_DARK)
        };
        ui.painter().rect_stroke(at, 12.0, Stroke::new(width, color), StrokeKind::Inside);
        ui.painter().text(
            at.center(),
            Align2::CENTER_CENTER,
            SPEAKERS[speaker].name,
            theme::display(HEADING_SIZE),
            theme::SILK,
        );
        if response.clicked() {
            tried = Some(speaker);
        }
    }
    tried
}

/// The cabinet a choice stands for, as it is designed: `None` for a file, which has no curve and
/// no sentence. `amp` is the lane's, whose own cabinet plays for a choice that is not there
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

/// What a sentence says about a built-in cabinet or the amp's own
fn cab_sentence(choice: &CabChoice, amp: Amp) -> Option<String> {
    match choice {
        CabChoice::Own => Some(format!("The one made for {}. Start here.", amp.model().name)),
        CabChoice::Speaker(speaker) => {
            guide::cab(SPEAKERS[*speaker].id).map(|told| told.sentence.to_owned())
        }
        _ => None,
    }
}

/// The cabinets' panel: a large miniature, the name and, unless it is a file of the player's, a
/// sentence and its tone curve with the cabinet playing now in grey behind it
#[allow(clippy::too_many_arguments)]
fn cab_panel(
    ui: &mut Ui,
    panel: Rect,
    choice: &CabChoice,
    name: &str,
    amp: Amp,
    lane: usize,
    status: CabStatus,
    playing: Option<&CabModel>,
) {
    let full = vec2(super::LANE_CAB_WIDTH, super::LANE_HEIGHT);
    let face = Rect::from_min_size(panel.min + vec2(20.0, 20.0), full * (190.0 / full.x));
    ui::miniature(ui, face, full, ("drawer-panel-cab", lane), |ui, face| {
        let mut style = *cab_face(choice, amp, status);
        style.plate_height = 0.0;
        ui::cabinet(ui, face, &style);
    });
    let sentence = cab_sentence(choice, amp);
    let text = sentence.as_deref().unwrap_or_default();
    paint_about(ui, panel, panel.left() + 244.0, name, text);
    let Some(model) = sentence.and(cab_model(choice, amp)) else {
        return;
    };
    // No grey curve of a file that plays, nor behind the card of the cabinet that plays itself
    // (which the lit card is not, when the chosen file is not there and the amp's own plays)
    let playing = playing.filter(|playing| *playing != model);
    let heading = if playing.is_some() { "Tone, against your cabinet now (grey)" } else { "Tone" };
    print_heading(ui, Pos2::new(panel.left() + 244.0, panel.top() + 220.0), heading);
    let area = Rect::from_min_max(
        Pos2::new(panel.left() + 28.0, panel.top() + 260.0),
        Pos2::new(panel.right() - 28.0, panel.top() + 460.0),
    );
    paint_curve(ui, area, model, playing);
    for (label, freq_hz, align) in [
        ("60 Hz", 60.0, Align2::LEFT_CENTER),
        ("500 Hz", 500.0, Align2::CENTER_CENTER),
        ("2 kHz", 2000.0, Align2::CENTER_CENTER),
        ("10 kHz", 10_000.0, Align2::RIGHT_CENTER),
    ] {
        let at = Pos2::new(area.left() + curve_x(freq_hz) * area.width(), area.bottom() + 18.0);
        ui.painter().text(at, align, label, theme::mono(AXIS_SIZE), ui::BRASS);
    }
}

/// The cards of the amps' drawer for `lane`: one for each amp, in the order of `Amp::ALL`, the
/// one that plays on the lane outlined and a mark for each lane an amp plays on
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
            button: false,
            hint: None,
        })
        .collect()
}

/// The look of the head the miniature on card `index` of the amps' drawer is drawn in
pub(super) fn amp_face(index: usize) -> &'static suite_common::ui::HeadStyle {
    &crate::looks::look(crate::Amp::ALL[index]).head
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
        format!("For Amp {} · point at one to read about it, click to play it", open.lane + 1);
    let heads = pedals.heads.get();
    let playing = chosen_of(pedals, open.lane);
    let headings: Vec<(&str, f32)> =
        Gain::ALL.iter().map(|gain| gain.title()).zip(AMP_COLUMN_X).collect();
    let listing = Listing {
        title: "AMPS",
        note: &note,
        cards: &cards,
        place: &|sheet, index, _| Some(amp_card_rect(sheet, Amp::ALL[index])),
        headings: &headings,
        last_row: 0,
        marks: params.amp2_on.value(),
        face: &|_| Some(vec2(super::LANE_HEAD_WIDTH, super::LANE_HEIGHT)),
        paint_face: &paint_amp,
        panel: &|ui, panel, index| amp_panel(ui, panel, Amp::ALL[index], open.lane, &playing),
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
/// each lane's cabinet is chosen as. The one that plays on the lane is outlined, and a card says
/// which lanes play it. A name is as the cabinet's nameplate shows it
pub(crate) fn cab_cards(
    choices: &[CabChoice],
    playing: &[String; 2],
    lane: usize,
    amp: Amp,
    loader: &CabLoader,
) -> Vec<Card> {
    choices
        .iter()
        .map(|choice| {
            let stored = choice.stored();
            let is_folder = *choice == CabChoice::Folder;
            let plays = |each: usize| !is_folder && playing[each] == stored;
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
    let note =
        format!("Cabinet for Amp {} · point at one to compare, click to play it", open.lane + 1);
    let status = if second { CabStatus::Fine } else { loader.status() };
    let mut headings: Vec<(&str, f32)> = Size::COLUMNS
        .iter()
        .enumerate()
        .map(|(column, size)| (size.title(), PAD + column as f32 * CAB_COLUMN_PITCH))
        .collect();
    if !second {
        headings.push(("Your files", FILES_X));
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
        // The built-in guitar cabinets are pictured; the rest of the cards are print
        face: &|index| match &choices[index] {
            CabChoice::Speaker(speaker) if SPEAKERS[*speaker].id != FULL_RANGE_ID => {
                Some(vec2(super::LANE_CAB_WIDTH, super::LANE_CAB_WIDTH))
            }
            _ => None,
        },
        paint_face: &|ui, index, face| {
            let mut style = *cab_face(&choices[index], amp, status);
            style.plate_height = 0.0;
            ui::cabinet(ui, face, &style);
        },
        panel: &|ui, panel, index| {
            // The folder's card is a button: the panel stays on what plays
            let index = match choices[index] {
                CabChoice::Folder => cards.iter().position(|card| card.lit)?,
                _ => index,
            };
            cab_panel(
                ui,
                panel,
                &choices[index],
                &cards[index].name,
                amp,
                open.lane,
                status,
                now_playing,
            );
            None
        },
    };
    let cabs = pedals.cabs.get();
    let clicked = show(ui, window, visible, slot, &listing, &cabs, now);
    if let Some(choice) = clicked.card.map(|index| &choices[index]) {
        pick_cabinet(pedals, open.lane, choice);
    }
}
