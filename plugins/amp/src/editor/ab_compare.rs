use super::*;
use crate::ab_compare::{AbCompare, AbSide};

// The A/B switch (#610) beside the preset display, in a plain form until a look is picked: A, B
// and Copy as `chrome_button`s on one line, each with its caption over it, A and B with a lamp
// between that is lit for the side that plays. They stand in the preset display's capsule
pub(super) const AB_A_X: f32 = PRESET_END + 34.0;
pub(super) const AB_B_X: f32 = AB_A_X + 36.0;
pub(super) const AB_COPY_X: f32 = AB_B_X + 44.0;
/// Where the A/B group ends: the right end of the Copy caption
pub(super) const AB_END: f32 = AB_COPY_X + 18.0;
pub(super) const AB_CAPTION_Y: f32 = STRIP_Y - 18.0;
pub(super) const AB_LED_Y: f32 = STRIP_Y - 3.0;
pub(super) const AB_BUTTON_Y: f32 = STRIP_Y + 15.0;
const AB_CAPTION_SIZE: f32 = 11.0;

/// The room one column of the group takes, around `x`: its caption, lamp and button
#[cfg(test)]
pub(super) fn ab_column_rect(x: f32, half_width: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(x - half_width, AB_CAPTION_Y - 7.0),
        Pos2::new(x + half_width, AB_BUTTON_Y + 13.0),
    )
}

impl PresetDisplay<'_> {
    /// The A, B and Copy buttons. They are only drawn with the preset display (the tuner takes
    /// both places), and do nothing while the looper's recording preset is on the rig: that holds
    /// a snapshot of its own, which it puts back when the recording ends
    pub(super) fn ab_buttons(&self, ui: &mut Ui, origin: Pos2, view: &mut View) {
        let side = AbSide::of(self.params);
        let mut pressed = None;
        for (x, caption, id, lit) in [
            (AB_A_X, "A", "ab-a", Some(side == AbSide::A)),
            (AB_B_X, "B", "ab-b", Some(side == AbSide::B)),
            (AB_COPY_X, "Copy", "ab-copy", None),
        ] {
            silk_label(ui.painter(), origin + vec2(x, AB_CAPTION_Y), caption, AB_CAPTION_SIZE);
            if let Some(lit) = lit {
                rig_led(ui.painter(), origin + vec2(x, AB_LED_Y), lit);
            }
            let hint = match caption {
                "Copy" => "Copy this side over the other",
                _ => "Compare two sounds: play this side",
            };
            if chrome_button(ui, origin + vec2(x, AB_BUTTON_Y), id).on_hover_text(hint).clicked() {
                pressed = Some(caption);
            }
        }
        if let Some(caption) = pressed {
            self.ab_pressed(caption, side, view);
        }
    }

    /// What a press of A, B or Copy does: the side that plays already does nothing
    pub(super) fn ab_pressed(&self, caption: &str, side: AbSide, view: &mut View) {
        if self.params.looper_jam.lock().unwrap_or_else(PoisonError::into_inner).is_some() {
            return;
        }
        let mut ab = AbCompare::of(self.params);
        match caption {
            "Copy" => ab.copy(self.params),
            pressed if pressed != side.letter() => {
                if ab.switch(self.params, self.setter) {
                    self.cab_loader.chosen();
                    (self.load_cabinet)();
                }
                // The side's bank is the one showing: read it, so the display and its `*` are right
                let bank = user_presets::bank_of(self.params);
                view.bank = Bank::read(self.params, user_presets::bank_dir(&bank).as_deref());
                view.note = None;
            }
            _ => return,
        }
        ab.store(self.params);
    }
}
