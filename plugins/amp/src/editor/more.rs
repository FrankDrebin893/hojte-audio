use super::*;
use crate::slots::MAX_SLOTS;
use nih_plug_egui::egui::{CornerRadius, Painter, Stroke, StrokeKind};

// The More side of a pedal (#480, the plate picked on the issue): a pedal whose kind has a More
// list wears a small icon at the foot of its face, left of the footswitch. A click on it raises
// a plate over the lower part of the face, in the pedal's own paint, with the More knobs on it;
// the knobs above it and the footswitch stay in sight and in reach, and the icon, which stays
// where it was and lights, takes the plate down again. A pedal with no More list has no icon, so
// the pedals of today look as they did. Every place is from the pedal's top centre (`face.center_top()`)

/// Which of a pedal's two views the window shows. Not a parameter and not stored: it is what the
/// window shows, like a scroll position, so every pedal opens on its face
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PedalView {
    Face,
    More,
}

/// The icon: a small round button of three dots, left of the footswitch (`PEDAL_SWITCH`)
pub(crate) const MORE_ICON: Vec2 = vec2(-57.0, 273.0);
const MORE_ICON_RADIUS: f32 = 11.0;
/// The side of the icon's hit area: wider than the icon, so that at the least zoom
/// (`MIN_ZOOM`, 0.45) it is still about 21 pixels across. It stands inside the pedal
pub(crate) const MORE_ICON_HIT: f32 = 48.0;
/// The top of the plate, down the face: over the Level knob of a trio and the lower knob of a
/// diagonal pair, under the upper knobs
const MORE_PLATE_TOP: f32 = 142.0;
/// The bottom of the plate, down the face: over the footswitch's row, which it clears
const MORE_PLATE_BOTTOM: f32 = 247.0;
/// How far the plate stands either side of the middle (the face is 90 either side)
const MORE_PLATE_HALF: f32 = 84.0;
/// The radius of the plate's corners
const MORE_PLATE_CORNER: f32 = 7.0;
/// The middle of the knobs' row: the tape under a knob (`ui::knob_caption_reach`) ends on the
/// plate, and the plate starts under the tapes of a trio's upper knobs
const MORE_KNOBS_Y: f32 = 175.0;
/// How far apart the knobs stand (three of the trio's size and their scales fit the plate)
const MORE_KNOB_PITCH: f32 = 52.0;
/// The knobs that fit the plate. The Reverb's fourth control, its voicing (#731), is not on it
/// until its new plate is picked (the issue's second milestone): the host's list of parameters
/// has it
pub(crate) const MORE_PLATE_KNOBS: usize = 3;
/// The radius of a knob of the plate
pub(crate) const MORE_KNOB_RADIUS: f32 = 15.0;

/// What a pedal's More list is: how many of a slot's More values a kind uses, what each is
/// called, and which of them are not a knob but a row of positions (`steps`: their labels, none
/// for a knob). The window is given `SHIPPED`; a test gives it a list for a kind that has none,
/// to draw the whole of the pattern
#[derive(Clone, Copy)]
pub(crate) struct MoreLists {
    pub count: fn(EffectKind) -> usize,
    pub caption: fn(EffectKind, usize) -> &'static str,
    pub steps: fn(EffectKind, usize) -> &'static [&'static str],
}

/// The lists the plugin ships: each kind's own (`EffectKind::more_count`). Each pedal's issue
/// names the controls of its list here: the Drive's one is its voicing (#481)
pub(crate) const SHIPPED: MoreLists =
    MoreLists { count: EffectKind::more_count, caption: shipped_caption, steps: shipped_steps };

fn shipped_caption(kind: EffectKind, index: usize) -> &'static str {
    match (kind, index) {
        (EffectKind::Drive | EffectKind::Fuzz, _) => "Voicing",
        // The Comp's parallel mix (#730)
        (EffectKind::Comp, _) => "Blend",
        // The EQ's cuts (#482)
        (EffectKind::Eq, 0) => "Low cut",
        (EffectKind::Eq, 1) => "High cut",
        // The Gate's (always first, or on a slot of its own)
        (EffectKind::Gate, 0) => "Hum",
        (EffectKind::Gate, 1) => "Listen",
        (EffectKind::Gate, 2) => "Floor",
        // The Delay's (#602)
        // Shorter than the EQ's: three knobs stand 52 apart and "Low cut" beside "High cut"
        // would touch
        (EffectKind::Delay, 0) => "Lo cut",
        (EffectKind::Delay, 1) => "Hi cut",
        (EffectKind::Delay, 2) => "Ducker",
        // The Reverb's tail (#603): short for the same reason as the Delay's
        (EffectKind::Reverb, 0) => "Pre-dly",
        (EffectKind::Reverb, 1) => "Lo cut",
        (EffectKind::Reverb, 2) => "Hi cut",
        (EffectKind::Distortion | EffectKind::Buzzsaw, _) => "Tight",
        (EffectKind::RingMod, 0) => "Sweep",
        (EffectKind::RingMod, 1) => "Speed",
        (EffectKind::Bitcrusher, 0) => "Sputter",
        (EffectKind::Bitcrusher, 1) => "Hi cut",
        _ => "More",
    }
}

/// The pedal's own parameter that a More knob of the plate stands for, where the pedal has one
/// that is a knob (the Drive's and the Fuzz's voicing are rows of positions and have none): it is what the knob
/// of a pedal's own slot turns, and what a slot's knob reads its value as (`Off`, 0.0 to 10.0). The
/// Distortion and the Buzzsaw have no slot of their own, so theirs is only read: Tight is told as
/// the Comp's Blend is
fn own_knob(params: &GuitarAmpParams, kind: EffectKind, index: usize) -> Option<&FloatParam> {
    match (kind, index) {
        (EffectKind::Comp | EffectKind::Distortion | EffectKind::Buzzsaw, 0) => {
            Some(&params.comp_blend)
        }
        (EffectKind::Eq, 0) => Some(&params.eq_low_cut),
        (EffectKind::Eq, 1) => Some(&params.eq_high_cut),
        (EffectKind::Gate, 0) => Some(&params.gate_hum),
        (EffectKind::Gate, 1) => Some(&params.gate_listen),
        (EffectKind::Gate, 2) => Some(&params.gate_floor),
        (EffectKind::Delay, 0) => Some(&params.delay_low_cut),
        (EffectKind::Delay, 1) => Some(&params.delay_high_cut),
        (EffectKind::Delay, 2) => Some(&params.delay_duck),
        (EffectKind::Reverb, 0) => Some(&params.reverb_pre_delay),
        (EffectKind::Reverb, 1) => Some(&params.reverb_low_cut),
        (EffectKind::Reverb, 2) => Some(&params.reverb_high_cut),
        _ => None,
    }
}

/// What a More knob of a pedal that only plays from a slot reads: a number of something, or `Off`
/// and 0.1 to 10.0, as the More knobs of the other pedals do
fn told(kind: EffectKind, index: usize) -> fn(f32) -> String {
    match (kind, index) {
        (EffectKind::RingMod, 1) => |dial| format!("{:.1} Hz", ring_mod::speed_hz(dial)),
        _ => |dial| match format!("{:.1}", dial * 10.0) {
            none if none == "0.0" => "Off".to_owned(),
            tenths => tenths,
        },
    }
}

/// The Drive's and the Fuzz's voicing: the positions in the order of `DriveVoicing` and `FuzzVoicing`, whose normalized values
/// (0, 0.5 and 1.0) are what a position holds on the pedal's own parameter and in a slot's More 1
fn shipped_steps(kind: EffectKind, _: usize) -> &'static [&'static str] {
    match kind {
        EffectKind::Drive => &["Soft", "Hard", "Asym"],
        // The Fuzz's voicing (#483): the positions in the order of `FuzzVoicing`
        EffectKind::Fuzz => &["Smooth", "Gated", "Wide open"],
        _ => &[],
    }
}

/// Where the title of a row of positions stands, down from the pedal's top centre (a list with a
/// row is made of that one alone, and the row fills the plate)
const MORE_STEPS_TITLE_Y: f32 = 160.0;
/// Where the lamps of a row of positions stand, under its title
const MORE_STEPS_LAMP_Y: f32 = 181.0;
/// Where the push buttons of a row of positions stand, under its lamps
const MORE_STEPS_BUTTON_Y: f32 = 203.0;
/// Where the labels of a row of positions stand, under its buttons
const MORE_STEPS_LABEL_Y: f32 = 227.0;
/// How far apart the positions of a row stand
const MORE_STEPS_PITCH: f32 = 52.0;
/// How many positions of a row fit the plate
pub(crate) const MORE_STEPS_MAX: usize = 3;

/// Where the `count` positions of a row stand, about the plate's middle
pub(crate) fn step_places(count: usize) -> Vec<f32> {
    let first = -MORE_STEPS_PITCH * (count as f32 - 1.0) / 2.0;
    (0..count).map(|index| first + MORE_STEPS_PITCH * index as f32).collect()
}

/// Where the button of position `index` in a row of `count` stands, from the pedal's top centre
pub(crate) fn step_button(index: usize, count: usize) -> Vec2 {
    vec2(step_places(count)[index], MORE_STEPS_BUTTON_Y)
}

/// The position a normalized value holds in a row of `count`: the nearest. A row's positions
/// are evenly spread over 0.0 to 1.0, so that the pedal's own stepped parameter and a slot's
/// More value hold a position as the same number
pub(crate) fn step_of(normalized: f32, count: usize) -> usize {
    (normalized.clamp(0.0, 1.0) * (count - 1) as f32).round() as usize
}

/// The normalized value of position `step` in a row of `count`
pub(crate) fn step_value(step: usize, count: usize) -> f32 {
    step as f32 / (count - 1) as f32
}

/// The place the gate that is always first has among the views, after the chain's slots: it is on
/// no slot, but has a More side like a pedal's own
pub(crate) const GATE_SLOT: u8 = MAX_SLOTS as u8;

/// The views the window shows of its pedals, by slot: a bit for each slot that shows its More side.
/// Held by the window for the session and never stored (`View::views`)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Views(u32);

impl Views {
    pub(crate) fn of(self, slot: u8) -> PedalView {
        if self.0 >> slot & 1 == 1 {
            PedalView::More
        } else {
            PedalView::Face
        }
    }

    pub(crate) fn turned(self, slot: u8) -> Views {
        Views(self.0 ^ (1 << slot))
    }

    /// Only the slots in the chain keep a view: a pedal taken out, or another put on its slot,
    /// opens on its face
    pub(crate) fn kept_for(self, chain: &Chain) -> Views {
        // The gate that is always first is never taken out: its view stays
        let held =
            chain.blocks().iter().fold(1_u32 << GATE_SLOT, |bits, block| bits | 1 << block.slot);
        Views(self.0 & held)
    }
}

/// The icon's hit area for a pedal whose top centre is `top`
pub(crate) fn icon_hit(top: Pos2) -> Rect {
    Rect::from_center_size(top + MORE_ICON, Vec2::splat(MORE_ICON_HIT))
}

/// The plate over the face of the pedal whose top centre is `top`
pub(crate) fn plate_rect(top: Pos2) -> Rect {
    Rect::from_min_max(
        top + vec2(-MORE_PLATE_HALF, MORE_PLATE_TOP),
        top + vec2(MORE_PLATE_HALF, MORE_PLATE_BOTTOM),
    )
}

/// Where the `count` knobs of the plate stand, in a row about the middle
pub(crate) fn knob_places(count: usize) -> Vec<Vec2> {
    let first = -MORE_KNOB_PITCH * (count as f32 - 1.0) / 2.0;
    (0..count).map(|index| vec2(first + MORE_KNOB_PITCH * index as f32, MORE_KNOBS_Y)).collect()
}

/// The icon at `center`, lit while the More side is showing
pub(crate) fn paint_icon(
    painter: &Painter,
    center: Pos2,
    paint: Color32,
    lit: bool,
    hovered: bool,
) {
    let rim = theme::blend(paint, theme::SILK, 0.55);
    painter.circle_filled(
        center,
        MORE_ICON_RADIUS,
        Color32::from_black_alpha(if hovered { 170 } else { 125 }),
    );
    painter.circle_stroke(
        center,
        MORE_ICON_RADIUS,
        Stroke::new(1.4_f32, if lit { ui::BRASS } else { rim }),
    );
    let dot = if lit { ui::BRASS } else { theme::SILK };
    for step in [-1.0_f32, 0.0, 1.0] {
        painter.circle_filled(center + vec2(5.6 * step, 0.0), 1.9, dot);
    }
}

/// The plate in the pedal's own paint: the paint taken toward black, a lit lip along its top
/// edge and a shadow above it,
fn paint_plate(painter: &Painter, plate: Rect, paint: Color32) {
    let corner = CornerRadius::same(MORE_PLATE_CORNER as u8);
    painter.rect_filled(
        Rect::from_min_max(
            plate.min - vec2(0.0, 5.0),
            vec2(plate.right(), plate.top() + 1.0).to_pos2(),
        ),
        corner,
        Color32::from_black_alpha(80),
    );
    painter.rect_filled(plate, corner, theme::blend(paint, Color32::BLACK, 0.58));
    painter.rect_stroke(
        plate,
        corner,
        Stroke::new(1.5_f32, theme::blend(paint, theme::SILK, 0.35)),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [plate.left_top() + vec2(8.0, 2.5), plate.right_top() + vec2(-8.0, 2.5)],
        Stroke::new(1.5_f32, theme::blend(paint, theme::SILK, 0.7)),
    );
}

impl Pedals<'_> {
    /// The More side of a block: the icon, and while the pedal shows its More side the plate with
    /// its controls. Drawn after the face, which it covers in part. A block whose kind has no
    /// list gets nothing. `face` is the pedal's top face
    ///
    /// The controls are the parameters of `GuitarAmpParams::more_params_of`: the slot's More
    /// values, or on a pedal's own slot the pedal's own (the Drive's or the Fuzz's voicing). A knob is drawn
    /// for a slot's value only; a pedal's own is a row of positions
    pub(super) fn more_layer(&self, ui: &mut Ui, src: Src, block: Block, face: Rect) {
        // A slot has all its More values, whatever the kind says it uses (a test lists more);
        // a pedal's own has the ones `pedal_more` names
        let controls: Vec<ParamPtr> = match src {
            Src::Slot(..) => self
                .params
                .more_knobs_of_slot(block.slot as usize)
                .map(|knob| knob.as_ptr())
                .to_vec(),
            // The gate that is always first stands on no slot: its More are its own parameters
            Src::Own if block.slot == GATE_SLOT => vec![
                self.params.gate_hum.as_ptr(),
                self.params.gate_listen.as_ptr(),
                self.params.gate_floor.as_ptr(),
            ],
            Src::Own => self.params.more_params_of(block),
        };
        let count = (self.more.count)(block.kind).min(MORE_PLATE_KNOBS).min(controls.len());
        if count == 0 {
            return;
        }
        let top = face.center_top();
        let slot = block.slot;
        let paint = kind_look(block.kind).paint;
        let open = self.views.get().of(slot) == PedalView::More;

        if open {
            let plate = plate_rect(top);
            // The plate takes every click and drag over it, so that the knobs of the face under
            // it, painted before it, answer nothing while it covers them
            ui.interact(plate, Id::new(("more-plate", slot)), Sense::click_and_drag());
            paint_plate(ui.painter(), plate, paint);
            // Only a slot has More values of its own to turn (the gate's are `own_knob`s)
            let knobs = self.params.more_knobs_of_slot((slot as usize).min(MAX_SLOTS - 1));
            for (index, offset) in knob_places(count).into_iter().enumerate() {
                let caption = (self.more.caption)(block.kind, index);
                let steps = (self.more.steps)(block.kind, index);
                if !steps.is_empty() {
                    self.paint_steps(ui, block, top, caption, steps, controls[index]);
                } else {
                    let own = own_knob(self.params, block.kind, index);
                    let at = top + offset;
                    match (src, own) {
                        // A pedal's own slot turns the pedal's own parameter
                        (Src::Own, Some(own)) => {
                            param_knob(ui, self.setter, own, at, MORE_KNOB_RADIUS, caption, None);
                        }
                        // A slot's value, told as the pedal's own would be
                        (Src::Slot(..), Some(own)) => {
                            ui::param_knob_as(
                                ui,
                                self.setter,
                                knobs[index],
                                own,
                                at,
                                MORE_KNOB_RADIUS,
                                caption,
                                None,
                            );
                        }
                        (Src::Slot(..), None) => {
                            let knob = knobs[index];
                            slot_knob(
                                ui,
                                self.setter,
                                knob,
                                Some(told(block.kind, index)),
                                at,
                                MORE_KNOB_RADIUS,
                                caption,
                            );
                        }
                        (Src::Own, None) => {}
                    }
                }
            }
        }

        let response = ui
            .interact(icon_hit(top), Id::new(("more-icon", slot)), Sense::click())
            .on_hover_text(if open { "Back to the face" } else { "More" });
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        paint_icon(ui.painter(), top + MORE_ICON, paint, open, response.hovered());
        if response.clicked() {
            self.views.set(self.views.get().turned(slot));
            // The window paints only when asked (ADR 0006): this frame drew the old view
            ui.ctx().request_repaint();
        }
    }

    /// A More control that is a row of positions, in the Delay's Sync idiom: under the title a
    /// lamp, a push button and the label of each position, the chosen one lit. A click on a
    /// position sets `control` to its normalized value (`step_value`), the pedal's own parameter
    /// or a slot's More value alike. The row fills the plate, so a list that has one has it alone
    fn paint_steps(
        &self,
        ui: &mut Ui,
        block: Block,
        top: Pos2,
        title: &str,
        steps: &[&str],
        control: ParamPtr,
    ) {
        debug_assert!(steps.len() <= MORE_STEPS_MAX, "a row of {} does not fit", steps.len());
        // SAFETY: the pointer is of a parameter of `GuitarAmpParams`, which outlives the editor
        let held = unsafe { control.unmodulated_normalized_value() };
        let chosen = step_of(held, steps.len());
        silk_label(ui.painter(), top + vec2(0.0, MORE_STEPS_TITLE_Y), title, LAMP_CAPTION_SIZE);
        for (index, (label, x)) in steps.iter().zip(step_places(steps.len())).enumerate() {
            rig_led(ui.painter(), top + vec2(x, MORE_STEPS_LAMP_Y), index == chosen);
            let at = top + step_button(index, steps.len());
            if chrome_button(ui, at, &format!("more-step-{}-{index}", block.slot)).clicked() {
                let edit = presets::Edit::raw(control, step_value(index, steps.len()));
                presets::set_together(self.setter, &[edit]);
            }
            silk_label(ui.painter(), top + vec2(x, MORE_STEPS_LABEL_Y), label, LAMP_CAPTION_SIZE);
        }
    }
}
