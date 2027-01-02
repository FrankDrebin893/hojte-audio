use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::Arc;

mod amp;
mod bank;
pub mod bench;
mod board;
mod buzzsaw;
mod cab;
mod cab_stage;
mod chain;
#[cfg(test)]
mod clean;
mod comp;
mod delay;
mod dial_memory;
mod distortion;
mod drive;
mod dsp;
mod editor;
mod effect;
mod effects;
mod eq;
mod extras;
mod fuzz;
pub mod gate;
mod guide;
mod lamps;
mod layout;
mod looks;
mod looper;
mod looper_preset;
mod metronome;
mod midi;
mod midi_map;
mod mods;
#[cfg(test)]
mod no_alloc;
mod order;
mod pitch;
mod presets;
mod reverb;
mod second;
mod settings;
mod slicer;
mod slots;
mod song;
pub mod standalone;
mod stomp;
#[cfg(test)]
mod test_util;
mod tuner;
mod user_cab;
mod user_presets;
mod wah;
mod width;
pub use amp::model::Amp;
use cab::MicType;
use cab_stage::CabLoader;
use chain::{AmpChain, AmpSettings, IN_GAIN_DB};
use comp::CompSettings;
use delay::{DelaySettings, FEEDBACK_MAX, TIME_MAX_MS, TIME_MIN_MS};
use dial_memory::DialMemory;
use drive::DriveVoicing;
use eq::EqSettings;
use fuzz::{FuzzSettings, FuzzVoicing};
use gate::{GATE_RELEASE_MS, GATE_THRESHOLD_DB};
use layout::{Layout, Voice};
use looper::{CountInPlan, Looper, LooperSettings};
use metronome::{ClickOut, Metronome, MetronomeSettings, Sound, TimeSignature};
use mods::chorus::{self, ChorusSettings};
use mods::flanger::{self, FlangerSettings};
use mods::phaser::{self, PhaserSettings};
use mods::tremolo::{self, TremoloSettings};
use order::Pedal;
use pitch::{PitchSettings, LATENCY_MS, SEMITONES};
use reverb::{ReverbSettings, ReverbVoicing, DECAY_MAX_S, DECAY_MIN_S};
use second::SecondSettings;
use slots::{EffectKind, SlotFourthParams, SlotMoreParams, SlotParams, StoredChain};
use song::{Place, Song};
use suite_common::dsp::NoteValue;
use wah::{WahMode, WahSettings};

// The id of the tuner switch, as in `GuitarAmpParams`
const TUNER_ID: &str = "tuner";

// The click's own output: one stereo pair, named for the host's routing
const CLICK_PORT: &[NonZeroU32] = &[new_nonzero_u32(2)];
const CLICK_PORT_NAME: PortNames = PortNames {
    layout: None,
    main_input: None,
    main_output: None,
    aux_inputs: &[],
    aux_outputs: &["Metronome"],
};

// The note the delay's Time knob picks when Sync is first switched on
const DELAY_NOTE: NoteValue = NoteValue::DottedEighth;

// The note the tremolo's Rate knob picks when Sync is first switched on: 1/8, the position
// every slot's fourth knob already holds, so a pedal and a new slot agree
const TREM_NOTE: NoteValue = NoteValue::Eighth;

const LEVEL_MIN_DB: f32 = -30.0;
const LEVEL_MAX_DB: f32 = 6.0;

pub struct GuitarAmpPlugin {
    params: Arc<GuitarAmpParams>,
    chain: AmpChain,
    // Reads the player's own cabinet from its file and leaves it for the chain to take
    cab_loader: Arc<CabLoader>,
    /// A cabinet read is owed: `initialize` only asks, the first block hands it to the host's
    /// background thread, so a slow disk never holds up activation
    cab_load_due: bool,
    /// The practice click, added to the output after the whole chain
    metronome: Metronome,
    /// Records the finished sound and plays it back, before the click (#280)
    looper: Looper,
    /// Program changes from a MIDI footcontroller, on their way to the editor (#479)
    midi: Arc<midi::MidiInbox>,
}

/// What is done away from the audio thread
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    /// Read the chosen cabinet, for the sample rate the host runs at now
    LoadCabinet,
}

// Frozen: the ids below are what DAW projects store. Add parameters, never rename an id.
// The full table of ids is in `ids.txt`, held by the `ids` test
#[derive(Params)]
pub struct GuitarAmpParams {
    #[persist = "editor-state-rig12"]
    pub editor_state: Arc<EguiState>,

    /// The update check's settings (its off switch, when it last asked, the newest version it
    /// found, the version whose line was closed): saved with the project, never a parameter
    #[persist = "update"]
    pub update: Arc<std::sync::Mutex<suite_common::update::UpdateSettings>>,

    /// Index into `presets::PRESETS` of the preset loaded last. Not a parameter: the editor
    /// sets the parameters themselves when a preset is loaded
    #[persist = "preset"]
    pub preset: std::sync::atomic::AtomicU32,

    /// File name, in the folder of the bank showing, of the player's own preset loaded
    /// last. Empty while the one loaded last is a factory preset (`preset`), and while a
    /// bank is showing that nothing has been loaded out of. Not a parameter, like `preset`
    #[persist = "user-preset"]
    pub user_preset: std::sync::Mutex<String>,

    /// The bank of presets showing on the head: empty for the factory presets, `/` for the
    /// presets folder itself and `/<folder>` for a folder in it (`user_presets`). A place,
    /// not a sound, so not a parameter
    #[persist = "preset-bank"]
    pub preset_bank: std::sync::Mutex<String>,

    /// File name, in the cabinets folder, of the player's own cabinet. Empty for the amp's
    /// own. Not a parameter: a file name cannot be one. The audio thread never reads it
    #[persist = "cabinet"]
    pub cabinet: std::sync::Mutex<String>,

    /// Where each amp's six dials stood when the player last switched away from it. Not
    /// parameters: the editor sets the dials themselves when an amp is picked on the head.
    /// The audio thread never reads it
    #[persist = "amp-dials"]
    pub dial_memory: DialMemory,

    /// The same for the second amp: where each amp's six dials stood when the player last
    /// switched the second amp away from it. Not parameters either
    #[persist = "amp2-dials"]
    pub dial_memory_second: DialMemory,

    /// The built-in cabinet the second amp plays through, as `cabinet` is the first amp's
    /// (but never a file): empty for the second amp's own, else `speaker:<id>`. Not a
    /// parameter. The chain reads it with the dials
    #[persist = "cabinet2"]
    pub cabinet_second: second::SecondCabinet,

    /// The chain: which effect stands on which slot and in what order, in front of the amps
    /// and behind the cabinets (`slots`). Not a parameter: an arrangement cannot be
    /// automated. The editor changes it, and the audio thread reads it with the dials
    #[persist = "chain"]
    pub chain: StoredChain,

    /// The preset the rig plays while a loop is recorded (#589): empty for Same as rig,
    /// `factory:<name>` or `user:<bank>:<file>` (`looper_preset::RecPreset`). Not a parameter:
    /// a preset choice never is
    #[persist = "looper-preset"]
    pub looper_preset: std::sync::Mutex<String>,

    /// The rig as it was before Record switched to the recording preset, until the recording ends
    /// (`looper_preset::SavedJam`). Held here so it survives the window closing; never saved
    pub looper_jam: std::sync::Mutex<Option<looper_preset::SavedJam>>,

    /// The order of the twelve pedals as a project saved it before the chain: read when a
    /// state has no `chain`, written as the chain's twelve-pedal view
    #[persist = "chain-order"]
    pub legacy_order: slots::LegacyOrder,

    #[id = "bypass"]
    pub bypass: BoolParam,

    // Input and gate
    #[id = "in_gain"]
    pub in_gain: FloatParam,

    #[id = "gate_on"]
    pub gate_on: BoolParam,

    #[id = "gate_thresh"]
    pub gate_thresh: FloatParam,

    #[id = "gate_release"]
    pub gate_release: FloatParam,

    // Fuzz pedal
    #[id = "fuzz_on"]
    pub fuzz_on: BoolParam,

    #[id = "fuzz_fuzz"]
    pub fuzz_fuzz: FloatParam,

    #[id = "fuzz_tone"]
    pub fuzz_tone: FloatParam,

    // Compressor pedal
    #[id = "comp_on"]
    pub comp_on: BoolParam,

    #[id = "comp_sustain"]
    pub comp_sustain: FloatParam,

    #[id = "comp_level"]
    pub comp_level: FloatParam,

    // Drive pedal
    #[id = "drive_on"]
    pub drive_on: BoolParam,

    #[id = "drive_gain"]
    pub drive_gain: FloatParam,

    #[id = "drive_tone"]
    pub drive_tone: FloatParam,

    #[id = "drive_level"]
    pub drive_level: FloatParam,

    // Amp
    #[id = "amp"]
    pub amp: EnumParam<Amp>,

    #[id = "gain"]
    pub gain: FloatParam,

    #[id = "bass"]
    pub bass: FloatParam,

    #[id = "mid"]
    pub mid: FloatParam,

    #[id = "treble"]
    pub treble: FloatParam,

    #[id = "presence"]
    pub presence: FloatParam,

    #[id = "master"]
    pub master: FloatParam,

    // The second amp, beside the first behind the same front pedals
    #[id = "amp2_on"]
    pub amp2_on: BoolParam,

    #[id = "amp2"]
    pub amp2: EnumParam<Amp>,

    #[id = "amp2_gain"]
    pub amp2_gain: FloatParam,

    #[id = "amp2_bass"]
    pub amp2_bass: FloatParam,

    #[id = "amp2_mid"]
    pub amp2_mid: FloatParam,

    #[id = "amp2_treble"]
    pub amp2_treble: FloatParam,

    #[id = "amp2_presence"]
    pub amp2_presence: FloatParam,

    #[id = "amp2_master"]
    pub amp2_master: FloatParam,

    /// 0.0 is the first amp alone, 1.0 the second alone
    #[id = "amp_blend"]
    pub amp_blend: FloatParam,

    // Modulation pedals
    #[id = "chorus_on"]
    pub chorus_on: BoolParam,

    #[id = "chorus_rate"]
    pub chorus_rate: FloatParam,

    #[id = "chorus_depth"]
    pub chorus_depth: FloatParam,

    #[id = "phaser_on"]
    pub phaser_on: BoolParam,

    #[id = "phaser_rate"]
    pub phaser_rate: FloatParam,

    #[id = "phaser_depth"]
    pub phaser_depth: FloatParam,

    #[id = "flanger_on"]
    pub flanger_on: BoolParam,

    #[id = "flanger_rate"]
    pub flanger_rate: FloatParam,

    #[id = "flanger_depth"]
    pub flanger_depth: FloatParam,

    #[id = "trem_on"]
    pub trem_on: BoolParam,

    #[id = "trem_rate"]
    pub trem_rate: FloatParam,

    #[id = "trem_depth"]
    pub trem_depth: FloatParam,

    // Cabinet
    #[id = "cab_on"]
    pub cab_on: BoolParam,

    #[id = "cab_mic"]
    pub cab_mic: FloatParam,

    #[id = "cab_res"]
    pub cab_res: FloatParam,

    #[id = "cab_mic_type"]
    pub cab_mic_type: EnumParam<MicType>,

    // Delay
    #[id = "delay_on"]
    pub delay_on: BoolParam,

    #[id = "delay_time"]
    pub delay_time: FloatParam,

    #[id = "delay_feedback"]
    pub delay_feedback: FloatParam,

    #[id = "delay_mix"]
    pub delay_mix: FloatParam,

    /// The delay follows the song's tempo: the Time knob picks `delay_note`, and `delay_time`
    /// keeps its ms for when Sync is off
    #[id = "delay_sync"]
    pub delay_sync: BoolParam,

    #[id = "delay_note"]
    pub delay_note: EnumParam<NoteValue>,

    // Reverb
    #[id = "reverb_on"]
    pub reverb_on: BoolParam,

    #[id = "reverb_decay"]
    pub reverb_decay: FloatParam,

    #[id = "reverb_mix"]
    pub reverb_mix: FloatParam,

    // Output
    #[id = "out_level"]
    pub out_level: FloatParam,

    // Tuner: a switch on the head, not part of the sound. Presets and saved projects leave it alone
    #[id = "tuner"]
    pub tuner_on: BoolParam,

    // Metronome: a click for practice, added to the output after the chain. Not part of a
    // sound, so presets leave them alone (and the seventh, `metronome_out`, last in the list)
    #[id = "metronome_on"]
    pub metronome_on: BoolParam,

    #[id = "metronome_bpm"]
    pub metronome_bpm: FloatParam,

    /// Follow the host's tempo and transport, where it gives them
    #[id = "metronome_sync"]
    pub metronome_sync: BoolParam,

    #[id = "metronome_time_sig"]
    pub metronome_time_sig: EnumParam<TimeSignature>,

    #[id = "metronome_volume"]
    pub metronome_volume: FloatParam,

    #[id = "metronome_sound"]
    pub metronome_sound: EnumParam<Sound>,

    // Pitch shifter pedal, in front of the amp. Last in the list so the parameters before it
    // keep their places for a host that shows them in order
    #[id = "pitch_on"]
    pub pitch_on: BoolParam,

    #[id = "pitch_semitones"]
    pub pitch_semitones: IntParam,

    #[id = "pitch_blend"]
    pub pitch_blend: FloatParam,

    #[id = "pitch_latency"]
    pub pitch_latency: FloatParam,

    // Where the metronome's click is heard. After the others, so every parameter before it
    // keeps its place for a host that shows them in order; not part of a sound, so presets
    // leave it alone like the metronome's other six
    #[id = "metronome_out"]
    pub metronome_out: EnumParam<ClickOut>,

    // EQ pedal, on either side of the amp. Last in the list so every parameter before it
    // keeps its place for a host that shows them in order. The dials are 0 to 10 around a
    // flat 5, like the amp's
    #[id = "eq_on"]
    pub eq_on: BoolParam,

    #[id = "eq_low"]
    pub eq_low: FloatParam,

    #[id = "eq_mid"]
    pub eq_mid: FloatParam,

    /// Where Mid is centred, 200 Hz to 5 kHz in octaves
    #[id = "eq_freq"]
    pub eq_freq: FloatParam,

    #[id = "eq_high"]
    pub eq_high: FloatParam,

    // Wah pedal, in front of the amp. Last in the list so every parameter before it keeps its
    // place for a host that shows them in order. A controller or an expression pedal is mapped
    // to `wah_pedal` in the host. The dials are 0 to 10, like the amp's
    #[id = "wah_on"]
    pub wah_on: BoolParam,

    /// The rocker: 0 is the heel, 10 the toe. In Auto mode, where it rests
    #[id = "wah_pedal"]
    pub wah_pedal: FloatParam,

    /// The resonance, shown as Bite
    #[id = "wah_q"]
    pub wah_q: FloatParam,

    #[id = "wah_mode"]
    pub wah_mode: EnumParam<WahMode>,

    /// Auto mode only: how far the playing opens the pedal
    #[id = "wah_sens"]
    pub wah_sens: FloatParam,

    // Looper (#280): how loud the loop is against the live sound. Last before the slots, so
    // every parameter before it keeps its place. Not part of a sound, so presets leave it
    // alone like the metronome's. The buttons are commands (`LooperControl`), not parameters
    #[id = "looper_level"]
    pub looper_level: FloatParam,

    // The slots of the chain (`slots`): a switch and five knobs each, named alike for the
    // host. The audio reads them for a block that is not on its pedal's own slot (`layout`,
    // `extras`, #268). Last in the list
    // so every parameter before them keeps its place for a host that shows them in order
    #[nested(id_prefix = "slot1", group = "Slot 1")]
    pub slot1: SlotParams,
    #[nested(id_prefix = "slot2", group = "Slot 2")]
    pub slot2: SlotParams,
    #[nested(id_prefix = "slot3", group = "Slot 3")]
    pub slot3: SlotParams,
    #[nested(id_prefix = "slot4", group = "Slot 4")]
    pub slot4: SlotParams,
    #[nested(id_prefix = "slot5", group = "Slot 5")]
    pub slot5: SlotParams,
    #[nested(id_prefix = "slot6", group = "Slot 6")]
    pub slot6: SlotParams,
    #[nested(id_prefix = "slot7", group = "Slot 7")]
    pub slot7: SlotParams,
    #[nested(id_prefix = "slot8", group = "Slot 8")]
    pub slot8: SlotParams,
    #[nested(id_prefix = "slot9", group = "Slot 9")]
    pub slot9: SlotParams,
    #[nested(id_prefix = "slot10", group = "Slot 10")]
    pub slot10: SlotParams,
    #[nested(id_prefix = "slot11", group = "Slot 11")]
    pub slot11: SlotParams,
    #[nested(id_prefix = "slot12", group = "Slot 12")]
    pub slot12: SlotParams,
    #[nested(id_prefix = "slot13", group = "Slot 13")]
    pub slot13: SlotParams,
    #[nested(id_prefix = "slot14", group = "Slot 14")]
    pub slot14: SlotParams,
    #[nested(id_prefix = "slot15", group = "Slot 15")]
    pub slot15: SlotParams,
    #[nested(id_prefix = "slot16", group = "Slot 16")]
    pub slot16: SlotParams,

    // The looper's length and its click (#450), and its count-in (#451). They went in at the end, so every
    // parameter before them keeps its place for a host that shows them in order. Not part of a
    // sound, so presets leave them alone like the looper's level
    /// How many bars of the click a loop is, or Free
    #[id = "looper_bars"]
    pub looper_bars: EnumParam<looper::LoopBars>,
    /// Whether the click goes on while the loop plays
    #[id = "looper_click"]
    pub looper_click: EnumParam<looper::LoopClick>,
    /// How many bars of the click are played before a recording starts (#451)
    #[id = "looper_count_in"]
    pub looper_count_in: EnumParam<looper::CountIn>,
    /// How loud track 2 and track 3 of the looper are (#452); `looper_level` is track 1's
    #[id = "looper_level_2"]
    pub looper_level_2: FloatParam,
    #[id = "looper_level_3"]
    pub looper_level_3: FloatParam,

    // The More side of each slot (#480): `slot<n>_m1` to `slot<n>_m3`, appended after every
    // other parameter so no id moves. Used by a kind that has a More list, none yet
    #[nested(id_prefix = "slot1", group = "Slot 1")]
    pub more1: SlotMoreParams,
    #[nested(id_prefix = "slot2", group = "Slot 2")]
    pub more2: SlotMoreParams,
    #[nested(id_prefix = "slot3", group = "Slot 3")]
    pub more3: SlotMoreParams,
    #[nested(id_prefix = "slot4", group = "Slot 4")]
    pub more4: SlotMoreParams,
    #[nested(id_prefix = "slot5", group = "Slot 5")]
    pub more5: SlotMoreParams,
    #[nested(id_prefix = "slot6", group = "Slot 6")]
    pub more6: SlotMoreParams,
    #[nested(id_prefix = "slot7", group = "Slot 7")]
    pub more7: SlotMoreParams,
    #[nested(id_prefix = "slot8", group = "Slot 8")]
    pub more8: SlotMoreParams,
    #[nested(id_prefix = "slot9", group = "Slot 9")]
    pub more9: SlotMoreParams,
    #[nested(id_prefix = "slot10", group = "Slot 10")]
    pub more10: SlotMoreParams,
    #[nested(id_prefix = "slot11", group = "Slot 11")]
    pub more11: SlotMoreParams,
    #[nested(id_prefix = "slot12", group = "Slot 12")]
    pub more12: SlotMoreParams,
    #[nested(id_prefix = "slot13", group = "Slot 13")]
    pub more13: SlotMoreParams,
    #[nested(id_prefix = "slot14", group = "Slot 14")]
    pub more14: SlotMoreParams,
    #[nested(id_prefix = "slot15", group = "Slot 15")]
    pub more15: SlotMoreParams,
    #[nested(id_prefix = "slot16", group = "Slot 16")]
    pub more16: SlotMoreParams,

    // How the drive pedal clips (#481). After every other parameter, so none moves. Part of a
    // sound: presets hold it. It has no control on the pedal's face
    #[id = "drive_voicing"]
    pub drive_voicing: EnumParam<DriveVoicing>,

    // The EQ's cuts (#482), on its More side: Off at 0.0, a high-pass and a low-pass whose
    // corners move in as the dial goes up. After every other parameter, so none moves. Part of
    // a sound: presets hold them
    #[id = "eq_low_cut"]
    pub eq_low_cut: FloatParam,

    #[id = "eq_high_cut"]
    pub eq_high_cut: FloatParam,

    // How the fuzz pedal sounds (#483). After every other parameter, so none moves. Part of a
    // sound: presets hold it
    #[id = "fuzz_voicing"]
    pub fuzz_voicing: EnumParam<FuzzVoicing>,

    // The gate's More side: the hum canceller, the detector's high-pass and how far down the gate
    // closes. Off (Full) at 0.0. After every other parameter, so none moves. Part of a sound:
    // presets hold them
    #[id = "gate_hum"]
    pub gate_hum: FloatParam,

    #[id = "gate_listen"]
    pub gate_listen: FloatParam,

    #[id = "gate_floor"]
    pub gate_floor: FloatParam,

    // The Delay's More side (#602): the repeats' high-pass and low-pass and the ducker, Off at
    // 0.0. After every other parameter, so none moves. Part of a sound: presets hold them
    #[id = "delay_low_cut"]
    pub delay_low_cut: FloatParam,

    #[id = "delay_high_cut"]
    pub delay_high_cut: FloatParam,

    #[id = "delay_duck"]
    pub delay_duck: FloatParam,

    // The Reverb's More side (#603): a wait before the tail, and a high-pass and a low-pass on
    // it, Off at 0.0. After every other parameter, so none moves. Part of a sound: presets hold them
    #[id = "reverb_pre_delay"]
    pub reverb_pre_delay: FloatParam,

    #[id = "reverb_low_cut"]
    pub reverb_low_cut: FloatParam,

    #[id = "reverb_high_cut"]
    pub reverb_high_cut: FloatParam,

    /// The tremolo follows the song's tempo: the Rate knob picks `trem_note`, and `trem_rate`
    /// keeps its Hz for when Sync is off (and for a host that gives no tempo)
    #[id = "trem_sync"]
    pub trem_sync: BoolParam,

    #[id = "trem_note"]
    pub trem_note: EnumParam<NoteValue>,

    /// Width (#612): the finished sound spread into stereo, Off at 0.0 (`width::Widener`). After
    /// every other parameter, so none moves. Part of a sound: presets hold it
    #[id = "width"]
    pub width: FloatParam,

    /// The Comp's More side (#730): Blend, how much of the untouched signal is mixed back in,
    /// Off at 0.0 (`comp::blend_share`)
    #[id = "comp_blend"]
    pub comp_blend: FloatParam,

    /// What the reverb sounds like (#731): Room as it was, Plate or Spring. Part of a sound:
    /// presets hold it
    #[id = "reverb_voicing"]
    pub reverb_voicing: EnumParam<ReverbVoicing>,

    // The fourth More value of each slot (#731): `slot<n>_m4`, apart from the other three so that
    // no id moves. The Reverb's voicing uses it
    #[nested(id_prefix = "slot1", group = "Slot 1")]
    pub fourth1: SlotFourthParams,
    #[nested(id_prefix = "slot2", group = "Slot 2")]
    pub fourth2: SlotFourthParams,
    #[nested(id_prefix = "slot3", group = "Slot 3")]
    pub fourth3: SlotFourthParams,
    #[nested(id_prefix = "slot4", group = "Slot 4")]
    pub fourth4: SlotFourthParams,
    #[nested(id_prefix = "slot5", group = "Slot 5")]
    pub fourth5: SlotFourthParams,
    #[nested(id_prefix = "slot6", group = "Slot 6")]
    pub fourth6: SlotFourthParams,
    #[nested(id_prefix = "slot7", group = "Slot 7")]
    pub fourth7: SlotFourthParams,
    #[nested(id_prefix = "slot8", group = "Slot 8")]
    pub fourth8: SlotFourthParams,
    #[nested(id_prefix = "slot9", group = "Slot 9")]
    pub fourth9: SlotFourthParams,
    #[nested(id_prefix = "slot10", group = "Slot 10")]
    pub fourth10: SlotFourthParams,
    #[nested(id_prefix = "slot11", group = "Slot 11")]
    pub fourth11: SlotFourthParams,
    #[nested(id_prefix = "slot12", group = "Slot 12")]
    pub fourth12: SlotFourthParams,
    #[nested(id_prefix = "slot13", group = "Slot 13")]
    pub fourth13: SlotFourthParams,
    #[nested(id_prefix = "slot14", group = "Slot 14")]
    pub fourth14: SlotFourthParams,
    #[nested(id_prefix = "slot15", group = "Slot 15")]
    pub fourth15: SlotFourthParams,
    #[nested(id_prefix = "slot16", group = "Slot 16")]
    pub fourth16: SlotFourthParams,
}

/// A looper track's level: -60 to +6 dB, 0 dB (the same for all three)
fn looper_level_param(name: &str) -> FloatParam {
    FloatParam::new(
        name,
        looper::LEVEL_DEFAULT_DB,
        FloatRange::Linear { min: looper::LEVEL_MIN_DB, max: looper::LEVEL_MAX_DB },
    )
    .with_unit(" dB")
    .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for GuitarAmpPlugin {
    fn default() -> Self {
        let chain = AmpChain::new();
        let cab_loader = Arc::new(CabLoader::new(chain.cab_stage(), chain.sample_rate()));
        Self {
            params: Arc::new(GuitarAmpParams::default()),
            chain,
            cab_loader,
            cab_load_due: false,
            metronome: Metronome::new(),
            looper: Looper::new(),
            midi: midi::MidiInbox::new(),
        }
    }
}

impl Default for GuitarAmpParams {
    fn default() -> Self {
        // Every default comes from the settings the chain itself starts with, and the
        // ranges from the limits the chain and the effects keep to
        let defaults = AmpSettings::default();
        let chain = StoredChain::new();
        let legacy_order = chain.legacy();
        Self {
            editor_state: editor::default_state(),
            update: Arc::default(),
            preset: std::sync::atomic::AtomicU32::new(0),
            user_preset: std::sync::Mutex::new(String::new()),
            preset_bank: std::sync::Mutex::new(String::new()),
            cabinet: std::sync::Mutex::new(String::new()),
            chain,
            looper_preset: std::sync::Mutex::new(String::new()),
            looper_jam: std::sync::Mutex::new(None),
            legacy_order,
            dial_memory: DialMemory::new([
                defaults.gain,
                defaults.bass,
                defaults.mid,
                defaults.treble,
                defaults.presence,
                defaults.master,
            ]),
            dial_memory_second: DialMemory::new(defaults.second.dials()),
            cabinet_second: second::SecondCabinet::new(),

            bypass: BoolParam::new("Bypass", defaults.bypass).make_bypass(),

            in_gain: FloatParam::new(
                "Input",
                defaults.in_gain_db,
                FloatRange::Linear { min: IN_GAIN_DB[0], max: IN_GAIN_DB[1] },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            gate_on: BoolParam::new("Gate", defaults.gate_on),
            gate_thresh: FloatParam::new(
                "Gate Threshold",
                defaults.gate_thresh_db,
                FloatRange::Linear { min: GATE_THRESHOLD_DB[0], max: GATE_THRESHOLD_DB[1] },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            gate_release: FloatParam::new(
                "Gate Release",
                defaults.gate_release_ms,
                FloatRange::Skewed {
                    min: GATE_RELEASE_MS[0],
                    max: GATE_RELEASE_MS[1],
                    factor: FloatRange::skew_factor(-1.0), // More resolution at low end
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            fuzz_on: BoolParam::new("Fuzz", defaults.fuzz.on),
            fuzz_fuzz: dial_param("Fuzz Amount", defaults.fuzz.fuzz),
            fuzz_tone: dial_param("Fuzz Tone", defaults.fuzz.tone),

            comp_on: BoolParam::new("Comp", defaults.comp.on),
            comp_sustain: dial_param("Comp Sustain", defaults.comp.sustain),
            comp_level: dial_param("Comp Level", defaults.comp.level),

            drive_on: BoolParam::new("Drive", defaults.drive_on),
            drive_gain: dial_param("Drive Gain", defaults.drive_gain),
            drive_tone: dial_param("Drive Tone", defaults.drive_tone),
            drive_level: dial_param("Drive Level", defaults.drive_level),

            amp: EnumParam::new("Amp", defaults.amp),

            gain: dial_param("Gain", defaults.gain),
            bass: dial_param("Bass", defaults.bass),
            mid: dial_param("Mid", defaults.mid),
            treble: dial_param("Treble", defaults.treble),
            presence: dial_param("Presence", defaults.presence),
            master: dial_param("Master", defaults.master),

            amp2_on: BoolParam::new("Amp 2", defaults.second.on),
            amp2: EnumParam::new("Amp 2 Model", defaults.second.amp),
            amp2_gain: dial_param("Amp 2 Gain", defaults.second.gain),
            amp2_bass: dial_param("Amp 2 Bass", defaults.second.bass),
            amp2_mid: dial_param("Amp 2 Mid", defaults.second.mid),
            amp2_treble: dial_param("Amp 2 Treble", defaults.second.treble),
            amp2_presence: dial_param("Amp 2 Presence", defaults.second.presence),
            amp2_master: dial_param("Amp 2 Master", defaults.second.master),
            amp_blend: dial_param("Amp Blend", defaults.blend),

            chorus_on: BoolParam::new("Chorus", defaults.chorus.on),
            chorus_rate: rate_param(
                "Chorus Rate",
                defaults.chorus.rate_hz,
                chorus::RATE_MIN_HZ,
                chorus::RATE_MAX_HZ,
            ),
            chorus_depth: percent_param("Chorus Depth", defaults.chorus.depth, 1.0),
            phaser_on: BoolParam::new("Phaser", defaults.phaser.on),
            phaser_rate: rate_param(
                "Phaser Rate",
                defaults.phaser.rate_hz,
                phaser::RATE_MIN_HZ,
                phaser::RATE_MAX_HZ,
            ),
            phaser_depth: percent_param("Phaser Depth", defaults.phaser.depth, 1.0),
            flanger_on: BoolParam::new("Flanger", defaults.flanger.on),
            flanger_rate: rate_param(
                "Flanger Rate",
                defaults.flanger.rate_hz,
                flanger::RATE_MIN_HZ,
                flanger::RATE_MAX_HZ,
            ),
            flanger_depth: percent_param("Flanger Depth", defaults.flanger.depth, 1.0),
            trem_on: BoolParam::new("Tremolo", defaults.tremolo.on),
            trem_rate: rate_param(
                "Tremolo Rate",
                defaults.tremolo.rate_hz,
                tremolo::RATE_MIN_HZ,
                tremolo::RATE_MAX_HZ,
            ),
            trem_depth: percent_param("Tremolo Depth", defaults.tremolo.depth, 1.0),

            cab_on: BoolParam::new("Cabinet", defaults.cab_on),
            cab_mic: dial_param("Cab Mic", defaults.cab_mic),
            cab_res: dial_param("Cab Resonance", defaults.cab_res),
            cab_mic_type: EnumParam::new("Cab Mic Type", defaults.mic_type),

            delay_on: BoolParam::new("Delay", defaults.delay.on),
            delay_time: FloatParam::new(
                "Delay Time",
                defaults.delay.time_ms,
                FloatRange::Skewed {
                    min: TIME_MIN_MS,
                    max: TIME_MAX_MS,
                    factor: FloatRange::skew_factor(-1.0), // More resolution at low end
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            delay_feedback: percent_param("Delay Feedback", defaults.delay.feedback, FEEDBACK_MAX),
            delay_mix: percent_param("Delay Mix", defaults.delay.mix, 1.0),
            // Off, so a project or a preset from before sounds as it did
            delay_sync: BoolParam::new("Delay Sync", false),
            delay_note: EnumParam::new("Delay Note", DELAY_NOTE),

            reverb_on: BoolParam::new("Reverb", defaults.reverb.on),
            reverb_decay: FloatParam::new(
                "Reverb Decay",
                defaults.reverb.decay_s,
                FloatRange::Skewed {
                    min: DECAY_MIN_S,
                    max: DECAY_MAX_S,
                    factor: FloatRange::skew_factor(-1.0), // More resolution at low end
                },
            )
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            reverb_mix: percent_param("Reverb Mix", defaults.reverb.mix, 1.0),

            out_level: FloatParam::new(
                "Output",
                defaults.out_level,
                FloatRange::Skewed {
                    min: util::db_to_gain(LEVEL_MIN_DB),
                    max: util::db_to_gain(LEVEL_MAX_DB),
                    factor: FloatRange::gain_skew_factor(LEVEL_MIN_DB, LEVEL_MAX_DB),
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),

            tuner_on: BoolParam::new("Tuner", defaults.tuner_on).non_automatable(),

            metronome_on: BoolParam::new("Metronome", false),
            metronome_bpm: FloatParam::new(
                "Metronome Tempo",
                metronome::BPM_DEFAULT,
                FloatRange::Linear { min: metronome::BPM_MIN, max: metronome::BPM_MAX },
            )
            .with_step_size(1.0)
            .with_unit(" bpm")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),
            metronome_sync: BoolParam::new("Metronome Sync", false),
            metronome_time_sig: EnumParam::new("Metronome Time Signature", TimeSignature::FourFour),
            metronome_volume: FloatParam::new(
                "Metronome Volume",
                metronome::VOLUME_DEFAULT_DB,
                FloatRange::Linear { min: metronome::VOLUME_MIN_DB, max: metronome::VOLUME_MAX_DB },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            metronome_sound: EnumParam::new("Metronome Sound", Sound::Woodblock),

            pitch_on: BoolParam::new("Pitch", defaults.pitch.on),
            pitch_semitones: IntParam::new(
                "Pitch Semitones",
                defaults.pitch.semitones,
                IntRange::Linear { min: SEMITONES[0], max: SEMITONES[1] },
            )
            .with_value_to_string(Arc::new(|semitones| format!("{semitones:+}").replace("+0", "0")))
            .with_string_to_value(Arc::new(|text| text.trim().parse::<i32>().ok())),
            pitch_blend: percent_param("Pitch Blend", defaults.pitch.blend, 1.0),
            pitch_latency: FloatParam::new(
                "Pitch Tracking",
                defaults.pitch.latency_ms,
                FloatRange::Skewed {
                    min: LATENCY_MS[0],
                    max: LATENCY_MS[1],
                    factor: FloatRange::skew_factor(-1.0), // More resolution at low end
                },
            )
            .with_unit(" ms")
            .with_value_to_string(formatters::v2s_f32_rounded(0)),

            metronome_out: EnumParam::new("Metronome Output", ClickOut::Mixed),

            eq_on: BoolParam::new("EQ", defaults.eq.on),
            eq_low: dial_param("EQ Low", defaults.eq.low),
            eq_mid: dial_param("EQ Mid", defaults.eq.mid),
            eq_freq: dial_param("EQ Freq", defaults.eq.freq),
            eq_high: dial_param("EQ High", defaults.eq.high),

            wah_on: BoolParam::new("Wah", defaults.wah.on),
            wah_pedal: dial_param("Wah Pedal", defaults.wah.pedal),
            wah_q: dial_param("Wah Bite", defaults.wah.bite),
            wah_mode: EnumParam::new("Wah Mode", defaults.wah.mode),
            wah_sens: dial_param("Wah Sens", defaults.wah.sens),

            looper_level: looper_level_param("Looper Level"),

            slot1: SlotParams::new(1),
            slot2: SlotParams::new(2),
            slot3: SlotParams::new(3),
            slot4: SlotParams::new(4),
            slot5: SlotParams::new(5),
            slot6: SlotParams::new(6),
            slot7: SlotParams::new(7),
            slot8: SlotParams::new(8),
            slot9: SlotParams::new(9),
            slot10: SlotParams::new(10),
            slot11: SlotParams::new(11),
            slot12: SlotParams::new(12),
            slot13: SlotParams::new(13),
            slot14: SlotParams::new(14),
            slot15: SlotParams::new(15),
            slot16: SlotParams::new(16),

            looper_bars: EnumParam::new("Looper Bars", looper::LoopBars::Free),
            looper_click: EnumParam::new("Looper Click", looper::LoopClick::Always),
            looper_count_in: EnumParam::new("Looper Count-in", looper::CountIn::Off),
            looper_level_2: looper_level_param("Looper Level 2"),
            looper_level_3: looper_level_param("Looper Level 3"),
            more1: SlotMoreParams::new(1),
            more2: SlotMoreParams::new(2),
            more3: SlotMoreParams::new(3),
            more4: SlotMoreParams::new(4),
            more5: SlotMoreParams::new(5),
            more6: SlotMoreParams::new(6),
            more7: SlotMoreParams::new(7),
            more8: SlotMoreParams::new(8),
            more9: SlotMoreParams::new(9),
            more10: SlotMoreParams::new(10),
            more11: SlotMoreParams::new(11),
            more12: SlotMoreParams::new(12),
            more13: SlotMoreParams::new(13),
            more14: SlotMoreParams::new(14),
            more15: SlotMoreParams::new(15),
            more16: SlotMoreParams::new(16),
            drive_voicing: EnumParam::new("Drive Voicing", defaults.drive_voicing),
            eq_low_cut: cut_param("EQ Low Cut", defaults.eq.low_cut),
            eq_high_cut: cut_param("EQ High Cut", defaults.eq.high_cut),
            fuzz_voicing: EnumParam::new("Fuzz Voicing", defaults.fuzz.voicing),
            gate_hum: hum_param("Gate Hum", defaults.gate_hum),
            gate_listen: more_dial_param("Gate Listen", defaults.gate_listen, "Off", |dial| {
                gate::listen_hz(dial).map(|hz| format!("{} Hz", hz.round()))
            }),
            gate_floor: more_dial_param("Gate Floor", defaults.gate_floor, "Full", |dial| {
                gate::floor_db(dial).map(|db| format!("-{} dB", db.round()))
            }),
            delay_low_cut: cut_param("Delay Low Cut", defaults.delay.low_cut),
            delay_high_cut: cut_param("Delay High Cut", defaults.delay.high_cut),
            delay_duck: cut_param("Delay Ducker", defaults.delay.duck),
            reverb_pre_delay: pre_delay_param("Reverb Pre-delay", defaults.reverb.pre_delay),
            reverb_low_cut: cut_param("Reverb Low Cut", defaults.reverb.tail_low_cut),
            reverb_high_cut: cut_param("Reverb High Cut", defaults.reverb.tail_high_cut),
            trem_sync: BoolParam::new("Tremolo Sync", false),
            trem_note: EnumParam::new("Tremolo Note", TREM_NOTE),
            width: cut_param("Width", defaults.width),
            comp_blend: cut_param("Comp Blend", defaults.comp.blend),
            reverb_voicing: EnumParam::new("Reverb Voicing", defaults.reverb.voicing),
            fourth1: SlotFourthParams::new(1),
            fourth2: SlotFourthParams::new(2),
            fourth3: SlotFourthParams::new(3),
            fourth4: SlotFourthParams::new(4),
            fourth5: SlotFourthParams::new(5),
            fourth6: SlotFourthParams::new(6),
            fourth7: SlotFourthParams::new(7),
            fourth8: SlotFourthParams::new(8),
            fourth9: SlotFourthParams::new(9),
            fourth10: SlotFourthParams::new(10),
            fourth11: SlotFourthParams::new(11),
            fourth12: SlotFourthParams::new(12),
            fourth13: SlotFourthParams::new(13),
            fourth14: SlotFourthParams::new(14),
            fourth15: SlotFourthParams::new(15),
            fourth16: SlotFourthParams::new(16),
        }
    }
}

impl GuitarAmpParams {
    /// The amp's own six dials, in the order they stand on the head
    pub fn amp_dials(&self) -> [&FloatParam; 6] {
        [&self.gain, &self.bass, &self.mid, &self.treble, &self.presence, &self.master]
    }

    /// The second amp's six dials, in the order they stand on the head
    pub fn amp2_dials(&self) -> [&FloatParam; 6] {
        [
            &self.amp2_gain,
            &self.amp2_bass,
            &self.amp2_mid,
            &self.amp2_treble,
            &self.amp2_presence,
            &self.amp2_master,
        ]
    }

    /// What the metronome is told this block: the knobs, and the host's tempo and transport
    /// where Sync is on. The tuner hushes it in `process`, but its clock runs on, so the loop,
    /// which counts in the click's bars, stays in step
    fn metronome_settings(
        &self,
        tempo: Option<f64>,
        playing: bool,
        beats: Option<f64>,
    ) -> MetronomeSettings {
        let sync = self.metronome_sync.value();
        MetronomeSettings {
            on: self.metronome_on.value(),
            bpm: self.metronome_bpm.value(),
            sync,
            time_signature: self.metronome_time_sig.value(),
            gain: metronome::volume_gain(self.metronome_volume.value()),
            sound: self.metronome_sound.value(),
            host_tempo: if sync { tempo } else { None },
            host_playing: playing,
            host_beats: if sync { beats } else { None },
            // Set by `process`, which knows what the looper is doing
            hushed: false,
        }
    }

    /// What the knobs say now, with the song at `tempo_bpm` (`None` where the host gives
    /// no tempo)
    #[cfg(test)]
    fn settings(&self, tempo_bpm: Option<f64>) -> AmpSettings {
        self.settings_on(Layout::of(&self.chain.get()), tempo_bpm)
    }

    /// Whether anything that plays follows the song's tempo, so `process` asks the host for it:
    /// the Delay's or the Tremolo's Sync, on the pedal or on a block on a slot. The Delay is
    /// asked whether it is on or not (its tail keeps its time); the Tremolo has no tail, so
    /// only while it is on. Reads parameters only: no lock, no allocation
    fn wants_tempo(&self, layout: &Layout) -> bool {
        layout.voices().iter().any(|voice| match *voice {
            Voice::Home(Pedal::Delay) => self.delay_sync.value(),
            Voice::Home(Pedal::Tremolo) => self.trem_on.value() && self.trem_sync.value(),
            Voice::Slot { kind: EffectKind::Delay, slot, .. } => {
                let slot = self.slot(slot as usize);
                self.delay_sync.preview_plain(slot.k4.value())
            }
            Voice::Slot { kind: EffectKind::Tremolo, slot, .. } => {
                let slot = self.slot(slot as usize);
                slot.on.value() && self.trem_sync.preview_plain(slot.k3.value())
            }
            _ => false,
        })
    }

    /// Whether a pedal that plays keeps time with the song's bar, so `process` works out where
    /// the song is: a Slicer that is switched on
    fn wants_song(&self, layout: &Layout) -> bool {
        layout.voices().iter().any(|voice| match *voice {
            Voice::Slot { kind: EffectKind::Slicer, slot, .. } => {
                self.slot(slot as usize).on.value()
            }
            _ => false,
        })
    }

    fn settings_on(&self, layout: Layout, tempo_bpm: Option<f64>) -> AmpSettings {
        AmpSettings {
            bypass: self.bypass.value(),
            in_gain_db: self.in_gain.value(),
            gate_on: self.gate_on.value(),
            gate_thresh_db: self.gate_thresh.value(),
            gate_release_ms: self.gate_release.value(),
            gate_hum: self.gate_hum.value(),
            gate_listen: self.gate_listen.value(),
            gate_floor: self.gate_floor.value(),
            fuzz: FuzzSettings {
                on: self.fuzz_on.value(),
                fuzz: self.fuzz_fuzz.value(),
                tone: self.fuzz_tone.value(),
                voicing: self.fuzz_voicing.value(),
            },
            comp: CompSettings {
                on: self.comp_on.value(),
                sustain: self.comp_sustain.value(),
                level: self.comp_level.value(),
                blend: self.comp_blend.value(),
            },
            eq: EqSettings {
                on: self.eq_on.value(),
                low: self.eq_low.value(),
                mid: self.eq_mid.value(),
                freq: self.eq_freq.value(),
                high: self.eq_high.value(),
                low_cut: self.eq_low_cut.value(),
                high_cut: self.eq_high_cut.value(),
            },
            wah: WahSettings {
                on: self.wah_on.value(),
                mode: self.wah_mode.value(),
                pedal: self.wah_pedal.value(),
                bite: self.wah_q.value(),
                sens: self.wah_sens.value(),
            },
            pitch: PitchSettings {
                on: self.pitch_on.value(),
                semitones: self.pitch_semitones.value(),
                blend: self.pitch_blend.value(),
                latency_ms: self.pitch_latency.value(),
            },
            drive_on: self.drive_on.value(),
            drive_gain: self.drive_gain.value(),
            drive_tone: self.drive_tone.value(),
            drive_level: self.drive_level.value(),
            drive_voicing: self.drive_voicing.value(),
            amp: self.amp.value(),
            gain: self.gain.value(),
            bass: self.bass.value(),
            mid: self.mid.value(),
            treble: self.treble.value(),
            presence: self.presence.value(),
            master: self.master.value(),
            second: SecondSettings {
                on: self.amp2_on.value(),
                amp: self.amp2.value(),
                speaker: self.cabinet_second.get(),
                gain: self.amp2_gain.value(),
                bass: self.amp2_bass.value(),
                mid: self.amp2_mid.value(),
                treble: self.amp2_treble.value(),
                presence: self.amp2_presence.value(),
                master: self.amp2_master.value(),
            },
            blend: self.amp_blend.value(),
            chorus: ChorusSettings {
                on: self.chorus_on.value(),
                rate_hz: self.chorus_rate.value(),
                depth: self.chorus_depth.value(),
            },
            phaser: PhaserSettings {
                on: self.phaser_on.value(),
                rate_hz: self.phaser_rate.value(),
                depth: self.phaser_depth.value(),
            },
            flanger: FlangerSettings {
                on: self.flanger_on.value(),
                rate_hz: self.flanger_rate.value(),
                depth: self.flanger_depth.value(),
            },
            tremolo: TremoloSettings {
                on: self.trem_on.value(),
                rate_hz: tremolo_rate_hz(
                    self.trem_rate.value(),
                    self.trem_sync.value(),
                    self.trem_note.value(),
                    tempo_bpm,
                ),
                depth: self.trem_depth.value(),
            },
            cab_on: self.cab_on.value(),
            cab_mic: self.cab_mic.value(),
            cab_res: self.cab_res.value(),
            mic_type: self.cab_mic_type.value(),
            delay: DelaySettings {
                on: self.delay_on.value(),
                time_ms: delay_time_ms(
                    self.delay_time.value(),
                    self.delay_sync.value(),
                    self.delay_note.value(),
                    tempo_bpm,
                ),
                feedback: self.delay_feedback.value(),
                mix: self.delay_mix.value(),
                low_cut: self.delay_low_cut.value(),
                high_cut: self.delay_high_cut.value(),
                duck: self.delay_duck.value(),
            },
            reverb: ReverbSettings {
                on: self.reverb_on.value(),
                decay_s: self.reverb_decay.value(),
                mix: self.reverb_mix.value(),
                pre_delay: self.reverb_pre_delay.value(),
                tail_low_cut: self.reverb_low_cut.value(),
                tail_high_cut: self.reverb_high_cut.value(),
                voicing: self.reverb_voicing.value(),
            },
            out_level: self.out_level.value(),
            width: self.width.value(),
            tuner_on: self.tuner_on.value(),
            slots: self.slot_settings(&layout, tempo_bpm),
            layout,
            // `process` puts it in, where a pedal follows it (`wants_song`)
            song: Song::default(),
        }
    }
}

/// The delay's time: the Time knob's ms, or with Sync on the note it picks at the song's tempo,
/// kept to the delay's range. A tempo that changes glides as a turn of the knob does
fn delay_time_ms(knob_ms: f32, sync: bool, note: NoteValue, tempo_bpm: Option<f64>) -> f32 {
    suite_common::dsp::delay_time_ms(
        knob_ms,
        sync.then_some(note),
        tempo_bpm,
        TIME_MIN_MS,
        TIME_MAX_MS,
    )
}

/// The tremolo's rate: the Rate knob's Hz, or with Sync on one turn per note at the song's tempo,
/// kept to the synced range. A tempo that changes glides as a turn of the knob does
fn tremolo_rate_hz(knob_hz: f32, sync: bool, note: NoteValue, tempo_bpm: Option<f64>) -> f32 {
    suite_common::dsp::note_rate_hz(
        knob_hz,
        sync.then_some(note),
        tempo_bpm,
        tremolo::SYNC_MIN_HZ,
        tremolo::SYNC_MAX_HZ,
    )
}

/// Before #730 the Comp had no More side, so the `slot<n>_m1` of a Comp on a slot of its own
/// held whatever the last block on that slot left, saved and unheard. It is the Blend now: in a
/// state that names no `comp_blend`, which is one from before, those are set to 0.0 (Off)
fn blend_off_on_comp_slots(state: &mut PluginState) {
    if state.params.contains_key("comp_blend") {
        return;
    }
    let Some(chain) = state.fields.get("chain") else { return };
    for slot in 1..=slots::MAX_SLOTS {
        // The field is the JSON list of `Chain::ids`: `comp@13` is a Comp on slot 13
        if chain.contains(&format!("\"comp@{slot}\"")) {
            let off = nih_plug::wrapper::state::ParamValue::F32(0.0);
            state.params.insert(format!("slot{slot}_m1"), off);
        }
    }
}

/// 0.0-1.0 parameter shown as an amp dial, 0.0 to 10.0
fn dial_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(Arc::new(|value| format!("{:.1}", value * 10.0)))
        .with_string_to_value(Arc::new(|text| {
            text.trim().parse::<f32>().ok().map(|dial| dial / 10.0)
        }))
}

/// A cut's dial: `dial_param`'s 0.0 to 10.0, with Off at 0.0 (`eq::low_cut_hz`). Width's and the
/// Comp's Blend too
fn cut_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(Arc::new(|value| {
            if value < 0.01 {
                "Off".to_owned()
            } else {
                format!("{:.1}", value * 10.0)
            }
        }))
        .with_string_to_value(Arc::new(|text| {
            let text = text.trim();
            if text.eq_ignore_ascii_case("off") {
                Some(0.0)
            } else {
                text.parse::<f32>().ok().map(|dial| dial / 10.0)
            }
        }))
}

/// The gate's Hum: Off at 0.0, then the mains in Hz, shown and typed as that
/// (`gate::hum_hz`: 50 or 60)
fn hum_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(Arc::new(|dial| match gate::hum_hz(dial) {
            Some(hz) => format!("{} Hz", hz.round()),
            None => "Off".to_owned(),
        }))
        .with_string_to_value(Arc::new(|text| {
            let text = text.trim();
            if text.eq_ignore_ascii_case("off") {
                return Some(0.0);
            }
            let number = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
            number.parse::<f32>().ok().map(gate::hum_dial)
        }))
}

/// The Reverb's Pre-delay: Off at 0.0, then the wait in ms, shown and typed as that
/// (`reverb::pre_delay_ms`)
fn pre_delay_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(Arc::new(|dial| match reverb::pre_delay_ms(dial) {
            Some(ms) => format!("{} ms", ms.round()),
            None => "Off".to_owned(),
        }))
        .with_string_to_value(Arc::new(|text| {
            let text = text.trim();
            if text.eq_ignore_ascii_case("off") {
                return Some(0.0);
            }
            let number = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
            number.parse::<f32>().ok().map(|ms| (ms / reverb::PRE_DELAY_MAX_MS).clamp(0.0, 1.0))
        }))
}

/// A 0.0 to 1.0 dial of a More side that reads as `off` at 0.0 and as `shown` after that;
/// typed, it takes the number shown or `off`. Only the dial (0.0 to 10.0) is typed back
fn more_dial_param(
    name: &str,
    default: f32,
    off: &'static str,
    shown: fn(f32) -> Option<String>,
) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_value_to_string(Arc::new(move |dial| shown(dial).unwrap_or_else(|| off.to_owned())))
        .with_string_to_value(Arc::new(move |text| {
            let text = text.trim();
            if text.eq_ignore_ascii_case(off) || text.eq_ignore_ascii_case("off") {
                Some(0.0)
            } else {
                text.parse::<f32>().ok().map(|dial| (dial / 10.0).clamp(0.0, 1.0))
            }
        }))
}

/// The rate of a modulation pedal, in Hz
fn rate_param(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed {
            min,
            max,
            factor: FloatRange::skew_factor(-1.0), // More resolution at low end
        },
    )
    .with_unit(" Hz")
    .with_value_to_string(formatters::v2s_f32_rounded(2))
}

/// 0.0 to `max` parameter shown as a percentage
fn percent_param(name: &str, default: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Plugin for GuitarAmpPlugin {
    const NAME: &'static str = "Hojt Guitar Amp";
    const VENDOR: &'static str = suite_common::VENDOR;
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Both layouts carry one more stereo output, "Metronome", for the click when Metronome
    // Output is Separate. A host that does not use it leaves it off
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_output_ports: CLICK_PORT,
            names: CLICK_PORT_NAME,
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            aux_output_ports: CLICK_PORT,
            names: CLICK_PORT_NAME,
            ..AudioIOLayout::const_default()
        },
    ];

    // Program changes pick a preset in the standalone (#479). A DAW only gives them where its
    // format has them, and the editor loads them, so a closed window ignores them
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;

    // The chain smooths its settings itself, once per chunk
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let params = self.params.clone();
        let cab_loader = self.cab_loader.clone();
        Box::new(move |task| match task {
            Task::LoadCabinet => cab_loader.load(&params.cabinet),
        })
    }

    fn editor(&mut self, async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(
            self.params.clone(),
            self.params.editor_state.clone(),
            self.chain.tuner_reading(),
            self.chain.lamp_reading(),
            self.metronome.reading(),
            self.looper.control(),
            self.cab_loader.clone(),
            self.midi.clone(),
            async_executor,
        )
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.chain.set_sample_rate(buffer_config.sample_rate);
        self.metronome.set_sample_rate(buffer_config.sample_rate);
        self.looper.set_sample_rate(buffer_config.sample_rate);
        // The player's own cabinet is made for one sample rate, and a project that was
        // just loaded may name another file: read it again. The read is not waited for:
        // the first block asks the host to do it in the background, and the amp plays
        // through its own cabinet until the file has been read. With no file chosen no
        // disk is read
        self.cab_loader.set_sample_rate(buffer_config.sample_rate);
        self.cab_load_due = true;
        true
    }

    fn reset(&mut self) {
        self.chain.reset();
        self.metronome.reset();
    }

    /// The tuner is a parameter, so hosts store it, but a project does not open muted
    /// because it was saved while tuning: the switch stays as it is when a state is loaded,
    /// which is off in a plugin that was just created. A project from before the Comp's Blend
    /// opens with it Off on every Comp (`blend_off_on_comp_slots`)
    fn filter_state(state: &mut PluginState) {
        state.params.remove(TUNER_ID);
        blend_off_on_comp_slots(state);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        if std::mem::take(&mut self.cab_load_due) {
            context.execute_background(Task::LoadCabinet);
        }
        // A program change is the editor's to load: only queued here, with no lock and no allocation
        while let Some(event) = context.next_event() {
            self.midi.take(&event);
        }
        // The song's tempo is only asked for while a delay or a tremolo follows it
        let layout = Layout::of(&self.params.chain.get());
        let tempo_bpm =
            if self.params.wants_tempo(&layout) { context.transport().tempo } else { None };
        let mut settings = self.params.settings_on(layout, tempo_bpm);

        // The host's tempo and place are only asked for while the click follows them
        let following = self.params.metronome_on.value() && self.params.metronome_sync.value();
        let (tempo, playing, beats) = if following {
            let transport = context.transport();
            (transport.tempo, transport.playing, transport.pos_beats())
        } else {
            (None, false, None)
        };
        let mut metronome = self.params.metronome_settings(tempo, playing, beats);
        // Where the song is, only while a pedal keeps time with its bar. The standalone program
        // has no song: its transport always runs, at a tempo nobody set, so there it is the click
        if self.params.wants_song(&settings.layout) {
            let host = (context.plugin_api() != PluginApi::Standalone).then(|| context.transport());
            settings.song = Song::followed(
                host.and_then(Song::host_bpm),
                host.and_then(Place::of_host),
                self.metronome.song(&metronome),
                self.params.metronome_bpm.value(),
            );
        }

        match buffer.as_slice() {
            [left, right] => self.chain.process(&settings, left, Some(&mut **right)),
            [mono] => self.chain.process(&settings, mono, None),
            _ => {}
        }

        // The loop records the finished sound and plays on top of it, before the click, which
        // is therefore never in it. A whole bar is the metronome's, where it is on; a set number
        // of bars is that many of them (with the click off the bar is none, so it is Free)
        let bar_samples = self.metronome.bar_samples(&metronome);
        let length_samples = bar_samples.and_then(|bar| {
            let bars = self.params.looper_bars.value().bars()?;
            Some(bar.saturating_mul(bars))
        });
        // A count-in plays that many bars of the click before the recording starts. A click that
        // runs by itself restarts at the press, so the press is its beat one; one that follows the
        // host keeps the host's clock, so the count-in begins on the host's next downbeat (and
        // there is none while the host is stopped, when no downbeat is coming)
        let count_in = bar_samples.and_then(|bar| {
            let bars = self.params.looper_count_in.value().bars()?;
            let following = metronome.sync && metronome.host_tempo.is_some_and(|tempo| tempo > 0.0);
            let (lead, restart) = if following {
                (self.metronome.samples_to_downbeat(&metronome)?, false)
            } else {
                (0, true)
            };
            Some(CountInPlan {
                lead,
                length: bar.saturating_mul(bars),
                bars,
                per_bar: metronome.time_signature.beats(),
                restart,
            })
        });
        let looping = LooperSettings {
            level: looper::level_gain(self.params.looper_level.value()),
            muted: self.params.tuner_on.value(),
            bar_samples,
            downbeat_samples: self.metronome.samples_to_downbeat(&metronome),
            length_samples,
            count_in,
            extra_levels: [
                looper::level_gain(self.params.looper_level_2.value()),
                looper::level_gain(self.params.looper_level_3.value()),
            ],
        };
        match buffer.as_slice() {
            [left, right] => self.looper.process(&looping, left, Some(&mut **right)),
            [mono] => self.looper.process(&looping, mono, None),
            _ => {}
        }
        // A count-in began with the click running by itself: it restarts, the press is its beat one
        if self.looper.take_restart() {
            self.metronome.restart();
        }
        // Click set to Rec only: held back (faded, the clock running on) while the loop plays
        // (a track 2 or 3 that records or waits to counts as a recording, so the click is heard)
        let control = self.looper.control();
        let heard_as =
            if control.extra_recording() { looper::State::Recording } else { control.state() };
        metronome.hushed =
            self.params.looper_click.value().hushes(heard_as) || self.params.tuner_on.value();
        // The click goes on top of the finished sound: the amp never distorts it, and
        // neither the Output knob nor Bypass changes it. The tuner hushes it, the clock running on
        // Mixed: on top of the amp. Separate: alone on the "Metronome" output, and the main
        // output is the amp alone. Where the host gives no such output (the standalone
        // program, or a host that left it off) the click is mixed in, so it is never lost
        // The standalone program is told apart by the wrapper's own api: its audio backends
        // declare the aux output and then throw what is written there away, so the output is
        // not to be trusted there even though it is handed over
        let separate = self.params.metronome_out.value() == ClickOut::Separate
            && context.plugin_api() != PluginApi::Standalone;
        let own = match aux.outputs.first_mut().map(|aux| aux.as_slice()) {
            Some([left, right, ..]) => Some((&mut **left, &mut **right)),
            _ => None,
        };
        match own {
            Some((left, right)) if separate => {
                self.metronome.process_alone(&metronome, left, Some(right));
            }
            own => {
                // A host does not clear an output it is given: silence, not what was there
                if let Some((left, right)) = own {
                    left.fill(0.0);
                    right.fill(0.0);
                }
                match buffer.as_slice() {
                    [left, right] => self.metronome.process(&metronome, left, Some(&mut **right)),
                    [mono] => self.metronome.process(&metronome, mono, None),
                    _ => {}
                }
            }
        }

        // The repeats and the reverb tail go on after the input has stopped. The chain
        // knows when the last of them has died away, to the sample; the host may stop
        // calling from there on. `Tail` would need their length ahead of time, which with
        // feedback is a guess, and gains nothing: CLAP hosts are told to go on either way
        // A click that follows the host waits for the song to play: asleep, the plugin would
        // not be called when it does
        if self.chain.is_idle() && self.metronome.is_idle() && self.looper.is_idle() && !following {
            ProcessStatus::Normal
        } else {
            ProcessStatus::KeepAlive
        }
    }
}

impl ClapPlugin for GuitarAmpPlugin {
    // Frozen: DAW projects find the plugin by this ID. Never change it
    const CLAP_ID: &'static str = "com.guitarpitchshifter.guitar-amp";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A low-latency guitar amp with pedals, cabinet, delay and reverb");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Distortion,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for GuitarAmpPlugin {
    // Frozen: DAW projects find the plugin by this ID. Never change it
    const VST3_CLASS_ID: [u8; 16] = *b"HojtGuitarAmp003";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
    // The delay and reverb ring on after the input stops, for as long as their settings say. A host that asks only once, before the first block, would hear 0
    const VST3_INFINITE_TAIL: bool = true;
}

nih_export_clap!(GuitarAmpPlugin);
// vst3-sys's `vtable` macro, which `nih_export_vst3!` expands, ends an expression with a
// semicolon, which Rust is phasing out (rust-lang/rust#79813). It is in vst3-sys, pinned by
// nih-plug, not in our code: a fixed vst3-sys, pinned through our nih-plug fork, removes this.
// An `allow` on the macro call itself is ignored, so it is on a module around it; the
// factory's `#[no_mangle]` functions are exported from inside a module all the same
#[allow(semicolon_in_expressions_from_non_local_macros)]
mod vst3_export {
    use super::*;
    nih_export_vst3!(GuitarAmpPlugin);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An init context that counts the tasks run on the calling thread
    struct CountingContext(std::cell::Cell<u32>);

    impl InitContext<GuitarAmpPlugin> for CountingContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }
        fn execute(&self, _task: Task) {
            self.0.set(self.0.get() + 1);
        }
        fn set_latency_samples(&self, _samples: u32) {}
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    #[test]
    fn test_activation_does_not_read_the_cabinet_file() {
        let mut amp = GuitarAmpPlugin::default();
        let mut context = CountingContext(std::cell::Cell::new(0));
        let config = BufferConfig {
            sample_rate: 44_100.0,
            min_buffer_size: None,
            max_buffer_size: 512,
            process_mode: ProcessMode::Realtime,
        };
        assert!(amp.initialize(&GuitarAmpPlugin::AUDIO_IO_LAYOUTS[0], &config, &mut context));
        // Nothing was read before `initialize` returned: the first block asks for it
        assert_eq!(context.0.get(), 0);
        assert!(amp.cab_load_due);
    }

    #[test]
    fn test_parameters_start_at_the_settings_the_chain_starts_with() {
        let params = GuitarAmpParams::default();
        assert_eq!(params.settings(None), AmpSettings::default());

        // The values DAW projects were saved against. Changing a default changes how a
        // project sounds that never touched that knob
        let settings = params.settings(None);
        assert!(!settings.bypass && settings.gate_on && !settings.drive_on && settings.cab_on);
        assert_eq!(
            (settings.comp.on, settings.comp.sustain, settings.comp.level),
            (false, 0.5, 0.5)
        );
        assert_eq!((settings.fuzz.on, settings.fuzz.fuzz, settings.fuzz.tone), (false, 0.5, 0.5));
        assert_eq!(
            (settings.eq.on, settings.eq.low, settings.eq.mid, settings.eq.freq, settings.eq.high),
            (false, 0.5, 0.5, 0.5, 0.5)
        );
        assert_eq!(
            (
                settings.pitch.on,
                settings.pitch.semitones,
                settings.pitch.blend,
                settings.pitch.latency_ms
            ),
            (false, 0, 1.0, 15.0)
        );
        assert_eq!(
            (settings.chorus.on, settings.chorus.rate_hz, settings.chorus.depth),
            (false, 0.8, 0.5)
        );
        assert_eq!(
            (settings.phaser.on, settings.phaser.rate_hz, settings.phaser.depth),
            (false, 0.5, 0.5)
        );
        assert_eq!(
            (settings.flanger.on, settings.flanger.rate_hz, settings.flanger.depth),
            (false, 0.3, 0.5)
        );
        assert_eq!(
            (settings.tremolo.on, settings.tremolo.rate_hz, settings.tremolo.depth),
            (false, 5.0, 0.5)
        );
        assert!(!settings.delay.on && !settings.reverb.on && !settings.tuner_on);
        assert_eq!(settings.amp, Amp::Roar);
        assert_eq!(
            (settings.in_gain_db, settings.gate_thresh_db, settings.gate_release_ms),
            (0.0, -60.0, 100.0)
        );
        assert_eq!(
            (settings.drive_gain, settings.drive_tone, settings.drive_level),
            (0.3, 0.5, 0.5)
        );
        assert_eq!(
            [
                settings.gain,
                settings.bass,
                settings.mid,
                settings.treble,
                settings.presence,
                settings.master
            ],
            [0.5; 6]
        );
        assert_eq!((settings.cab_mic, settings.cab_res), (0.5, 0.5));
        // The microphone that was the only one before there were three
        assert_eq!(settings.mic_type, MicType::Dynamic);
        assert_eq!(
            (settings.delay.time_ms, settings.delay.feedback, settings.delay.mix),
            (350.0, 0.35, 0.25)
        );
        assert_eq!((settings.reverb.decay_s, settings.reverb.mix), (1.5, 0.2));
        assert_eq!(settings.out_level, 1.0);
    }

    #[test]
    fn test_the_metronome_starts_off_at_120_in_four_four_and_is_not_a_sound() {
        let params = GuitarAmpParams::default();
        let settings = params.metronome_settings(Some(90.0), false, Some(4.0));
        assert_eq!(settings, MetronomeSettings::default());
        assert!(!settings.on && !settings.sync);
        assert_eq!(
            (settings.bpm, settings.time_signature, settings.sound),
            (120.0, TimeSignature::FourFour, Sound::Woodblock)
        );
        assert!((settings.gain - 0.2512).abs() < 1e-3, "-12 dB");
        assert_eq!(
            (
                metronome::BPM_MIN,
                metronome::BPM_MAX,
                metronome::VOLUME_MIN_DB,
                metronome::VOLUME_MAX_DB
            ),
            (40.0, 300.0, -60.0, 0.0)
        );
        // The host's tempo and place only matter while Sync is on
        assert_eq!((settings.host_tempo, settings.host_beats), (None, None));
        assert!(!params.metronome_sync.default_plain_value());
    }

    #[test]
    fn test_the_metronome_follows_the_knobs_and_the_tuner_silences_it() {
        let params = GuitarAmpParams {
            metronome_on: BoolParam::new("Metronome", true),
            metronome_sync: BoolParam::new("Metronome Sync", true),
            ..GuitarAmpParams::default()
        };
        let settings = params.metronome_settings(Some(90.0), false, Some(4.0));
        assert!(settings.on && settings.sync && !settings.host_playing);
        assert_eq!((settings.host_tempo, settings.host_beats), (Some(90.0), Some(4.0)));
        let tuning = GuitarAmpParams {
            metronome_on: BoolParam::new("Metronome", true),
            tuner_on: BoolParam::new("Tuner", true),
            ..GuitarAmpParams::default()
        };
        assert!(tuning.metronome_settings(None, true, None).on, "the clock runs on while tuning");
    }

    #[test]
    fn test_the_metronome_is_not_part_of_a_projects_tuner_filter_and_has_its_ids() {
        let params = GuitarAmpParams::default();
        let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
        for id in [
            "metronome_on",
            "metronome_bpm",
            "metronome_sync",
            "metronome_time_sig",
            "metronome_volume",
            "metronome_sound",
            "metronome_out",
        ] {
            assert!(ids.iter().any(|each| each == id), "{id}");
        }
    }

    /// A host with no transport and no events: enough while nothing follows the song
    struct PlainHost(PluginApi);

    impl ProcessContext<GuitarAmpPlugin> for PlainHost {
        fn plugin_api(&self) -> PluginApi {
            self.0
        }
        fn execute_background(&self, _task: Task) {}
        fn execute_gui(&self, _task: Task) {}
        fn transport(&self) -> &Transport {
            unimplemented!("nothing here follows the host")
        }
        fn next_event(&mut self) -> Option<PluginNoteEvent<GuitarAmpPlugin>> {
            None
        }
        fn send_event(&mut self, _event: PluginNoteEvent<GuitarAmpPlugin>) {}
        fn set_latency_samples(&self, _samples: u32) {}
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    /// An amp playing a guitar-like tone with the metronome on, the click going `out`
    fn clicking(on: bool, out: ClickOut) -> GuitarAmpPlugin {
        let mut amp = GuitarAmpPlugin {
            params: Arc::new(GuitarAmpParams {
                metronome_on: BoolParam::new("Metronome", on),
                metronome_out: EnumParam::new("Metronome Output", out),
                ..GuitarAmpParams::default()
            }),
            ..GuitarAmpPlugin::default()
        };
        let config = BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: 512,
            process_mode: ProcessMode::Realtime,
        };
        let mut context = CountingContext(std::cell::Cell::new(0));
        assert!(amp.initialize(&GuitarAmpPlugin::AUDIO_IO_LAYOUTS[0], &config, &mut context));
        amp.reset();
        amp
    }

    /// Plays `blocks` blocks of 480 samples through `amp`. Returns the main output and, if
    /// the host gives the "Metronome" output, that one (which starts as noise: an amp that
    /// leaves it unwritten is heard)
    fn play(amp: &mut GuitarAmpPlugin, blocks: usize, with_aux: bool) -> (Vec<f32>, Vec<f32>) {
        play_in(amp, blocks, with_aux, PluginApi::Vst3)
    }

    /// `play` in a host of the given kind
    fn play_in(
        amp: &mut GuitarAmpPlugin,
        blocks: usize,
        with_aux: bool,
        api: PluginApi,
    ) -> (Vec<f32>, Vec<f32>) {
        play_driven(amp, blocks, with_aux, api, |_, _| {})
    }

    /// `play_in`, with `before` called ahead of each block (its number, the amp): the player's
    /// hand on the looper
    fn play_driven(
        amp: &mut GuitarAmpPlugin,
        blocks: usize,
        with_aux: bool,
        api: PluginApi,
        mut before: impl FnMut(usize, &GuitarAmpPlugin),
    ) -> (Vec<f32>, Vec<f32>) {
        const LEN: usize = 480;
        let (mut main_out, mut aux_out) = (Vec::new(), Vec::new());
        for block in 0..blocks {
            before(block, amp);
            let tone = |channel: f32| -> Vec<f32> {
                (0..LEN)
                    .map(|i| {
                        let t = (block * LEN + i) as f32 / 48_000.0;
                        0.3 * (std::f32::consts::TAU * (110.0 + channel) * t).sin()
                    })
                    .collect()
            };
            let (mut left, mut right) = (tone(0.0), tone(1.0));
            let (mut aux_left, mut aux_right) = (vec![0.7f32; LEN], vec![-0.7f32; LEN]);
            let mut buffer = Buffer::default();
            let mut aux_buffer = Buffer::default();
            // SAFETY: the slices are the vectors above, which outlive the buffers, `LEN` long
            unsafe {
                buffer.set_slices(LEN, |slices| {
                    slices.clear();
                    slices.extend([&mut left[..], &mut right[..]]);
                });
                aux_buffer.set_slices(LEN, |slices| {
                    slices.clear();
                    slices.extend([&mut aux_left[..], &mut aux_right[..]]);
                });
            }
            {
                let mut aux_buffers = [aux_buffer];
                let outputs: &mut [Buffer] = if with_aux { &mut aux_buffers } else { &mut [] };
                let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs };
                amp.process(&mut buffer, &mut aux, &mut PlainHost(api));
            }
            drop(buffer);
            main_out.extend(left);
            main_out.extend(right);
            if with_aux {
                aux_out.extend(aux_left);
                aux_out.extend(aux_right);
            }
        }
        (main_out, aux_out)
    }

    #[test]
    fn test_mixed_is_the_click_added_after_the_amp_bit_for_bit_with_or_without_the_aux_output() {
        // What the plugin did before the click had an output of its own: the amp, then the
        // click added to it
        let mut chain = AmpChain::new();
        chain.set_sample_rate(48_000.0);
        let mut old = Metronome::new();
        old.set_sample_rate(48_000.0);
        let params = GuitarAmpParams {
            metronome_on: BoolParam::new("Metronome", true),
            ..GuitarAmpParams::default()
        };
        let settings = params.settings(None);
        let click = params.metronome_settings(None, false, None);
        let mut expected = Vec::new();
        for block in 0..40 {
            let tone = |channel: f32| -> Vec<f32> {
                (0..480)
                    .map(|i| {
                        let t = (block * 480 + i) as f32 / 48_000.0;
                        0.3 * (std::f32::consts::TAU * (110.0 + channel) * t).sin()
                    })
                    .collect()
            };
            let (mut left, mut right) = (tone(0.0), tone(1.0));
            chain.process(&settings, &mut left, Some(&mut right));
            old.process(&click, &mut left, Some(&mut right));
            expected.extend(left);
            expected.extend(right);
        }
        assert!(expected.iter().any(|s| s.abs() > 0.0));

        let (alone, _) = play(&mut clicking(true, ClickOut::Mixed), 40, false);
        assert_eq!(alone, expected, "without the aux output");
        let (with_aux, aux) = play(&mut clicking(true, ClickOut::Mixed), 40, true);
        assert_eq!(with_aux, expected, "with the aux output");
        assert!(aux.iter().all(|s| *s == 0.0), "Mixed leaves the click output silent");
    }

    #[test]
    fn test_separate_leaves_the_amp_alone_on_main_and_the_click_alone_on_its_output() {
        let (amp_only, _) = play(&mut clicking(false, ClickOut::Mixed), 40, false);
        let (mixed, _) = play(&mut clicking(true, ClickOut::Mixed), 40, false);
        assert_ne!(amp_only, mixed, "the test must hear the click");

        let (main, aux) = play(&mut clicking(true, ClickOut::Separate), 40, true);
        assert_eq!(main, amp_only, "the main output is the amp alone");
        // The click on its own: what Mixed added, by itself, the same in both channels
        let mut click = Metronome::new();
        click.set_sample_rate(48_000.0);
        let params = GuitarAmpParams {
            metronome_on: BoolParam::new("Metronome", true),
            ..GuitarAmpParams::default()
        };
        let settings = params.metronome_settings(None, false, None);
        let mut expected = Vec::new();
        for _ in 0..40 {
            let (mut left, mut right) = (vec![0.0f32; 480], vec![0.0f32; 480]);
            click.process(&settings, &mut left, Some(&mut right));
            expected.extend(left);
            expected.extend(right);
        }
        assert!(expected.iter().any(|s| s.abs() > 0.1));
        assert_eq!(aux, expected);

        // Off: the click output is silence, not what the host left in it
        let (_, aux) = play(&mut clicking(false, ClickOut::Separate), 4, true);
        assert!(aux.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn test_separate_without_a_click_output_is_mixed_in_so_it_is_still_heard() {
        let (mixed, _) = play(&mut clicking(true, ClickOut::Mixed), 40, false);
        let (separate, _) = play(&mut clicking(true, ClickOut::Separate), 40, false);
        assert_eq!(separate, mixed);
    }

    #[test]
    fn test_in_the_standalone_program_separate_is_mixed_in_although_an_aux_output_is_handed_over() {
        // The standalone wrapper declares the aux output and throws what is written there away
        let (mixed, _) =
            play_in(&mut clicking(true, ClickOut::Mixed), 40, false, PluginApi::Standalone);
        let (main, aux) =
            play_in(&mut clicking(true, ClickOut::Separate), 40, true, PluginApi::Standalone);
        assert_eq!(main, mixed, "the click is on the main output");
        assert!(aux.iter().all(|s| *s == 0.0), "and the aux output is silent");
        let (amp_only, _) =
            play_in(&mut clicking(false, ClickOut::Mixed), 40, false, PluginApi::Standalone);
        assert_ne!(main, amp_only);
    }

    /// The looper's buttons, pressed as a player would over `blocks` of 480 samples (10 ms)
    fn pressed(block: usize, amp: &GuitarAmpPlugin) {
        let control = amp.looper.control();
        match block {
            0 | 40 | 80 | 120 | 200 => control.press(),
            // Record 3 to 40, play, overdub 80 to 120, play, stop 160, resume 180, press at
            // 200 overdubs, clear at 240, record again from 260
            160 | 180 => control.stop(),
            // Undo the overdub, put it back, and Undo while the overdub of 200 runs (#611)
            130 | 135 | 205 | 210 => control.undo_track(0),
            // Reverse on while the overdub runs, off and on again while its copy is pending, off
            90 | 125 | 128 | 150 | 215 => control.reverse_track(0),
            240 => control.clear(),
            260 | 300 => control.press(),
            _ => {}
        }
    }

    #[test]
    fn test_an_empty_looper_leaves_the_sound_bit_for_bit_as_it_was_and_so_does_a_cleared_one() {
        let (plain, _) = play(&mut clicking(true, ClickOut::Mixed), 340, false);
        // The level knob at any place, nothing recorded: untouched
        let mut quiet = clicking(true, ClickOut::Mixed);
        quiet.params = Arc::new(GuitarAmpParams {
            metronome_on: BoolParam::new("Metronome", true),
            looper_level: FloatParam::new(
                "Looper Level",
                -20.0,
                FloatRange::Linear { min: looper::LEVEL_MIN_DB, max: looper::LEVEL_MAX_DB },
            ),
            ..GuitarAmpParams::default()
        });
        let (empty, _) = play(&mut quiet, 340, false);
        assert_eq!(empty, plain);

        // Played with, then cleared: from the block after the fade, as if never there
        let mut used = clicking(true, ClickOut::Mixed);
        let (handled, _) =
            play_driven(&mut used, 340, false, PluginApi::Vst3, |block, amp| match block {
                0 | 40 | 80 => amp.looper.control().press(),
                120 => amp.looper.control().clear(),
                _ => {}
            });
        assert_ne!(handled[480 * 2 * 60..480 * 2 * 70], plain[480 * 2 * 60..480 * 2 * 70]);
        let from = 480 * 2 * 125;
        assert_eq!(handled[from..], plain[from..], "after Clear");
        assert!(used.looper.is_idle());
    }

    #[test]
    fn test_the_loop_is_in_the_sound_and_the_click_is_not_in_the_loop() {
        // Record the same playing with the click on and with it off: the chain is the same,
        // so the loops must be bit for bit the same. A looper that sat after the click would
        // have the click in its loop
        let record = |click: bool| {
            let mut amp = clicking(click, ClickOut::Mixed);
            let (heard, _) = play_driven(&mut amp, 60, false, PluginApi::Vst3, |block, amp| {
                // From block 0, the downbeat: with the click on a first record waits for it
                if block == 0 || block == 40 {
                    amp.looper.control().press();
                }
            });
            (amp, heard)
        };
        let (with_click, heard_with) = record(true);
        let (without_click, heard_without) = record(false);
        // The click is on the output while the loop is playing (it is not just inaudible)
        assert_ne!(heard_with, heard_without, "the click must be heard");
        let (left_with, right_with) = with_click.looper.recorded();
        let (left_without, right_without) = without_click.looper.recorded();
        assert!(left_with.len() >= 480 * 30);
        assert!(left_with.iter().any(|s| s.abs() > 0.01), "something was recorded");
        // Bar rounding aside (the click's metronome knows a bar), what was played is the same
        let played = 480 * 38;
        assert_eq!(left_with[..played], left_without[..played]);
        assert_eq!(right_with[..played], right_without[..played]);
        // And the loop is in the sound: with it playing, the output is not the plain amp's
        let (plain, _) = play(&mut clicking(false, ClickOut::Mixed), 60, false);
        assert_ne!(heard_without, plain);
    }

    #[test]
    fn test_with_the_click_on_the_loop_starts_on_the_downbeat_and_closes_on_a_whole_bar() {
        // 120 bpm in 4/4: a bar is 96000 samples, 200 blocks of 480
        let bars = |close_after: usize| {
            let mut amp = clicking(true, ClickOut::Mixed);
            let mut seen = Vec::new();
            play_driven(&mut amp, 200 + close_after + 5, false, PluginApi::Vst3, |block, amp| {
                let control = amp.looper.control();
                if block == 30 || block == 200 + close_after {
                    control.press();
                }
                if [100, 199, 201].contains(&block) {
                    seen.push((block, control.state()));
                }
            });
            (amp.looper.control().length(), seen)
        };
        // Pressed at 30, in the middle of the first bar: waiting, then recording from block 200
        let (length, seen) = bars(290);
        assert_eq!(
            seen,
            [
                (100, looper::State::Empty),
                (199, looper::State::Empty),
                (201, looper::State::Recording)
            ]
        );
        assert_eq!(length, 96_000, "1.45 bars is one");
        assert_eq!(bars(310).0, 192_000, "1.55 bars is two");
        assert_eq!(bars(20).0, 96_000, "a fifth of a bar is one, never none");
    }

    #[test]
    fn test_process_with_the_looper_in_every_state_allocates_nothing() {
        use suite_common::host;
        let mut amp = clicking(true, ClickOut::Mixed);
        let control = amp.looper.control();
        let (mut left, mut right) = (vec![0.0f32; 480], vec![0.0f32; 480]);
        let mut seen = std::collections::HashSet::new();
        for block in 0..340 {
            pressed(block, &amp);
            for i in 0..480 {
                let t = (block * 480 + i) as f32 / 48_000.0;
                left[i] = 0.3 * (std::f32::consts::TAU * 110.0 * t).sin();
                right[i] = left[i];
            }
            let mut buffer = Buffer::default();
            // SAFETY: the slices are the vectors above, which outlive the buffer, 480 long
            unsafe {
                buffer.set_slices(480, |slices| {
                    slices.clear();
                    slices.extend([&mut left[..], &mut right[..]]);
                });
            }
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            host::assert_allocates_nothing("The looper's process", || {
                amp.process(&mut buffer, &mut aux, &mut PlainHost(PluginApi::Vst3));
            });
            seen.insert(control.state());
        }
        use looper::State::*;
        for state in [Empty, Recording, Playing, Overdubbing, Stopped] {
            assert!(seen.contains(&state), "the test did not reach {state:?}");
        }
    }

    #[test]
    fn test_process_while_the_first_record_waits_for_the_downbeat_allocates_nothing() {
        use suite_common::host;
        let mut amp = clicking(true, ClickOut::Mixed);
        let control = amp.looper.control();
        let (mut left, mut right) = (vec![0.1f32; 480], vec![0.1f32; 480]);
        for block in 0..260 {
            // Pressed in the middle of the bar: waits from block 30 to the downbeat at 200
            if block == 30 {
                control.press();
            }
            let mut buffer = Buffer::default();
            // SAFETY: the slices are the vectors above, which outlive the buffer, 480 long
            unsafe {
                buffer.set_slices(480, |slices| {
                    slices.clear();
                    slices.extend([&mut left[..], &mut right[..]]);
                });
            }
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            host::assert_allocates_nothing("The looper waiting for the downbeat", || {
                amp.process(&mut buffer, &mut aux, &mut PlainHost(PluginApi::Vst3));
            });
        }
        assert_eq!(control.state(), looper::State::Recording);
    }

    /// An amp with the click `on` (120 bpm, 4/4), the looper's Bars at `bars` and its Click at `click`
    fn with_bars(on: bool, bars: looper::LoopBars, click: looper::LoopClick) -> GuitarAmpPlugin {
        let mut amp = clicking(on, ClickOut::Mixed);
        amp.params = Arc::new(GuitarAmpParams {
            metronome_on: BoolParam::new("Metronome", on),
            looper_bars: EnumParam::new("Looper Bars", bars),
            looper_click: EnumParam::new("Looper Click", click),
            ..GuitarAmpParams::default()
        });
        amp
    }

    /// Plays `total` samples of a tone through `amp` in blocks of the sizes in `sizes` in turn;
    /// `before` is called ahead of each block with the samples played so far
    fn play_sizes(
        amp: &mut GuitarAmpPlugin,
        sizes: &[usize],
        total: usize,
        mut before: impl FnMut(usize, &GuitarAmpPlugin),
    ) -> Vec<f32> {
        let mut heard = Vec::with_capacity(total);
        let (mut played, mut turn) = (0, 0);
        while played < total {
            let len = sizes[turn % sizes.len()].min(total - played);
            turn += 1;
            before(played, amp);
            let mut left: Vec<f32> = (0..len)
                .map(|i| {
                    0.3 * (std::f32::consts::TAU * 110.0 * (played + i) as f32 / 48_000.0).sin()
                })
                .collect();
            let mut right = left.clone();
            let mut buffer = Buffer::default();
            // SAFETY: the slices are the vectors above, which outlive the buffer, `len` long
            unsafe {
                buffer.set_slices(len, |slices| {
                    slices.clear();
                    slices.extend([&mut left[..], &mut right[..]]);
                });
            }
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            amp.process(&mut buffer, &mut aux, &mut PlainHost(PluginApi::Vst3));
            drop(buffer);
            heard.extend(left);
            played += len;
        }
        heard
    }

    #[test]
    fn test_two_bars_at_120_close_after_exactly_192000_samples_and_play_on_the_next() {
        use looper::{LoopBars, LoopClick, State};
        for sizes in [&[64usize][..], &[333], &[512], &[64, 333, 512, 480]] {
            let mut amp = with_bars(true, LoopBars::Bars2, LoopClick::Always);
            let control = amp.looper.control();
            let mut states = Vec::new();
            // Pressed on the first sample: the click was just switched on, so that is a downbeat
            let total = 192_000 + 5000;
            play_sizes(&mut amp, sizes, total, |played, amp| {
                if played == 0 {
                    amp.looper.control().press();
                }
                states.push((played, amp.looper.control().state()));
            });
            assert_eq!(control.state(), State::Playing, "{sizes:?}");
            assert_eq!(control.length(), 192_000, "{sizes:?}");
            // The loop's head is where the samples since the close put it: it closed on the
            // 192000th sample and began on the next
            assert_eq!(control.position() as usize, total - 192_000, "{sizes:?}");
            // And it was still recording at the block that started on or before that sample
            let last_recording = states.iter().rev().find(|(_, s)| *s == State::Recording).unwrap();
            assert!(last_recording.0 < 192_000, "{sizes:?}");
        }
    }

    #[test]
    fn test_the_loop_of_a_set_length_is_what_was_played_and_starts_the_sample_after() {
        use looper::{LoopBars, LoopClick};
        let mut amp = with_bars(true, LoopBars::Bars1, LoopClick::Always);
        let (mut plain, mut click) = (
            with_bars(false, LoopBars::Free, LoopClick::Always),
            with_bars(true, LoopBars::Free, LoopClick::Always),
        );
        // A bar of 96000: what plays before the close is the amp and the click, as ever
        let total = 96_000 + 2000;
        let heard = play_sizes(&mut amp, &[333], total, |played, amp| {
            if played == 0 {
                amp.looper.control().press();
            }
        });
        let before = play_sizes(&mut click, &[333], total, |_, _| {});
        assert_eq!(heard[..96_000], before[..96_000], "until the close nothing is touched");
        // The loop holds what the amp gave (no click): the amp alone, from the first sample
        let alone = play_sizes(&mut plain, &[333], 96_000, |_, _| {});
        let (recorded, _) = amp.looper.recorded();
        assert_eq!(recorded.len(), 96_000);
        for k in 480..96_000 - 480 {
            assert_eq!(recorded[k], alone[k], "sample {k}");
        }
        // The very next sample is the loop's first, with the click beside it
        assert_ne!(heard[96_000..], before[96_000..], "the loop plays from the next sample");
    }

    #[test]
    fn test_with_the_click_off_a_set_number_of_bars_reads_free() {
        use looper::{LoopBars, LoopClick};
        let session = |bars| {
            let mut amp = with_bars(false, bars, LoopClick::Always);
            play_sizes(&mut amp, &[480], 480 * 300, |played, amp| {
                if [0, 480 * 40, 480 * 120].contains(&played) {
                    amp.looper.control().press();
                }
            })
        };
        assert_eq!(session(LoopBars::Bars2), session(LoopBars::Free));
    }

    #[test]
    fn test_rec_only_silences_the_click_while_the_loop_plays_and_it_is_back_after_clear() {
        use looper::{LoopBars, LoopClick, State};
        // Record 4 beats (a bar of 96000 is 200 blocks), then play, overdub, mute, and clear
        let run = |click| {
            let mut amp = with_bars(true, LoopBars::Bars1, click);
            let mut seen = Vec::new();
            let heard = play_sizes(&mut amp, &[480], 480 * 1000, |played, amp| {
                let control = amp.looper.control();
                match played / 480 {
                    0 => control.press(),
                    // Playing from 200; overdub at 300 to 400; muted at 500, back at 600
                    300 | 400 => control.press(),
                    500 | 600 => control.stop(),
                    800 => control.clear(),
                    _ => {}
                }
                if played % 480 == 0 {
                    seen.push((played / 480, control.state()));
                }
            });
            (heard, seen)
        };
        let (always, states) = run(LoopClick::Always);
        let (rec_only, _) = run(LoopClick::Recording);
        let state_at = |block: usize| states.iter().find(|(b, _)| *b == block).unwrap().1;
        assert_eq!(state_at(100), State::Recording);
        assert_eq!(state_at(250), State::Playing);
        assert_eq!(state_at(350), State::Overdubbing);
        assert_eq!(state_at(550), State::Stopped);
        let samples =
            |signal: &[f32], from: usize, to: usize| signal[from * 480..to * 480].to_vec();
        // While recording, the same click: bit for bit
        assert_eq!(samples(&always, 0, 200), samples(&rec_only, 0, 200));
        // While the loop plays, overdubs and is muted, only the click differs, and it is missing
        for (from, to) in [(205, 300), (305, 400), (405, 500), (505, 600), (605, 790)] {
            assert_ne!(samples(&always, from, to), samples(&rec_only, from, to), "{from}..{to}");
        }
        // Back on the beat after Clear: from the block after the fade, the two are the same
        assert_eq!(samples(&always, 830, 1000), samples(&rec_only, 830, 1000));
        // The loop is the same either way: what plays back is the same loop (the click is not in it)
        assert_eq!(state_at(900), State::Empty);
    }

    #[test]
    fn test_the_loop_holds_no_click_with_either_setting_of_the_click() {
        use looper::{LoopBars, LoopClick};
        let loops = |click| {
            let mut amp = with_bars(true, LoopBars::Bars1, click);
            play_sizes(&mut amp, &[480], 480 * 250, |played, amp| {
                if played == 0 {
                    amp.looper.control().press();
                }
            });
            amp.looper.recorded().0.to_vec()
        };
        assert_eq!(loops(LoopClick::Always), loops(LoopClick::Recording));
    }

    #[test]
    fn test_process_through_a_set_length_close_allocates_nothing() {
        use looper::{LoopBars, LoopClick};
        use suite_common::host;
        let mut amp = with_bars(true, LoopBars::Bars1, LoopClick::Recording);
        let control = amp.looper.control();
        let (mut left, mut right) = (vec![0.1f32; 480], vec![0.1f32; 480]);
        for block in 0..260 {
            if block == 0 {
                control.press();
            }
            let mut buffer = Buffer::default();
            // SAFETY: the slices are the vectors above, which outlive the buffer, 480 long
            unsafe {
                buffer.set_slices(480, |slices| {
                    slices.clear();
                    slices.extend([&mut left[..], &mut right[..]]);
                });
            }
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            host::assert_allocates_nothing("The looper closing itself", || {
                amp.process(&mut buffer, &mut aux, &mut PlainHost(PluginApi::Vst3));
            });
        }
        assert_eq!(control.state(), looper::State::Playing);
        assert_eq!(control.length(), 96_000);
    }

    /// An amp with the click on (120 bpm, 4/4), Bars at `bars` and the looper's Count-in at `count`
    fn with_count_in(bars: looper::LoopBars, count: looper::CountIn) -> GuitarAmpPlugin {
        let mut amp = clicking(true, ClickOut::Mixed);
        amp.params = Arc::new(GuitarAmpParams {
            metronome_on: BoolParam::new("Metronome", true),
            looper_bars: EnumParam::new("Looper Bars", bars),
            looper_count_in: EnumParam::new("Looper Count-in", count),
            ..GuitarAmpParams::default()
        });
        amp
    }

    #[test]
    fn test_a_count_in_of_one_bar_starts_recording_exactly_96000_samples_after_the_press() {
        use looper::{CountIn, LoopBars, State};
        for sizes in [&[64usize][..], &[333], &[512], &[64, 333, 512, 480]] {
            let mut amp = with_count_in(LoopBars::Free, CountIn::Bar1);
            let mut plain = with_bars(false, LoopBars::Free, looper::LoopClick::Always);
            let control = amp.looper.control();
            // Pressed in the middle of a beat: the click runs by itself and is not on a downbeat
            let (mut pressed_at, mut first_recording) = (None, None);
            let total = 10_000 + 96_000 + 3000;
            play_sizes(&mut amp, sizes, total, |played, amp| {
                if pressed_at.is_none() && played >= 10_000 {
                    pressed_at = Some(played);
                    amp.looper.control().press();
                }
                if first_recording.is_none() && amp.looper.control().state() == State::Recording {
                    first_recording = Some(played);
                }
            });
            let press = pressed_at.unwrap();
            // The block that holds sample press + 96000 is where recording began: it is the last
            // block start at or before it, so the recorder has seen everything from there
            let (recorded, _) = amp.looper.recorded();
            assert_eq!(recorded.len(), total - press - 96_000, "{sizes:?}: exactly a bar after");
            let alone = play_sizes(&mut plain, sizes, total, |_, _| {});
            for k in 480..recorded.len() {
                assert_eq!(recorded[k], alone[press + 96_000 + k], "{sizes:?}: sample {k}");
            }
            assert!(first_recording.is_some());
            assert_eq!(control.state(), State::Recording);
        }
    }

    #[test]
    fn test_a_count_in_restarts_the_click_so_the_press_is_beat_one_and_the_start_is_a_downbeat() {
        use looper::{CountIn, LoopBars};
        let mut amp = with_count_in(LoopBars::Free, CountIn::Bar1);
        let reading = amp.metronome.reading();
        let mut seen = Vec::new();
        // Blocks of 64: the press lands at 6400, a bar of 96 000 is a whole number of blocks
        play_sizes(&mut amp, &[64], 6400 + 96_000 + 640, |played, amp| {
            if played == 6400 {
                amp.looper.control().press();
            }
            seen.push((played, reading.read()));
        });
        let at = |played: usize| seen.iter().find(|(p, _)| *p == played).unwrap().1;
        // The block after the press holds a downbeat: one more beat counted, accented
        let (before, _) = at(6400);
        assert_eq!(at(6400 + 64), (before + 1, true), "the press is beat one");
        // A beat every 24 000 samples from there, and the fifth is the start, accented
        let after_bar = at(6400 + 96_000 + 64);
        assert_eq!(after_bar, (before + 5, true), "the recording starts on a downbeat");
        assert_eq!(at(6400 + 96_000).0, before + 4);
        assert_eq!(amp.looper.control().state(), looper::State::Recording);
    }

    #[test]
    fn test_a_second_press_or_clear_takes_a_count_in_back_and_off_is_as_it_was() {
        use looper::{CountIn, LoopBars, LoopClick, State};
        for how in 0..2 {
            let mut amp = with_count_in(LoopBars::Free, CountIn::Bars2);
            let control = amp.looper.control();
            play_sizes(&mut amp, &[480], 480 * 600, |played, amp| {
                let control = amp.looper.control();
                if played == 0 {
                    control.press();
                }
                if played == 480 * 100 {
                    assert!(control.count_in().is_some());
                    if how == 0 {
                        control.press();
                    } else {
                        control.clear();
                    }
                }
                if played > 480 * 100 {
                    assert_eq!(control.state(), State::Empty);
                }
            });
            assert!(control.count_in().is_none());
            assert_eq!(control.state(), State::Empty);
        }
        // Off: the same as an amp that has never heard of a count-in
        let session = |mut amp: GuitarAmpPlugin| {
            play_sizes(&mut amp, &[480], 480 * 300, |played, amp| {
                if [0, 480 * 40, 480 * 120].contains(&played) {
                    amp.looper.control().press();
                }
            })
        };
        assert_eq!(
            session(with_count_in(LoopBars::Free, CountIn::Off)),
            session(with_bars(true, LoopBars::Free, LoopClick::Always))
        );
    }

    #[test]
    fn test_a_count_in_then_two_bars_closes_and_plays_to_the_sample() {
        use looper::{CountIn, LoopBars, State};
        let mut amp = with_count_in(LoopBars::Bars2, CountIn::Bar1);
        let control = amp.looper.control();
        let mut closed = None;
        let total = 3 * 96_000 + 3000;
        play_sizes(&mut amp, &[333], total, |played, amp| {
            if played == 0 {
                amp.looper.control().press();
            }
            if closed.is_none() && amp.looper.control().state() == State::Playing {
                closed = Some(played);
            }
        });
        let closed = closed.expect("closed by itself");
        // Counted in one bar, two recorded: the block holding sample 288 000 closes it
        assert!((3 * 96_000..=3 * 96_000 + 333).contains(&closed), "{closed}");
        assert_eq!(control.length(), 192_000);
        assert_eq!(control.position() as usize, total - 3 * 96_000);
    }

    #[test]
    fn test_process_through_a_count_in_allocates_nothing() {
        use looper::{CountIn, LoopBars, State};
        use suite_common::host;
        let mut amp = with_count_in(LoopBars::Bars1, CountIn::Bar1);
        let control = amp.looper.control();
        let (mut left, mut right) = (vec![0.1f32; 480], vec![0.1f32; 480]);
        // 200 blocks of 480 are a bar of count-in, then the recording starts
        for block in 0..260 {
            if block == 3 {
                control.press();
            }
            let mut buffer = Buffer::default();
            // SAFETY: the slices are the vectors above, which outlive the buffer, 480 long
            unsafe {
                buffer.set_slices(480, |slices| {
                    slices.clear();
                    slices.extend([&mut left[..], &mut right[..]]);
                });
            }
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            host::assert_allocates_nothing("The looper counting in", || {
                amp.process(&mut buffer, &mut aux, &mut PlainHost(PluginApi::Vst3));
            });
        }
        assert_eq!(control.state(), State::Recording);
    }

    #[test]
    fn test_process_with_three_tracks_playing_and_overdubbing_allocates_nothing() {
        use looper::{LoopBars, LoopClick, State};
        use suite_common::host;
        // One bar of 96 000 samples is 200 blocks of 480
        let mut amp = with_bars(true, LoopBars::Bars1, LoopClick::Always);
        let control = amp.looper.control();
        let (mut left, mut right) = (vec![0.0f32; 480], vec![0.0f32; 480]);
        let mut seen = std::collections::HashSet::new();
        for block in 0..1000 {
            match block {
                // The press waits for the click's next downbeat, a bar (200 blocks) on
                3 => control.press(),
                // Waiting for the loop to come round, then a pass each
                410 => control.press_track(1),
                415 => control.press_track(2),
                // Overdub track 2, mute track 3, clear track 2
                820 => control.press_track(1),
                840 => control.stop_track(2),
                900 => control.clear_track(1),
                _ => {}
            }
            for i in 0..480 {
                let t = (block * 480 + i) as f32 / 48_000.0;
                left[i] = 0.3 * (std::f32::consts::TAU * 110.0 * t).sin();
                right[i] = left[i];
            }
            let mut buffer = Buffer::default();
            // SAFETY: the slices are the vectors above, which outlive the buffer, 480 long
            unsafe {
                buffer.set_slices(480, |slices| {
                    slices.clear();
                    slices.extend([&mut left[..], &mut right[..]]);
                });
            }
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            host::assert_allocates_nothing("The looper with three tracks", || {
                amp.process(&mut buffer, &mut aux, &mut PlainHost(PluginApi::Vst3));
            });
            seen.insert((control.track_state(1), control.track_waiting(1)));
            seen.insert((control.track_state(2), control.track_waiting(2)));
        }
        for reached in [
            (State::Empty, true),
            (State::Recording, false),
            (State::Playing, false),
            (State::Overdubbing, false),
            (State::Stopped, false),
        ] {
            assert!(seen.contains(&reached), "the test did not reach {reached:?}");
        }
        assert_eq!(control.track_state(1), State::Empty, "cleared");
    }

    /// What `process` answers after `blocks` blocks of silence
    fn status_after_silence(amp: &mut GuitarAmpPlugin, blocks: usize) -> ProcessStatus {
        let mut status = ProcessStatus::Normal;
        for _ in 0..blocks {
            let (mut left, mut right) = (vec![0.0f32; 480], vec![0.0f32; 480]);
            let mut buffer = Buffer::default();
            // SAFETY: the slices are the vectors above, which outlive the buffer, 480 long
            unsafe {
                buffer.set_slices(480, |slices| {
                    slices.clear();
                    slices.extend([&mut left[..], &mut right[..]]);
                });
            }
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            status = amp.process(&mut buffer, &mut aux, &mut PlainHost(PluginApi::Vst3));
        }
        status
    }

    /// Beats the metronome has counted after `blocks` blocks, the tuner on for the given ones
    fn beats_with_tuner_during(blocks: usize, tuning: std::ops::Range<usize>) -> u32 {
        let mut amp = GuitarAmpPlugin::default();
        let reading = amp.metronome.reading();
        for block in 0..blocks {
            amp.params = Arc::new(GuitarAmpParams {
                metronome_on: BoolParam::new("Metronome", true),
                tuner_on: BoolParam::new("Tuner", tuning.contains(&block)),
                ..GuitarAmpParams::default()
            });
            status_after_silence(&mut amp, 1);
        }
        reading.read().0
    }

    #[test]
    fn test_the_tuner_does_not_stop_the_metronomes_clock_so_the_loop_stays_in_step() {
        // 600 blocks of 480 samples at 48 kHz is 6 s: 12 beats at 120 BPM. A tuner that
        // silences the click must not stop or restart its clock, or it falls out of step
        // with a loop that went on (the looper counts on it for its bars)
        let steady = beats_with_tuner_during(600, 0..0);
        let tuned = beats_with_tuner_during(600, 100..350);
        assert_eq!(tuned, steady);
        // And the bar the loop is rounded to is still there while tuning
        let amp = GuitarAmpPlugin {
            params: Arc::new(GuitarAmpParams {
                metronome_on: BoolParam::new("Metronome", true),
                tuner_on: BoolParam::new("Tuner", true),
                ..GuitarAmpParams::default()
            }),
            ..GuitarAmpPlugin::default()
        };
        assert!(amp.params.metronome_settings(None, false, None).on);
    }

    #[test]
    fn test_the_amp_has_a_stereo_metronome_output_and_the_click_switch_comes_before_the_eq() {
        for layout in GuitarAmpPlugin::AUDIO_IO_LAYOUTS {
            assert_eq!(layout.aux_output_ports.len(), 1);
            assert_eq!(layout.aux_output_ports[0].get(), 2);
            assert_eq!(layout.names.aux_outputs, &["Metronome"]);
        }
        let mut ids: Vec<String> =
            GuitarAmpParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
        // The slots' fourth More values (#731) come after the Reverb's voicing
        let fourth: Vec<String> =
            (1..=slots::MAX_SLOTS).map(|slot| format!("slot{slot}_m4")).collect();
        assert_eq!(ids[ids.len() - slots::MAX_SLOTS..], fourth[..]);
        ids.truncate(ids.len() - slots::MAX_SLOTS);
        // The Reverb's voicing (#731) comes after the Comp's Blend
        assert_eq!(ids[ids.len() - 1], "reverb_voicing");
        ids.truncate(ids.len() - 1);
        // The Comp's Blend (#730) comes after Width
        assert_eq!(ids[ids.len() - 1], "comp_blend");
        ids.truncate(ids.len() - 1);
        // Width (#612) comes after the Tremolo's Sync
        assert_eq!(ids[ids.len() - 1], "width");
        ids.truncate(ids.len() - 1);
        // The Tremolo's Sync (#604) comes before it, after the Reverb's More side
        assert_eq!(ids[ids.len() - 2..], ["trem_sync", "trem_note"]);
        ids.truncate(ids.len() - 2);
        // The Reverb's More side (#603) comes after the Delay's
        assert_eq!(ids[ids.len() - 3..], ["reverb_pre_delay", "reverb_low_cut", "reverb_high_cut"]);
        ids.truncate(ids.len() - 3);
        // The Delay's More side (#602) comes after the gate's
        assert_eq!(ids[ids.len() - 3..], ["delay_low_cut", "delay_high_cut", "delay_duck"]);
        ids.truncate(ids.len() - 3);
        // The gate's More side comes after the fuzz's voicing (#483)
        assert_eq!(ids[ids.len() - 3..], ["gate_hum", "gate_listen", "gate_floor"]);
        ids.truncate(ids.len() - 3);
        // The fuzz's voicing (#483) comes after the EQ's cuts (#482)
        assert_eq!(ids[ids.len() - 1], "fuzz_voicing");
        ids.truncate(ids.len() - 1);
        // The EQ's cuts (#482) come after the drive's voicing (#481)
        assert_eq!(ids[ids.len() - 2..], ["eq_low_cut", "eq_high_cut"]);
        ids.truncate(ids.len() - 2);
        assert_eq!(ids[ids.len() - 1], "drive_voicing");
        ids.truncate(ids.len() - 1);
        // The slots' first three More values (#480) are at the end of their block: slot1_m1 to
        // slot16_m3. The fourth is further on, above
        let first = slots::MORE_KNOBS - 1;
        let more = slots::MAX_SLOTS * first;
        let expected: Vec<String> = (1..=slots::MAX_SLOTS)
            .flat_map(|slot| (1..=first).map(move |m| format!("slot{slot}_m{m}")))
            .collect();
        assert_eq!(ids[ids.len() - more..], expected[..]);
        ids.truncate(ids.len() - more);
        // The looper's bars and click (#450) come after the slots, and before their More values
        assert_eq!(
            ids[ids.len() - 5..],
            ["looper_bars", "looper_click", "looper_count_in", "looper_level_2", "looper_level_3"]
        );
        ids.truncate(ids.len() - 5);
        // Only the EQ's five, the wah's five, the looper's level and the slots' ninety-six come after it
        let slots = slots::MAX_SLOTS * (1 + slots::KNOBS);
        assert_eq!(ids.iter().position(|id| id == "metronome_out"), Some(ids.len() - 12 - slots));
        assert!(ids[ids.len() - slots..].iter().all(|id| id.starts_with("slot")));
        assert_eq!(
            &ids[ids.len() - 11 - slots..ids.len() - 1 - slots],
            [
                "eq_on",
                "eq_low",
                "eq_mid",
                "eq_freq",
                "eq_high",
                "wah_on",
                "wah_pedal",
                "wah_q",
                "wah_mode",
                "wah_sens"
            ]
        );
        assert_eq!(ids[ids.len() - 1 - slots], "looper_level");
        assert_eq!(GuitarAmpParams::default().metronome_out.value(), ClickOut::Mixed);
    }

    /// Where the first repeat of an impulse lands, in ms, through the delay at `time_ms`:
    /// half way between its left side and its right one, which the spread puts 1.2 % early
    /// and late
    fn first_repeat_ms(time_ms: f32) -> f32 {
        const RATE: f32 = 48_000.0;
        let mut impulse = vec![0.0; (1.5 * RATE) as usize];
        impulse[0] = 1.0;
        let (left, right) =
            crate::delay::tests::run(&DelaySettings { time_ms, ..settings(0.0) }, &impulse, RATE);
        let peak = |channel: &[f32]| {
            (1..channel.len()).max_by(|&a, &b| channel[a].abs().total_cmp(&channel[b].abs()))
        };
        let (left, right) = (peak(&left).unwrap(), peak(&right).unwrap());
        (left + right) as f32 * 0.5 / RATE * 1000.0
    }

    /// The delay on, one repeat, all wet
    fn settings(feedback: f32) -> DelaySettings {
        DelaySettings { on: true, time_ms: 350.0, feedback, mix: 1.0, ..DelaySettings::default() }
    }

    #[test]
    fn test_a_synced_delay_repeats_on_the_note_at_the_songs_tempo() {
        let synced = |bpm| delay_time_ms(350.0, true, NoteValue::DottedEighth, Some(bpm));
        let at_120 = first_repeat_ms(synced(120.0));
        assert!((at_120 - 375.0).abs() <= 1.0, "a dotted 1/8 at 120 bpm repeats at {at_120} ms");
        let at_90 = first_repeat_ms(synced(90.0));
        assert!((at_90 - 500.0).abs() <= 1.0, "a dotted 1/8 at 90 bpm repeats at {at_90} ms");
        // Slower than the delay reaches: its longest time. With no tempo, the knob
        assert_eq!(delay_time_ms(350.0, true, NoteValue::Quarter, Some(50.0)), TIME_MAX_MS);
        assert_eq!(delay_time_ms(350.0, true, NoteValue::Quarter, None), 350.0);
    }

    #[test]
    fn test_without_sync_the_delay_is_as_it_was_at_any_tempo() {
        const RATE: f32 = 48_000.0;
        let mut noise = suite_common::dsp::Noise::new(7);
        let input: Vec<f32> = (0..(RATE as usize)).map(|_| 0.3 * noise.next()).collect();
        for knob_ms in [20.0, 350.0, 1000.0] {
            let knob = DelaySettings { time_ms: knob_ms, ..settings(0.6) };
            let before = crate::delay::tests::run(&knob, &input, RATE);
            for tempo in [None, Some(60.0), Some(120.0), Some(187.5)] {
                for note in [NoteValue::Quarter, NoteValue::Sixteenth] {
                    let time_ms = delay_time_ms(knob_ms, false, note, tempo);
                    let now =
                        crate::delay::tests::run(&DelaySettings { time_ms, ..knob }, &input, RATE);
                    assert!(now == before, "{knob_ms} ms at {tempo:?} bpm");
                }
            }
        }
        // The parameters as they start, and as a project from before has them: Sync off
        let params = GuitarAmpParams::default();
        assert!(!params.delay_sync.value());
        assert_eq!(params.delay_note.value(), NoteValue::DottedEighth);
        assert_eq!(params.settings(Some(120.0)), params.settings(None));
    }

    #[test]
    fn test_the_tremolos_sync_follows_the_note_at_the_tempo_and_starts_off() {
        let params = GuitarAmpParams::default();
        assert!(!params.trem_sync.value());
        assert_eq!(params.trem_note.value(), NoteValue::Eighth);
        assert_eq!(params.trem_note.default_plain_value(), NoteValue::Eighth);
        // Off: the tempo is of no matter, as before; a project from before names neither id
        assert_eq!(params.settings(Some(120.0)), params.settings(None));
        assert_eq!(params.settings(None).tremolo.rate_hz, params.trem_rate.value());
        let at = |note, bpm| tremolo_rate_hz(5.0, true, note, bpm);
        assert!((at(NoteValue::Eighth, Some(120.0)) - 4.0).abs() < 1e-5);
        assert!((at(NoteValue::Quarter, Some(90.0)) - 1.5).abs() < 1e-5);
        assert!((at(NoteValue::EighthTriplet, Some(150.0)) - 7.5).abs() < 1e-5);
        // Past the knob's 12 Hz: a 1/16 at 240 bpm stays on the beat
        assert_eq!(at(NoteValue::Sixteenth, Some(240.0)), 16.0);
        // No tempo: the knob's rate
        assert_eq!(at(NoteValue::Eighth, None), 5.0);
        assert_eq!(tremolo_rate_hz(5.0, false, NoteValue::Eighth, Some(120.0)), 5.0);
    }

    /// The tempo is asked of the host while a Delay or a Tremolo that plays follows it: on the
    /// pedal or on a duplicate, and not otherwise (#604)
    #[test]
    fn test_the_tempo_is_asked_for_only_while_a_delay_or_a_tremolo_follows_it() {
        use nih_plug::prelude::BoolParam;
        use slots::Chain;
        let wants = |params: &GuitarAmpParams| {
            let layout = Layout::of(&params.chain.get());
            params.wants_tempo(&layout)
        };
        let params = GuitarAmpParams::default();
        assert!(!wants(&params));
        // The pedals' own Sync: the Delay's with the pedal off too (its tail keeps its time),
        // the Tremolo's only with the pedal on
        let delay = GuitarAmpParams { delay_sync: BoolParam::new("", true), ..Default::default() };
        assert!(wants(&delay));
        let off = GuitarAmpParams { trem_sync: BoolParam::new("", true), ..Default::default() };
        assert!(!wants(&off));
        let on = GuitarAmpParams {
            trem_sync: BoolParam::new("", true),
            trem_on: BoolParam::new("", true),
            ..Default::default()
        };
        assert!(wants(&on));
        // A Tremolo or a Delay that is taken off the line asks for nothing
        let gone = GuitarAmpParams {
            trem_sync: BoolParam::new("", true),
            trem_on: BoolParam::new("", true),
            delay_sync: BoolParam::new("", true),
            ..Default::default()
        };
        let mut chain = Chain::default();
        chain.remove(Pedal::Tremolo.index() as u8);
        chain.remove(Pedal::Delay.index() as u8);
        gone.chain.put(chain);
        assert!(!wants(&gone));
        // A duplicate on a slot: its Sync knob up (above the middle) and, for the Tremolo, its
        // switch on
        let duplicates = |trem: bool, sync: f32, on: bool| {
            let mut params = GuitarAmpParams::default();
            let mut chain = Chain::default();
            let kind = if trem { EffectKind::Tremolo } else { EffectKind::Delay };
            let slot = chain.add(kind, crate::order::Zone::Back, 0).unwrap();
            assert_eq!(slot, 12);
            params.chain.put(chain);
            let knob = |name: &str, value| dial_param(name, value);
            if trem {
                params.slot13.k3 = knob("k3", sync);
            } else {
                params.slot13.k4 = knob("k4", sync);
            }
            params.slot13.on = BoolParam::new("on", on);
            wants(&params)
        };
        assert!(duplicates(true, 1.0, true));
        assert!(!duplicates(true, 1.0, false));
        assert!(!duplicates(true, 0.5, true), "a slot that was never set is Off");
        assert!(duplicates(false, 1.0, false), "the duplicated Delay follows the tempo too");
        assert!(!duplicates(false, 0.5, true));
    }

    /// A host whose transport says what it is told to
    struct SongHost {
        api: PluginApi,
        transport: Transport,
    }

    impl ProcessContext<GuitarAmpPlugin> for SongHost {
        fn plugin_api(&self) -> PluginApi {
            self.api
        }
        fn execute_background(&self, _task: Task) {}
        fn execute_gui(&self, _task: Task) {}
        fn transport(&self) -> &Transport {
            &self.transport
        }
        fn next_event(&mut self) -> Option<PluginNoteEvent<GuitarAmpPlugin>> {
            None
        }
        fn send_event(&mut self, _event: PluginNoteEvent<GuitarAmpPlugin>) {}
        fn set_latency_samples(&self, _samples: u32) {}
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    /// The steps a Slicer that plays every sixteenth goes through in two seconds of a held chord,
    /// behind the cabinet of an amp whose metronome is at 150 and `click`s, in a host of the
    /// given kind whose song is at 60
    fn sliced_steps(api: PluginApi, click: bool) -> Vec<u8> {
        let mut params = GuitarAmpParams::default();
        let mut chain = slots::Chain::default();
        assert_eq!(chain.add(EffectKind::Slicer, crate::order::Zone::Back, 0).unwrap(), 12);
        params.chain.put(chain);
        params.slot13.on = BoolParam::new("on", true);
        params.metronome_on = BoolParam::new("click", click);
        params.metronome_bpm = FloatParam::new(
            "bpm",
            150.0,
            FloatRange::Linear { min: metronome::BPM_MIN, max: metronome::BPM_MAX },
        );
        let mut amp = GuitarAmpPlugin { params: Arc::new(params), ..GuitarAmpPlugin::default() };
        amp.chain.set_sample_rate(48_000.0);
        amp.metronome.set_sample_rate(48_000.0);
        amp.looper.set_sample_rate(48_000.0);
        // It plays, but gives no place: a `Transport` made here cannot
        let mut transport = Transport::new(48_000.0);
        transport.tempo = Some(60.0);
        transport.playing = true;
        let mut host = SongHost { api, transport };
        let (reading, mut steps) = (amp.chain.lamp_reading(), Vec::new());
        for block in 0..200 {
            let mut left: Vec<f32> =
                (0..480).map(|i| 0.3 * ((block * 480 + i) as f32 * 0.029).sin()).collect();
            let mut right = left.clone();
            let mut buffer = Buffer::default();
            // SAFETY: the slices live as long as the buffer
            unsafe {
                buffer.set_slices(480, |slices| *slices = vec![&mut left[..], &mut right[..]]);
            }
            let mut aux = AuxiliaryBuffers { inputs: &mut [], outputs: &mut [] };
            amp.process(&mut buffer, &mut aux, &mut host);
            if let Some(step) = reading.steps()[12] {
                if steps.last() != Some(&step) {
                    steps.push(step);
                }
            }
        }
        steps
    }

    /// Whose tempo the Slicer goes at: a DAW's, the click's while that is on and no song gives
    /// its place, and in the standalone program, whose transport always runs at a tempo nobody
    /// set, the metronome's knob
    #[test]
    fn test_the_slicer_follows_the_song_the_click_or_the_metronomes_tempo() {
        // Four steps a second at 60, ten at 150
        for (api, click, expected) in [
            (PluginApi::Vst3, false, 8),
            (PluginApi::Clap, false, 8),
            (PluginApi::Vst3, true, 20),
            (PluginApi::Standalone, false, 20),
            (PluginApi::Standalone, true, 20),
        ] {
            let steps = sliced_steps(api, click);
            assert!(
                (expected - 1..=expected + 1).contains(&steps.len()),
                "{api:?}, click {click}: {steps:?}"
            );
            // From the first step on, one after the other
            for (nth, &step) in steps.iter().enumerate() {
                assert_eq!(usize::from(step), nth % 16, "{api:?}, click {click}: {steps:?}");
            }
        }
    }

    /// The song is only asked for while a Slicer that is on follows it
    #[test]
    fn test_the_song_is_asked_for_only_while_a_slicer_follows_it() {
        let wants = |kind: EffectKind, on: bool| {
            let mut params = GuitarAmpParams::default();
            let mut chain = slots::Chain::default();
            assert_eq!(chain.add(kind, crate::order::Zone::Front, 0).unwrap(), 12);
            params.chain.put(chain);
            params.slot13.on = BoolParam::new("on", on);
            params.wants_song(&Layout::of(&params.chain.get()))
        };
        assert!(wants(EffectKind::Slicer, true));
        assert!(!wants(EffectKind::Slicer, false));
        assert!(!wants(EffectKind::Tremolo, true));
    }

    #[test]
    fn test_a_project_from_before_opens_with_sync_off() {
        // A state saved before there was Sync names neither new id. Nothing adds them, so
        // they stay at what a new plugin starts with: Sync off
        let mut state = PluginState {
            version: "0.2.0".to_owned(),
            params: [
                ("delay_on", nih_plug::wrapper::state::ParamValue::Bool(true)),
                ("delay_time", nih_plug::wrapper::state::ParamValue::F32(512.0)),
            ]
            .into_iter()
            .map(|(id, value)| (id.to_owned(), value))
            .collect(),
            fields: Default::default(),
        };
        GuitarAmpPlugin::filter_state(&mut state);
        assert!(!state.params.contains_key("delay_sync"));
        assert!(!state.params.contains_key("delay_note"));
        assert!(!GuitarAmpParams::default().delay_sync.default_plain_value());
    }

    // #474: the mode is `amp2_on`, saved in every project. A host's load is the wrapper's, which
    // only the host reaches (its setters are private to nih-plug): `filter_state`, then each saved
    // value into the parameter of its id. Here the plugin's half is run for real (the state keeps
    // the switch, and its id is the one parameter `amp2_on`) and the value the wrapper would
    // restore starts the params; they play as two amps. One from before names nothing: one amp
    #[test]
    fn test_a_project_saved_with_two_amps_opens_as_two() {
        use nih_plug::wrapper::state::ParamValue;
        let open = |saved: &[bool]| {
            let mut state = PluginState {
                version: "0.2.0".to_owned(),
                params: saved
                    .iter()
                    .map(|on| ("amp2_on".to_owned(), ParamValue::Bool(*on)))
                    .collect(),
                fields: Default::default(),
            };
            GuitarAmpPlugin::filter_state(&mut state);
            let defaults = GuitarAmpParams::default();
            let on = match state.params.get("amp2_on") {
                Some(ParamValue::Bool(on)) => {
                    let (_, ptr, _) = defaults
                        .param_map()
                        .into_iter()
                        .find(|(id, _, _)| id == "amp2_on")
                        .expect("the project's id is a parameter");
                    assert!(ptr == defaults.amp2_on.as_ptr());
                    *on
                }
                _ => defaults.amp2_on.value(),
            };
            GuitarAmpParams { amp2_on: BoolParam::new("Amp 2", on), ..GuitarAmpParams::default() }
        };
        for (saved, two) in [(vec![true], true), (vec![false], false), (vec![], false)] {
            let params = open(&saved);
            assert_eq!(params.amp2_on.value(), two, "{saved:?}");
            assert_eq!(params.settings(None).second.on, two, "{saved:?}");
        }
    }

    // #612: Width is saved in a project under its id, the plugin's half of a load keeps it, and
    // it plays; a project from before names none and opens Off, shown as Off
    #[test]
    fn test_a_project_keeps_its_width_and_one_from_before_opens_with_width_off() {
        use nih_plug::wrapper::state::ParamValue;
        let open = |saved: Option<f32>| {
            let mut state = PluginState {
                version: "0.8.0".to_owned(),
                params: saved
                    .into_iter()
                    .map(|width| ("width".to_owned(), ParamValue::F32(width)))
                    .collect(),
                fields: Default::default(),
            };
            GuitarAmpPlugin::filter_state(&mut state);
            let defaults = GuitarAmpParams::default();
            let (_, ptr, _) =
                defaults.param_map().into_iter().find(|(id, _, _)| id == "width").unwrap();
            assert!(ptr == defaults.width.as_ptr());
            let width = match state.params.get("width") {
                Some(ParamValue::F32(width)) => *width,
                _ => defaults.width.value(),
            };
            GuitarAmpParams { width: cut_param("Width", width), ..GuitarAmpParams::default() }
        };
        let params = open(Some(0.6));
        assert_eq!(params.settings(None).width, 0.6);
        let params = open(None);
        assert_eq!(params.settings(None).width, 0.0);
        assert_eq!(params.width.to_string(), "Off");
        assert_eq!(params.width.normalized_value_to_string(0.75, true), "7.5");
    }

    // #730: before the Comp had a More side, its slot's `m1` held whatever the last block there
    // left, unheard. A project from then names no `comp_blend`: the Comps on slots of their own
    // open with Blend Off, and every other kind's `m1` is as saved. A project with `comp_blend`
    // is from a build that has the Blend, and is left as it is
    #[test]
    fn test_a_project_from_before_opens_with_blend_off_on_its_comp_slots() {
        use crate::slots::Chain;
        use nih_plug::wrapper::state::ParamValue;
        let saved = GuitarAmpParams::default();
        saved.chain.put(Chain::from_ids(["amps=1", "comp@13", "drive@14", "amp", "comp@16"]));
        let open = |blend: Option<f32>| {
            let m1 = ["slot1_m1", "slot13_m1", "slot14_m1"]
                .map(|id| (id.to_owned(), ParamValue::F32(0.5)));
            let mut state = PluginState {
                version: "1.0.0".to_owned(),
                params: m1
                    .into_iter()
                    .chain(blend.map(|blend| ("comp_blend".to_owned(), ParamValue::F32(blend))))
                    .collect(),
                fields: saved.serialize_fields(),
            };
            GuitarAmpPlugin::filter_state(&mut state);
            ["slot1_m1", "slot13_m1", "slot14_m1", "slot16_m1"].map(|id| {
                match state.params.get(id) {
                    Some(ParamValue::F32(value)) => Some(*value),
                    None => None,
                    other => panic!("{other:?}"),
                }
            })
        };
        // Slot 16 has no `m1` in the state (a project from before the More values): it is given
        // one, so that what the running plugin holds there does not stay
        assert_eq!(open(None), [Some(0.5), Some(0.0), Some(0.5), Some(0.0)]);
        assert_eq!(open(Some(0.0)), [Some(0.5), Some(0.5), Some(0.5), None]);
    }

    // #702: the A/B switch (#610) came and went between releases, so a development build's project
    // may hold its `ab-compare` field. Loaded into this build, the field is skipped, and every
    // parameter and every other persisted field lands as saved. A host's load is the wrapper's:
    // `filter_state`, each saved value into the parameter of its id, then `deserialize_fields`
    #[test]
    fn test_a_project_saved_with_the_ab_switch_still_opens() {
        use crate::slots::Chain;
        use nih_plug::prelude::ParamPtr;
        use nih_plug::wrapper::state::ParamValue;
        use std::sync::atomic::Ordering;

        // A rig of its own: an amp, dials away from the defaults, two amps, a line with blocks off
        // their own slots, both cabinets and a preset, a file and a bank on the strip
        let saved = GuitarAmpParams {
            amp: EnumParam::new("Amp", Amp::Thunder),
            gain: FloatParam::new("Gain", 0.81, FloatRange::Linear { min: 0.0, max: 1.0 }),
            delay_mix: FloatParam::new(
                "Delay Mix",
                0.37,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            ),
            amp2_on: BoolParam::new("Amp 2", true),
            ..GuitarAmpParams::default()
        };
        saved.chain.put(Chain::from_ids([
            "amps=2", "comp@1", "gate@13", "amp", "chorus@3", "delay@7", "delay@14",
        ]));
        "custom.wav".clone_into(&mut saved.cabinet.lock().unwrap());
        saved.cabinet_second.set_choice("speaker:4x12-heavy");
        saved.preset.store(2, Ordering::Relaxed);
        "My tone.preset".clone_into(&mut saved.user_preset.lock().unwrap());
        "/Mine".clone_into(&mut saved.preset_bank.lock().unwrap());

        // The parameters as the wrapper saves them: each under its id, in its own kind of value.
        // SAFETY: `saved` outlives the pointers
        let values: std::collections::BTreeMap<String, ParamValue> = saved
            .param_map()
            .into_iter()
            .map(|(id, ptr, _)| {
                let plain = unsafe { ptr.unmodulated_plain_value() };
                let value = match ptr {
                    ParamPtr::FloatParam(_) => ParamValue::F32(plain),
                    ParamPtr::IntParam(_) | ParamPtr::EnumParam(_) => ParamValue::I32(plain as i32),
                    ParamPtr::BoolParam(_) => ParamValue::Bool(plain > 0.5),
                };
                (id, value)
            })
            .collect();
        let fields = saved.serialize_fields();
        assert!(!fields.contains_key("ab-compare"), "this build saves no A/B field");
        // A project saved on B, its field as the switch wrote it (the lines its round-trip test held)
        let mut with_ab = fields.clone();
        with_ab.insert(
            "ab-compare".to_owned(),
            "ab_side = B\nab_preset = 2\nab_user = My tone.preset\nab_bank = /Mine\n\
             gain = 0.3\nchain = amps=2 comp@1 gate@13 amp chorus@3 delay@7 delay@14\n\
             cabinet = custom.wav\ncabinet2 = speaker:4x12-heavy\n"
                .to_owned(),
        );
        let mut state =
            PluginState { version: "0.8.0".to_owned(), params: values.clone(), fields: with_ab };

        GuitarAmpPlugin::filter_state(&mut state);
        let opened = GuitarAmpParams::default();
        let ids: Vec<String> = opened.param_map().into_iter().map(|(id, _, _)| id).collect();
        // Every parameter but the tuner (never opened on, see `filter_state`) is kept as saved,
        // under an id this build has
        let mut kept = values;
        kept.remove(TUNER_ID);
        assert_eq!(format!("{:?}", state.params), format!("{kept:?}"));
        assert!(kept.keys().all(|id| ids.contains(id)));
        // The persisted fields: the A/B one is skipped and every other lands as saved
        opened.deserialize_fields(&state.fields);
        assert_eq!(opened.serialize_fields(), fields);
        assert_eq!(*opened.preset_bank.lock().unwrap(), "/Mine");
        assert_eq!(opened.preset.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_parameter_ranges_are_the_limits_of_the_chain() {
        let params = GuitarAmpParams::default();
        let range = |param: &FloatParam| (param.preview_plain(0.0), param.preview_plain(1.0));
        assert_eq!(range(&params.in_gain), (-24.0, 24.0));
        assert_eq!(range(&params.gate_thresh), (-80.0, -20.0));
        assert_eq!(range(&params.gate_release), (20.0, 500.0));
        assert_eq!(range(&params.delay_time), (20.0, 1000.0));
        assert_eq!(range(&params.delay_feedback), (0.0, 0.9));
        assert_eq!(range(&params.delay_mix), (0.0, 1.0));
        assert_eq!(range(&params.reverb_decay), (0.3, 6.0));
        assert_eq!(range(&params.reverb_mix), (0.0, 1.0));
        assert_eq!(range(&params.chorus_rate), (0.1, 6.0));
        assert_eq!(range(&params.phaser_rate), (0.1, 8.0));
        assert_eq!(range(&params.flanger_rate), (0.05, 5.0));
        assert_eq!(range(&params.trem_rate), (0.5, 12.0));
        assert_eq!(range(&params.pitch_latency), (2.0, 50.0));
        assert_eq!(range(&params.pitch_blend), (0.0, 1.0));
        assert_eq!(
            (params.pitch_semitones.preview_plain(0.0), params.pitch_semitones.preview_plain(1.0)),
            (-12, 12)
        );
        for depth in
            [&params.chorus_depth, &params.phaser_depth, &params.flanger_depth, &params.trem_depth]
        {
            assert_eq!(range(depth), (0.0, 1.0));
        }
        for dial in [
            &params.gain,
            &params.drive_gain,
            &params.cab_mic,
            &params.comp_sustain,
            &params.comp_level,
            &params.fuzz_fuzz,
            &params.fuzz_tone,
            &params.eq_low,
            &params.eq_mid,
            &params.eq_freq,
            &params.eq_high,
            &params.eq_low_cut,
            &params.eq_high_cut,
            &params.wah_pedal,
            &params.wah_q,
            &params.wah_sens,
        ] {
            assert_eq!(range(dial), (0.0, 1.0));
        }
    }

    /// The gate's More dials: 0.0 to 1.0, default 0.0, read Off / Off / Full, and Hum is typed and
    /// shown in Hz
    #[test]
    fn test_the_gate_more_dials_start_off_and_hum_reads_in_hz() {
        let params = GuitarAmpParams::default();
        for dial in [&params.gate_hum, &params.gate_listen, &params.gate_floor] {
            assert_eq!((dial.preview_plain(0.0), dial.preview_plain(1.0)), (0.0, 1.0));
            assert_eq!((dial.default_plain_value(), dial.value()), (0.0, 0.0));
        }
        assert_eq!(params.gate_hum.normalized_value_to_string(0.0, false), "Off");
        assert_eq!(params.gate_listen.normalized_value_to_string(0.0, false), "Off");
        assert_eq!(params.gate_floor.normalized_value_to_string(0.0, false), "Full");
        assert_eq!(params.gate_listen.normalized_value_to_string(1.0, false), "1000 Hz");
        assert_eq!(params.gate_floor.normalized_value_to_string(1.0, false), "-6 dB");
        for mains in [50.0, 60.0] {
            let dial = gate::hum_dial(mains);
            assert_eq!(
                params.gate_hum.normalized_value_to_string(dial, false),
                format!("{mains} Hz")
            );
            let typed = params.gate_hum.string_to_normalized_value(&format!("{mains} Hz")).unwrap();
            assert_eq!(gate::hum_hz(typed), Some(mains));
            let bare = params.gate_hum.string_to_normalized_value(&format!("{mains}")).unwrap();
            assert_eq!(gate::hum_hz(bare), Some(mains));
        }
        assert_eq!(params.gate_hum.string_to_normalized_value("off"), Some(0.0));
        assert_eq!(params.gate_floor.string_to_normalized_value("Full"), Some(0.0));
        // They reach the gate as the dials say
        let settings = params.settings(None);
        assert_eq!((settings.gate_hum, settings.gate_listen, settings.gate_floor), (0.0, 0.0, 0.0));
    }

    /// The EQ's cuts (#482): 0.0 to 1.0, default 0.0 (Off), shown Off and then 0.1 to 10.0
    #[test]
    fn test_the_eq_cuts_are_dials_that_start_off() {
        let params = GuitarAmpParams::default();
        for cut in [&params.eq_low_cut, &params.eq_high_cut] {
            assert_eq!((cut.preview_plain(0.0), cut.preview_plain(1.0)), (0.0, 1.0));
            assert_eq!(cut.default_plain_value(), 0.0);
            assert_eq!(cut.value(), 0.0);
            assert_eq!(cut.normalized_value_to_string(0.0, false), "Off");
            assert_eq!(cut.normalized_value_to_string(0.5, false), "5.0");
            assert_eq!(cut.normalized_value_to_string(1.0, false), "10.0");
            assert_eq!(cut.string_to_normalized_value("Off"), Some(0.0));
            assert_eq!(cut.string_to_normalized_value("2.5"), Some(0.25));
        }
        // They reach the pedal as the dials say
        let eq = params.settings(None).eq;
        assert_eq!((eq.low_cut, eq.high_cut), (0.0, 0.0));
    }

    /// The Comp's Blend (#730): 0.0 to 1.0, default 0.0 (Off), shown Off and then 0.1 to 10.0
    #[test]
    fn test_the_comps_blend_is_a_dial_that_starts_off() {
        let params = GuitarAmpParams::default();
        let blend = &params.comp_blend;
        assert_eq!((blend.preview_plain(0.0), blend.preview_plain(1.0)), (0.0, 1.0));
        assert_eq!((blend.default_plain_value(), blend.value()), (0.0, 0.0));
        assert_eq!(blend.normalized_value_to_string(0.0, false), "Off");
        assert_eq!(blend.normalized_value_to_string(0.01, false), "0.1");
        assert_eq!(blend.normalized_value_to_string(0.5, false), "5.0");
        assert_eq!(blend.normalized_value_to_string(1.0, false), "10.0");
        assert_eq!(blend.string_to_normalized_value("Off"), Some(0.0));
        assert_eq!(blend.string_to_normalized_value("2.5"), Some(0.25));
        assert_eq!(params.settings(None).comp.blend, 0.0);
    }

    /// The Reverb's More side (#603): three dials from 0.0 to 1.0 that default to 0.0 and read
    /// Off there. The cuts show 0.1 to 10.0, the pre-delay shows and takes milliseconds
    #[test]
    fn test_the_reverbs_more_dials_start_off_and_the_pre_delay_reads_in_milliseconds() {
        let params = GuitarAmpParams::default();
        for dial in [&params.reverb_pre_delay, &params.reverb_low_cut, &params.reverb_high_cut] {
            assert_eq!((dial.preview_plain(0.0), dial.preview_plain(1.0)), (0.0, 1.0));
            assert_eq!(dial.default_plain_value(), 0.0);
            assert_eq!(dial.value(), 0.0);
            assert_eq!(dial.normalized_value_to_string(0.0, false), "Off");
            assert_eq!(dial.string_to_normalized_value("Off"), Some(0.0));
        }
        for cut in [&params.reverb_low_cut, &params.reverb_high_cut] {
            assert_eq!(cut.normalized_value_to_string(0.5, false), "5.0");
            assert_eq!(cut.normalized_value_to_string(1.0, false), "10.0");
            assert_eq!(cut.string_to_normalized_value("2.5"), Some(0.25));
        }
        let pre_delay = &params.reverb_pre_delay;
        assert_eq!(pre_delay.normalized_value_to_string(0.01, false), "1 ms");
        assert_eq!(pre_delay.normalized_value_to_string(0.6, false), "60 ms");
        assert_eq!(pre_delay.normalized_value_to_string(1.0, false), "100 ms");
        assert_eq!(pre_delay.string_to_normalized_value("60 ms"), Some(0.6));
        assert_eq!(pre_delay.string_to_normalized_value("100"), Some(1.0));
        assert_eq!(pre_delay.string_to_normalized_value("250 ms"), Some(1.0));
        // They reach the reverb as the dials say
        let reverb = params.settings(None).reverb;
        assert_eq!((reverb.pre_delay, reverb.tail_low_cut, reverb.tail_high_cut), (0.0, 0.0, 0.0));
    }

    /// The Reverb's voicing (#731): Room, Plate and Spring, Room by default, in the host's list
    #[test]
    fn test_the_reverbs_voicing_is_a_choice_of_three_that_starts_at_room() {
        let params = GuitarAmpParams::default();
        let voicing = &params.reverb_voicing;
        assert_eq!(voicing.default_plain_value(), ReverbVoicing::Room);
        assert_eq!(ReverbVoicing::ids(), Some(&["room", "plate", "spring"][..]));
        for (normalized, name) in [(0.0, "Room"), (0.5, "Plate"), (1.0, "Spring")] {
            assert_eq!(voicing.normalized_value_to_string(normalized, false), name);
            assert_eq!(voicing.string_to_normalized_value(name), Some(normalized));
        }
        assert_eq!(params.settings(None).reverb.voicing, ReverbVoicing::Room);
    }
}

#[cfg(test)]
mod ids {
    /// Bundle name, plugin ids and every parameter id stay as saved projects know them
    #[test]
    fn ids() {
        suite_common::ids::check::<super::GuitarAmpPlugin>(
            env!("CARGO_MANIFEST_DIR"),
            include_str!("../../../bundler.toml"),
            "amp",
        );
    }

    #[test]
    fn vst3_tail_is_infinite() {
        use nih_plug::prelude::Vst3Plugin;
        let infinite = super::GuitarAmpPlugin::VST3_INFINITE_TAIL;
        assert!(infinite);
    }

    #[test]
    fn the_windows_size_is_saved_under_the_key_of_the_current_width() {
        // The key moves on whenever the window's default size does, so a project saved at the
        // old size opens at the new one (the slim strip made it lower: rig12)
        use nih_plug::prelude::Params;
        let fields = <super::GuitarAmpParams as Default>::default().serialize_fields();
        assert!(fields.contains_key("editor-state-rig12"));
        for old in [
            "editor-state-rig11",
            "editor-state-rig10",
            "editor-state-rig9",
            "editor-state-rig8",
            "editor-state-rig7",
        ] {
            assert!(!fields.contains_key(old), "{old} is an old size's key");
        }
    }
}
