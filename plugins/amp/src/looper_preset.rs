//! The recording preset of the looper (#589): the preset the rig plays while a loop is recorded,
//! and the sound it puts back afterwards.
//!
//! The choice is `#[persist = "looper-preset"]` text (never a parameter). Presets are loaded on
//! the editor thread only (`presets::set_together`), so the editor does the switching: it
//! snapshots the rig as the player has it (`SavedJam`) and loads the recording preset when Record
//! is pressed, and puts the snapshot back once the recording ends or is cancelled. The snapshot is
//! held on the params, not in the window, so it survives the window closing mid-recording.

use std::time::{Duration, Instant};

use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::ParamSetter;

use crate::dial_memory::AmpDials;
use crate::presets::PRESETS;
use crate::user_presets::{self, UserPreset};
use crate::{user_cab, GuitarAmpParams};

const FACTORY_KEY: &str = "factory:";
const USER_KEY: &str = "user:";

/// What the opener on the looper's plate says for no recording preset
pub const SAME_AS_RIG: &str = "Same as rig";

/// How long a press may take to show in the looper before the snapshot is put back anyway (a
/// press that did nothing, such as one before the looper has a buffer)
pub const GRACE: Duration = Duration::from_millis(1000);

/// The player's choice of recording preset
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecPreset {
    /// No switching: the rig plays as it stands
    Same,
    /// A factory preset, by its index in `PRESETS`
    Factory(usize),
    /// A preset file of a bank of the player's (`/` or `/<folder>`)
    User { bank: String, file: String },
}

impl RecPreset {
    /// What the persisted text says: empty is `Same`, `factory:<name>` a factory preset by its
    /// name, `user:<bank>:<file>` a file. Anything else (a preset this build does not have, a
    /// bank or file name that is a path) is `Same`
    pub fn parse(text: &str) -> Self {
        if let Some(name) = text.strip_prefix(FACTORY_KEY) {
            return PRESETS
                .iter()
                .position(|preset| preset.name == name)
                .map_or(Self::Same, Self::Factory);
        }
        if let Some((bank, file)) =
            text.strip_prefix(USER_KEY).and_then(|rest| rest.split_once(':'))
        {
            if bank.starts_with('/') && user_presets::is_bank(bank) && user_cab::is_file_name(file)
            {
                return Self::User { bank: bank.to_owned(), file: file.to_owned() };
            }
        }
        Self::Same
    }

    /// The persisted text
    pub fn to_text(&self) -> String {
        match self {
            Self::Same => String::new(),
            Self::Factory(index) => format!("{FACTORY_KEY}{}", PRESETS[*index].name),
            Self::User { bank, file } => format!("{USER_KEY}{bank}:{file}"),
        }
    }

    /// The choice the project holds
    pub fn of(params: &GuitarAmpParams) -> Self {
        Self::parse(&params.looper_preset.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// Keeps this as the project's choice
    pub fn store(&self, params: &GuitarAmpParams) {
        *params.looper_preset.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
            self.to_text();
    }

    /// The bank the preset is in: the factory bank for a factory preset
    pub fn bank(&self) -> Option<&str> {
        match self {
            Self::Same => None,
            Self::Factory(_) => Some(user_presets::FACTORY),
            Self::User { bank, .. } => Some(bank),
        }
    }

    /// A player's preset whose file is no longer there
    pub fn is_missing(&self) -> bool {
        match self {
            Self::User { bank, file } => {
                user_presets::bank_dir(bank).is_none_or(|dir| !dir.join(file).is_file())
            }
            _ => false,
        }
    }
}

/// Which preset the strip's display names: what a manual pick changes
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Markers {
    pub preset: u32,
    pub user: String,
    pub bank: String,
}

impl Markers {
    pub fn of(params: &GuitarAmpParams) -> Self {
        let lock = |text: &std::sync::Mutex<String>| {
            text.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
        };
        Self {
            preset: params.preset.load(std::sync::atomic::Ordering::Relaxed),
            user: lock(&params.user_preset),
            bank: lock(&params.preset_bank),
        }
    }

    fn put(&self, params: &GuitarAmpParams) {
        params.preset.store(self.preset, std::sync::atomic::Ordering::Relaxed);
        self.user.clone_into(
            &mut params.user_preset.lock().unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        self.bank.clone_into(
            &mut params.preset_bank.lock().unwrap_or_else(std::sync::PoisonError::into_inner),
        );
    }
}

/// The whole sound as it stands (every dial, the chain with its blocks, both cabinets) and which
/// preset the strip names for it: what the looper's recording preset puts back and what a side of
/// the A/B switch holds (`ab_compare`)
#[derive(Clone, Debug, PartialEq)]
pub struct RigSnapshot {
    pub sound: UserPreset,
    pub markers: Markers,
}

impl RigSnapshot {
    /// The rig as it stands now, unsaved knob edits included
    pub fn capture(params: &GuitarAmpParams) -> Self {
        Self { sound: UserPreset::capture(params), markers: Markers::of(params) }
    }

    /// Puts the sound back as one edit for the host, and the strip's bank and preset. Returns
    /// whether the cabinet changed, which then has to be read in the background
    pub fn restore(&self, params: &GuitarAmpParams, setter: &ParamSetter) -> bool {
        let changed = self.sound.load(params, setter);
        self.markers.put(params);
        changed
    }
}

/// The rig as the player had it before Record switched to the recording preset
pub struct SavedJam {
    rig: RigSnapshot,
    dials: Vec<AmpDials>,
    dials_second: Vec<AmpDials>,
    /// What the strip named right after the recording preset was loaded: a change from it is the
    /// player's own pick, which the plugin does not fight
    pub set: Markers,
    /// The looper has been seen recording (or about to) since
    pub seen: bool,
    /// When Record was pressed
    pub since: Instant,
}

impl SavedJam {
    /// The rig as it stands now, unsaved knob edits included
    pub fn capture(params: &GuitarAmpParams) -> Self {
        let rig = RigSnapshot::capture(params);
        Self {
            set: rig.markers.clone(),
            rig,
            dials: params.dial_memory.map(Clone::clone),
            dials_second: params.dial_memory_second.map(Clone::clone),
            seen: false,
            since: Instant::now(),
        }
    }

    /// Puts the rig back as it was captured: sound, chain, cabinets, each amp's remembered dials
    /// and the strip's bank and preset. Returns whether the cabinet changed, which then has to be
    /// read in the background
    pub fn restore(&self, params: &GuitarAmpParams, setter: &ParamSetter) -> bool {
        let changed = self.rig.restore(params, setter);
        params.dial_memory.set(self.dials.clone());
        params.dial_memory_second.set(self.dials_second.clone());
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_choice_round_trips() {
        let user = RecPreset::User { bank: "/Rhythm".into(), file: "Crunch.preset".into() };
        let mine = RecPreset::User { bank: "/".into(), file: "My tone.preset".into() };
        for choice in [
            RecPreset::Same,
            RecPreset::Factory(0),
            RecPreset::Factory(PRESETS.len() - 1),
            user,
            mine,
        ] {
            assert_eq!(RecPreset::parse(&choice.to_text()), choice);
        }
        assert_eq!(RecPreset::Same.to_text(), "");
    }

    #[test]
    fn test_a_text_that_names_nothing_is_same_as_rig() {
        for text in [
            "",
            "factory:No such preset",
            "user:",
            "user:/:",
            "user:nobank:file.preset",
            "user:/..:file.preset",
            "user:/Bank:../x.preset",
            "user:/Bank",
            "rubbish",
        ] {
            assert_eq!(RecPreset::parse(text), RecPreset::Same, "{text}");
        }
    }

    #[test]
    fn test_it_is_kept_in_the_params_and_is_not_a_parameter() {
        let params = GuitarAmpParams::default();
        assert_eq!(RecPreset::of(&params), RecPreset::Same);
        RecPreset::Factory(1).store(&params);
        assert_eq!(RecPreset::of(&params), RecPreset::Factory(1));
    }
}
