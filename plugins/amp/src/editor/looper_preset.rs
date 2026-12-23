use super::*;
use crate::looper_preset::{Markers, RecPreset, SavedJam, GRACE, SAME_AS_RIG};

// The Rec preset row of the looper's plate (#589), under the click row: a caption, and a display
// in the style of the strip's preset display that opens the list of banks and presets
pub(super) const LOOPER_REC_X: f32 = 250.0 * LOOPER_SCALE;
pub(super) const LOOPER_REC_CAPTION_Y: f32 = 264.0 * LOOPER_SCALE;
pub(super) const LOOPER_REC_Y: f32 = 290.0 * LOOPER_SCALE;
pub(super) const REC_CHARS: usize = 26;
pub(super) const REC_WIDTH: f32 = led_width(REC_CHARS);
// While the rig is switched for a recording, the window looks again this often to see it end
const FOLLOW_EVERY: std::time::Duration = std::time::Duration::from_millis(50);

/// What the opener says of `rec`: `Same as rig`, or the bank and the preset, with the player's
/// preset marked `?` when its file is gone, as the strip's display marks it
pub(super) fn rec_text(rec: &RecPreset) -> String {
    let bank = |bank: &str| user_presets::bank_name(bank, BANK_SHOWN_CHARS);
    match rec {
        RecPreset::Same => SAME_AS_RIG.to_owned(),
        RecPreset::Factory(index) => {
            format!("{} \u{b7} {}", bank(user_presets::FACTORY), PRESETS[*index].name)
        }
        RecPreset::User { bank: from, file } => {
            let mark =
                if rec.is_missing() { user_cab::MISSING_MARK.to_string() } else { String::new() };
            format!(
                "{} \u{b7} {mark}{}",
                bank(from),
                user_presets::display_name(file, USER_NAME_CHARS)
            )
        }
    }
}

fn lock<T>(held: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PresetDisplay<'_> {
    /// The looper's big button of `track` was pressed. Record on an empty track 1 first puts the
    /// recording preset on the rig, so the count-in or the wait for the downbeat is played with
    /// it and the amp's own fade is over before the first sample is recorded
    pub(super) fn press_looper(&self, control: &LooperControl, track: usize, view: &mut View) {
        if track == 0 && control.state() == LoopState::Empty && !control.is_waiting() {
            self.begin_recording_preset(view);
        }
        control.press_track(track);
    }

    /// Snapshots the rig as it stands and loads the recording preset. Nothing happens for Same as
    /// rig, for a preset whose file is gone, or while a snapshot is held already
    pub(super) fn begin_recording_preset(&self, view: &mut View) {
        let mut jam = lock(&self.params.looper_jam);
        let rec = RecPreset::of(self.params);
        if jam.is_some() || rec == RecPreset::Same || rec.is_missing() {
            return;
        }
        let mut saved = SavedJam::capture(self.params);
        if !self.load_recording_preset(&rec, view) {
            return;
        }
        saved.set = Markers::of(self.params);
        *jam = Some(saved);
    }

    /// Loads `rec` as a click on its row does, and makes its bank the one showing. Returns
    /// whether it was loaded: a player's preset that cannot be found is left alone
    fn load_recording_preset(&self, rec: &RecPreset, view: &mut View) -> bool {
        match rec {
            RecPreset::Same => false,
            RecPreset::Factory(index) => {
                self.set_bank(user_presets::FACTORY);
                view.bank = Bank::read(self.params, None);
                self.load_factory(*index);
                true
            }
            RecPreset::User { bank, file } => {
                let read = Bank::read(self.params, user_presets::bank_dir(bank).as_deref());
                let Some(at) = read.position(file) else {
                    return false;
                };
                self.set_bank(bank);
                view.bank = read;
                self.load_user(at, view);
                true
            }
        }
    }

    /// Every frame: while the rig is switched for a recording, watches the looper and puts the
    /// player's sound back when the recording is over (the loop plays, or the press was taken
    /// back, or Stop or Clear). A different preset picked by hand meanwhile ends the watch
    /// without a restore: the plugin does not fight an explicit choice
    pub(super) fn follow_looper(&self, control: &LooperControl, view: &mut View, ctx: &Context) {
        let mut jam = lock(&self.params.looper_jam);
        let Some(saved) = jam.as_mut() else {
            return;
        };
        if Markers::of(self.params) != saved.set {
            *jam = None;
            return;
        }
        if control.is_recording_soon() {
            saved.seen = true;
        } else if saved.seen || saved.since.elapsed() > GRACE {
            if let Some(saved) = jam.take() {
                if saved.restore(self.params, self.setter) {
                    self.cab_loader.chosen();
                    (self.load_cabinet)();
                }
                let bank = user_presets::bank_of(self.params);
                view.bank = Bank::read(self.params, user_presets::bank_dir(&bank).as_deref());
            }
            return;
        }
        ctx.request_repaint_after(FOLLOW_EVERY);
    }
}

/// The opener on the plate: a display like the strip's preset display, with the marker that says
/// it opens. Returns whether it was clicked
pub(super) fn rec_opener(ui: &mut Ui, centre: Pos2, rec: &RecPreset, open: bool) -> bool {
    let window = Rect::from_center_size(centre, vec2(REC_WIDTH, LED_HEIGHT));
    let response = ui
        .interact(window, Id::new("looper-rec-preset"), Sense::click())
        .on_hover_text("The preset the rig plays while a loop is recorded");
    let shown: String = rec_text(rec).chars().take(REC_CHARS - 2).collect();
    led_display(ui.painter(), centre, REC_CHARS, &shown);
    if response.hovered() || open {
        ui.painter().rect_filled(window, 6.0, Color32::from_white_alpha(14));
    }
    let tip = if open { -1.0 } else { 1.0 };
    let mark = centre + vec2(REC_WIDTH / 2.0 - 20.0, 0.0);
    ui.painter().add(nih_plug_egui::egui::Shape::convex_polygon(
        vec![
            mark + vec2(-5.0, -2.5 * tip),
            mark + vec2(5.0, -2.5 * tip),
            mark + vec2(0.0, 3.5 * tip),
        ],
        theme::TAPE_TEXT,
        nih_plug_egui::egui::Stroke::NONE,
    ));
    response.clicked()
}

/// The menu a click on the opener opens: the bank of the choice listed, else the one showing
pub(super) fn rec_menu(params: &GuitarAmpParams) -> Menu {
    let rec = RecPreset::of(params);
    let listed = rec.bank().map_or_else(|| user_presets::bank_of(params), str::to_owned);
    let files = user_presets::bank_dir(&listed)
        .map(|dir| user_cab::list_with_extension(&dir, user_presets::EXTENSION))
        .unwrap_or_default();
    Menu { listed, files, naming: None }
}

/// The rows of the bank column: Same as rig, then every bank
fn rec_bank_rows(banks: &[String], listed: &str, rec: &RecPreset) -> Vec<Row> {
    let mut rows = bank_rows(banks, listed, None);
    // The row that makes a bank has no place here
    rows.pop();
    rows.insert(
        0,
        Row { text: SAME_AS_RIG.to_owned(), lit: *rec == RecPreset::Same, ..Row::default() },
    );
    rows
}

/// The list of banks and presets that drops from the opener, to pick the recording preset: Same
/// as rig at the top of the banks, no Save or Folder under it. Drawn in a layer above the window
pub(super) fn rec_picker(ui: &mut Ui, params: &GuitarAmpParams, view: &mut View, anchor: Rect) {
    let mut menu = match view.plate.take() {
        Some(Open::RecPreset(menu)) => menu,
        other => {
            view.plate = other;
            return;
        }
    };
    let rec = RecPreset::of(params);
    let banks = user_presets::banks(user_presets::presets_dir().as_deref());
    let listed_is_factory = user_presets::bank_dir(&menu.listed).is_none();
    let loaded = match &rec {
        RecPreset::Factory(index) if listed_is_factory => Loaded::Factory(*index),
        RecPreset::User { bank, file } if *bank == menu.listed => Loaded::File(file),
        _ => Loaded::Nothing,
    };
    let bank_column = rec_bank_rows(&banks, &menu.listed, &rec);
    let preset_column = preset_rows((!listed_is_factory).then_some(menu.files.as_slice()), loaded);
    let columns = [
        Column { title: "Bank", key: "rec-banks", width: DROP_BANK_WIDTH, rows: &bank_column },
        Column {
            title: "Preset",
            key: &menu.listed,
            width: DROP_PRESET_WIDTH,
            rows: &preset_column,
        },
    ];
    let top = Pos2::new(anchor.center().x, anchor.bottom() + 4.0);
    let picked = drop_panel_with(ui, top, &columns, "rec-preset", anchor, 0.0, |_, _| {});
    let open = !picked.closed && !apply_pick(params, &mut menu, &banks, picked.row);
    view.plate = Some(if open { Open::RecPreset(menu) } else { Open::Looper });
}

/// What a click on a row of the picker does: Same as rig (the first row of the banks) or a preset
/// chooses and ends the picking, a bank lists its presets. Returns whether the picking is over
pub(super) fn apply_pick(
    params: &GuitarAmpParams,
    menu: &mut Menu,
    banks: &[String],
    row: Option<(usize, usize)>,
) -> bool {
    match row {
        Some((BANK_COLUMN, 0)) => {
            RecPreset::Same.store(params);
            true
        }
        Some((BANK_COLUMN, row)) => {
            if let Some(bank) = banks.get(row - 1) {
                menu.files = user_presets::bank_dir(bank)
                    .map(|dir| user_cab::list_with_extension(&dir, user_presets::EXTENSION))
                    .unwrap_or_default();
                menu.listed = bank.to_owned();
            }
            false
        }
        Some((_, row)) => {
            let chosen = if user_presets::bank_dir(&menu.listed).is_none() {
                (row < PRESETS.len()).then_some(RecPreset::Factory(row))
            } else {
                menu.files
                    .get(row)
                    .map(|file| RecPreset::User { bank: menu.listed.clone(), file: file.clone() })
            };
            chosen.inspect(|chosen| chosen.store(params)).is_some()
        }
        None => false,
    }
}
