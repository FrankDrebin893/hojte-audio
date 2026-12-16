//! The A/B switch (#610): two sides of the whole sound, to hear "before and after" without saving
//! a preset for each try.
//!
//! The live sound is always the side the player is on, so only the other side is ever stored:
//! `AbCompare` is that side's `RigSnapshot` (empty until the first switch or Copy) and which side
//! is live. Switching captures the live sound, loads the stored one and keeps the captured one as
//! the other side. The first switch has nothing stored: it captures and flips, and loads nothing,
//! so B starts as a copy of A. Copy stores a capture of the live sound as the other side.
//!
//! Presets are loaded on the editor thread only (`presets::set_together`), so the editor does the
//! switching, and a switch is one edit for the host. The state is kept as one
//! `#[persist = "ab-compare"]` text field on the params (never a parameter, so a host cannot
//! automate it), read forgivingly like a preset file. Each amp's remembered dials are not part of a
//! side: they stay shared, as they are across presets.

use nih_plug::prelude::ParamSetter;

use crate::looper_preset::{Markers, RigSnapshot};
use crate::user_presets::{self, UserPreset};
use crate::{user_cab, GuitarAmpParams};

// The keys of the lines in front of the stored side's preset text. `UserPreset::parse` skips them,
// as it skips any line that names no control of its own
const SIDE_KEY: &str = "ab_side";
const PRESET_KEY: &str = "ab_preset";
const USER_KEY: &str = "ab_user";
const BANK_KEY: &str = "ab_bank";

/// The side of the switch that plays
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AbSide {
    #[default]
    A,
    B,
}

impl AbSide {
    /// The other side
    pub fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }

    /// The letter the persisted text and the buttons use
    pub fn letter(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }

    /// The side the project holds, read without reading the stored sound (cheap enough for
    /// every frame): a damaged text is on A
    pub fn of(params: &GuitarAmpParams) -> Self {
        let text = lock(&params.ab_compare);
        side_and_stored(&text).map_or(Self::A, |(side, _)| side)
    }
}

/// Which side plays, and the side that does not, as it was left
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbCompare {
    pub side: AbSide,
    /// The side the player is not on: empty until the first switch or Copy
    pub other: Option<RigSnapshot>,
}

impl AbCompare {
    /// What the project holds
    pub fn of(params: &GuitarAmpParams) -> Self {
        Self::parse(params, &lock(&params.ab_compare))
    }

    /// Keeps this as the project's state
    pub fn store(&self, params: &GuitarAmpParams) {
        *lock(&params.ab_compare) = self.to_text(params);
    }

    /// What the persisted text says. A text that is empty or damaged (no side, an unknown side,
    /// B with nothing stored) is "on A, nothing stored"; unknown lines are skipped and the stored
    /// sound is read as a preset file is
    pub fn parse(params: &GuitarAmpParams, text: &str) -> Self {
        let Some((side, stored)) = side_and_stored(text) else {
            return Self::default();
        };
        if !stored {
            return Self { side, other: None };
        }
        let value = |key: &str| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(each, _)| each.trim() == key)
                .map(|(_, value)| value.trim())
        };
        let preset = value(PRESET_KEY).and_then(|value| value.parse().ok()).unwrap_or(0);
        // A file is only ever named, never reached by a path, and a bank is never a path either
        let user = value(USER_KEY)
            .filter(|user| user_cab::is_file_name(user))
            .unwrap_or_default()
            .to_owned();
        let bank = value(BANK_KEY)
            .filter(|bank| user_presets::is_bank(bank))
            .unwrap_or_default()
            .to_owned();
        let sound = UserPreset::parse(params, text);
        Self { side, other: Some(RigSnapshot { sound, markers: Markers { preset, user, bank } }) }
    }

    /// The persisted text: the side, then, with a side stored, its markers and its preset text
    pub fn to_text(&self, params: &GuitarAmpParams) -> String {
        let mut text = format!("{SIDE_KEY} = {}\n", self.side.letter());
        if let Some(other) = &self.other {
            let markers = &other.markers;
            text.push_str(&format!("{PRESET_KEY} = {}\n", markers.preset));
            text.push_str(&format!("{USER_KEY} = {}\n", markers.user));
            text.push_str(&format!("{BANK_KEY} = {}\n", markers.bank));
            text.push_str(&other.sound.to_text(params));
        }
        text
    }

    /// Plays the other side: the live sound is kept as the side that is left, and the stored
    /// one is loaded as one edit, the strip's bank and preset with it. The first switch has
    /// nothing to load and changes nothing that is heard. Returns whether the cabinet changed,
    /// which then has to be read in the background
    pub fn switch(&mut self, params: &GuitarAmpParams, setter: &ParamSetter) -> bool {
        let left = RigSnapshot::capture(params);
        let changed = self.other.take().is_some_and(|other| other.restore(params, setter));
        self.other = Some(left);
        self.side = self.side.other();
        changed
    }

    /// Overwrites the other side with the live sound, so both are the same
    pub fn copy(&mut self, params: &GuitarAmpParams) {
        self.other = Some(RigSnapshot::capture(params));
    }
}

/// The side a text names and whether a side is stored in it; none for a damaged text
fn side_and_stored(text: &str) -> Option<(AbSide, bool)> {
    let mut side = None;
    let mut stored = false;
    for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
        match key.trim() {
            SIDE_KEY => {
                side = match value.trim() {
                    "A" => Some(AbSide::A),
                    "B" => Some(AbSide::B),
                    _ => return None,
                }
            }
            PRESET_KEY => stored = value.trim().parse::<u32>().is_ok(),
            _ => {}
        }
    }
    // On B the side left is always stored: B with nothing is a damaged text
    match side? {
        AbSide::B if !stored => None,
        side => Some((side, stored)),
    }
}

fn lock(text: &std::sync::Mutex<String>) -> std::sync::MutexGuard<'_, String> {
    text.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
