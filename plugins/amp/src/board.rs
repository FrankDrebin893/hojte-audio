//! The signal line under the strip: every block of the chain at full size in the order the
//! signal goes through them (the gate, the effects in front of the amps, the stack of the amp
//! lanes with their cabinets, the effects behind them), with couplers between the blocks that
//! stand side by side and patch cables into the head and out of the cabinet. A block is moved by
//! dragging it by its title: the others make room, and it lands in the nearest place it may
//! have.
//!
//! The chain is built on the line (#272): a plus appears in the gap the pointer is over and opens
//! the effects bank (`bank.rs`); a card dragged out of the bank opens a place in the nearest gap
//! and lands there when it is let go; the cross on a block's corner takes it out, its settings
//! kept. A chain with no blocks is two dashed places that say so, one on each side of the amps.
//!
//! The line is the chain model's (`slots::Chain`, kept with the parameters and saved with the
//! project) and its width follows it: a block keeps its size and the gap between two blocks is
//! always the same, so a longer chain is a wider line, which the window scales or scrolls
//! (`editor::Fit`). What lives in the window is only where the blocks are drawn while one is
//! held or gliding to its place.

use nih_plug_egui::egui::{vec2, Color32, Id, Painter, Pos2, Rect, Stroke, StrokeKind, Ui};
use suite_common::ui::{self, theme, BENCH_MARGIN, PLUG_Y};

use crate::bank::{self, Kept, Sheet};
use crate::editor::{
    Jacks, Pedals, LANE_CAB_GAP, LANE_CAB_WIDTH, LANE_HEAD_WIDTH, PEDAL_HEIGHT, PEDAL_TOP,
    PEDAL_WIDTH, STACK_HEIGHT, STACK_TOP,
};
use crate::order::Zone;
use crate::slots::{Block, Chain, EffectKind, StoredChain, MAX_AMPS, MAX_SLOTS};

/// The center divider gap on the floorboard between Pre-Amp and Post-Cab pedals
pub const STACK_WIDTH: f32 = 64.0;
/// The space between two neighbours of the floorboard
pub const GAP: f32 = 20.0;

// Share of its way to its place that a block making room goes in a second, were it to keep its speed
const GLIDE_PER_SECOND: f32 = 18.0;

/// The cross on a block's corner: its radius and how far in from the corner it stands
const CROSS_RADIUS: f32 = 13.0;
const CROSS_INSET: f32 = 24.0;
/// The plus of an empty side of the line
const SLOT_PLUS_RADIUS: f32 = 18.0;

/// One piece of the line: the gate that is always first, a block of the chain, the stack of
/// amp lanes that the blocks in front of the amps lead into, or a dashed place with no block in
/// it: the side of an empty chain, or where a block that is dragged in from the bank will stand
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Gate,
    Block(Block),
    Stack,
    /// `empty` for a side of a chain with no blocks, which invites one; otherwise the place
    /// made for a dragged card
    Slot {
        zone: Zone,
        empty: bool,
    },
}

/// What a piece is called while it is drawn and glides: the gate, the stack, one for each
/// slot, so a block that moves is the same piece after it, and the two dashed places
const KEYS: usize = 4 + MAX_SLOTS;

impl Piece {
    fn key(self) -> usize {
        match self {
            Piece::Gate => 0,
            Piece::Stack => 1,
            Piece::Block(block) => 2 + block.slot as usize,
            Piece::Slot { zone, .. } => 2 + MAX_SLOTS + usize::from(zone == Zone::Back),
        }
    }

    pub(crate) fn width(self) -> f32 {
        match self {
            Piece::Stack => STACK_WIDTH,
            Piece::Gate | Piece::Block(_) | Piece::Slot { .. } => PEDAL_WIDTH,
        }
    }

    /// Only a block of the chain is moved: the gate is always first, and the stack is where the
    /// amps are
    fn movable(self) -> bool {
        matches!(self, Piece::Block(_))
    }
}

/// A gap of the line a block can be put in: where the plus stands, and which place it is in the
/// chain
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gap {
    pub zone: Zone,
    /// Counted from 0 in its zone, as `Chain::add` takes it
    pub place: usize,
    /// The middle of the gap, from the left edge of the layer. A card dropped nearest to it
    /// lands here
    pub x: f32,
    /// The gap's reach, from the left edge of the layer: where the pointer is over it
    pub left: f32,
    pub right: f32,
    /// The gap is a dashed place of an empty side, which has a plus of its own
    pub slot: bool,
}

/// The pieces in signal order. The stack is `stack`th of them: the gate and the blocks in front
/// of the amps come before it, the blocks behind the cabinets after it
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pieces: Vec<Piece>,
    stack: usize,
}

impl Line {
    /// The line a chain makes. A chain with no blocks has a dashed place on each side of the amps
    pub(crate) fn of_chain(chain: &Chain) -> Line {
        let empty = chain.blocks().is_empty();
        let mut pieces = vec![Piece::Gate];
        if empty {
            pieces.push(Piece::Slot { zone: Zone::Front, empty });
        }
        pieces.extend(chain.front().iter().map(|&block| Piece::Block(block)));
        let stack = pieces.len();
        pieces.push(Piece::Stack);
        if empty {
            pieces.push(Piece::Slot { zone: Zone::Back, empty });
        }
        pieces.extend(chain.back().iter().map(|&block| Piece::Block(block)));
        Line { pieces, stack }
    }

    /// The width of the line's design layer: a margin at each end, every piece and a gap
    /// between each two
    pub(crate) fn width(&self) -> f32 {
        let pieces: f32 = self.pieces.iter().map(|piece| piece.width()).sum();
        2.0 * BENCH_MARGIN + pieces + GAP * (self.pieces.len() - 1) as f32
    }

    #[cfg(test)]
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // its tests draw, and run on Linux alone
    pub(crate) fn pieces_for_test(&self) -> &[Piece] {
        &self.pieces
    }

    /// The left edge of the piece at each place of the line, from the left edge of the layer
    #[cfg(test)]
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // its tests draw, and run on Linux alone
    pub(crate) fn places_for_test(&self) -> Vec<f32> {
        let lefts = self.places();
        self.pieces.iter().map(|piece| lefts[piece.key()]).collect()
    }

    /// The left edge of every piece (by `Piece::key`), from the left edge of the layer
    fn places(&self) -> [f32; KEYS] {
        let mut lefts = [0.0; KEYS];
        let mut x = BENCH_MARGIN;
        for piece in &self.pieces {
            lefts[piece.key()] = x;
            x += piece.width() + GAP;
        }
        lefts
    }

    /// Where `piece` stands as the chain counts it: its zone and its number in it
    fn zone_and_place(&self, piece: Piece) -> Option<(Zone, usize)> {
        let at = self.pieces.iter().position(|&other| other == piece)?;
        Some(if at < self.stack {
            (Zone::Front, at - 1)
        } else {
            (Zone::Back, at - self.stack - 1)
        })
    }

    /// Every gap a block can be put in, first to last: after the gate, after each block, either
    /// side of the stack and after the last piece. The dashed place of an empty side is its own
    /// gap, and the gaps beside it are not
    pub(crate) fn gaps(&self) -> Vec<Gap> {
        let lefts = self.places();
        let width = self.width();
        let mut gaps = Vec::new();
        for (at, &piece) in self.pieces.iter().enumerate() {
            let left = lefts[piece.key()];
            if let Piece::Slot { zone, .. } = piece {
                gaps.push(Gap {
                    zone,
                    place: 0,
                    x: left + piece.width() / 2.0,
                    left,
                    right: left + piece.width(),
                    slot: true,
                });
                continue;
            }
            let next = self.pieces.get(at + 1);
            if matches!(next, Some(Piece::Slot { .. })) {
                continue;
            }
            let (zone, place) =
                if at < self.stack { (Zone::Front, at) } else { (Zone::Back, at - self.stack) };
            let right = left + piece.width();
            let (end, x) = match next {
                Some(next) => (lefts[next.key()], right + GAP / 2.0),
                // The last gap is the margin: the plus stands as far in as it can without
                // leaving the layer
                None => (width, (right + GAP / 2.0).min(width - ui::PLUS_RADIUS - 1.0)),
            };
            gaps.push(Gap { zone, place, x, left: right, right: end, slot: false });
        }
        gaps
    }

    /// The gap a card of `kind` let go with its middle at `x` (from the left edge of the layer)
    /// lands in: of the gaps its kind may stand in, the one nearest there
    pub(crate) fn drop_target(&self, kind: EffectKind, x: f32) -> Option<Gap> {
        self.gaps()
            .into_iter()
            .filter(|gap| kind.can_be_in(gap.zone))
            .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
    }

    /// This line with a dashed place open in `gap`, for the blocks to make room round
    fn with_drop(&self, gap: Gap) -> Line {
        let place = Piece::Slot { zone: gap.zone, empty: false };
        let mut line = self.clone();
        if let Some(at) = line
            .pieces
            .iter()
            .position(|piece| matches!(piece, Piece::Slot { zone, .. } if *zone == gap.zone))
        {
            line.pieces[at] = place;
        } else {
            let at = match gap.zone {
                Zone::Front => 1 + gap.place,
                Zone::Back => self.stack + 1 + gap.place,
            };
            line.pieces.insert(at, place);
            if gap.zone == Zone::Front {
                line.stack += 1;
            }
        }
        line
    }

    /// Every line with `piece` in a place it may have, this one included, and the others as
    /// they follow each other now. None for a piece that is fixed
    fn moves(&self, piece: Piece) -> Vec<Line> {
        let (Piece::Block(block), Some(was)) =
            (piece, self.pieces.iter().position(|&other| other == piece))
        else {
            return Vec::new();
        };
        let mut others = self.pieces.clone();
        others.remove(was);
        // The stack is at this place among the others
        let stack = self.stack - usize::from(was < self.stack);

        let mut found = Vec::new();
        // Never in front of the gate
        for at in 1..=others.len() {
            let in_front = at <= stack;
            let zone = if in_front { Zone::Front } else { Zone::Back };
            if block.kind.can_be_in(zone) {
                let mut pieces = others.clone();
                pieces.insert(at, piece);
                found.push(Line { pieces, stack: stack + usize::from(in_front) });
            }
        }
        found
    }

    /// The line `piece` would land in if it were let go with its left edge at `left`: of the
    /// places it may have, the one nearest to there
    fn nearest(&self, piece: Piece, left: f32) -> Line {
        let distance = |line: &Line| (line.places()[piece.key()] - left).abs();
        self.moves(piece)
            .into_iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap_or_else(|| self.clone())
    }
}

/// The piece that is held by its title
#[derive(Clone, Copy)]
struct Held {
    piece: Piece,
    /// From the piece's left edge to where the pointer took it
    grip: f32,
    /// Its left edge, from the left edge of the layer
    left: f32,
}

/// What the window keeps of the line from frame to frame
#[derive(Clone)]
struct Board {
    held: Option<Held>,
    /// Where every piece is drawn now: they glide to their places
    lefts: [f32; KEYS],
    /// Which pieces were in the line the last time it was drawn: one that is new stands where it
    /// belongs at once
    present: [bool; KEYS],
    /// The gap whose plus was showing the last time the line was drawn, so that the pointer
    /// reaching for the plus, which is wider than the gap, does not lose it
    plus: Option<(Zone, usize)>,
}

/// The whole line under the strip, in the order `chain` holds, which a block that is dragged and
/// let go changes. `window` is the layer's top left corner (the line's own, scrolled by
/// `scroll`); `pedals` draws each piece. `sheet` is the effects bank if it is open: the line
/// opens it from a plus or a cross, and shows the place a card that is dragged out of it will
/// land in
#[allow(clippy::too_many_arguments)]
pub fn board(
    ui: &mut Ui,
    window: Pos2,
    visible_width: f32,
    pedals: &Pedals,
    chain: &StoredChain,
    sheet: &mut Option<Sheet>,
    scroll: f32,
    now: f64,
) {
    // Read every frame: a preset or the host may have changed it
    let current = chain.get();
    let line = Line::of_chain(&current);
    let board_x_offset = ((visible_width - line.width()) / 2.0).max(0.0);
    let board_window = window + vec2(board_x_offset - scroll, 0.0);
    let center_x = window.x + visible_width / 2.0;

    let id = Id::new("board");
    let mut board: Board = ui.data(|data| data.get_temp(id)).unwrap_or(Board {
        held: None,
        lefts: line.places(),
        present: [false; KEYS],
        plus: None,
    });
    let held = board.held.map(|held| held.piece);
    // A block that is held and was taken out of the chain meanwhile (a preset was loaded) is let go
    if held.is_some_and(|piece| !line.pieces.contains(&piece)) {
        board.held = None;
    }
    let held = board.held.map(|held| held.piece);

    // A card from the bank is being dragged: the gap it would land in, if it is over the line
    // and not over the sheet it came from
    let card = sheet.as_ref().and_then(|sheet| sheet.drag);
    let sheet_top = ui.max_rect().bottom() - bank::SHEET_HEIGHT - board_window.y;
    let target = card
        .filter(|card| card.pointer.y < sheet_top)
        .and_then(|card| line.drop_target(card.kind, card.pointer.x - board_x_offset + scroll));

    // The others stand where they would if the held piece were let go now, or where they make
    // room for the card
    let shown = match (board.held, target) {
        (Some(held), _) => line.nearest(held.piece, held.left),
        (None, Some(gap)) => line.with_drop(gap),
        (None, None) => line.clone(),
    };
    let places = shown.places();
    let step = (ui.input(|input| input.stable_dt) * GLIDE_PER_SECOND).min(1.0);
    let mut gliding = false;
    let mut present = [false; KEYS];
    for &piece in &shown.pieces {
        let key = piece.key();
        present[key] = true;
        if Some(piece) == held {
            continue;
        }
        let (at, to) = (&mut board.lefts[key], places[key]);
        if !board.present[key] || (to - *at).abs() < 0.5 {
            *at = to;
        } else {
            *at += (to - *at) * step;
            gliding = true;
        }
    }
    board.present = present;
    if gliding {
        ui.ctx().request_repaint();
    }

    // 1. Handcrafted dark-anodized & walnut floorboard deck centered below
    paint_floorboard_deck(ui.painter(), board_window, &shown, &board.lefts);

    // 2. Rear-routed orthogonal cables drawn BEFORE the credenza stack so vertical runs
    //    to Amp 2 pass cleanly behind the Mix Console Bar and walnut shelf
    let pre_jacks = pedals.stack_geometry(center_x, window.y + STACK_TOP);
    rear_cables(ui.painter(), board_window, &shown, &board.lefts, pre_jacks);

    // 3. Upper credenza stack (Amp Head(s), Cabinet(s), Walnut Shelf, Horizontal Mix Bar)
    let jacks = pedals.stack(ui, center_x, window.y + STACK_TOP);

    // 4. Floorboard pedals (held piece last so it floats above the others and the cables)
    let in_turn = shown
        .pieces
        .iter()
        .copied()
        .filter(|&piece| piece != Piece::Stack && Some(piece) != held)
        .chain(held);
    let full = current.blocks().len() >= MAX_SLOTS;
    let browsing = held.is_none() && card.is_none();
    let mut cabled = false;
    let mut changed = false;
    for piece in in_turn {
        if Some(piece) == held {
            signal(ui.painter(), board_window, &shown, &board.lefts, held, jacks);
            cabled = true;
        }
        let left = board.lefts[piece.key()];
        let mut rect = Rect::from_min_size(
            board_window + vec2(left, PEDAL_TOP),
            vec2(piece.width(), PEDAL_HEIGHT),
        );
        if Some(piece) == held {
            rect = ui::lifted(ui.painter(), rect);
        }
        let (face, grip_id) = match piece {
            Piece::Gate => (pedals.gate(ui, rect), None),
            Piece::Block(block) => {
                (pedals.block(ui, block, rect), Some(format!("block-{}", block.slot)))
            }
            Piece::Slot { zone, empty } => {
                if slot(ui, rect, zone, empty, full) {
                    open(sheet, (zone, 0), now, None);
                    changed = true;
                }
                continue;
            }
            Piece::Stack => continue,
        };
        let Some(grip_id) = grip_id.filter(|_| piece.movable()) else {
            continue;
        };

        let grip = ui::title_grip(ui, face, &grip_id);

        // The cross on the corner of the block the pointer is over takes it out, its values
        // kept in the bank
        if let (Piece::Block(block), true) = (piece, browsing && ui::pointer_over(ui, rect)) {
            ui.painter().rect_stroke(
                rect.expand(4.0),
                8.0,
                Stroke::new(2.5_f32, ui::BRASS),
                StrokeKind::Outside,
            );
            let cross = ui::cross_button(
                ui,
                rect.right_top() + vec2(-CROSS_INSET, CROSS_INSET),
                CROSS_RADIUS,
                &format!("block-{}", block.slot),
            );
            if cross.clicked() {
                if let Some((zone, place)) = line.zone_and_place(piece) {
                    if pedals.take_out(block.slot).is_some() {
                        let kept = Kept { kind: block.kind, zone, place };
                        open(sheet, (zone, place), now, Some(kept));
                        changed = true;
                    }
                }
                continue;
            }
        }

        if grip.drag_started() {
            // Where the button went down, not where the drag was noticed
            let from_global =
                ui.ctx().layer_transform_from_global(ui.layer_id()).unwrap_or_default();
            let taken = ui
                .input(|input| input.pointer.press_origin())
                .map_or(face.center().x, |pos| (from_global * pos).x);
            board.held = Some(Held { piece, grip: taken - rect.left(), left });
        }
        if let (Some(held), Some(pointer)) = (&mut board.held, grip.interact_pointer_pos()) {
            // Not over the gate and not out of the line
            let leftmost = BENCH_MARGIN + PEDAL_WIDTH + GAP;
            let rightmost = line.width() - BENCH_MARGIN - piece.width();
            held.left = (pointer.x - board_window.x - held.grip).clamp(leftmost, rightmost);
            board.lefts[piece.key()] = held.left;
        }
        if grip.drag_stopped() {
            if let (Some(held), Piece::Block(block)) = (board.held.take(), piece) {
                let landed = line.nearest(held.piece, held.left);
                if let Some((zone, place)) = landed.zone_and_place(held.piece) {
                    let mut moved = chain.get();
                    if moved.move_block(block.slot, zone, place).is_ok() && moved != chain.get() {
                        chain.put(moved);
                    }
                }
            }
        }
    }
    if !cabled {
        signal(ui.painter(), board_window, &shown, &board.lefts, held, jacks);
    }

    // The pluses, over the couplers: the one in the gap the pointer is over, and the one in the
    // gap the open bank adds to
    if !changed {
        let origin = sheet.as_ref().map(|sheet| sheet.from);
        let pointer_over = |gap: &Gap| {
            let zone = Rect::from_min_max(
                board_window + vec2(gap.left, PEDAL_TOP - 8.0),
                board_window + vec2(gap.right, PEDAL_TOP + PEDAL_HEIGHT),
            );
            ui::pointer_over(ui, zone)
        };
        let mut plus = None;
        for gap in line.gaps() {
            if gap.slot {
                // An empty side has its own plus
                continue;
            }
            let here = (gap.zone, gap.place);
            let opened_here = origin == Some(here);
            // The plus is wider than the gap: the pointer on the plus itself keeps it, but only
            // there, or it would hold itself up for ever
            let reaching = board.plus == Some(here)
                && ui::pointer_over(
                    ui,
                    Rect::from_center_size(
                        board_window + vec2(gap.x, PEDAL_TOP + PLUG_Y),
                        vec2(1.0, 1.0) * (2.0 * ui::PLUS_RADIUS + 8.0),
                    ),
                );
            let hot = reaching || (browsing && pointer_over(&gap));
            if !(hot && browsing) && !opened_here {
                continue;
            }
            plus = Some(here);
            // At the plug's height, or, while the bank stands over it, above the bank
            let plug = PEDAL_TOP + PLUG_Y;
            let lowest = if opened_here { sheet_top - 26.0 } else { plug };
            let center = board_window + vec2(gap.x, plug.min(lowest));
            if !full {
                let top = board_window.y + PEDAL_TOP - 4.0;
                ui::dashed_rule(
                    ui.painter(),
                    center.x,
                    top,
                    board_window.y + PEDAL_TOP + PEDAL_HEIGHT + 4.0,
                    ui::BRASS.gamma_multiply(0.8),
                );
            }
            let caption = if full { "All 16 slots in use" } else { "Add here" };
            let caption_x = center.x.min(board_window.x + line.width() - 70.0);
            ui::aside(
                ui.painter(),
                Pos2::new(caption_x, board_window.y + PEDAL_TOP - 20.0),
                caption,
                12.0,
            );
            let button = ui::plus_button(
                ui,
                center,
                ui::PLUS_RADIUS,
                &format!("{:?}{}", gap.zone, gap.place),
                !full,
            );
            if button.clicked() {
                open(sheet, here, now, None);
                changed = true;
            }
        }
        board.plus = plus;
    }
    // The plus over the amp shelf while fewer than MAX_AMPS are active
    if !changed && browsing && current.amps() < MAX_AMPS {
        let pair_w = LANE_HEAD_WIDTH + LANE_CAB_GAP + LANE_CAB_WIDTH;
        let stack = Rect::from_min_size(
            Pos2::new(center_x - pair_w / 2.0, window.y + STACK_TOP),
            vec2(pair_w, STACK_HEIGHT),
        );
        if ui::pointer_over(ui, stack) {
            let center = Pos2::new(stack.center().x - 80.0, stack.bottom() - 18.0);
            ui::center_label(
                ui.painter(),
                center + vec2(110.0, 0.0),
                &format!("Add amp ({} of {MAX_AMPS})", current.amps() + 1),
                15.0,
                theme::SILK,
            );
            if ui::plus_button(ui, center, ui::PLUS_RADIUS, "amp", true).clicked() {
                let mut more = chain.get();
                more.add_amp();
                chain.put(more);
                changed = true;
            }
        }
    }
    if changed {
        ui.ctx().request_repaint();
    }

    ui.data_mut(|data| data.insert_temp(id, board));
}

/// The bank is opened for `from`, or, if it is open, brought to that gap; `kept` is the block
/// that was just taken out
fn open(sheet: &mut Option<Sheet>, from: (Zone, usize), now: f64, kept: Option<Kept>) {
    *sheet = Some(match sheet.take() {
        Some(mut open) => {
            open.from = from;
            open.fresh = true;
            open.kept = kept;
            open
        }
        None => Sheet::opened(from, now, kept),
    });
}

/// A dashed place with no block in it, in `rect`. With `empty` it is a side of an empty chain and
/// invites a block, with a plus (`full` says why there is none); otherwise it is where a card from
/// the bank would land. True when the plus is clicked
fn slot(ui: &mut Ui, rect: Rect, zone: Zone, empty: bool, full: bool) -> bool {
    let painter = ui.painter();
    let ink = theme::SILK.gamma_multiply(0.45);
    ui::dashed_frame(painter, rect.shrink(2.0), ink);
    if !empty {
        painter.rect_filled(rect.shrink(2.0), 6.0, ui::BRASS.gamma_multiply(0.07));
        ui::aside(painter, rect.center_bottom() + vec2(0.0, -16.0), "Drop here", 12.0);
        return false;
    }
    let plus = rect.center() + vec2(0.0, -40.0);
    let (title, note) = match zone {
        Zone::Front => ("Add an effect", "Click, or drag one in"),
        Zone::Back => ("Or one after the amps", ""),
    };
    ui::center_label(
        painter,
        rect.center() + vec2(0.0, 12.0),
        title,
        14.0,
        theme::SILK.gamma_multiply(0.85),
    );
    if !note.is_empty() {
        ui::aside(painter, rect.center() + vec2(0.0, 40.0), note, 11.0);
    }
    ui::plus_button(ui, plus, SLOT_PLUS_RADIUS, &format!("slot-{zone:?}"), !full).clicked()
}

/// Paints what the floor of the window carries under the pedals: the pre/post divider bar. The
/// pedals stand on the window's own full-width floor (the studio wall's), with no box of their
/// own round them
fn paint_floorboard_deck(
    painter: &Painter,
    board_window: Pos2,
    _shown: &Line,
    lefts: &[f32; KEYS],
) {
    let top = board_window.y + PEDAL_TOP - 20.0;
    let bottom = board_window.y + PEDAL_TOP + PEDAL_HEIGHT + 20.0;

    // Brushed champagne-brass pre/post divider bar centered between Pre-Amp and Post-Cab sections
    let div_x = board_window.x + lefts[Piece::Stack.key()] + STACK_WIDTH / 2.0;
    let bar = Rect::from_min_max(
        Pos2::new(div_x - 2.5, top + 18.0),
        Pos2::new(div_x + 2.5, bottom - 18.0),
    );
    painter.rect_filled(bar, 2.0, Color32::from_rgb(192, 172, 142));
    painter.line_segment(
        [bar.left_top() + vec2(1.0, 2.0), bar.left_bottom() + vec2(1.0, -2.0)],
        Stroke::new(1.0_f32, Color32::from_rgb(236, 222, 198)),
    );
    for ry in [bar.top() + 5.0, bar.bottom() - 5.0] {
        painter.circle_filled(Pos2::new(div_x, ry), 2.0, Color32::from_rgb(44, 32, 24));
    }
}

fn swept_polyline(points: &[Pos2], radius: f32) -> Vec<Pos2> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(points.len() * 9);
    out.push(points[0]);
    for i in 1..points.len() - 1 {
        let prev = points[i - 1];
        let curr = points[i];
        let next = points[i + 1];
        let v1 = prev - curr;
        let v2 = next - curr;
        let l1 = v1.length();
        let l2 = v2.length();
        if l1 < 1.0 || l2 < 1.0 {
            out.push(curr);
            continue;
        }
        let r = radius.min(l1 * 0.45).min(l2 * 0.45);
        let p_in = curr + v1 / l1 * r;
        let p_out = curr + v2 / l2 * r;
        for step in 0..=8 {
            let t = step as f32 / 8.0;
            let u = 1.0 - t;
            let pt = Pos2::new(
                p_in.x * (u * u) + curr.x * (2.0 * u * t) + p_out.x * (t * t),
                p_in.y * (u * u) + curr.y * (2.0 * u * t) + p_out.y * (t * t),
            );
            out.push(pt);
        }
    }
    out.push(*points.last().unwrap());
    out
}

fn draw_braid_ticks(painter: &Painter, pts: &[Pos2], spacing: f32, half_w: f32, color: Color32) {
    let mut carry = 0.0_f32;
    let mut parity = false;
    for seg in pts.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        let d = b - a;
        let len = d.length();
        if len < 0.5 {
            continue;
        }
        let dir = d / len;
        let perp = vec2(-dir.y, dir.x);
        let mut t = spacing - carry;
        while t < len {
            let c = a + dir * t;
            let slant = if parity { dir * 1.1 } else { -dir * 1.1 };
            painter.line_segment(
                [c - perp * half_w - slant, c + perp * half_w + slant],
                Stroke::new(1.0_f32, color),
            );
            parity = !parity;
            t += spacing;
        }
        carry = (carry + len) % spacing;
    }
}

fn draw_swept_braided_cable(painter: &Painter, points: &[Pos2]) {
    // Generous 20pt minimum bend radius like tidy, properly dressed studio instrument cable
    let pts = swept_polyline(points, 20.0);
    // Feathered two-layer drop shadow (cable sits slightly off the wall & bench)
    let shadow_far: Vec<Pos2> = pts.iter().map(|&p| p + vec2(1.0, 3.5)).collect();
    painter.add(nih_plug_egui::egui::Shape::line(
        shadow_far,
        Stroke::new(9.0_f32, Color32::from_black_alpha(52)),
    ));
    let shadow_near: Vec<Pos2> = pts.iter().map(|&p| p + vec2(0.5, 2.2)).collect();
    painter.add(nih_plug_egui::egui::Shape::line(
        shadow_near,
        Stroke::new(6.8_f32, Color32::from_black_alpha(115)),
    ));
    // Matte dark-charcoal studio cable outer jacket
    painter.add(nih_plug_egui::egui::Shape::line(
        pts.clone(),
        Stroke::new(5.6_f32, Color32::from_rgb(24, 21, 19)),
    ));
    // Inner cylindrical charcoal-espresso braided core
    painter.add(nih_plug_egui::egui::Shape::line(
        pts.clone(),
        Stroke::new(3.4_f32, Color32::from_rgb(56, 50, 45)),
    ));
    // Subtle woven cloth-braid crosshatch texture along the jacket
    draw_braid_ticks(painter, &pts, 6.0, 1.5, Color32::from_rgba_unmultiplied(120, 108, 94, 48));
    // Soft diffused overhead specular sheen along top edge of cylinder
    let sheen: Vec<Pos2> = pts.iter().map(|&p| p + vec2(0.0, -1.1)).collect();
    painter.add(nih_plug_egui::egui::Shape::line(
        sheen,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(240, 228, 210, 56)),
    ));
}

fn draw_mic_return_cable(painter: &Painter, points: &[Pos2]) {
    // Slightly slimmer balanced studio mic/line cable (same tidy dark-charcoal studio loom)
    let pts = swept_polyline(points, 16.0);
    let shadow_far: Vec<Pos2> = pts.iter().map(|&p| p + vec2(0.8, 3.0)).collect();
    painter.add(nih_plug_egui::egui::Shape::line(
        shadow_far,
        Stroke::new(7.4_f32, Color32::from_black_alpha(48)),
    ));
    let shadow_near: Vec<Pos2> = pts.iter().map(|&p| p + vec2(0.4, 1.8)).collect();
    painter.add(nih_plug_egui::egui::Shape::line(
        shadow_near,
        Stroke::new(5.6_f32, Color32::from_black_alpha(105)),
    ));
    painter.add(nih_plug_egui::egui::Shape::line(
        pts.clone(),
        Stroke::new(4.6_f32, Color32::from_rgb(24, 21, 19)),
    ));
    painter.add(nih_plug_egui::egui::Shape::line(
        pts.clone(),
        Stroke::new(2.6_f32, Color32::from_rgb(52, 47, 43)),
    ));
    draw_braid_ticks(painter, &pts, 5.5, 1.2, Color32::from_rgba_unmultiplied(116, 104, 92, 42));
    let sheen: Vec<Pos2> = pts.iter().map(|&p| p + vec2(0.0, -0.9)).collect();
    painter.add(nih_plug_egui::egui::Shape::line(
        sheen,
        Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(238, 226, 208, 48)),
    ));
}

fn draw_steel_plug(painter: &Painter, at: Pos2, dx: f32, dy: f32) {
    let horiz = dx.abs() > dy.abs();
    // Rubber strain-relief boot tapering into the cable
    let strain_c = at + vec2(dx * 15.5, dy * 15.5);
    let strain_sz = if horiz { vec2(7.5, 6.2) } else { vec2(6.2, 7.5) };
    painter.rect_filled(
        Rect::from_center_size(strain_c + vec2(0.0, 2.0), strain_sz),
        2.0,
        Color32::from_black_alpha(85),
    );
    painter.rect_filled(
        Rect::from_center_size(strain_c, strain_sz),
        2.0,
        Color32::from_rgb(30, 26, 24),
    );
    // Pro black-anodized Neutrik-style connector barrel with satin-brass collar ring
    let barrel_c = at + vec2(dx * 8.0, dy * 8.0);
    let barrel_sz = if horiz { vec2(10.5, 8.2) } else { vec2(8.2, 10.5) };
    painter.rect_filled(
        Rect::from_center_size(barrel_c + vec2(0.0, 2.2), barrel_sz),
        2.2,
        Color32::from_black_alpha(110),
    );
    let barrel = Rect::from_center_size(barrel_c, barrel_sz);
    painter.rect_filled(barrel, 2.2, Color32::from_rgb(34, 30, 28));
    painter.rect_stroke(
        barrel,
        2.2,
        Stroke::new(0.9_f32, Color32::from_rgb(86, 78, 70)),
        StrokeKind::Inside,
    );
    // Satin-brass identification collar ring near the plug head
    let ring_c = at + vec2(dx * 4.8, dy * 4.8);
    let ring_sz = if horiz { vec2(2.4, 8.2) } else { vec2(8.2, 2.4) };
    painter.rect_filled(
        Rect::from_center_size(ring_c, ring_sz),
        0.5,
        Color32::from_rgb(196, 174, 138),
    );
    // Right-angle satin-brass plug cap seated cleanly on the jack
    painter.circle_filled(at + vec2(0.0, 1.8), 5.2, Color32::from_black_alpha(105));
    painter.circle_filled(at, 5.0, Color32::from_rgb(204, 186, 158));
    painter.circle_stroke(at, 5.0, Stroke::new(1.2_f32, Color32::from_rgb(36, 28, 22)));
    painter.circle_filled(
        at + vec2(-0.8, -0.8),
        2.0,
        Color32::from_rgba_unmultiplied(246, 236, 214, 140),
    );
}

fn draw_speaker_bridge(painter: &Painter, from: Pos2, to: Pos2) {
    // Heavy-gauge matte-black speaker jumper cable with machined brass/black pro plugs
    let shadow = [from + vec2(0.0, 2.8), to + vec2(0.0, 2.8)];
    painter.line_segment(shadow, Stroke::new(9.5_f32, Color32::from_black_alpha(110)));
    painter.line_segment([from, to], Stroke::new(6.8_f32, Color32::from_rgb(22, 19, 17)));
    painter.line_segment([from, to], Stroke::new(3.6_f32, Color32::from_rgb(54, 48, 43)));
    painter.line_segment(
        [from + vec2(0.0, -1.2), to + vec2(0.0, -1.2)],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(235, 222, 202, 55)),
    );
    // Machined horizontal connector barrels seated flush against head & cabinet
    for (x, dir) in [(from.x, 1.0), (to.x, -1.0)] {
        let barrel = Rect::from_center_size(Pos2::new(x + dir * 5.0, from.y), vec2(10.0, 8.6));
        painter.rect_filled(barrel, 2.0, Color32::from_rgb(36, 31, 28));
        painter.rect_stroke(
            barrel,
            2.0,
            Stroke::new(1.0_f32, Color32::from_rgb(176, 156, 126)),
            StrokeKind::Inside,
        );
        let collar = Rect::from_center_size(Pos2::new(x + dir * 2.0, from.y), vec2(2.4, 8.4));
        painter.rect_filled(collar, 0.5, Color32::from_rgb(196, 174, 138));
    }
}

fn draw_shelf_grommet(painter: &Painter, x: f32, shelf_top: f32, shelf_bottom: f32) {
    for y in [shelf_top + 1.2, shelf_bottom - 1.2] {
        let flange = Rect::from_center_size(Pos2::new(x, y), vec2(13.0, 3.8));
        painter.rect_filled(flange, 1.5, Color32::from_rgb(52, 44, 38));
        painter.rect_stroke(
            flange,
            1.5,
            Stroke::new(0.9_f32, Color32::from_rgb(186, 166, 134)),
            StrokeKind::Inside,
        );
    }
}

fn draw_cable_clip(painter: &Painter, at: Pos2) {
    // Tidy pro studio P-clip saddle clamp with brass mounting screw
    let clip = Rect::from_center_size(at, vec2(10.0, 11.0));
    painter.rect_filled(clip.translate(vec2(0.5, 1.8)), 2.5, Color32::from_black_alpha(90));
    painter.rect_filled(clip, 2.5, Color32::from_rgb(32, 28, 25));
    painter.rect_stroke(
        clip,
        2.5,
        Stroke::new(1.0_f32, Color32::from_rgb(138, 122, 102)),
        StrokeKind::Inside,
    );
    painter.circle_filled(at, 1.8, Color32::from_rgb(204, 184, 148));
    painter.circle_filled(at, 0.7, Color32::from_rgb(44, 34, 26));
}

/// Zero-crossing 4-stage architectural routing behind shelf & modular pod rail.
fn rear_cables(
    painter: &Painter,
    board_window: Pos2,
    shown: &Line,
    lefts: &[f32; KEYS],
    jacks: Jacks,
) {
    let plug_y = board_window.y + PEDAL_TOP + PLUG_Y;
    let deck_top = board_window.y + PEDAL_TOP - 20.0;
    let pod_bot = crate::editor::mix::pod_bottom(jacks.mix_bar);
    let bus_y = ((pod_bot + deck_top) * 0.5 + 10.0).round();
    let mic_ch_y = ((jacks.shelf_bottom + (jacks.mix_bar.top() + 8.0)) * 0.5).round();

    let before = shown.pieces[shown.stack - 1];
    let pre_x = board_window.x + lefts[before.key()] + before.width();
    let div_x = board_window.x + lefts[Piece::Stack.key()] + STACK_WIDTH * 0.5;
    let rise_x = (pre_x + div_x) * 0.5;

    let turn1_x = (jacks.vis_heads[0].left() - 28.0).min(jacks.mix_bar.left() - 24.0);
    let in_ch_y = if turn1_x > rise_x { bus_y - 8.0 } else { bus_y };
    let out_ch_y = if turn1_x > rise_x { bus_y + 8.0 } else { bus_y };

    // 1. Pre-amp Send -> Amp 1 IN (and clean Y-split -> Amp 2 IN in dual mode)
    draw_swept_braided_cable(
        painter,
        &[
            Pos2::new(pre_x, plug_y),
            Pos2::new(rise_x, plug_y),
            Pos2::new(rise_x, in_ch_y),
            Pos2::new(turn1_x, in_ch_y),
            Pos2::new(turn1_x, jacks.inputs[0].y),
            jacks.inputs[0],
        ],
    );
    if (rise_x - turn1_x).abs() > 260.0 {
        draw_cable_clip(painter, Pos2::new((rise_x + turn1_x) * 0.5, in_ch_y));
    }

    if jacks.lanes > 1 {
        let turn2_x = (jacks.vis_cabs[0].right() + jacks.vis_heads[1].left()) * 0.5;
        let (low_x, high_x) = if turn1_x <= rise_x { (turn1_x, rise_x) } else { (rise_x, turn1_x) };
        let junction = if turn2_x > low_x + 8.0 && turn2_x < high_x - 8.0 {
            let j = Pos2::new(turn2_x, in_ch_y);
            draw_swept_braided_cable(
                painter,
                &[j, Pos2::new(turn2_x, jacks.inputs[1].y), jacks.inputs[1]],
            );
            j
        } else {
            let split = Pos2::new(rise_x, in_ch_y);
            draw_swept_braided_cable(
                painter,
                &[
                    split,
                    Pos2::new(turn2_x, in_ch_y),
                    Pos2::new(turn2_x, jacks.inputs[1].y),
                    jacks.inputs[1],
                ],
            );
            split
        };
        // Machined champagne-brass T-junction / Y-splitter collar
        painter.circle_filled(junction, 6.0, Color32::from_rgb(40, 28, 22));
        painter.circle_filled(junction, 3.8, Color32::from_rgb(204, 186, 158));
        painter.circle_filled(junction, 1.5, Color32::from_rgb(28, 20, 16));
    }

    // 3. Cab(s) -> Shelf Grommet -> Open Mic Corridor -> Top-Edge XLR Ports
    let ports = crate::editor::mix::mic_return_ports(jacks.mix_bar, jacks.lanes > 1);
    for lane in 0..jacks.lanes {
        let vis_cab = jacks.vis_cabs[lane];
        if vis_cab != Rect::NOTHING {
            let cx = vis_cab.center().x;
            let port = ports[lane];
            draw_mic_return_cable(
                painter,
                &[
                    Pos2::new(cx, jacks.shelf_bottom),
                    Pos2::new(cx, mic_ch_y),
                    Pos2::new(port.x, mic_ch_y),
                    port,
                ],
            );
        }
    }

    // 4. Mixer Bottom OUT Collar -> Post-Cab First Pedal
    if let Some(&after) = shown.pieces.get(shown.stack + 1) {
        let post_x = board_window.x + lefts[after.key()];
        let drop_x = (div_x + post_x) * 0.5;
        draw_swept_braided_cable(
            painter,
            &[
                Pos2::new(jacks.output.x, pod_bot),
                Pos2::new(jacks.output.x, out_ch_y),
                Pos2::new(drop_x, out_ch_y),
                Pos2::new(drop_x, plug_y),
                Pos2::new(post_x, plug_y),
            ],
        );
        if (jacks.output.x - drop_x).abs() > 260.0 {
            draw_cable_clip(painter, Pos2::new((jacks.output.x + drop_x) * 0.5, out_ch_y));
        }
    }
}

/// Foreground couplers, amp input plugs, speaker bridges, and shelf pass-through grommets.
fn signal(
    painter: &Painter,
    board_window: Pos2,
    shown: &Line,
    lefts: &[f32; KEYS],
    held: Option<Piece>,
    jacks: Jacks,
) {
    let plug_y = board_window.y + PEDAL_TOP + PLUG_Y;
    let left_of = |piece: Piece| board_window.x + lefts[piece.key()];
    let right_of = |piece: Piece| left_of(piece) + piece.width();
    for pair in shown.pieces.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a == Piece::Stack || b == Piece::Stack || held == Some(a) || held == Some(b) {
            continue;
        }
        let (from, to) = (right_of(a), left_of(b));
        if (to - from - GAP).abs() < 1.0 {
            if matches!(a, Piece::Slot { .. }) || matches!(b, Piece::Slot { .. }) {
                painter.line_segment(
                    [Pos2::new(from, plug_y), Pos2::new(to, plug_y)],
                    Stroke::new(4.0_f32, theme::CABLE),
                );
            } else {
                ui::coupler(painter, from, to, plug_y);
            }
        }
    }

    let before = shown.pieces[shown.stack - 1];
    draw_steel_plug(painter, Pos2::new(right_of(before), plug_y), 1.0, 0.0);
    for lane in 0..jacks.lanes {
        let inp = jacks.inputs[lane];
        let vis_head = jacks.vis_heads[lane];
        let vis_cab = jacks.vis_cabs[lane];
        let entry_x = (vis_head.left() - 16.0).min(inp.x - 16.0);
        draw_swept_braided_cable(painter, &[Pos2::new(entry_x, inp.y), inp]);
        draw_steel_plug(painter, inp, -1.0, 0.0);

        if vis_head != Rect::NOTHING && vis_cab != Rect::NOTHING {
            // 2. Speaker Bridge Head -> Cab aligned to panel jack midline & flush to visible boxes
            let spk_y = inp.y.clamp(vis_cab.top() + 30.0, vis_cab.bottom() - 28.0);
            draw_speaker_bridge(
                painter,
                Pos2::new(vis_head.right() - 1.0, spk_y),
                Pos2::new(vis_cab.left() + 1.0, spk_y),
            );
            // Machined pewter shelf pass-through grommet directly under each cab
            draw_shelf_grommet(painter, vis_cab.center().x, jacks.shelf_top, jacks.shelf_bottom);
        }
    }
    let turn1_x = (jacks.vis_heads[0].left() - 28.0).min(jacks.mix_bar.left() - 24.0);
    draw_shelf_grommet(painter, turn1_x, jacks.shelf_top, jacks.shelf_bottom);
    if jacks.lanes > 1 {
        let turn2_x = (jacks.vis_cabs[0].right() + jacks.vis_heads[1].left()) * 0.5;
        draw_shelf_grommet(painter, turn2_x, jacks.shelf_top, jacks.shelf_bottom);
    }
    if let Some(&after) = shown.pieces.get(shown.stack + 1) {
        draw_steel_plug(painter, Pos2::new(left_of(after), plug_y), -1.0, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::order::{ChainOrder, Pedal};
    use crate::slots::EffectKind;

    fn default_line() -> Line {
        Line::of_chain(&Chain::default())
    }

    fn blocks(line: &Line) -> Vec<Block> {
        line.pieces
            .iter()
            .filter_map(|piece| if let Piece::Block(block) = piece { Some(*block) } else { None })
            .collect()
    }

    /// Every line that is `depth` moves away from `line`
    fn lines_after(line: &Line, depth: usize) -> Vec<Line> {
        let mut lines = vec![line.clone()];
        for _ in 0..depth {
            lines = lines
                .iter()
                .flat_map(|line| {
                    blocks(line).into_iter().flat_map(|block| line.moves(Piece::Block(block)))
                })
                .collect();
        }
        lines
    }

    /// A chain of sixteen blocks, as many in front of the amps as behind, with no more than
    /// `MAX_PER_KIND` of a kind
    fn full_chain() -> Chain {
        Chain::from_ids([
            "wah@12",
            "pitch@10",
            "fuzz@9",
            "comp@1",
            "comp@13",
            "drive@2",
            "eq@11",
            "phaser@4",
            "amp",
            "chorus@3",
            "chorus@14",
            "flanger@5",
            "tremolo@6",
            "delay@7",
            "delay@15",
            "reverb@8",
            "reverb@16",
        ])
    }

    #[test]
    fn test_the_line_of_a_project_from_before_is_the_old_board_with_the_cabinets_grown() {
        // The gate, the twelve pedals, the center divider and the gaps fill 2684 points
        let line = default_line();
        assert_eq!(line.pieces.len(), 14);
        assert_eq!(line.width(), 2684.0);
        let lefts = line.places();
        assert_eq!(lefts[Piece::Gate.key()], BENCH_MARGIN);
        for pair in line.pieces.windows(2) {
            assert_eq!(lefts[pair[0].key()] + pair[0].width() + GAP, lefts[pair[1].key()]);
        }
        let last = *line.pieces.last().unwrap();
        assert_eq!(lefts[last.key()] + last.width() + BENCH_MARGIN, line.width());
        // In the order the chain had: the gate, six in front, the stack, six behind
        assert_eq!(line.pieces[0], Piece::Gate);
        assert_eq!(line.pieces[line.stack], Piece::Stack);
        assert_eq!(line.stack, 7);
        // Every block is as wide as the next
        assert!(blocks(&line).iter().all(|&block| Piece::Block(block).width() == PEDAL_WIDTH));
    }

    #[test]
    fn test_the_line_follows_the_chain_and_a_block_keeps_its_size() {
        // With no blocks there is a dashed place on each side of the amps
        let empty = Line::of_chain(&Chain::empty());
        let (front, back) = (
            Piece::Slot { zone: Zone::Front, empty: true },
            Piece::Slot { zone: Zone::Back, empty: true },
        );
        assert_eq!(empty.pieces, [Piece::Gate, front, Piece::Stack, back]);
        let bare = 2.0 * BENCH_MARGIN + PEDAL_WIDTH + GAP + STACK_WIDTH;
        assert_eq!(empty.width(), bare + 2.0 * (PEDAL_WIDTH + GAP));
        // Each block adds one block and one gap, whichever side it stands on
        let full = Line::of_chain(&full_chain());
        assert_eq!(full.pieces.len(), 2 + 16);
        assert_eq!(full.width(), bare + 16.0 * (PEDAL_WIDTH + GAP));
        assert_eq!(full.stack, 1 + 8);
        // Sixteen blocks on sixteen slots: each has a place of its own to glide from
        let mut keys: Vec<usize> = full.pieces.iter().map(|piece| piece.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), full.pieces.len());
        assert!(keys.iter().all(|&key| key < KEYS));
    }

    #[test]
    fn test_no_move_breaks_the_rules() {
        // Every line that is two moves away from the default one
        let lines = lines_after(&default_line(), 2);
        assert!(lines.len() > 1000);
        for line in lines {
            assert_eq!(line.pieces[0], Piece::Gate, "{line:?}");
            assert_eq!(line.pieces[line.stack], Piece::Stack, "{line:?}");
            assert_eq!(line.pieces.iter().filter(|&&piece| piece == Piece::Stack).count(), 1);
            let mut slots: Vec<u8> = blocks(&line).iter().map(|block| block.slot).collect();
            slots.sort_unstable();
            assert_eq!(slots, (0..12).collect::<Vec<u8>>(), "{line:?}");
        }
    }

    #[test]
    fn test_the_line_is_the_chain_and_back_whatever_is_moved() {
        // Dropping a block where a move puts it makes the chain the line shows, slots and all
        let chain = Chain::default();
        for block in blocks(&default_line()) {
            for line in default_line().moves(Piece::Block(block)) {
                let (zone, place) = line.zone_and_place(Piece::Block(block)).unwrap();
                let mut moved = chain;
                assert!(moved.move_block(block.slot, zone, place).is_ok());
                assert_eq!(Line::of_chain(&moved), line);
            }
        }
        // And a second move from there, with the twelve-pedal view of the chain still legal
        for first in lines_after(&default_line(), 1).into_iter().step_by(7) {
            let mut chain_one = chain;
            if let Some(block) = blocks(&first).into_iter().next() {
                let (zone, place) = first.zone_and_place(Piece::Block(block)).unwrap();
                chain_one.move_block(block.slot, zone, place).unwrap();
            }
            for second in lines_after(&Line::of_chain(&chain_one), 1).into_iter().step_by(11) {
                let mut moved = chain_one;
                for block in blocks(&second) {
                    let (zone, place) = second.zone_and_place(Piece::Block(block)).unwrap();
                    if Line::of_chain(&moved).zone_and_place(Piece::Block(block))
                        != Some((zone, place))
                    {
                        moved.move_block(block.slot, zone, place).unwrap();
                        break;
                    }
                }
                let order = moved.order();
                assert_eq!(order.front().len() + order.back().len(), Pedal::ALL.len());
            }
        }
        assert_eq!(Chain::from_order(&ChainOrder::default()), Chain::default());
    }

    #[test]
    fn test_a_second_block_of_a_kind_is_a_piece_of_its_own_and_moves_with_its_slot() {
        let mut chain = Chain::default();
        let second = chain.add(EffectKind::Delay, Zone::Front, 0).unwrap();
        assert_ne!(second as usize, Pedal::Delay.index());
        let line = Line::of_chain(&chain);
        let own = Piece::Block(chain.block_on(second).unwrap());
        assert_eq!(line.pieces[1], own);
        assert_eq!(line.pieces.len(), 15);
        // Carried across the amps it lands behind them, and is still on its slot
        let landed = line.nearest(own, line.width());
        assert_eq!(*landed.pieces.last().unwrap(), own);
        let (zone, place) = landed.zone_and_place(own).unwrap();
        assert_eq!(zone, Zone::Back);
        let mut moved = chain;
        moved.move_block(second, zone, place).unwrap();
        assert_eq!(moved.back().last().map(|block| block.slot), Some(second));
    }

    #[test]
    fn test_fixed_pieces_have_no_moves() {
        let line = default_line();
        assert!(line.moves(Piece::Gate).is_empty());
        assert!(line.moves(Piece::Stack).is_empty());
        assert_eq!(line.nearest(Piece::Stack, 0.0), line);
        assert!(!Piece::Gate.movable() && !Piece::Stack.movable());
    }

    #[test]
    fn test_a_gate_block_stays_in_front_of_the_amps() {
        let mut chain = Chain::default();
        let slot = chain.add(EffectKind::Gate, Zone::Front, 0).unwrap();
        let line = Line::of_chain(&chain);
        let gate = Piece::Block(chain.block_on(slot).unwrap());
        for moved in line.moves(gate) {
            assert!(moved.pieces.iter().position(|&p| p == gate) < Some(moved.stack));
        }
        // As far right as it goes it is last in front, not behind the cabinet
        let landed = line.nearest(gate, line.width());
        assert_eq!(landed.pieces[landed.stack - 1], gate);
    }

    fn pedal_block(pedal: Pedal) -> Piece {
        Piece::Block(Block { slot: pedal.index() as u8, kind: EffectKind::of_pedal(pedal) })
    }

    #[test]
    fn test_a_block_lands_in_the_nearest_place_it_may_have() {
        let line = default_line();
        let places = line.places();
        // Let go where it stands, nothing moves
        for block in blocks(&line) {
            let piece = Piece::Block(block);
            assert_eq!(line.nearest(piece, places[piece.key()]), line);
        }
        let landing = |pedal: Pedal, left: f32| {
            let landed = line.nearest(pedal_block(pedal), left);
            (landed.zone_and_place(pedal_block(pedal)).unwrap(), landed.stack)
        };
        // The chorus across the amp to right behind the gate
        assert_eq!(landing(Pedal::Chorus, 0.0), ((Zone::Front, 0), 8));
        // The drive as far right as it goes: last behind the cabinet (#268)
        assert_eq!(landing(Pedal::Drive, line.width()), ((Zone::Back, 6), 6));
        // The reverb as far left as it goes: right behind the gate, in front of the amp
        assert_eq!(landing(Pedal::Reverb, 0.0), ((Zone::Front, 0), 8));
        // Just behind the cabinet is still possible
        assert_eq!(
            landing(Pedal::Reverb, places[pedal_block(Pedal::Chorus).key()]).0 .0,
            Zone::Back
        );
        // Right in front of the amp: the last place before it
        let landed = line.nearest(pedal_block(Pedal::Eq), places[Piece::Stack.key()]);
        assert_eq!(landed.pieces[landed.stack - 1], pedal_block(Pedal::Eq));
        // The wah as far left as it goes is first after the gate
        let landed = line.nearest(pedal_block(Pedal::Wah), 0.0);
        assert_eq!(landed.pieces[1], pedal_block(Pedal::Wah));
    }
}
