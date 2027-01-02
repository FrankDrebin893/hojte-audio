//! The pedals' drawer, which was the effects bank (#272): the sheet that rises from the bottom of
//! the window when a plus, a cross or the chevron on a pedal opens it, laid out as the drawers of
//! amps and cabinets are (`editor/drawer.rs`): a compact card for every pedal there is, in columns
//! by what it is for, and a large panel that reads about the one under the pointer. Pointing
//! changes the panel and never the sound. While it is open the rig slides up by `lift`, so that
//! the pedals stand in full view over it.
//!
//! Opened from a plus, a click on a card adds that pedal there; opened from a pedal, it puts the
//! card's pedal in that one's place, so one can be tried after another. Either way a card can be
//! dragged into a gap of the line (`board.rs` opens a place for it, and it lands there when it is
//! let go over the line). What is picked comes in switched on. A pedal taken out with its cross
//! opens the drawer with a note that its settings are kept, and an Undo.
//!
//! What the drawer keeps from frame to frame is a `Sheet`, held by the editor's `View`: `None` is
//! closed, so there is one at most. The surface itself is `suite_common::ui::sheet`. This file is
//! where things stand and what is done; `editor/drawer/pedals.rs` draws the cards and the panel.
//!
//! The chain it builds is the model's (`slots::Chain`). The Gate is the line's first piece and
//! always there, so it has no card.

use nih_plug_egui::egui::{vec2, Color32, CursorIcon, Id, Pos2, Rect, Sense, Shadow, Ui};
use suite_common::ui;

use crate::editor::drawer::{self, pedals as paint, Standing};
use crate::editor::{kind_look, Pedals, PEDAL_HEIGHT, PEDAL_TOP, PEDAL_WIDTH};
use crate::guide::{self, Use};
use crate::order::Zone;
use crate::slots::{Block, Chain, EffectKind, MAX_PER_KIND, MAX_SLOTS};

/// How tall the sheet stands once it has risen: as the other drawers
pub(crate) const SHEET_HEIGHT: f32 = drawer::SHEET_HEIGHT;
/// How long it takes to rise, in seconds, and the rig to slide up with it
const RISE_S: f64 = 0.2;
/// A press this soon after it began to rise, in seconds, is the second half of a double-click on
/// what opened it: the card that has risen under the pointer by then was not aimed at
const SETTLED_S: f64 = 0.4;
/// The space between the sheet's edge and the window's
const INSET: f32 = 20.0;
const PAD: f32 = 24.0;
/// How many cards there can be in a column: as few as leave every card `CARD_LEAST` wide
const ROWS: std::ops::RangeInclusive<usize> = 4..=7;
/// The widest a card gets
const CARD_WIDTH: f32 = 312.0;
/// The narrowest card that its words have room on
const CARD_LEAST: f32 = 230.0;
const CARDS_TOP: f32 = 92.0;
/// The height the rows share, each with `ROW_GAP` under it
const ROWS_HEIGHT: f32 = 482.0;
const ROW_GAP: f32 = 12.0;
/// The space between two columns of a group
const COLUMN_GAP: f32 = 12.0;
/// The space between two groups
const GROUP_GAP: f32 = 28.0;
const HEADING_Y: f32 = 73.0;
/// The widest the columns get together: with more of them the cards are narrower
const COLUMNS_MAX: f32 = 1480.0;
/// The widest the cards and the panel get together: as wide as the line with every slot taken, so
/// the sheet is full in the window that shows all of that
const CONTENTS_MAX: f32 = 3444.0;
/// The space between the cards and the panel
const PANEL_GAP: f32 = 32.0;
const CLOSE_SIZE: (f32, f32) = (108.0, 30.0);
const UNDO_SIZE: (f32, f32) = (84.0, 30.0);
/// The size of a card's pedal while it is dragged, as a share of a pedal on the line
const GHOST_SCALE: f32 = 0.5;
/// How far above the pointer it is held
const GHOST_LIFT: f32 = 90.0;
/// The space between the pedals' feet and the sheet while the rig is lifted
const FLOOR_SHOWN: f32 = 20.0;

/// The cards, in the order of the table's lines (`effects.rs`): one for each kind that is a pedal.
/// Where each stands is by its group and the order of `guide::PEDALS`
pub(crate) use crate::effects::CARDS;

/// How the cards stand: in columns, one or more for each group of `Use::ALL`, with as many rows as
/// it takes to keep them wide enough
#[derive(Clone, Copy, Debug)]
struct Grid {
    rows: usize,
    columns: [usize; Use::ALL.len()],
}

impl Grid {
    /// For groups of so many cards
    fn of(counts: [usize; Use::ALL.len()]) -> Grid {
        let with = |rows: usize| Grid { rows, columns: counts.map(|count| count.div_ceil(rows)) };
        ROWS.map(with).find(|grid| grid.card_width() >= CARD_LEAST).unwrap_or(with(*ROWS.end()))
    }

    /// For the pedals there are
    fn of_pedals() -> Grid {
        Grid::of(Use::ALL.map(|group| of_group(group).count()))
    }

    /// How many columns there are
    fn across(&self) -> usize {
        self.columns.iter().sum()
    }

    fn card_width(&self) -> f32 {
        let gaps = self.column_x(self.across() - 1, 0.0) - PAD;
        ((COLUMNS_MAX - gaps) / self.across() as f32).min(CARD_WIDTH)
    }

    /// Where column `index` begins, from the left edge of the sheet's contents, with cards `width`
    /// wide. Two groups are further apart than two columns of one
    fn column_x(&self, index: usize, width: f32) -> f32 {
        let begun = |group: &usize| self.columns[..*group].iter().sum::<usize>() <= index;
        let groups_before = (1..self.columns.len()).filter(begun).count() as f32;
        PAD + index as f32 * (width + COLUMN_GAP) + groups_before * (GROUP_GAP - COLUMN_GAP)
    }

    /// Where the columns of group number `group` begin and end
    fn group_x(&self, group: usize) -> [f32; 2] {
        let before = self.columns[..group].iter().sum::<usize>();
        let last = before + self.columns[group].max(1) - 1;
        let width = self.card_width();
        [self.column_x(before, width), self.column_x(last, width) + width]
    }

    /// Where the cards end
    fn right(&self) -> f32 {
        let width = self.card_width();
        self.column_x(self.across() - 1, width) + width
    }

    /// Where card number `place` of group number `group` stands on a sheet whose contents fill
    /// `sheet`
    fn card(&self, sheet: Rect, group: usize, place: usize) -> Rect {
        let across = self.columns[..group].iter().sum::<usize>() + place / self.rows;
        let pitch = ROWS_HEIGHT / self.rows as f32;
        let down = (place % self.rows) as f32 * pitch;
        let width = self.card_width();
        Rect::from_min_size(
            sheet.min + vec2(self.column_x(across, width), CARDS_TOP + down),
            vec2(width, pitch - ROW_GAP),
        )
    }
}

/// The pedals of `group`, in the order of their cards
fn of_group(group: Use) -> impl Iterator<Item = &'static guide::PedalGuide> {
    guide::PEDALS.iter().filter(move |guide| guide.group == group)
}

/// Where card number `index` of `CARDS` stands on a sheet whose contents fill `sheet`: in the
/// column of its group
pub(crate) fn card_rect(sheet: Rect, index: usize) -> Rect {
    let told = guide::pedal(CARDS[index]);
    let place = of_group(told.group).position(|each| each.kind == told.kind).unwrap_or_default();
    Grid::of_pedals().card(sheet, told.group as usize, place)
}

/// Where the cards of groups of `counts` would stand, to look at how more pedals will
#[cfg(test)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // what draws them runs on Linux alone
pub(crate) fn planned_rects(sheet: Rect, counts: [usize; Use::ALL.len()]) -> Vec<Rect> {
    let grid = Grid::of(counts);
    let of = |group: usize| (0..counts[group]).map(move |place| grid.card(sheet, group, place));
    (0..counts.len()).flat_map(of).collect()
}

/// What a sheet filling `sheet` has the cards and the panel on: the middle of it, in a window
/// wider than any line
pub(crate) fn contents_rect(sheet: Rect) -> Rect {
    let width = sheet.width().min(CONTENTS_MAX);
    Rect::from_center_size(sheet.center(), vec2(width, sheet.height()))
}

/// The panel beside the cards, on a sheet whose contents fill `sheet`
pub(crate) fn panel_rect(sheet: Rect) -> Rect {
    Rect::from_min_max(
        sheet.min + vec2(Grid::of_pedals().right() + PANEL_GAP, 62.0),
        Pos2::new(sheet.right() - PAD, sheet.bottom() - 14.0),
    )
}

/// The sheet's Close button
pub(crate) fn close_rect(sheet: Rect) -> Rect {
    Rect::from_center_size(
        Pos2::new(sheet.right() - PAD - CLOSE_SIZE.0 / 2.0, sheet.top() + 32.0),
        vec2(CLOSE_SIZE.0, CLOSE_SIZE.1),
    )
}

/// The sheet once it has risen, in a window `width` by `height` points at full size
#[cfg(test)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // its tests draw, and run on Linux alone
pub(crate) fn risen_rect(width: f32, height: f32) -> Rect {
    drawer::risen_rect(width, height)
}

/// The Undo button of the note in the sheet's header: beside Close, on its left
pub(crate) fn undo_rect(sheet: Rect) -> Rect {
    let close = close_rect(sheet);
    Rect::from_center_size(
        Pos2::new(close.left() - 16.0 - UNDO_SIZE.0 / 2.0, close.center().y),
        vec2(UNDO_SIZE.0, UNDO_SIZE.1),
    )
}

/// How far the rig is slid up in a window `height` points high while the drawer is open: as far as
/// puts the pedals' feet over the sheet. None of it in a window so high that they are there already
pub(crate) fn lift(height: f32) -> f32 {
    (PEDAL_TOP + PEDAL_HEIGHT + FLOOR_SHOWN - (height - SHEET_HEIGHT)).max(0.0)
}

/// `lift` on its way there or back, for a window that has the drawer `open` or not. Asks for a
/// repaint while it moves
pub(crate) fn lifted(ui: &Ui, height: f32, open: bool) -> f32 {
    let easing = nih_plug_egui::egui::emath::easing::quadratic_out;
    let id = Id::new("rig-lift");
    lift(height) * ui.ctx().animate_bool_with_time_and_easing(id, open, RISE_S as f32, easing)
}

/// A block that was taken out: what it was and where it stood, for the note and its Undo
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    pub kind: EffectKind,
    pub zone: Zone,
    pub place: usize,
}

/// A card being dragged: what it is and where the pointer is, in the layer's points
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drag {
    pub kind: EffectKind,
    pub pointer: Pos2,
}

/// The drawer while it is open
#[derive(Clone, Debug)]
pub(crate) struct Sheet {
    /// The gap a click on a card adds to: its zone and place in it
    pub from: (Zone, usize),
    /// The slot of the pedal whose place a click on a card gives to another, if the drawer was
    /// opened from one
    pub swap: Option<u8>,
    /// The pedal the panel reads about while the pointer is on no card and none is being swapped:
    /// the last one that was pointed at or picked
    pub about: Option<EffectKind>,
    /// When it began to rise, in seconds of the window's clock
    pub since: f64,
    /// It was opened or moved in this frame, which the click that did it must not close
    pub fresh: bool,
    /// The block that was taken out to open it, if one was
    pub kept: Option<Kept>,
    pub drag: Option<Drag>,
    /// The last press came within `SETTLED_S`, so nothing on a card comes of it
    pub too_soon: bool,
}

impl Sheet {
    pub(crate) fn opened(from: (Zone, usize), now: f64, kept: Option<Kept>) -> Sheet {
        Sheet {
            from,
            swap: None,
            about: None,
            since: now,
            fresh: true,
            kept,
            drag: None,
            too_soon: false,
        }
    }

    /// Where the sheet's top edge is, from the window's top, in a window `height` points high,
    /// `now` seconds in: it rises from below the window to `SHEET_HEIGHT` up from its bottom
    pub(crate) fn top(&self, height: f32, now: f64) -> f32 {
        height - SHEET_HEIGHT * rise(now - self.since)
    }
}

/// How far up the sheet is, 0 to 1, `elapsed` seconds after it began: it slows as it arrives
fn rise(elapsed: f64) -> f32 {
    let t = (elapsed / RISE_S).clamp(0.0, 1.0) as f32;
    1.0 - (1.0 - t) * (1.0 - t)
}

/// What a frame of the sheet asks the line to do
enum Action {
    Close,
    /// A card was clicked
    Pick(EffectKind),
    /// A card was let go with the pointer at this place
    Drop(EffectKind, Pos2),
    Undo(Kept),
}

/// Whether a click on the card of `kind` can do something: there is a slot for another, and the
/// chain has not the most it may of the kind. `swapped` is the pedal whose place it would take,
/// which needs no slot
fn can_pick(chain: &Chain, kind: EffectKind, swapped: Option<Block>) -> bool {
    match swapped {
        Some(block) => block.kind == kind || chain.count_of(kind) < MAX_PER_KIND,
        None => chain.blocks().len() < MAX_SLOTS && chain.count_of(kind) < MAX_PER_KIND,
    }
}

/// What the header says can be done
fn note(chain: &Chain, swapped: Option<Block>, kept: Option<Kept>) -> String {
    let in_use = chain.blocks().len();
    if let Some(kept) = kept {
        format!("{} is taken out. Its settings are kept.", kind_look(kept.kind).title)
    } else if let Some(block) = swapped {
        let title = kind_look(block.kind).title;
        format!("In place of {title}. Point at one to read about it, click to play it there.")
    } else if in_use >= MAX_SLOTS {
        format!("All {MAX_SLOTS} slots in use. Swap a pedal for another, or take one out.")
    } else {
        format!(
            "Point at one to read about it. Click to add it, or drag it into the chain. {in_use} \
             of {MAX_SLOTS} slots in use."
        )
    }
}

/// What the panel says beside the group of `kind`: how it stands in the chain, and whether it is
/// switched on. Nothing for a kind that is not there
fn status(
    chain: &Chain,
    kind: EffectKind,
    swapped: Option<Block>,
    is_on: impl Fn(Block) -> bool,
) -> Option<(String, bool)> {
    let here = swapped.filter(|block| block.kind == kind);
    let mut of_kind = chain.blocks().iter().copied().filter(|block| block.kind == kind);
    let first = of_kind.next()?;
    let on = here.map_or_else(|| is_on(first) || of_kind.any(&is_on), &is_on);
    let place = match chain.count_of(kind) {
        _ if here.is_some() => "in this place now",
        1 => "in your chain",
        _ => "twice in your chain",
    };
    Some((if on { place.to_owned() } else { format!("{place}, switched off") }, on))
}

/// Draws the drawer, if it is open, and does what is done on it. `window` is the layer's top left
/// corner, `visible` how much of the layer the window shows, `scroll` how far the line is scrolled
/// (a card is dropped where the line is, not where the window shows it) and `lifted` how far up
/// the rig stands
#[allow(clippy::too_many_arguments)]
pub(crate) fn show(
    ui: &mut Ui,
    window: Pos2,
    visible: f32,
    pedals: &Pedals,
    slot: &mut Option<Sheet>,
    scroll: f32,
    lifted: f32,
    now: f64,
) {
    let Some(sheet) = slot.as_mut() else {
        return;
    };
    let elapsed = now - sheet.since;
    if elapsed < RISE_S {
        ui.ctx().request_repaint();
    }
    let height = ui.max_rect().bottom() - window.y;
    let top = window.y + sheet.top(height, now);
    let rect = Rect::from_min_max(
        Pos2::new(window.x + INSET, top),
        Pos2::new(window.x + visible - INSET, top + SHEET_HEIGHT),
    );
    // Where the sheet stands once risen, which a card is dropped above
    let risen_top = window.y + height - SHEET_HEIGHT;
    let chain = pedals.chain();
    // The pedal it was opened from may be gone: a preset was loaded, or its cross was clicked
    let swapped = sheet.swap.and_then(|slot| chain.block_on(slot));
    sheet.swap = swapped.map(|block| block.slot);
    let full = chain.blocks().len() >= MAX_SLOTS;
    let fresh = std::mem::take(&mut sheet.fresh);
    if ui.input(|input| input.pointer.any_pressed()) {
        sheet.too_soon = elapsed < SETTLED_S;
    }
    let meant = !sheet.too_soon;
    let kept = sheet.kept;

    let mut action = None;
    let close = ui::sheet(ui, rect, "bank", fresh, |ui, rect| {
        if ui::key_button(ui, close_rect(rect), "bank-close", "Close", ui::Mark::Cross).clicked() {
            action = Some(Action::Close);
        }
        if let Some(kept) = kept {
            // What was taken out, and the way back
            if ui::key_button(ui, undo_rect(rect), "bank-undo", "Undo", ui::Mark::Back).clicked() {
                action = Some(Action::Undo(kept));
            }
        }
        let opening = Id::new(("pedals-opening", sheet.since.to_bits()));
        let rect = contents_rect(rect);
        let title_at = rect.min + vec2(PAD, 32.0);
        ui::sheet_title(ui.painter(), title_at, "Pedals", &note(&chain, swapped, kept), 36.0);
        let grid = Grid::of_pedals();
        for (number, group) in Use::ALL.into_iter().enumerate() {
            let [left, right] = grid.group_x(number).map(|x| rect.left() + x);
            let at = Pos2::new(left, rect.top() + HEADING_Y);
            drawer::print_column_heading(ui.painter(), at, group.title(), right);
        }

        // The cards. What is done on each first, so that it is known which one is read about
        let mut pointed = None;
        let cards = CARDS.map(|kind| {
            let live = can_pick(&chain, kind, swapped);
            // A card can be dragged into the chain only where there is a slot for it
            let addable = !full && chain.count_of(kind) < MAX_PER_KIND;
            let sense = match (live, addable) {
                (_, true) => Sense::click_and_drag(),
                (true, false) => Sense::click(),
                (false, false) => Sense::hover(),
            };
            let index = CARDS.iter().position(|each| *each == kind).unwrap_or_default();
            let at = card_rect(rect, index);
            let response = ui.interact(at, Id::new(("bank-card", kind.id())), sense);
            if response.hovered() {
                pointed = Some(kind);
            }
            if response.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if live && response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if let Some(pointer) = response.interact_pointer_pos().filter(|_| addable && meant) {
                if response.drag_started() || response.dragged() {
                    sheet.drag = Some(Drag { kind, pointer });
                }
                if response.drag_stopped() {
                    action = Some(Action::Drop(kind, pointer));
                }
            }
            if response.clicked() && meant {
                action = Some(Action::Pick(kind));
            }
            if !live && !full {
                response.clone().on_hover_text("Twice in your chain, the most there can be");
            }
            (kind, at, live, response)
        });

        // What the panel reads about: the card that is dragged or under the pointer, else the pedal
        // whose place is given to another, else the last one read about, else the first that the
        // chain has not
        let over = sheet.drag.map(|drag| drag.kind).or(pointed);
        sheet.about = over.or(sheet.about);
        let kind = over
            .or(swapped.map(|block| block.kind))
            .or(sheet.about)
            .or_else(|| {
                let mut guides = guide::PEDALS.iter().map(|guide| guide.kind);
                guides.find(|kind| chain.count_of(*kind) == 0)
            })
            .unwrap_or(guide::PEDALS[0].kind);
        for (each, at, live, response) in cards {
            let lamps: Vec<bool> = chain
                .blocks()
                .iter()
                .filter(|block| block.kind == each)
                .map(|block| pedals.is_on(*block))
                .collect();
            let stands = if swapped.is_some_and(|block| block.kind == each) {
                Standing::Lit
            } else if lamps.contains(&true) {
                Standing::Plays
            } else {
                Standing::Plain
            };
            // The one the panel reads about keeps its mark when the pointer has left it. The brass
            // line round the one that is swapped is mark enough
            let marked = each == kind && (response.hovered() || stands != Standing::Lit);
            let card = paint::PedalCard {
                kind: each,
                stands,
                lamps,
                dead: !live,
                carried: sheet.drag.is_some_and(|drag| drag.kind == each),
                pointed: drawer::pointed(ui, response.id, marked),
            };
            paint::paint_card(ui, at, &card);
        }
        let status = status(&chain, kind, swapped, |block| pedals.is_on(block));
        paint::paint_panel(ui, panel_rect(rect), &paint::About { kind, status }, opening);
    });

    // The pedal that follows the pointer, above everything
    if let Some(drag) = sheet.drag.filter(|_| action.is_none() && !close.escape) {
        let full = vec2(PEDAL_WIDTH, PEDAL_HEIGHT);
        // Held above the pointer, so that the place it opens in the line stays in view
        let at = drag.pointer - vec2(0.0, GHOST_LIFT);
        let at = Rect::from_center_size(at, full * GHOST_SCALE);
        ui::miniature(ui, at, full, "bank-ghost", |ui, face| {
            let color = Color32::from_black_alpha(150);
            let shadow = Shadow { offset: [0, 18], blur: 34, spread: 2, color };
            ui.painter().add(shadow.as_shape(face, 14.0));
            crate::editor::paint_miniature(ui, face, drag.kind, true, true);
        });
    }

    let line = crate::board::Line::of_chain(&chain);
    // A line narrower than the window is centred in it
    let line_left = window.x + ((visible - line.width()) / 2.0).max(0.0) - scroll;
    let mut edited = false;
    // Escape lets go of a card that is being dragged, and nothing else
    let let_go = close.escape && sheet.drag.is_some();
    match action {
        Some(Action::Pick(kind)) => {
            edited = match swapped {
                Some(block) if block.kind == kind => false,
                Some(block) => match pedals.swap(block.slot, kind) {
                    Some(new) => {
                        sheet.swap = Some(new.slot);
                        true
                    }
                    None => false,
                },
                None => {
                    let (zone, place) = sheet.from;
                    let added = pedals.pick(kind, zone, place).is_some();
                    if added {
                        sheet.from = (zone, place + 1);
                    }
                    added
                }
            };
        }
        Some(Action::Drop(kind, pointer)) => {
            sheet.drag = None;
            // Let go over the sheet it came from, it goes back
            if pointer.y < risen_top && !let_go {
                if let Some(gap) = line.drop_target(kind, pointer.x - line_left) {
                    if pedals.pick(kind, gap.zone, gap.place).is_some() {
                        sheet.from = (gap.zone, gap.place + 1);
                        edited = true;
                    }
                }
            }
            ui.ctx().request_repaint();
        }
        Some(Action::Undo(kept)) => {
            edited = pedals.put_in(kept.kind, kept.zone, kept.place).is_some();
        }
        Some(Action::Close) => {
            *slot = None;
            ui.ctx().request_repaint();
            return;
        }
        None => {}
    }
    if let_go {
        sheet.drag = None;
        ui.ctx().request_repaint();
    }
    if edited {
        sheet.kept = None;
        ui.ctx().request_repaint();
    }
    // The pedals over the sheet are what it is about: a knob turned or a pedal switched there is
    // not a click outside
    let row = Rect::from_min_size(
        Pos2::new(line_left, window.y - lifted + PEDAL_TOP),
        vec2(line.width(), PEDAL_HEIGHT),
    );
    let on_row = ui.input(|input| input.pointer.interact_pos()).is_some_and(|at| {
        let from_global = ui.ctx().layer_transform_from_global(ui.layer_id()).unwrap_or_default();
        row.contains(from_global * at) && (from_global * at).y < top
    });
    if (close.escape || (close.outside && !on_row)) && !edited && !let_go {
        *slot = None;
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{STRIP_MIN_WIDTH, WINDOW_HEIGHT, WINDOW_WIDTH};
    use EffectKind::*;

    fn chain_of(front: &[EffectKind]) -> Chain {
        let mut chain = Chain::empty();
        for (place, kind) in front.iter().enumerate() {
            chain.add(*kind, Zone::Front, place).unwrap();
        }
        chain
    }

    // Every card and the panel lie on the sheet, apart from each other and clear of Close, in the
    // window as it is, at its narrowest and wider
    #[test]
    fn test_every_card_and_the_panel_lie_on_the_sheet_apart_and_clear_of_close() {
        for width in [STRIP_MIN_WIDTH, WINDOW_WIDTH as f32, 3600.0] {
            let sheet = risen_rect(width, WINDOW_HEIGHT as f32);
            let on = contents_rect(sheet);
            let mut rects: Vec<Rect> = (0..CARDS.len()).map(|index| card_rect(on, index)).collect();
            rects.push(panel_rect(on));
            for (index, rect) in rects.iter().enumerate() {
                assert!(sheet.contains_rect(*rect), "{index}: {rect:?} off {sheet:?}");
                for other in rects[index + 1..].iter().chain([&close_rect(sheet)]) {
                    assert!(!rect.intersects(*other), "{index}: {rect:?} over {other:?}");
                }
            }
        }
    }

    // A column is a group of the guide's, and the cards in it follow the guide
    #[test]
    fn test_the_cards_stand_in_the_columns_of_their_groups() {
        let sheet = contents_rect(risen_rect(WINDOW_WIDTH as f32, WINDOW_HEIGHT as f32));
        let card = |kind| card_rect(sheet, CARDS.iter().position(|each| *each == kind).unwrap());
        for pair in guide::PEDALS.windows(2) {
            let (a, b) = (card(pair[0].kind), card(pair[1].kind));
            if pair[0].group == pair[1].group {
                assert!(a.right() < b.left() || a.bottom() < b.top(), "{:?}", pair[1].kind);
            } else {
                assert!(a.right() < b.left(), "{:?} begins no column", pair[1].kind);
            }
        }
    }

    // The cards keep to their room however many there are, apart from each other, each group in
    // columns of its own, and none so small that its name and words do not stand on it. The last
    // are 28, the most that are planned
    #[test]
    fn test_there_is_room_for_more_pedals_and_the_panel_keeps_its_own() {
        for counts in [[2, 4, 4, 2], [4, 4, 4, 2], [6, 4, 4, 6], [8, 7, 6, 7]] {
            let grid = Grid::of(counts);
            let rects = planned_rects(Rect::ZERO, counts);
            assert!(grid.right() <= PAD + COLUMNS_MAX + 0.01, "{counts:?}: {grid:?}");
            assert!(grid.card_width() >= CARD_LEAST, "{counts:?}: {grid:?}");
            for (index, rect) in rects.iter().enumerate() {
                assert!(rect.height() >= 54.0, "{counts:?}: {rect:?}");
                assert!(rect.bottom() <= SHEET_HEIGHT - 14.0, "{counts:?}: {rect:?}");
                for other in &rects[index + 1..] {
                    assert!(!rect.intersects(*other), "{counts:?}: {rect:?} over {other:?}");
                }
            }
            for group in 1..counts.len() {
                assert!(grid.group_x(group - 1)[1] < grid.group_x(group)[0], "{counts:?}");
            }
        }
        // As many rows as it takes and no more
        assert_eq!(Grid::of([2, 4, 4, 2]).rows, *ROWS.start());
    }

    #[test]
    fn test_the_rig_is_lifted_until_the_pedals_stand_over_the_sheet_and_no_further() {
        let feet = PEDAL_TOP + PEDAL_HEIGHT;
        for height in [WINDOW_HEIGHT as f32, 1200.0, 1400.0] {
            assert!(feet - lift(height) + FLOOR_SHOWN <= height - SHEET_HEIGHT + 0.01);
        }
        assert_eq!(lift(feet + FLOOR_SHOWN + SHEET_HEIGHT), 0.0);
        assert_eq!(lift(2400.0), 0.0, "a window that has room for both");
    }

    #[test]
    fn test_what_a_click_on_a_card_can_do() {
        let chain = chain_of(&[Drive, Drive, Comp]);
        let of = |place: usize| Some(chain.front()[place]);
        assert!(can_pick(&chain, Comp, None) && can_pick(&chain, Fuzz, None));
        assert!(!can_pick(&chain, Drive, None), "twice is the most");
        // A third Drive in the Comp's place is one too many; a Comp in a Drive's is not
        assert!(!can_pick(&chain, Drive, of(2)) && can_pick(&chain, Comp, of(0)));
        // The pedal that stands there is no fault to point at
        assert!(can_pick(&chain, Drive, of(0)));
    }

    #[test]
    fn test_the_panel_says_how_a_pedal_stands_in_the_chain() {
        let chain = chain_of(&[Drive, Drive, Comp]);
        let first_on = |block: Block| block == chain.front()[0];
        let of = |kind, swapped| status(&chain, kind, swapped, first_on);
        let says = |text: &str, on| Some((text.to_owned(), on));
        assert_eq!(of(Fuzz, None), None);
        assert_eq!(of(Comp, None), says("in your chain, switched off", false));
        assert_eq!(of(Drive, None), says("twice in your chain", true));
        // Of the one that is swapped it says how that one is
        assert_eq!(of(Drive, Some(chain.front()[0])), says("in this place now", true));
        let second = Some(chain.front()[1]);
        assert_eq!(of(Drive, second), says("in this place now, switched off", false));
    }

    #[test]
    fn test_the_header_says_what_can_be_done() {
        let chain = chain_of(&[Drive, Comp]);
        assert!(note(&chain, None, None).ends_with("2 of 16 slots in use."));
        assert!(note(&chain, Some(chain.front()[0]), None).starts_with("In place of Drive."));
        let kept = Kept { kind: Comp, zone: Zone::Front, place: 1 };
        assert!(note(&chain, None, Some(kept)).starts_with("Comp is taken out."));
    }
}
