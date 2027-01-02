//! The chain model: the blocks of the signal line, the slots that hold their knobs, and what
//! the project saves of them (#252, #266).
//!
//! The line has two zones: effects before the amps (one channel, at the amps' oversampled
//! rate) and effects after the cabinets (two channels, at the host's rate). Up to
//! `MAX_SLOTS` effect blocks stand in them, and one amp lane or more (`MAX_AMPS`) in the
//! middle; the first amp lane is always there.
//!
//! **Slots.** A block stands on a slot, 1 to 16, and a slot holds one effect kind with its
//! switch and up to `KNOBS` knobs: the parameters `slot<n>_on` and `slot<n>_k<m>` (`SlotParams`,
//! and `slot<n>_m<j>` for the More side, `SlotMoreParams` and `SlotFourthParams`; host names
//! "Slot 3 Knob 2"). The kind of each slot and the order of the blocks are not parameters: they
//! are the `chain` the project saves (`StoredChain`).
//!
//! **The twelve pedals.** The pedals the amp had before it had a chain keep their own
//! parameters (`comp_on`, `delay_time` and so on, which hosts and projects know): a block of
//! kind K standing on the slot of that pedal (`Chain::home`) is bound to them, and the audio
//! reads them as it always did, so a host's automation of them keeps working and nothing is
//! copied or renamed. Every other block (a second delay, a pedal on the wrong slot, anything
//! on slots the pedals do not own) keeps its values in the slot parameters, which the audio reads
//! (`layout`, `extras`, #268). A pedal the chain does not hold is not played, whatever its own
//! switch says. A project or preset from before
//! has no `chain` and opens as `Chain::from_order` of its `chain-order`: the same twelve
//! pedals, in the saved order, with their own on/off state, which stays in their parameters.
//!
//! **Instances.** A chain holds at most `MAX_PER_KIND` (2) blocks of a kind: the audio makes the
//! effects that are not a pedal's own with the chain, that many of each kind (`extras::Pool`),
//! so that putting a block in allocates nothing on the audio thread.
//!
//! **Memory.** Taking a block out keeps its values by effect kind (`Memory`), and putting one
//! of that kind in again brings them back, on whichever slot it lands.

use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::*;
use std::sync::atomic::{fence, AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use crate::effects::{self, BlockSettings};
use crate::layout::{Layout, Voice};
use crate::order::{ChainOrder, Pedal, Zone, AMP_ID};
use crate::presets::{set_together, Edit};
use crate::GuitarAmpParams;

/// Effect slots in a chain
pub const MAX_SLOTS: usize = 16;

/// Knobs of a slot (`K`): those of the widest pedal, the delay (Time, Feedback, Mix, Sync, Note).
/// Frozen with the ids `slot<n>_k1` to `slot<n>_k5`
pub const KNOBS: usize = 5;

/// The "More" knobs of a slot (#480): a second, separate set after the `KNOBS`, for the
/// controls a pedal keeps on its More side. The ids `slot<n>_m1` to `slot<n>_m3`, and from #731
/// `slot<n>_m4`, are appended after every other parameter and frozen. Each kind says how many it
/// uses (`more:` in the table of `effects.rs`, read as `EffectKind::more_count`), and 0.0 is the
/// position that plays as before
pub const MORE_KNOBS: usize = 4;

/// The More knobs a slot had before the fourth (#731). A saved line without a fourth value has
/// this many
const MORE_KNOBS_BEFORE: usize = 3;

/// Blocks of one kind in a chain (#268): the pedal's own on its slot and one more, or two on
/// other slots. The audio makes the instances of the effects that are not a pedal's own with
/// the chain, off the audio thread, so there is a number of them to make
pub const MAX_PER_KIND: usize = 2;

/// Amp lanes. The first is always there; the second is as it is today
pub const MAX_AMPS: usize = 2;

/// What a slot can hold
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectKind {
    Gate,
    Drive,
    Comp,
    Fuzz,
    Pitch,
    Wah,
    Eq,
    Chorus,
    Flanger,
    Phaser,
    Tremolo,
    Delay,
    Reverb,
}

impl EffectKind {
    pub const ALL: [EffectKind; 13] = [
        EffectKind::Gate,
        EffectKind::Drive,
        EffectKind::Comp,
        EffectKind::Fuzz,
        EffectKind::Pitch,
        EffectKind::Wah,
        EffectKind::Eq,
        EffectKind::Chorus,
        EffectKind::Flanger,
        EffectKind::Phaser,
        EffectKind::Tremolo,
        EffectKind::Delay,
        EffectKind::Reverb,
    ];

    /// Frozen: what a saved project calls the kind (one line of the table, `effects.rs`)
    pub fn id(self) -> &'static str {
        effects::id_of(self)
    }

    fn from_id(id: &str) -> Option<EffectKind> {
        EffectKind::ALL.into_iter().find(|kind| kind.id() == id)
    }

    /// Position in `ALL`
    pub fn index(self) -> usize {
        self as usize
    }

    /// How many knobs the kind uses of the `KNOBS` a slot has (Sync and Note of the delay,
    /// and the wah's mode, count as knobs)
    pub fn knob_count(self) -> usize {
        effects::knobs_of(self)
    }

    /// How many of a slot's `MORE_KNOBS` the kind uses: the controls of its More side
    pub fn more_count(self) -> usize {
        effects::more_of(self)
    }

    /// The pedal the amp had before it had a chain. `None` for the gate, which stood in front
    /// of the chain and was never part of its order
    pub fn pedal(self) -> Option<Pedal> {
        effects::pedal_of(self)
    }

    pub fn of_pedal(pedal: Pedal) -> EffectKind {
        effects::kind_of(pedal)
    }

    /// The gate listens to the guitar as it arrives, so it only stands in front of the amps;
    /// the rest stand where their pedal does
    pub fn can_be_in(self, zone: Zone) -> bool {
        self.pedal().map_or(zone == Zone::Front, |pedal| pedal.can_be_in(zone))
    }

    /// The slot (counted from 0) of a pedal's own parameters, if the kind is one of them
    pub fn home(self) -> Option<usize> {
        self.pedal().map(Pedal::index)
    }

    // Four bits in the saved word: 0 is no block
    fn code(self) -> u64 {
        self.index() as u64 + 1
    }

    fn from_code(code: u64) -> Option<EffectKind> {
        EffectKind::ALL.get((code as usize).checked_sub(1)?).copied()
    }
}

/// One effect of the chain: the slot it stands on (counted from 0) and what it is
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub slot: u8,
    pub kind: EffectKind,
}

/// Why a block could not be added
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddError {
    /// All `MAX_SLOTS` are taken
    Full,
    /// The kind cannot stand in that zone
    WrongZone,
    /// The chain already has `MAX_PER_KIND` of that kind
    TooMany,
    /// No block stands where the new one was to take its place
    NotThere,
}

/// The line: the blocks before the amps and after the cabinets, in order, and how many amp
/// lanes there are. Plain data of a fixed size, so the audio thread can read and copy it
#[derive(Clone, Copy, Debug)]
pub struct Chain {
    blocks: [Block; MAX_SLOTS],
    len: usize,
    front: usize,
    amps: usize,
}

impl Default for Chain {
    /// The twelve pedals in the order the chain had before it could be rearranged
    fn default() -> Self {
        Chain::from_order(&ChainOrder::default())
    }
}

// Equal when the line is: what stands past the last block is no part of it
impl PartialEq for Chain {
    fn eq(&self, other: &Chain) -> bool {
        self.blocks() == other.blocks() && self.front == other.front && self.amps == other.amps
    }
}

impl Eq for Chain {}

const FILLER: Block = Block { slot: 0, kind: EffectKind::Comp };

impl Chain {
    /// No effects and the one amp that is always there
    pub fn empty() -> Chain {
        Chain { blocks: [FILLER; MAX_SLOTS], len: 0, front: 0, amps: 1 }
    }

    /// The twelve pedals in `order`, each on the slot of its own parameters, and the amp
    /// lanes of today
    pub fn from_order(order: &ChainOrder) -> Chain {
        let mut chain = Chain::empty();
        chain.amps = MAX_AMPS;
        for (place, &pedal) in order.front().iter().chain(order.back()).enumerate() {
            chain.blocks[place] =
                Block { slot: pedal.index() as u8, kind: EffectKind::of_pedal(pedal) };
        }
        chain.len = order.front().len() + order.back().len();
        chain.front = order.front().len();
        chain
    }

    /// The twelve-pedal view the board draws and a project saves for an older build: the
    /// pedals of the chain in its order. A pedal the chain lacks, or has twice or where it
    /// cannot stand, goes where `ChainOrder::from_ids` puts it, so this is always a legal
    /// order. That puts a pedal back that the chain has taken out, so the audio does not read
    /// this view: it reads `Layout::of`
    pub fn order(&self) -> ChainOrder {
        let front = self.front().iter().filter_map(|block| block.kind.pedal()).map(Pedal::id);
        let back = self.back().iter().filter_map(|block| block.kind.pedal()).map(Pedal::id);
        ChainOrder::from_ids(front.chain(std::iter::once(AMP_ID)).chain(back))
    }

    /// Every block, first to last
    pub fn blocks(&self) -> &[Block] {
        &self.blocks[..self.len]
    }

    /// The blocks in front of the amps, first to last
    pub fn front(&self) -> &[Block] {
        &self.blocks[..self.front]
    }

    /// The blocks behind the cabinets, first to last
    pub fn back(&self) -> &[Block] {
        &self.blocks[self.front..self.len]
    }

    pub fn amps(&self) -> usize {
        self.amps
    }

    /// How many blocks of `kind` the chain has
    pub fn count_of(&self, kind: EffectKind) -> usize {
        self.blocks().iter().filter(|block| block.kind == kind).count()
    }

    pub fn block_on(&self, slot: u8) -> Option<Block> {
        self.blocks().iter().copied().find(|block| block.slot == slot)
    }

    /// Whether the block stands on the slot of its own pedal's parameters (so the audio reads
    /// those) and not on the slot's parameters
    pub fn is_home(block: Block) -> bool {
        block.kind.home() == Some(block.slot as usize)
    }

    /// Put a block of `kind` in `zone` as number `place` (0 is first; past the end is last).
    /// It takes the slot of its own pedal's parameters when that is free and the lowest
    /// free slot otherwise, and the slot it took is given back
    pub fn add(&mut self, kind: EffectKind, zone: Zone, place: usize) -> Result<u8, AddError> {
        if !kind.can_be_in(zone) {
            return Err(AddError::WrongZone);
        }
        if self.len == MAX_SLOTS {
            return Err(AddError::Full);
        }
        if self.count_of(kind) >= MAX_PER_KIND {
            return Err(AddError::TooMany);
        }
        let free = |slot: usize| self.block_on(slot as u8).is_none();
        let slot = kind
            .home()
            .filter(|&home| free(home))
            .or_else(|| (0..MAX_SLOTS).find(|&slot| free(slot)))
            .unwrap_or(0) as u8;
        let (start, len) = match zone {
            Zone::Front => (0, self.front),
            Zone::Back => (self.front, self.len - self.front),
        };
        let at = start + place.min(len);
        self.blocks.copy_within(at..self.len, at + 1);
        self.blocks[at] = Block { slot, kind };
        self.len += 1;
        if zone == Zone::Front {
            self.front += 1;
        }
        Ok(slot)
    }

    /// Take the block on `slot` out. Its slot is free again; nothing else moves
    pub fn remove(&mut self, slot: u8) -> Option<Block> {
        let at = self.blocks().iter().position(|block| block.slot == slot)?;
        let block = self.blocks[at];
        self.blocks.copy_within(at + 1..self.len, at);
        self.len -= 1;
        if at < self.front {
            self.front -= 1;
        }
        Some(block)
    }

    /// Move the block on `slot` to be number `place` (0 is first; past the end is last) of
    /// `zone`. It keeps its slot, and with it the values it holds. A block that is not on the
    /// chain, or that cannot stand in that zone, leaves the chain as it is
    pub fn move_block(&mut self, slot: u8, zone: Zone, place: usize) -> Result<(), AddError> {
        let Some(block) = self.block_on(slot) else {
            return Ok(());
        };
        if !block.kind.can_be_in(zone) {
            return Err(AddError::WrongZone);
        }
        self.remove(slot);
        let (start, len) = match zone {
            Zone::Front => (0, self.front),
            Zone::Back => (self.front, self.len - self.front),
        };
        let at = start + place.min(len);
        self.blocks.copy_within(at..self.len, at + 1);
        self.blocks[at] = block;
        self.len += 1;
        if zone == Zone::Front {
            self.front += 1;
        }
        Ok(())
    }

    /// Add an amp lane, if there is room. Gives its number (the first is 0)
    pub fn add_amp(&mut self) -> Option<usize> {
        (self.amps < MAX_AMPS).then(|| {
            self.amps += 1;
            self.amps - 1
        })
    }

    /// Take an amp lane out. The first one cannot go, and nor can a lane that is not there
    pub fn remove_amp(&mut self, lane: usize) -> bool {
        let removable = lane > 0 && lane < self.amps;
        if removable {
            self.amps -= 1;
        }
        removable
    }

    /// The names a project saves: `amps=<n>`, then `<kind>@<slot>` for each block in order,
    /// with `amp` between the two zones
    pub fn ids(&self) -> Vec<String> {
        let block = |block: &Block| format!("{}@{}", block.kind.id(), block.slot + 1);
        let mut ids = vec![format!("amps={}", self.amps)];
        ids.extend(self.front().iter().map(block));
        ids.push(AMP_ID.to_string());
        ids.extend(self.back().iter().map(block));
        ids
    }

    /// The chain a saved project names. Whatever is wrong with the list is put right and not
    /// refused, since a project has to open: a name this build does not know is skipped, so
    /// is a slot named twice, a block on the side its kind cannot stand on, a third block of a
    /// kind and any block past the sixteenth. A list with no `amp` in it is damaged and gives the default
    pub fn from_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> Chain {
        let mut chain = Chain::empty();
        let mut zone = Zone::Front;
        let mut seen_amp = false;
        let mut taken = [false; MAX_SLOTS];
        for id in ids {
            if id == AMP_ID {
                seen_amp = true;
                zone = Zone::Back;
                chain.front = chain.len;
            } else if let Some(amps) = id.strip_prefix("amps=") {
                chain.amps = amps.parse().unwrap_or(1).clamp(1, MAX_AMPS);
            } else if let Some((kind, slot)) = id.split_once('@') {
                let kind = EffectKind::from_id(kind);
                let slot = slot.parse::<usize>().ok().filter(|n| (1..=MAX_SLOTS).contains(n));
                if let (Some(kind), Some(slot)) = (kind, slot) {
                    let free = !std::mem::replace(&mut taken[slot - 1], true);
                    let room = chain.len < MAX_SLOTS && chain.count_of(kind) < MAX_PER_KIND;
                    if free && kind.can_be_in(zone) && room {
                        chain.blocks[chain.len] = Block { slot: slot as u8 - 1, kind };
                        chain.len += 1;
                    } else if free {
                        taken[slot - 1] = false;
                    }
                }
            }
        }
        if seen_amp {
            chain
        } else {
            Chain::default()
        }
    }

    // The chain as three words: sixteen bytes of blocks (kind code and slot, 0 for none),
    // then the number of blocks in front and of amp lanes
    fn to_words(self) -> [u64; 3] {
        let mut words = [0u64; 3];
        for (place, block) in self.blocks().iter().enumerate() {
            let byte = (block.kind.code() << 4) | block.slot as u64;
            words[place / 8] |= byte << (8 * (place % 8));
        }
        words[2] = self.front as u64 | ((self.amps as u64) << 8);
        words
    }

    /// `None` for words no chain has
    fn from_words(words: [u64; 3]) -> Option<Chain> {
        let mut chain = Chain::empty();
        let mut taken = [false; MAX_SLOTS];
        let mut ended = false;
        for place in 0..MAX_SLOTS {
            let byte = (words[place / 8] >> (8 * (place % 8))) & 0xff;
            if byte == 0 {
                ended = true;
                continue;
            }
            let kind = EffectKind::from_code(byte >> 4)?;
            let slot = (byte & 0xf) as usize;
            if ended || std::mem::replace(&mut taken[slot], true) {
                return None;
            }
            chain.blocks[place] = Block { slot: slot as u8, kind };
            chain.len += 1;
        }
        chain.front = (words[2] & 0xff) as usize;
        chain.amps = ((words[2] >> 8) & 0xff) as usize;
        let legal = chain.front <= chain.len
            && EffectKind::ALL.iter().all(|&kind| chain.count_of(kind) <= MAX_PER_KIND)
            && (1..=MAX_AMPS).contains(&chain.amps)
            && chain.front().iter().all(|block| block.kind.can_be_in(Zone::Front))
            && chain.back().iter().all(|block| block.kind.can_be_in(Zone::Back));
        legal.then_some(chain)
    }
}

/// What a slot holds: its switch and its knobs, each as the parameter stores it (0.0 to 1.0)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotValues {
    pub on: bool,
    pub knobs: [f32; KNOBS],
    /// The More side's values (`MORE_KNOBS`): 0.0 is what every kind maps to its sound from before
    pub more: [f32; MORE_KNOBS],
}

impl SlotValues {
    /// What a slot holds before anything sets it: off, every knob at the middle, every More
    /// value at 0.0
    pub const DEFAULT: SlotValues =
        SlotValues { on: false, knobs: [0.5; KNOBS], more: [0.0; MORE_KNOBS] };

    /// As a preset file writes it: `<0 or 1>:<knob>,<knob>,...`, and the More values after the
    /// knobs only when one is not 0.0, so a line without any is the line of before. The fourth
    /// (#731) likewise only when it is not 0.0, for a build from before it to read the line
    pub(crate) fn to_text(self) -> String {
        let more_kept = self.more.iter().any(|&value| value != 0.0);
        let shown = if self.more[MORE_KNOBS_BEFORE..].iter().any(|&value| value != 0.0) {
            KNOBS + MORE_KNOBS
        } else if more_kept {
            KNOBS + MORE_KNOBS_BEFORE
        } else {
            KNOBS
        };
        let all = self.knobs.iter().chain(&self.more).take(shown);
        let knobs: Vec<String> = all.map(|knob| knob.to_string()).collect();
        format!("{}:{}", u8::from(self.on), knobs.join(","))
    }

    /// `None` for text that is not that
    pub(crate) fn from_text(text: &str) -> Option<SlotValues> {
        let (on, knobs) = text.split_once(':')?;
        let on = match on {
            "0" => false,
            "1" => true,
            _ => return None,
        };
        let mut values = SlotValues { on, knobs: [0.0; KNOBS], more: [0.0; MORE_KNOBS] };
        let mut parts = knobs.split(',');
        let read = |part: &str| part.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v));
        for knob in values.knobs.iter_mut() {
            *knob = read(parts.next()?)?;
        }
        // A line from before has no More values, or no fourth: they read 0.0
        let mut more = 0;
        for part in parts {
            *values.more.get_mut(more)? = read(part)?;
            more += 1;
        }
        [0, MORE_KNOBS_BEFORE, MORE_KNOBS].contains(&more).then_some(values)
    }
}

/// What a slot's parameters are: a switch and `KNOBS` plain knobs from 0 to 10, whose meaning
/// is the effect kind's that stands on the slot
#[derive(Params)]
pub struct SlotParams {
    #[id = "on"]
    pub on: BoolParam,
    #[id = "k1"]
    pub k1: FloatParam,
    #[id = "k2"]
    pub k2: FloatParam,
    #[id = "k3"]
    pub k3: FloatParam,
    #[id = "k4"]
    pub k4: FloatParam,
    #[id = "k5"]
    pub k5: FloatParam,
}

impl SlotParams {
    /// The parameters of slot `number`, counted from 1
    pub fn new(number: usize) -> Self {
        let knob = |index: usize| crate::dial_param(&format!("Slot {number} Knob {index}"), 0.5);
        Self {
            on: BoolParam::new(format!("Slot {number} On"), false),
            k1: knob(1),
            k2: knob(2),
            k3: knob(3),
            k4: knob(4),
            k5: knob(5),
        }
    }

    pub fn knobs(&self) -> [&FloatParam; KNOBS] {
        [&self.k1, &self.k2, &self.k3, &self.k4, &self.k5]
    }
}

/// A slot's More values (#480): `slot<n>_m1` to `slot<n>_m3`, in a struct of their own placed
/// after every other parameter, so no id moves. 0.0 to 1.0, 0.0 by default: the position every
/// kind maps to the sound it had before it had a More side
#[derive(Params)]
pub struct SlotMoreParams {
    #[id = "m1"]
    pub m1: FloatParam,
    #[id = "m2"]
    pub m2: FloatParam,
    #[id = "m3"]
    pub m3: FloatParam,
}

impl SlotMoreParams {
    /// The More parameters of slot `number`, counted from 1
    pub fn new(number: usize) -> Self {
        let more = |index: usize| crate::dial_param(&format!("Slot {number} More {index}"), 0.0);
        Self { m1: more(1), m2: more(2), m3: more(3) }
    }
}

/// A slot's fourth More value (#731): `slot<n>_m4`, in a struct of its own placed after every other
/// parameter, since `SlotMoreParams` stands in the middle of them and no id may move. 0.0 to 1.0,
/// 0.0 by default, like the other three
#[derive(Params)]
pub struct SlotFourthParams {
    #[id = "m4"]
    pub m4: FloatParam,
}

impl SlotFourthParams {
    /// The fourth More parameter of slot `number`, counted from 1
    pub fn new(number: usize) -> Self {
        Self { m4: crate::dial_param(&format!("Slot {number} More 4"), 0.0) }
    }
}

// The values `Memory` keeps for a kind: the switch and the knobs as bits, and whether it
// holds any. Atomics, since a host may restore a saved state from the audio thread
struct Saved {
    filled: AtomicBool,
    on: AtomicBool,
    knobs: [AtomicU32; KNOBS],
    more: [AtomicU32; MORE_KNOBS],
}

/// The values of the effects that were taken out, by kind: putting one of that kind in again
/// brings them back. Only the editor reads it
pub struct Memory {
    saved: [Saved; EffectKind::ALL.len()],
}

impl Memory {
    pub fn new() -> Self {
        Self {
            saved: std::array::from_fn(|_| Saved {
                filled: AtomicBool::new(false),
                on: AtomicBool::new(false),
                knobs: std::array::from_fn(|_| AtomicU32::new(0)),
                more: std::array::from_fn(|_| AtomicU32::new(0)),
            }),
        }
    }

    pub fn remember(&self, kind: EffectKind, values: SlotValues) {
        let saved = &self.saved[kind.index()];
        saved.on.store(values.on, Ordering::Relaxed);
        for (stored, knob) in saved.knobs.iter().zip(values.knobs) {
            stored.store(knob.to_bits(), Ordering::Relaxed);
        }
        for (stored, value) in saved.more.iter().zip(values.more) {
            stored.store(value.to_bits(), Ordering::Relaxed);
        }
        saved.filled.store(true, Ordering::Relaxed);
    }

    pub fn recall(&self, kind: EffectKind) -> Option<SlotValues> {
        let saved = &self.saved[kind.index()];
        saved.filled.load(Ordering::Relaxed).then(|| SlotValues {
            on: saved.on.load(Ordering::Relaxed),
            knobs: std::array::from_fn(|index| {
                f32::from_bits(saved.knobs[index].load(Ordering::Relaxed))
            }),
            more: std::array::from_fn(|index| {
                f32::from_bits(saved.more[index].load(Ordering::Relaxed))
            }),
        })
    }

    fn texts(&self) -> Vec<String> {
        EffectKind::ALL
            .into_iter()
            .filter_map(|kind| Some(format!("mem:{}:{}", kind.id(), self.recall(kind)?.to_text())))
            .collect()
    }

    fn read(&self, text: &str) {
        let parts = text.strip_prefix("mem:").and_then(|rest| rest.split_once(':'));
        if let Some((kind, values)) = parts {
            if let (Some(kind), Some(values)) =
                (EffectKind::from_id(kind), SlotValues::from_text(values))
            {
                self.remember(kind, values);
            }
        }
    }
}

struct Inner {
    // Three words and a sequence number: a write makes the number odd while it changes the
    // words, so a read that saw an odd or a changed number tries again
    sequence: AtomicU32,
    words: [AtomicU64; 3],
    // A `chain` came with the state being loaded: the `chain-order` that follows it is the
    // older form of the same, and is left alone
    explicit: AtomicBool,
    memory: Memory,
}

impl Inner {
    fn get(&self) -> Chain {
        for _ in 0..16 {
            let before = self.sequence.load(Ordering::Acquire);
            if !before.is_multiple_of(2) {
                std::hint::spin_loop();
                continue;
            }
            let words = std::array::from_fn(|index| self.words[index].load(Ordering::Relaxed));
            fence(Ordering::Acquire);
            if self.sequence.load(Ordering::Relaxed) == before {
                return Chain::from_words(words).unwrap_or_default();
            }
        }
        Chain::default()
    }

    fn put(&self, chain: Chain) {
        let words = chain.to_words();
        let begun = loop {
            let before = self.sequence.load(Ordering::Relaxed);
            if before.is_multiple_of(2)
                && self
                    .sequence
                    .compare_exchange_weak(before, before + 1, Ordering::Acquire, Ordering::Relaxed)
                    .is_ok()
            {
                break before + 1;
            }
            std::hint::spin_loop();
        };
        // The odd number must be seen before any of the words
        fence(Ordering::Release);
        for (stored, word) in self.words.iter().zip(words) {
            stored.store(word, Ordering::Relaxed);
        }
        fence(Ordering::Release);
        self.sequence.store(begun + 1, Ordering::Release);
    }
}

/// The chain as the editor sets it and the audio thread reads it, without either waiting for
/// the other (a host may restore a saved state from the audio thread), and the memory of the
/// effects taken out. Saved with the project as `chain`
pub struct StoredChain {
    inner: Arc<Inner>,
}

impl StoredChain {
    pub fn new() -> Self {
        let inner = Inner {
            sequence: AtomicU32::new(0),
            words: Chain::default().to_words().map(AtomicU64::new),
            explicit: AtomicBool::new(false),
            memory: Memory::new(),
        };
        Self { inner: Arc::new(inner) }
    }

    pub fn get(&self) -> Chain {
        self.inner.get()
    }

    /// Any change that is not a state being loaded: a `chain` that came without a
    /// `chain-order` no longer hides the next old-style state from `LegacyOrder`
    pub fn put(&self, chain: Chain) {
        self.inner.explicit.store(false, Ordering::Relaxed);
        self.inner.put(chain);
    }

    /// The twelve-pedal view of the chain: what the audio reads and the board draws
    pub fn order(&self) -> ChainOrder {
        self.get().order()
    }

    /// The twelve pedals in `order`, as a preset or a drag on the board puts them. The amp
    /// lanes stay as they are
    pub fn put_order(&self, order: ChainOrder) {
        let mut chain = Chain::from_order(&order);
        chain.amps = self.get().amps;
        self.put(chain);
    }

    pub fn memory(&self) -> &Memory {
        &self.inner.memory
    }

    /// What the project saved before there was a chain calls it `chain-order`
    pub fn legacy(&self) -> LegacyOrder {
        LegacyOrder { inner: self.inner.clone() }
    }
}

/// Saved with the project as the list of `Chain::ids` and the memory
impl PersistentField<'_, Vec<String>> for StoredChain {
    fn set(&self, new_value: Vec<String>) {
        let texts = new_value.iter().map(String::as_str);
        self.inner.put(Chain::from_ids(texts.clone().filter(|text| !text.starts_with("mem:"))));
        for text in texts {
            self.inner.memory.read(text);
        }
        self.inner.explicit.store(true, Ordering::Relaxed);
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&Vec<String>) -> R,
    {
        let mut saved = self.get().ids();
        saved.extend(self.inner.memory.texts());
        f(&saved)
    }
}

/// `chain-order`: the order of the twelve pedals as a project saved it before the chain, a
/// list of `ChainOrder::ids`. It is read when no `chain` came with it (the state is a
/// project's from before) and written as the twelve-pedal view of the chain, so that an older
/// build reading the project still finds its pedals in their order. A state is read key by key
/// in alphabetical order, `chain` before `chain-order`
pub struct LegacyOrder {
    inner: Arc<Inner>,
}

impl PersistentField<'_, Vec<String>> for LegacyOrder {
    fn set(&self, new_value: Vec<String>) {
        if self.inner.explicit.swap(false, Ordering::Relaxed) {
            return;
        }
        let order = ChainOrder::from_ids(new_value.iter().map(String::as_str));
        let amps = self.inner.get().amps();
        let mut chain = Chain::from_order(&order);
        chain.amps = amps;
        self.inner.put(chain);
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&Vec<String>) -> R,
    {
        f(&self.inner.get().order().ids().into_iter().map(String::from).collect())
    }
}

// The parameters of a pedal's More side that are the pedal's own (#481, #483): the Drive's and the
// Fuzz's voicing, as their normalized positions 0, 0.5 and 1.0 that a slot's `slot<n>_m1` holds
// as 0.0, 0.5 and 1.0, and the EQ's two cuts (#482), plain 0.0 to 1.0 dials like a slot's More 1 and 2.
// Every kind that has `more:` in the table names them here, in the order of its More list
fn pedal_more(params: &GuitarAmpParams, kind: EffectKind) -> Vec<ParamPtr> {
    match kind {
        EffectKind::Drive => vec![params.drive_voicing.as_ptr()],
        // The Fuzz's voicing (#483), a row of positions as the Drive's
        EffectKind::Fuzz => vec![params.fuzz_voicing.as_ptr()],
        // The Comp's Blend (#730)
        EffectKind::Comp => vec![params.comp_blend.as_ptr()],
        // The EQ's cuts (#482): the same 0.0 to 1.0 dials as a slot's More 1 and 2 hold
        EffectKind::Eq => vec![params.eq_low_cut.as_ptr(), params.eq_high_cut.as_ptr()],
        // The Delay's repeats (#602): Low cut, High cut, Ducker
        EffectKind::Delay => vec![
            params.delay_low_cut.as_ptr(),
            params.delay_high_cut.as_ptr(),
            params.delay_duck.as_ptr(),
        ],
        // The Reverb's tail (#603): Pre-delay, Low cut, High cut, and its voicing (#731)
        EffectKind::Reverb => vec![
            params.reverb_pre_delay.as_ptr(),
            params.reverb_low_cut.as_ptr(),
            params.reverb_high_cut.as_ptr(),
            params.reverb_voicing.as_ptr(),
        ],
        _ => Vec::new(),
    }
}

// The parameters a pedal has had since before there was a chain, as its switch and its knobs
// Not called until the window edits the chain (#272), which does it through `Live`
#[cfg_attr(not(test), allow(dead_code))]
fn pedal_params(params: &GuitarAmpParams, kind: EffectKind) -> (ParamPtr, Vec<ParamPtr>) {
    let p = params;
    match kind {
        EffectKind::Gate => {
            (p.gate_on.as_ptr(), vec![p.gate_thresh.as_ptr(), p.gate_release.as_ptr()])
        }
        EffectKind::Drive => (
            p.drive_on.as_ptr(),
            vec![p.drive_gain.as_ptr(), p.drive_tone.as_ptr(), p.drive_level.as_ptr()],
        ),
        EffectKind::Comp => {
            (p.comp_on.as_ptr(), vec![p.comp_sustain.as_ptr(), p.comp_level.as_ptr()])
        }
        EffectKind::Fuzz => (p.fuzz_on.as_ptr(), vec![p.fuzz_fuzz.as_ptr(), p.fuzz_tone.as_ptr()]),
        EffectKind::Pitch => (
            p.pitch_on.as_ptr(),
            vec![p.pitch_semitones.as_ptr(), p.pitch_blend.as_ptr(), p.pitch_latency.as_ptr()],
        ),
        EffectKind::Wah => (
            p.wah_on.as_ptr(),
            vec![p.wah_pedal.as_ptr(), p.wah_q.as_ptr(), p.wah_mode.as_ptr(), p.wah_sens.as_ptr()],
        ),
        EffectKind::Eq => (
            p.eq_on.as_ptr(),
            vec![p.eq_low.as_ptr(), p.eq_mid.as_ptr(), p.eq_freq.as_ptr(), p.eq_high.as_ptr()],
        ),
        EffectKind::Chorus => {
            (p.chorus_on.as_ptr(), vec![p.chorus_rate.as_ptr(), p.chorus_depth.as_ptr()])
        }
        EffectKind::Flanger => {
            (p.flanger_on.as_ptr(), vec![p.flanger_rate.as_ptr(), p.flanger_depth.as_ptr()])
        }
        EffectKind::Phaser => {
            (p.phaser_on.as_ptr(), vec![p.phaser_rate.as_ptr(), p.phaser_depth.as_ptr()])
        }
        EffectKind::Tremolo => (
            p.trem_on.as_ptr(),
            vec![
                p.trem_rate.as_ptr(),
                p.trem_depth.as_ptr(),
                p.trem_sync.as_ptr(),
                p.trem_note.as_ptr(),
            ],
        ),
        EffectKind::Delay => (
            p.delay_on.as_ptr(),
            vec![
                p.delay_time.as_ptr(),
                p.delay_feedback.as_ptr(),
                p.delay_mix.as_ptr(),
                p.delay_sync.as_ptr(),
                p.delay_note.as_ptr(),
            ],
        ),
        EffectKind::Reverb => {
            (p.reverb_on.as_ptr(), vec![p.reverb_decay.as_ptr(), p.reverb_mix.as_ptr()])
        }
    }
}

impl GuitarAmpParams {
    /// The parameters of slot `index`, counted from 0
    pub fn slot(&self, index: usize) -> &SlotParams {
        self.slots()[index]
    }

    /// The first three More parameters of slot `index`, counted from 0
    pub fn more_of_slot(&self, index: usize) -> &SlotMoreParams {
        self.more_slots()[index]
    }

    /// Every More parameter of slot `index`, counted from 0, in order
    pub fn more_knobs_of_slot(&self, index: usize) -> [&FloatParam; MORE_KNOBS] {
        let more = self.more_of_slot(index);
        [&more.m1, &more.m2, &more.m3, &self.fourth_slots()[index].m4]
    }

    /// The fourth More parameter of every slot, in order
    fn fourth_slots(&self) -> [&SlotFourthParams; MAX_SLOTS] {
        [
            &self.fourth1,
            &self.fourth2,
            &self.fourth3,
            &self.fourth4,
            &self.fourth5,
            &self.fourth6,
            &self.fourth7,
            &self.fourth8,
            &self.fourth9,
            &self.fourth10,
            &self.fourth11,
            &self.fourth12,
            &self.fourth13,
            &self.fourth14,
            &self.fourth15,
            &self.fourth16,
        ]
    }

    /// The More parameters of every slot, in order
    pub fn more_slots(&self) -> [&SlotMoreParams; MAX_SLOTS] {
        [
            &self.more1,
            &self.more2,
            &self.more3,
            &self.more4,
            &self.more5,
            &self.more6,
            &self.more7,
            &self.more8,
            &self.more9,
            &self.more10,
            &self.more11,
            &self.more12,
            &self.more13,
            &self.more14,
            &self.more15,
            &self.more16,
        ]
    }

    /// The parameters of every slot, in order
    pub fn slots(&self) -> [&SlotParams; MAX_SLOTS] {
        [
            &self.slot1,
            &self.slot2,
            &self.slot3,
            &self.slot4,
            &self.slot5,
            &self.slot6,
            &self.slot7,
            &self.slot8,
            &self.slot9,
            &self.slot10,
            &self.slot11,
            &self.slot12,
            &self.slot13,
            &self.slot14,
            &self.slot15,
            &self.slot16,
        ]
    }

    /// The parameters of the More values of a block, only as many as its kind uses: its pedal's
    /// own (`pedal_more`) when it stands on their slot (`Chain::is_home`), else its slot's
    pub(crate) fn more_params_of(&self, block: Block) -> Vec<ParamPtr> {
        self.params_of(block).2
    }

    // The switch, the knobs and the More values a block's values are in: its pedal's own
    // parameters when it stands on their slot (`Chain::is_home`), else its slot's. Only as many
    // knobs and More values as its kind uses
    fn params_of(&self, block: Block) -> (ParamPtr, Vec<ParamPtr>, Vec<ParamPtr>) {
        let (on, mut knobs, mut more) = if Chain::is_home(block) {
            let (on, knobs) = pedal_params(self, block.kind);
            (on, knobs, pedal_more(self, block.kind))
        } else {
            let slot = self.slot(block.slot as usize);
            let more = self.more_knobs_of_slot(block.slot as usize);
            (
                slot.on.as_ptr(),
                slot.knobs().iter().map(|knob| knob.as_ptr()).collect(),
                more.iter().map(|knob| knob.as_ptr()).collect(),
            )
        };
        knobs.truncate(block.kind.knob_count());
        more.truncate(block.kind.more_count());
        (on, knobs, more)
    }
}

impl GuitarAmpParams {
    /// What the effects that play from a slot's parameters (`Voice::Slot`) are told, by slot
    /// (counted from 0), with the song at `tempo_bpm`. Every slot knob is 0.0 to 1.0 and
    /// means what the same knob of the pedal's own parameters means at that position (the
    /// parameter's own range, so a value that moves from one to the other, as `Memory` moves
    /// it, is heard as it was set)
    pub(crate) fn slot_settings(
        &self,
        layout: &Layout,
        tempo_bpm: Option<f64>,
    ) -> [BlockSettings; MAX_SLOTS] {
        let mut settings = [BlockSettings::None; MAX_SLOTS];
        for voice in layout.voices() {
            if let Voice::Slot { kind, slot, .. } = *voice {
                settings[slot as usize] = self.block_settings(kind, slot as usize, tempo_bpm);
            }
        }
        settings
    }

    /// What a block of `kind` is told from slot `slot` (counted from 0)
    pub(crate) fn block_settings(
        &self,
        kind: EffectKind,
        slot: usize,
        tempo_bpm: Option<f64>,
    ) -> BlockSettings {
        let params = self.slot(slot);
        let knobs = params.knobs().map(|knob| knob.value());
        let more = self.more_knobs_of_slot(slot).map(|knob| knob.value());
        self.block_settings_from(kind, params.on.value(), knobs, more, tempo_bpm)
    }

    /// What a block of `kind` is told from a switch and knobs at these positions (0.0 to 1.0)
    pub(crate) fn block_settings_from(
        &self,
        kind: EffectKind,
        on: bool,
        knobs: [f32; KNOBS],
        more: [f32; MORE_KNOBS],
        tempo_bpm: Option<f64>,
    ) -> BlockSettings {
        effects::slot_settings(kind, self, on, knobs, more, tempo_bpm)
    }
}

/// Where the values of the blocks are read and written: the parameters (`Live`), or whatever
/// stands in for them in a test, since a parameter can only be set through the host
pub trait Values {
    fn read(&self, block: Block) -> SlotValues;
    /// Gives each of `all` its values, as one edit. A kind's unused knobs are left alone
    fn write_all(&self, all: &[(Block, SlotValues)]);
    fn write(&self, block: Block, values: SlotValues) {
        self.write_all(&[(block, values)]);
    }
    /// A pedal of `kind` that nobody has turned yet, switched on
    fn as_it_comes(&self, kind: EffectKind) -> SlotValues;
}

/// The parameters of a plugin, set through the host's setter as one edit
pub struct Live<'a> {
    pub params: &'a GuitarAmpParams,
    pub setter: &'a ParamSetter<'a>,
}

impl GuitarAmpParams {
    /// What the block holds now, as the parameters store it. A kind's unused knobs read 0
    pub(crate) fn values_of(&self, block: Block) -> SlotValues {
        let (on, knobs, more) = self.params_of(block);
        let mut values = SlotValues { on: false, knobs: [0.0; KNOBS], more: [0.0; MORE_KNOBS] };
        // SAFETY: the pointers are of parameters of `self`
        unsafe {
            values.on = on.unmodulated_normalized_value() > 0.5;
            for (value, knob) in values.knobs.iter_mut().zip(knobs) {
                *value = knob.unmodulated_normalized_value();
            }
            for (value, knob) in values.more.iter_mut().zip(more) {
                *value = knob.unmodulated_normalized_value();
            }
        }
        values
    }

    /// A pedal of `kind` as it comes: switched on, its dials where its own pedal's stand in a new
    /// project (in the middle for a kind that lives on a slot's parameters alone) and nothing on
    /// its More side
    pub(crate) fn as_it_comes(&self, kind: EffectKind) -> SlotValues {
        let mut values = SlotValues { on: true, ..SlotValues::DEFAULT };
        if kind.home().is_some() {
            let (_, knobs) = pedal_params(self, kind);
            for (value, knob) in values.knobs.iter_mut().zip(knobs) {
                // SAFETY: the pointers are of parameters of `self`
                *value = unsafe { knob.default_normalized_value() };
            }
        }
        values
    }

    /// The edits that give the block `values`: its switch and the knobs its kind uses
    pub(crate) fn edits_of(&self, block: Block, values: SlotValues) -> Vec<Edit> {
        let (on, knobs, more) = self.params_of(block);
        let on_value = if values.on { 1.0 } else { 0.0 };
        std::iter::once(Edit::raw(on, on_value))
            .chain(knobs.into_iter().zip(values.knobs).map(|(knob, value)| Edit::raw(knob, value)))
            .chain(more.into_iter().zip(values.more).map(|(knob, value)| Edit::raw(knob, value)))
            .collect()
    }
}

impl Values for Live<'_> {
    /// What the block holds now. A kind's unused knobs read 0
    fn read(&self, block: Block) -> SlotValues {
        self.params.values_of(block)
    }

    fn write_all(&self, all: &[(Block, SlotValues)]) {
        let edits: Vec<Edit> =
            all.iter().flat_map(|&(block, values)| self.params.edits_of(block, values)).collect();
        set_together(self.setter, &edits);
    }

    fn as_it_comes(&self, kind: EffectKind) -> SlotValues {
        self.params.as_it_comes(kind)
    }
}

impl StoredChain {
    /// Make `chain` the whole chain, as loading a preset does (#271, decision #260). What the
    /// old chain holds of a kind that the new one lacks is kept by kind, as taking its block
    /// out keeps it (the first block of that kind in the line, read before any value is set),
    /// so putting the kind in again brings it back. A kind that stays has its values replaced
    /// by the preset's, which is not taking anything out. Nothing is written to the values
    pub fn replace(&self, values: &impl Values, chain: Chain) {
        let old = self.get();
        for kind in EffectKind::ALL {
            if chain.count_of(kind) > 0 {
                continue;
            }
            if let Some(block) = old.blocks().iter().copied().find(|block| block.kind == kind) {
                self.memory().remember(kind, values.read(block));
            }
        }
        self.put(chain);
    }

    /// Take the block on `slot` out of the chain, keeping its values by kind. A block on its
    /// pedal's own parameters (`Chain::is_home`) is switched off too: the audio reads the twelve
    /// pedals through `Chain::order`, which puts back a pedal the chain lacks, so only its switch
    /// keeps it silent. Putting the kind in again brings the switch back with the rest of the
    /// values. (#268's audio plays the blocks themselves, and then needs no switch)
    pub fn take_out(&self, values: &impl Values, slot: u8) -> Option<Block> {
        let mut chain = self.get();
        let block = chain.remove(slot)?;
        let kept = values.read(block);
        self.memory().remember(block.kind, kept);
        self.put(chain);
        if Chain::is_home(block) && kept.on {
            values.write(block, SlotValues { on: false, ..kept });
        }
        Some(block)
    }

    /// Put a block of `kind` into the chain, with the values the last of its kind had when it
    /// was taken out. With none remembered, what its slot holds otherwise, but with its More
    /// side Off: a More value left on the slot is another block's, and means something else here
    pub fn put_in(
        &self,
        values: &impl Values,
        kind: EffectKind,
        zone: Zone,
        place: usize,
    ) -> Result<Block, AddError> {
        let mut chain = self.get();
        let slot = chain.add(kind, zone, place)?;
        let block = Block { slot, kind };
        if let Some(remembered) = self.memory().recall(kind) {
            values.write(block, remembered);
        } else if !Chain::is_home(block) {
            let held = values.read(block);
            if held.more != [0.0; MORE_KNOBS] {
                values.write(block, SlotValues { more: [0.0; MORE_KNOBS], ..held });
            }
        }
        self.put(chain);
        Ok(block)
    }

    /// Put a block of `kind` into the chain because it was picked from the pedals' drawer: like
    /// `put_in`, but switched on, since it was picked to be heard, and with none remembered as the
    /// pedal comes: what another kind's knobs left on the slot is nothing to begin from
    pub fn pick(
        &self,
        values: &impl Values,
        kind: EffectKind,
        zone: Zone,
        place: usize,
    ) -> Result<Block, AddError> {
        let mut chain = self.get();
        let slot = chain.add(kind, zone, place)?;
        let block = Block { slot, kind };
        values.write(block, self.picked(values, block));
        self.put(chain);
        Ok(block)
    }

    /// Put a block of `kind` where the block on `slot` stands, which is taken out as `take_out`
    /// does, its values kept by kind, and the new one comes in as `pick` has it. The chain changes
    /// once, and the host gets one edit. A kind that is there already, or that the chain has as many of as it may, changes
    /// nothing
    pub fn swap(
        &self,
        values: &impl Values,
        slot: u8,
        kind: EffectKind,
    ) -> Result<Block, AddError> {
        let mut chain = self.get();
        let Some(at) = chain.blocks().iter().position(|block| block.slot == slot) else {
            return Err(AddError::NotThere);
        };
        let (zone, place) = match at.checked_sub(chain.front().len()) {
            None => (Zone::Front, at),
            Some(behind) => (Zone::Back, behind),
        };
        let old = chain.blocks()[at];
        if old.kind == kind {
            return Ok(old);
        }
        chain.remove(slot);
        let block = Block { slot: chain.add(kind, zone, place)?, kind };
        // Read before anything is written: the new one may stand on the slot of the old
        let kept = values.read(old);
        self.memory().remember(old.kind, kept);
        let mut all = vec![(block, self.picked(values, block))];
        if Chain::is_home(old) && kept.on {
            all.push((old, SlotValues { on: false, ..kept }));
        }
        values.write_all(&all);
        self.put(chain);
        Ok(block)
    }

    /// What a block that was picked begins with
    fn picked(&self, values: &impl Values, block: Block) -> SlotValues {
        let begins = self.memory().recall(block.kind).unwrap_or_else(|| {
            if Chain::is_home(block) {
                values.read(block)
            } else {
                values.as_it_comes(block.kind)
            }
        });
        SlotValues { on: true, ..begins }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::{BTreeMap, HashMap};

    fn kinds(blocks: &[Block]) -> Vec<EffectKind> {
        blocks.iter().map(|block| block.kind).collect()
    }

    #[test]
    fn test_the_default_chain_is_the_twelve_pedals_in_the_order_they_always_had() {
        let chain = Chain::default();
        assert_eq!(chain.order(), ChainOrder::default());
        assert_eq!(chain.blocks().len(), Pedal::ALL.len());
        assert_eq!(chain.amps(), MAX_AMPS);
        use EffectKind::*;
        assert_eq!(kinds(chain.front()), [Pitch, Wah, Fuzz, Comp, Drive, Phaser]);
        assert_eq!(kinds(chain.back()), [Chorus, Flanger, Tremolo, Eq, Delay, Reverb]);
        // Each pedal stands on the slot of its own parameters
        assert!(chain.blocks().iter().all(|&block| Chain::is_home(block)));
    }

    #[test]
    fn test_every_order_of_the_pedals_comes_back_from_the_chain_and_from_its_names() {
        let default = ChainOrder::default();
        let mut orders = vec![default];
        for pedal in Pedal::ALL {
            for zone in [Zone::Front, Zone::Back] {
                for place in 0..8 {
                    orders.push(default.moved(pedal, zone, place));
                }
            }
        }
        for order in orders {
            let chain = Chain::from_order(&order);
            assert_eq!(chain.order(), order);
            let ids = chain.ids();
            assert_eq!(Chain::from_ids(ids.iter().map(String::as_str)), chain);
            assert_eq!(Chain::from_words(chain.to_words()), Some(chain));
        }
    }

    #[test]
    fn test_amp_one_cannot_be_removed_and_the_amps_stop_at_their_number() {
        let mut chain = Chain::empty();
        assert_eq!(chain.amps(), 1);
        assert!(!chain.remove_amp(0));
        assert_eq!(chain.add_amp(), Some(1));
        assert_eq!(chain.add_amp(), None);
        assert!(!chain.remove_amp(0));
        assert!(!chain.remove_amp(5));
        assert!(chain.remove_amp(1));
        assert_eq!(chain.amps(), 1);
        assert!(!chain.remove_amp(0));
        assert!(!chain.remove_amp(1));
    }

    #[test]
    fn test_a_block_that_is_moved_keeps_its_slot_and_stays_in_a_zone_it_may_have() {
        let mut chain = Chain::empty();
        let delay = chain.add(EffectKind::Delay, Zone::Back, 0).unwrap();
        let second = chain.add(EffectKind::Delay, Zone::Back, 1).unwrap();
        let comp = chain.add(EffectKind::Comp, Zone::Front, 0).unwrap();
        let gate = chain.add(EffectKind::Gate, Zone::Front, 1).unwrap();
        // A second delay is on a slot of its own; moving it across the amps keeps that slot
        assert!(chain.move_block(second, Zone::Front, 1).is_ok());
        assert_eq!(chain.front().iter().map(|b| b.slot).collect::<Vec<_>>(), [comp, second, gate]);
        assert_eq!(chain.back().iter().map(|b| b.slot).collect::<Vec<_>>(), [delay]);
        assert!(chain.move_block(second, Zone::Back, 9).is_ok());
        assert_eq!(chain.back().iter().map(|b| b.slot).collect::<Vec<_>>(), [delay, second]);
        assert!(!Chain::is_home(chain.block_on(second).unwrap()));
        // The gate stays in front; a block that is not there changes nothing
        let before = chain;
        assert_eq!(chain.move_block(gate, Zone::Back, 0), Err(AddError::WrongZone));
        assert!(chain.move_block(15, Zone::Back, 0).is_ok());
        assert_eq!(chain, before);
    }

    #[test]
    fn test_sixteen_slots_are_the_limit_and_a_kind_stands_only_where_it_can() {
        let mut chain = Chain::empty();
        for number in 0..MAX_SLOTS {
            let zone = if number % 2 == 0 { Zone::Front } else { Zone::Back };
            // Eight kinds, two of each (`MAX_PER_KIND`)
            let kind = EffectKind::ALL[1 + number / 2];
            let slot = chain.add(kind, zone, 99).unwrap();
            assert!(chain.block_on(slot).is_some());
        }
        assert_eq!(chain.blocks().len(), MAX_SLOTS);
        let mut slots: Vec<u8> = chain.blocks().iter().map(|block| block.slot).collect();
        slots.sort();
        assert_eq!(slots, (0..MAX_SLOTS as u8).collect::<Vec<_>>());
        assert_eq!(chain.add(EffectKind::Comp, Zone::Front, 0), Err(AddError::Full));

        // A third of a kind is refused
        let mut chain = Chain::empty();
        assert!(chain.add(EffectKind::Comp, Zone::Front, 0).is_ok());
        assert!(chain.add(EffectKind::Comp, Zone::Front, 0).is_ok());
        assert_eq!(chain.add(EffectKind::Comp, Zone::Back, 0), Err(AddError::TooMany));

        let mut chain = Chain::empty();
        // Every effect stands on either side (#268); the gate only in front
        assert!(chain.add(EffectKind::Drive, Zone::Back, 0).is_ok());
        chain = Chain::empty();
        assert_eq!(chain.add(EffectKind::Gate, Zone::Back, 0), Err(AddError::WrongZone));
        assert!(chain.blocks().is_empty());
    }

    #[test]
    fn test_blocks_go_in_at_their_place_and_take_the_slot_of_their_own_pedal_first() {
        let mut chain = Chain::empty();
        let delay = chain.add(EffectKind::Delay, Zone::Back, 0).unwrap();
        assert_eq!(delay as usize, Pedal::Delay.index());
        // A second one takes the lowest free slot
        let second = chain.add(EffectKind::Delay, Zone::Back, 0).unwrap();
        assert_eq!(second, 0);
        let drive = chain.add(EffectKind::Drive, Zone::Front, 5).unwrap();
        assert_eq!(chain.front(), [Block { slot: drive, kind: EffectKind::Drive }]);
        assert_eq!(chain.back()[0].slot, second);
        assert_eq!(chain.back()[1].slot, delay);
        // Out and in again: the slot is free for the next one
        assert_eq!(chain.remove(second).map(|block| block.kind), Some(EffectKind::Delay));
        assert_eq!(chain.remove(second), None);
        assert_eq!(chain.back().len(), 1);
        assert_eq!(chain.add(EffectKind::Comp, Zone::Front, 0), Ok(Pedal::Comp.index() as u8));
    }

    #[test]
    fn test_a_damaged_chain_still_opens_as_a_legal_one() {
        let chain = Chain::from_ids([
            "amps=9",
            "comp@1",
            "comp@1",
            "delay@2",
            "mystery@3",
            "fuzz@x",
            "fuzz@0",
            "fuzz@17",
            "amp",
            "drive@4",
            "delay@5",
            "eq@6",
        ]);
        assert_eq!(chain.amps(), MAX_AMPS);
        // The delay named in front of the amp stands there (#268)
        assert_eq!(kinds(chain.front()), [EffectKind::Comp, EffectKind::Delay]);
        // The drive named behind the cabinet stands there too (#268)
        assert_eq!(kinds(chain.back()), [EffectKind::Drive, EffectKind::Delay, EffectKind::Eq]);
        // No amp in it: damaged
        assert_eq!(Chain::from_ids(["comp@1"]), Chain::default());
        assert_eq!(Chain::from_ids([]), Chain::default());
        // Words no chain has
        for words in [[u64::MAX; 3], [0, 0, 5], [0x10, 0x10, 0x100]] {
            assert_eq!(Chain::from_words(words), None, "{words:x?}");
        }
        // More than sixteen are cut at the sixteenth
        let many: Vec<String> = (0..40)
            .map(|n| format!("{}@{}", EffectKind::ALL[1 + n % 8].id(), n % 16 + 1))
            .chain(["amp".to_string()])
            .collect();
        assert_eq!(Chain::from_ids(many.iter().map(String::as_str)).blocks().len(), MAX_SLOTS);
    }

    #[test]
    fn test_the_stored_chain_starts_at_the_default_and_survives_saving_with_its_memory() {
        let stored = StoredChain::new();
        assert_eq!(stored.get(), Chain::default());
        assert_eq!(stored.order(), ChainOrder::default());

        let mut chain = Chain::default();
        chain.remove(Pedal::Wah.index() as u8);
        chain.add(EffectKind::Delay, Zone::Back, 0).unwrap();
        assert_eq!(chain.add(EffectKind::Gate, Zone::Back, 2), Err(AddError::WrongZone));
        stored.put(chain);
        let values = SlotValues {
            on: true,
            knobs: [0.1, 0.25, 0.5, 0.75, 1.0 / 3.0],
            ..SlotValues::DEFAULT
        };
        stored.memory().remember(EffectKind::Wah, values);
        let saved = stored.map(|ids| ids.clone());

        let restored = StoredChain::new();
        restored.set(saved.clone());
        assert_eq!(restored.get(), chain);
        assert_eq!(restored.memory().recall(EffectKind::Wah), Some(values));
        assert_eq!(restored.memory().recall(EffectKind::Eq), None);
        assert_eq!(restored.map(|ids| ids.clone()), saved);

        // Words no chain has, from a damaged state, read as the default
        stored.inner.words[2].store(0xffff, Ordering::Relaxed);
        assert_eq!(stored.get(), Chain::default());
    }

    fn list(ids: &[&str]) -> String {
        format!("[{}]", ids.iter().map(|id| format!("\"{id}\"")).collect::<Vec<_>>().join(","))
    }

    #[test]
    fn test_a_project_from_before_opens_with_the_same_twelve_pedals_in_their_saved_order() {
        let params = GuitarAmpParams::default();
        let order = ChainOrder::default().moved(Pedal::Tremolo, Zone::Front, 0).moved(
            Pedal::Reverb,
            Zone::Back,
            0,
        );
        // What a build of before saved: `chain-order` and no `chain`
        let old = BTreeMap::from([("chain-order".to_string(), list(&order.ids()))]);
        params.deserialize_fields(&old);
        assert_eq!(params.chain.order(), order);
        assert_eq!(params.chain.get(), Chain::from_order(&order));

        // A project with neither keeps the default, and one of this build saves and opens the same
        let params = GuitarAmpParams::default();
        params.deserialize_fields(&BTreeMap::new());
        assert_eq!(params.chain.get(), Chain::default());
        let mut chain = Chain::default();
        chain.remove(Pedal::Eq.index() as u8);
        params.chain.put(chain);
        let saved = params.serialize_fields();
        assert!(saved.contains_key("chain") && saved.contains_key("chain-order"));
        let opened = GuitarAmpParams::default();
        opened.deserialize_fields(&saved);
        assert_eq!(opened.chain.get(), chain);
        // The older key of the same state did not put the twelve back, nor does a second load
        opened.deserialize_fields(&saved);
        assert_eq!(opened.chain.get(), chain);
        // And a project of before, after one of now, still opens as it was
        opened.deserialize_fields(&old);
        assert_eq!(opened.chain.get(), Chain::from_order(&order));

        // A state with a `chain` and no `chain-order`, then one of before
        let mut chain_only = saved.clone();
        chain_only.remove("chain-order");
        let params = GuitarAmpParams::default();
        params.deserialize_fields(&chain_only);
        assert_eq!(params.chain.get(), chain);
        params.chain.put(Chain::default());
        params.deserialize_fields(&old);
        assert_eq!(params.chain.get(), Chain::from_order(&order));
    }

    #[test]
    fn test_the_slots_have_generic_names_and_every_pedal_has_its_knobs() {
        let params = GuitarAmpParams::default();
        assert_eq!(params.slot(2).k2.name(), "Slot 3 Knob 2");
        assert_eq!(params.slot(15).on.name(), "Slot 16 On");
        assert_eq!(params.slots().len(), MAX_SLOTS);
        for kind in EffectKind::ALL {
            let (_, knobs) = pedal_params(&params, kind);
            assert_eq!(knobs.len(), kind.knob_count(), "{kind:?}");
        }
        // K is the widest pedal
        assert_eq!(EffectKind::ALL.into_iter().map(EffectKind::knob_count).max(), Some(KNOBS));
    }

    /// Stands in for the parameters: the values of a block that stands on its pedal's slot are
    /// kept apart from those of a block on a slot of its own, as the parameters keep them
    #[derive(Default)]
    struct Store(RefCell<HashMap<(bool, u8), SlotValues>>, std::cell::Cell<usize>);

    impl Values for Store {
        fn read(&self, block: Block) -> SlotValues {
            let key = (Chain::is_home(block), block.slot);
            self.0.borrow().get(&key).copied().unwrap_or(SlotValues {
                on: false,
                knobs: [0.5; KNOBS],
                ..SlotValues::DEFAULT
            })
        }
        fn write_all(&self, all: &[(Block, SlotValues)]) {
            self.1.set(self.1.get() + 1);
            for &(block, values) in all {
                self.0.borrow_mut().insert((Chain::is_home(block), block.slot), values);
            }
        }
        fn as_it_comes(&self, _kind: EffectKind) -> SlotValues {
            SlotValues { on: true, knobs: [0.4; KNOBS], ..SlotValues::DEFAULT }
        }
    }

    fn block(kind: EffectKind, slot: u8) -> Block {
        Block { slot, kind }
    }

    #[test]
    fn test_a_duplicate_effect_keeps_its_own_settings() {
        let (chain, store) = (StoredChain::new(), Store::default());
        // The chorus is in the chain on its own slot, so another one is a duplicate, on the
        // lowest free slot: the thirteenth
        let home = block(EffectKind::Chorus, Pedal::Chorus.index() as u8);
        let second = chain.put_in(&store, EffectKind::Chorus, Zone::Back, 0).unwrap();
        assert_eq!(second.slot as usize, Pedal::ALL.len());
        assert_eq!(chain.get().blocks().len(), Pedal::ALL.len() + 1);
        let (a, b) = (
            SlotValues { on: true, knobs: [0.2, 0.9, 0.0, 0.0, 0.0], ..SlotValues::DEFAULT },
            SlotValues { on: false, knobs: [0.7, 0.1, 0.0, 0.0, 0.0], ..SlotValues::DEFAULT },
        );
        store.write(home, a);
        store.write(second, b);
        assert_eq!(store.read(home), a);
        assert_eq!(store.read(second), b);
        // Taking the duplicate out leaves the first as it is
        assert_eq!(chain.take_out(&store, second.slot), Some(second));
        assert_eq!(store.read(home), a);
        assert_eq!(chain.get().blocks().len(), Pedal::ALL.len());
    }

    #[test]
    fn test_taking_a_block_out_and_putting_it_in_again_brings_its_settings_back() {
        let (chain, store) = (StoredChain::new(), Store::default());
        let delay = block(EffectKind::Delay, Pedal::Delay.index() as u8);
        let values =
            SlotValues { on: true, knobs: [0.3, 0.6, 0.4, 1.0, 0.75], ..SlotValues::DEFAULT };
        store.write(delay, values);
        assert_eq!(chain.take_out(&store, delay.slot), Some(delay));
        assert_eq!(chain.take_out(&store, delay.slot), None);
        assert!(!chain.get().blocks().contains(&delay));
        // The slot is turned while the pedal is out
        store.write(delay, SlotValues { on: false, knobs: [0.0; KNOBS], ..SlotValues::DEFAULT });
        let again = chain.put_in(&store, EffectKind::Delay, Zone::Back, 0).unwrap();
        assert_eq!(again, delay);
        assert_eq!(store.read(again), values);

        // A duplicate on a slot of its own comes back with its values on whichever slot it lands
        let extra = chain.put_in(&store, EffectKind::Delay, Zone::Back, 0).unwrap();
        assert_eq!(extra.slot as usize, Pedal::ALL.len());
        let other =
            SlotValues { on: true, knobs: [0.9, 0.8, 0.7, 0.0, 0.5], ..SlotValues::DEFAULT };
        store.write(extra, other);
        assert_eq!(chain.take_out(&store, extra.slot), Some(extra));
        store.write(extra, SlotValues { on: false, knobs: [0.0; KNOBS], ..SlotValues::DEFAULT });
        let back = chain.put_in(&store, EffectKind::Delay, Zone::Back, 3).unwrap();
        assert_eq!(back, extra);
        assert_eq!(store.read(back), other);
        assert_eq!(chain.get().back()[3], back);
        // What a block of another kind left is not what a block of this one gets
        assert_eq!(chain.memory().recall(EffectKind::Wah), None);
    }

    #[test]
    fn test_replacing_the_chain_keeps_the_kinds_it_takes_out_and_only_those() {
        let (chain, store) = (StoredChain::new(), Store::default());
        let (comp, delay) = (
            block(EffectKind::Comp, Pedal::Comp.index() as u8),
            block(EffectKind::Delay, Pedal::Delay.index() as u8),
        );
        // A chain of the player's: a gate on a slot of its own, the comp, two delays
        let mine = Chain::from_ids(["amps=2", "gate@13", "comp@1", "amp", "delay@7", "delay@14"]);
        chain.put(mine);
        let gate = block(EffectKind::Gate, 12);
        let second = block(EffectKind::Delay, 13);
        let values = |at: f32| SlotValues {
            on: at > 0.5,
            knobs: [at, at / 2.0, 0.1, 0.2, 0.3],
            ..SlotValues::DEFAULT
        };
        for (block, at) in [(gate, 0.9), (comp, 0.3), (delay, 0.6), (second, 0.8)] {
            store.write(block, values(at));
        }
        // A preset that keeps the comp and has neither the gate nor a delay
        let theirs = Chain::from_ids(["amps=1", "comp@1", "amp", "reverb@8"]);
        chain.replace(&store, theirs);
        assert_eq!(chain.get(), theirs);
        let memory = chain.memory();
        assert_eq!(memory.recall(EffectKind::Gate), Some(values(0.9)));
        // Of two delays the first in the line is kept
        assert_eq!(memory.recall(EffectKind::Delay), Some(values(0.6)));
        // A kind that stays is not taken out, and a kind that was not there is not kept
        assert_eq!(memory.recall(EffectKind::Comp), None);
        assert_eq!(memory.recall(EffectKind::Reverb), None);
        // The values themselves are not touched by the replace
        assert_eq!(store.read(comp), values(0.3));
        // Back again: the gate and the delay come with what they had
        let put = chain.put_in(&store, EffectKind::Gate, Zone::Front, 0).unwrap();
        assert_eq!(store.read(put), values(0.9));
        let put = chain.put_in(&store, EffectKind::Delay, Zone::Back, 0).unwrap();
        assert_eq!(store.read(put), values(0.6));
        // Replacing with the chain that is there takes nothing out
        let again = StoredChain::new();
        again.replace(&store, Chain::default());
        assert!(EffectKind::ALL.iter().all(|&kind| again.memory().recall(kind).is_none()));
    }

    /// A slot keeps the More values of the block that left it, for another kind to find (#730:
    /// a Drive's voicing would be a new Comp's Blend). A new block with nothing remembered takes
    /// none of them: its More side starts Off, its switch and knobs are what the slot holds
    #[test]
    fn test_a_new_block_takes_no_more_value_another_kind_left_on_its_slot() {
        let (chain, store) = (StoredChain::new(), Store::default());
        let drive = chain.put_in(&store, EffectKind::Drive, Zone::Front, 0).unwrap();
        let left =
            SlotValues { on: true, knobs: [0.2, 0.9, 0.4, 0.0, 0.0], more: [0.5, 0.3, 1.0, 0.7] };
        store.write(drive, left);
        chain.take_out(&store, drive.slot);
        let comp = chain.put_in(&store, EffectKind::Comp, Zone::Front, 0).unwrap();
        assert_eq!(comp.slot, drive.slot);
        assert_eq!(store.read(comp), SlotValues { more: [0.0; MORE_KNOBS], ..left });
    }

    #[test]
    fn test_a_picked_pedal_comes_in_switched_on_with_its_own_settings() {
        let (chain, store) = (StoredChain::new(), Store::default());
        // A second chorus lands on a slot where another kind left its knobs, and begins as it comes
        let slot = block(EffectKind::Chorus, Pedal::ALL.len() as u8);
        store.write(slot, SlotValues { knobs: [0.9; KNOBS], ..SlotValues::DEFAULT });
        let second = chain.pick(&store, EffectKind::Chorus, Zone::Back, 1).unwrap();
        assert_eq!(second, slot);
        assert_eq!(chain.get().back()[1], second);
        assert_eq!(store.read(second), store.as_it_comes(EffectKind::Chorus));
        // One that was taken out switched off comes in as it was left, switched on
        let left = SlotValues { on: false, knobs: [0.2; KNOBS], ..SlotValues::DEFAULT };
        store.write(second, left);
        chain.take_out(&store, second.slot).unwrap();
        let again = chain.pick(&store, EffectKind::Chorus, Zone::Front, 0).unwrap();
        assert_eq!(store.read(again), SlotValues { on: true, ..left });
        assert_eq!(chain.pick(&store, EffectKind::Chorus, Zone::Front, 0), Err(AddError::TooMany));
    }

    #[test]
    fn test_a_pedal_swapped_for_another_stands_in_its_place_and_keeps_its_settings() {
        let (chain, store) = (StoredChain::new(), Store::default());
        let drive = block(EffectKind::Drive, Pedal::Drive.index() as u8);
        let turned =
            SlotValues { on: true, knobs: [0.3, 0.6, 0.2, 0.0, 0.0], ..SlotValues::DEFAULT };
        store.write(drive, turned);
        let before = chain.get();
        let place = before.front().iter().position(|each| *each == drive).unwrap();

        let edits = store.1.get();
        let fuzz = chain.swap(&store, drive.slot, EffectKind::Fuzz).unwrap();
        assert_eq!(store.1.get(), edits + 1, "the host gets one edit for the two pedals");
        let mut expected = kinds(before.blocks());
        expected[place] = EffectKind::Fuzz;
        assert_eq!(kinds(chain.get().blocks()), expected);
        assert_eq!(chain.get().front()[place], fuzz);
        assert!(store.read(fuzz).on);
        // The drive's own switch is off, since a pedal the chain lacks must be silent
        assert!(!store.read(drive).on);
        assert_eq!(chain.memory().recall(EffectKind::Drive), Some(turned));

        // And back: everything is as it was
        assert_eq!(chain.swap(&store, fuzz.slot, EffectKind::Drive), Ok(drive));
        assert_eq!(chain.get(), before);
        assert_eq!(store.read(drive), turned);
    }

    #[test]
    fn test_a_swap_that_cannot_be_changes_nothing() {
        let (chain, store) = (StoredChain::new(), Store::default());
        chain.pick(&store, EffectKind::Delay, Zone::Back, 0).unwrap();
        let before = chain.get();
        let drive = Pedal::Drive.index() as u8;
        store
            .write(block(EffectKind::Drive, drive), SlotValues { on: true, ..SlotValues::DEFAULT });
        let held = store.read(block(EffectKind::Drive, drive));
        // There are two delays already
        assert_eq!(chain.swap(&store, drive, EffectKind::Delay), Err(AddError::TooMany));
        // Nothing stands there
        assert_eq!(chain.swap(&store, 15, EffectKind::Comp), Err(AddError::NotThere));
        // It is that already
        assert!(chain.swap(&store, drive, EffectKind::Drive).is_ok());
        assert_eq!(chain.get(), before);
        assert_eq!(store.read(block(EffectKind::Drive, drive)), held);
        assert_eq!(chain.memory().recall(EffectKind::Drive), None);
        // A delay may take the other delay's place: there are still two
        let delay = before.back()[0];
        assert_eq!(chain.swap(&store, delay.slot, EffectKind::Delay), Ok(delay));
        // Every slot can be in use: a swap needs no free one
        let full: Vec<Block> = {
            for kind in [EffectKind::Drive, EffectKind::Comp, EffectKind::Eq] {
                chain.pick(&store, kind, Zone::Back, 0).unwrap();
            }
            chain.get().blocks().to_vec()
        };
        assert_eq!(full.len(), MAX_SLOTS);
        assert!(chain.swap(&store, full[0].slot, EffectKind::Tremolo).is_ok());
        assert_eq!(chain.get().blocks().len(), MAX_SLOTS);
    }

    #[test]
    fn test_a_pedal_taken_out_is_switched_off_and_comes_back_switched_on() {
        // The audio plays the twelve pedals by their own switches (`Chain::order` puts a pedal the
        // chain lacks back in its place), so a pedal taken out must be off to be silent
        let (chain, store) = (StoredChain::new(), Store::default());
        let comp = block(EffectKind::Comp, Pedal::Comp.index() as u8);
        let values =
            SlotValues { on: true, knobs: [0.3, 0.6, 0.0, 0.0, 0.0], ..SlotValues::DEFAULT };
        store.write(comp, values);
        chain.take_out(&store, comp.slot).unwrap();
        assert!(!store.read(comp).on);
        assert_eq!(store.read(comp).knobs, values.knobs);
        assert_eq!(chain.memory().recall(EffectKind::Comp), Some(values));
        chain.put_in(&store, EffectKind::Comp, Zone::Front, 2).unwrap();
        assert_eq!(store.read(comp), values);
        // A duplicate on a slot of its own is left as it is: the audio does not play it (yet)
        let extra = chain.put_in(&store, EffectKind::Comp, Zone::Front, 0).unwrap();
        store.write(extra, values);
        chain.take_out(&store, extra.slot).unwrap();
        assert_eq!(store.read(extra), values);
    }

    /// The parameters are set as one edit, a pedal's own for a block on its slot and the
    /// slot's for any other, and the amp's other parameters are left alone
    #[test]
    fn test_the_values_go_to_the_pedals_own_parameters_or_to_the_slots_through_the_host() {
        use crate::user_presets::tests::{as_one_edit, Host};
        let params = GuitarAmpParams::default();
        let host = Host::default();
        let setter = ParamSetter::new(&host);
        let live = Live { params: &params, setter: &setter };
        let ptrs = |block| params.params_of(block);

        let delay = block(EffectKind::Delay, Pedal::Delay.index() as u8);
        let (on, knobs, _) = ptrs(delay);
        assert!(on == params.delay_on.as_ptr() && knobs[0] == params.delay_time.as_ptr());
        assert_eq!(knobs.len(), 5);
        let duplicate = block(EffectKind::Delay, 12);
        let (on, knobs, _) = ptrs(duplicate);
        assert!(on == params.slot13.on.as_ptr() && knobs[4] == params.slot13.k5.as_ptr());
        assert_eq!(ptrs(block(EffectKind::Reverb, 11)).1.len(), 2);

        let chain = StoredChain::new();
        chain.take_out(&live, delay.slot);
        chain.memory().remember(
            EffectKind::Delay,
            SlotValues { on: true, knobs: [0.5; KNOBS], ..SlotValues::DEFAULT },
        );
        host.told.lock().unwrap().clear();
        chain.put_in(&live, EffectKind::Delay, Zone::Back, 0).unwrap();
        let told = host.told.lock().unwrap();
        assert!(as_one_edit(&told));
        // The switch, five knobs and the three More dials of the Delay (#602), each told in three calls
        assert_eq!(told.len(), 3 * (6 + 3));
        assert!(told.iter().any(|&(_, ptr)| ptr == params.delay_sync.as_ptr()));
        assert!(told.iter().all(|&(_, ptr)| ptr != params.reverb_on.as_ptr()));
    }

    /// What a block is told, as the numbers of its knobs in the order of the slot's
    fn numbers(told: BlockSettings) -> Vec<f32> {
        match told {
            BlockSettings::None => vec![],
            BlockSettings::Gate(s) => vec![s.threshold_db, s.release_ms],
            BlockSettings::Drive(s) => vec![s.drive, s.tone, s.level],
            BlockSettings::Comp(s) => vec![s.sustain, s.level],
            BlockSettings::Fuzz(s) => vec![s.fuzz, s.tone],
            BlockSettings::Pitch(s) => vec![s.semitones as f32, s.blend, s.latency_ms],
            BlockSettings::Wah(s) => vec![s.pedal, s.bite, s.mode as usize as f32, s.sens],
            BlockSettings::Eq(s) => vec![s.low, s.mid, s.freq, s.high],
            BlockSettings::Chorus(s) => vec![s.rate_hz, s.depth],
            BlockSettings::Flanger(s) => vec![s.rate_hz, s.depth],
            BlockSettings::Phaser(s) => vec![s.rate_hz, s.depth],
            BlockSettings::Tremolo(s) => vec![s.rate_hz, s.depth],
            BlockSettings::Delay(s) => vec![s.time_ms, s.feedback, s.mix],
            BlockSettings::Reverb(s) => vec![s.decay_s, s.mix],
        }
    }

    /// A slot's knobs mean what the same knobs of the pedal's own parameters do at that
    /// position, in the same order (a value that moves between the two, as `Memory` moves it, is
    /// heard as it was set): every kind, each knob at a position of its own
    #[test]
    fn test_a_slot_knob_means_what_the_pedals_own_knob_does_at_that_position() {
        let params = GuitarAmpParams::default();
        for kind in EffectKind::ALL {
            let (on, own) = pedal_params(&params, kind);
            assert!(on != params.slot(0).on.as_ptr());
            for step in 0..=8usize {
                let mut knobs = [0.0; KNOBS];
                for (index, knob) in knobs.iter_mut().enumerate() {
                    *knob = ((step + 3 * index) % 9) as f32 / 8.0;
                }
                let told = params.block_settings_from(kind, true, knobs, [0.0; MORE_KNOBS], None);
                assert!(told.is_on());
                let heard = numbers(told);
                let mut expected: Vec<f32> = own
                    .iter()
                    .zip(knobs)
                    // SAFETY: the pointers are of parameters of `params`
                    .map(|(ptr, position)| unsafe { ptr.preview_plain(position) })
                    .collect();
                // The delay's Sync and Note are no number of its settings
                expected.truncate(heard.len());
                assert_eq!(heard, expected, "{kind:?} step {step}");
            }
            assert!(!params
                .block_settings_from(kind, false, [0.5; KNOBS], [0.0; MORE_KNOBS], None)
                .is_on());
        }
    }

    /// What a memory line of a project from before holds after the `on` flag: the `KNOBS` knob
    /// values and no More values, however many of either there are now
    fn knobs_only_text() -> String {
        let knobs: Vec<String> = (0..KNOBS).map(|index| format!("0.{index}")).collect();
        knobs.join(",")
    }

    /// A kind without a More list plays the same whatever its More values are, so a duplicate with
    /// More values set plays as the pedal's own, to the bit, and a chain with every More value
    /// at its default is the chain from before. A kind with a list ignores the More values after
    /// it, and a kind without ignores them all; each list's own dials have a test of their own
    #[test]
    fn test_more_values_play_as_the_default_for_every_kind_that_has_no_more_list() {
        let params = GuitarAmpParams::default();
        for kind in EffectKind::ALL {
            assert!(kind.more_count() <= MORE_KNOBS, "{kind:?}");
            for step in 0..=8usize {
                let mut knobs = [0.0; KNOBS];
                for (index, knob) in knobs.iter_mut().enumerate() {
                    *knob = ((step + 3 * index) % 9) as f32 / 8.0;
                }
                for on in [false, true] {
                    let base = params.block_settings_from(kind, on, knobs, [0.0; MORE_KNOBS], None);
                    // What the kind does not use changes nothing: the values after its list
                    for tail in [1.0, 0.25] {
                        let mut more = [0.0; MORE_KNOBS];
                        more[kind.more_count()..].fill(tail);
                        let told = params.block_settings_from(kind, on, knobs, more, None);
                        assert_eq!(told, base, "{kind:?} step {step} more {more:?}");
                    }
                    if kind.more_count() == 0 {
                        for more in
                            [[1.0; MORE_KNOBS], [0.25, 0.5, 0.75, 0.6], [0.0, 1.0, 0.0, 0.0]]
                        {
                            let told = params.block_settings_from(kind, on, knobs, more, None);
                            assert_eq!(told, base, "{kind:?} step {step} more {more:?}");
                        }
                    }
                }
            }
        }
    }

    /// A slot's Drive reads its voicing from More 1: 0.0 is Soft, so a slot from before plays as
    /// it did, and the three positions are the pedal's own parameter's normalized values, so a
    /// voicing that moves between a slot and the pedal (as `Memory` moves it) is heard as it was
    #[test]
    fn test_a_slot_drive_reads_its_voicing_from_more_1_as_the_pedals_own_parameter() {
        use crate::drive::DriveVoicing;
        let params = GuitarAmpParams::default();
        let voicing_of = |position: f32| match params.block_settings_from(
            EffectKind::Drive,
            true,
            [0.5; KNOBS],
            [position, 0.0, 0.0, 0.0],
            None,
        ) {
            BlockSettings::Drive(drive) => drive.voicing,
            other => panic!("{other:?}"),
        };
        assert_eq!(voicing_of(0.0), DriveVoicing::Soft);
        assert_eq!(voicing_of(0.5), DriveVoicing::Hard);
        assert_eq!(voicing_of(1.0), DriveVoicing::Asymmetric);
        for voicing in [DriveVoicing::Soft, DriveVoicing::Hard, DriveVoicing::Asymmetric] {
            let normalized = params.drive_voicing.preview_normalized(voicing);
            assert_eq!(voicing_of(normalized), voicing);
        }
        // Between two positions it falls to the nearer
        assert_eq!(voicing_of(0.2), DriveVoicing::Soft);
        assert_eq!(voicing_of(0.3), DriveVoicing::Hard);
        assert_eq!(voicing_of(0.8), DriveVoicing::Asymmetric);
    }

    /// The More parameters are `slot<n>_m1` to `slot<n>_m4`, every slot, 0.0 to 1.0 and 0.0 by
    /// default; a block that uses none of them reads and writes none
    #[test]
    fn test_every_slot_has_its_more_parameters_at_zero_and_a_block_reads_none_of_them() {
        let params = GuitarAmpParams::default();
        let map = params.param_map();
        for index in 0..MAX_SLOTS {
            for (j, knob) in params.more_knobs_of_slot(index).into_iter().enumerate() {
                assert_eq!(knob.default_plain_value(), 0.0);
                assert_eq!(knob.name(), format!("Slot {} More {}", index + 1, j + 1));
                let id = format!("slot{}_m{}", index + 1, j + 1);
                assert!(
                    map.iter().any(|(each, ptr, _)| *each == id && *ptr == knob.as_ptr()),
                    "{id}"
                );
            }
        }
        for kind in EffectKind::ALL {
            for slot in [SPARE as u8, 15] {
                let (_, _, more) = params.params_of(block(kind, slot));
                assert_eq!(more.len(), kind.more_count());
                assert_eq!(params.values_of(block(kind, slot)).more, [0.0; MORE_KNOBS]);
            }
            let (_, _, own) = params.params_of(block(kind, kind.home().unwrap_or(0) as u8));
            assert!(kind.home().is_none() || own.len() == kind.more_count());
        }
    }

    /// The More values travel with the block as the knobs do: in a preset's line (a line from
    /// before reads them as 0.0 and a line with none is the line of before), in the memory of the
    /// kinds taken out, and in what the project saves (`StoredChain`)
    #[test]
    fn test_the_more_values_survive_a_line_the_memory_and_a_saved_project() {
        let values = SlotValues {
            on: true,
            knobs: [0.2, 0.9, 0.0, 0.5, 0.25],
            more: [0.25, 0.5, 1.0, 0.75],
        };
        assert_eq!(SlotValues::from_text(&values.to_text()), Some(values));
        assert_eq!(values.to_text().split(',').count(), KNOBS + MORE_KNOBS);
        // The line of before: five knobs, and the More values are 0.0
        let before = SlotValues { more: [0.0; MORE_KNOBS], ..values };
        assert_eq!(before.to_text(), "1:0.2,0.9,0,0.5,0.25");
        assert_eq!(SlotValues::from_text("1:0.2,0.9,0,0.5,0.25"), Some(before));
        // A line with three More values (from before the fourth, #731) reads the fourth as 0.0,
        // and a fourth of 0.0 is not written, so that line is as it was too
        let three = SlotValues { more: [0.25, 0.5, 1.0, 0.0], ..values };
        assert_eq!(three.to_text(), "1:0.2,0.9,0,0.5,0.25,0.25,0.5,1");
        assert_eq!(SlotValues::from_text(&three.to_text()), Some(three));
        // The fourth alone writes all four
        let fourth = SlotValues { more: [0.0, 0.0, 0.0, 0.5], ..values };
        assert_eq!(fourth.to_text(), "1:0.2,0.9,0,0.5,0.25,0,0,0,0.5");
        assert_eq!(SlotValues::from_text(&fourth.to_text()), Some(fourth));
        // One or two More values, or five, are no line, nor is a value out of range
        for wrong in ["0.5", "0.5,0.5", "0.5,0.5,0.5,0.5,0.5", "0.5,0.5,1.5", "0,0,0,1.5", ""] {
            assert_eq!(SlotValues::from_text(&format!("{},{wrong}", before.to_text())), None);
        }

        let chain = StoredChain::new();
        chain.memory().remember(EffectKind::Delay, values);
        assert_eq!(chain.memory().recall(EffectKind::Delay), Some(values));
        let saved = PersistentField::map(&chain, |saved: &Vec<String>| saved.clone());
        let opened = StoredChain::new();
        PersistentField::set(&opened, saved);
        assert_eq!(opened.memory().recall(EffectKind::Delay), Some(values));
        // A project from before has no More values in its memory lines: they read 0.0
        let old = StoredChain::new();
        PersistentField::set(&old, vec!["mem:delay:1:0.2,0.9,0,0.5,0.25".to_string()]);
        assert_eq!(old.memory().recall(EffectKind::Delay), Some(before));
        // and one from before the fourth has three
        PersistentField::set(&old, vec![format!("mem:reverb:{}", three.to_text())]);
        assert_eq!(old.memory().recall(EffectKind::Reverb), Some(three));
    }

    /// The Drive's voicing travels with the block (#481): written to a pedal on its own slot it is
    /// the pedal's `drive_voicing`, written to a duplicate it is that slot's More 1, at the same
    /// normalized value, so taking a Drive out of one place and putting it into the other (what
    /// `Memory` and the dial memory do) keeps it. A project from before has none and reads Soft
    #[test]
    fn test_the_drives_voicing_is_written_to_the_pedal_and_to_a_slot_alike() {
        use crate::drive::DriveVoicing;
        let params = GuitarAmpParams::default();
        let host = crate::user_presets::tests::Host::default();
        let setter = nih_plug::prelude::ParamSetter::new(&host);
        let live = Live { params: &params, setter: &setter };
        let home = block(EffectKind::Drive, EffectKind::Drive.home().unwrap() as u8);
        let duplicate = block(EffectKind::Drive, SPARE as u8);
        for (position, voicing) in
            [(0.0, DriveVoicing::Soft), (0.5, DriveVoicing::Hard), (1.0, DriveVoicing::Asymmetric)]
        {
            let values = SlotValues { more: [position, 0.0, 0.0, 0.0], ..SlotValues::DEFAULT };
            for (target, ptr) in [
                (home, params.drive_voicing.as_ptr()),
                (duplicate, params.more_of_slot(SPARE).m1.as_ptr()),
            ] {
                host.set.lock().unwrap().clear();
                live.write(target, values);
                let set = host.set.lock().unwrap().clone();
                assert!(set.contains(&(ptr, position)), "{target:?} {voicing:?}: {set:?}");
            }
            assert_eq!(params.drive_voicing.preview_plain(position), voicing);
        }
        // Both read back what the other holds
        assert_eq!(live.read(home).more, [0.0; MORE_KNOBS]);
        assert_eq!(live.read(duplicate).more, [0.0; MORE_KNOBS]);
        // The memory of a Drive taken out keeps its voicing, and a project from before reads Soft
        let chain = StoredChain::new();
        let held = SlotValues { more: [0.5, 0.0, 0.0, 0.0], ..SlotValues::DEFAULT };
        chain.memory().remember(EffectKind::Drive, held);
        assert_eq!(chain.memory().recall(EffectKind::Drive), Some(held));
        let old = StoredChain::new();
        PersistentField::set(&old, vec![format!("mem:drive:1:{}", knobs_only_text())]);
        assert_eq!(old.memory().recall(EffectKind::Drive).unwrap().more, [0.0; MORE_KNOBS]);
    }

    /// A slot's Fuzz reads its voicing from More 1 (#483): 0.0 is Smooth, so a slot from before
    /// plays as it did, and the three positions are the pedal's own parameter's normalized
    /// values; written to the pedal or to a duplicate it is the same value, and the memory of a
    /// Fuzz taken out keeps it
    #[test]
    fn test_a_slot_fuzz_reads_its_voicing_from_more_1_and_writes_it_like_the_pedal() {
        use crate::fuzz::FuzzVoicing;
        let params = GuitarAmpParams::default();
        let voicing_of = |position: f32| match params.block_settings_from(
            EffectKind::Fuzz,
            true,
            [0.5; KNOBS],
            [position, 0.0, 0.0, 0.0],
            None,
        ) {
            BlockSettings::Fuzz(fuzz) => fuzz.voicing,
            other => panic!("{other:?}"),
        };
        assert_eq!(voicing_of(0.0), FuzzVoicing::Smooth);
        assert_eq!(voicing_of(0.5), FuzzVoicing::Gated);
        assert_eq!(voicing_of(1.0), FuzzVoicing::WideOpen);
        for voicing in [FuzzVoicing::Smooth, FuzzVoicing::Gated, FuzzVoicing::WideOpen] {
            assert_eq!(voicing_of(params.fuzz_voicing.preview_normalized(voicing)), voicing);
        }
        let host = crate::user_presets::tests::Host::default();
        let setter = nih_plug::prelude::ParamSetter::new(&host);
        let live = Live { params: &params, setter: &setter };
        let home = block(EffectKind::Fuzz, EffectKind::Fuzz.home().unwrap() as u8);
        let duplicate = block(EffectKind::Fuzz, SPARE as u8);
        let values = SlotValues { more: [0.5, 0.0, 0.0, 0.0], ..SlotValues::DEFAULT };
        for (target, ptr) in [
            (home, params.fuzz_voicing.as_ptr()),
            (duplicate, params.more_of_slot(SPARE).m1.as_ptr()),
        ] {
            host.set.lock().unwrap().clear();
            live.write(target, values);
            let set = host.set.lock().unwrap().clone();
            assert!(set.contains(&(ptr, 0.5)), "{target:?}: {set:?}");
        }
        let chain = StoredChain::new();
        chain.memory().remember(EffectKind::Fuzz, values);
        assert_eq!(chain.memory().recall(EffectKind::Fuzz), Some(values));
        // A project from before has no More values and reads Smooth
        let old = StoredChain::new();
        PersistentField::set(&old, vec![format!("mem:fuzz:1:{}", knobs_only_text())]);
        assert_eq!(old.memory().recall(EffectKind::Fuzz).unwrap().more, [0.0; MORE_KNOBS]);
    }

    /// A slot's Comp reads its Blend from More 1 (#730): a duplicated Comp plays as the pedal's
    /// own at the same Blend, to the bit, 0.0 (a slot from before) is Off, and written to the
    /// pedal or to a duplicate it is the same dial
    #[test]
    fn test_a_slot_comp_reads_its_blend_from_more_1_and_plays_like_the_pedal() {
        use crate::effect::Effect;
        let params = GuitarAmpParams::default();
        let told = |position: f32| match params.block_settings_from(
            EffectKind::Comp,
            true,
            [0.8, 0.6, 0.0, 0.0, 0.0],
            [position, 0.0, 0.0, 0.0],
            None,
        ) {
            BlockSettings::Comp(comp) => comp,
            other => panic!("{other:?}"),
        };
        assert_eq!(told(0.0).blend, 0.0);
        let input: Vec<f32> = (0..4800).map(|index| 0.3 * (index as f32 * 0.03).sin()).collect();
        let play = |settings: &crate::comp::CompSettings| {
            let mut comp = <crate::comp::Comp as Effect>::new();
            comp.set_sample_rate(48_000.0);
            let mut output = input.clone();
            comp.process_mono(settings, &mut output);
            output
        };
        let own = crate::comp::CompSettings { on: true, sustain: 0.8, level: 0.6, blend: 0.5 };
        assert!(play(&told(0.5)) == play(&own));
        assert!(play(&told(0.0)) != play(&own));

        let host = crate::user_presets::tests::Host::default();
        let setter = nih_plug::prelude::ParamSetter::new(&host);
        let live = Live { params: &params, setter: &setter };
        let home = block(EffectKind::Comp, EffectKind::Comp.home().unwrap() as u8);
        let duplicate = block(EffectKind::Comp, SPARE as u8);
        let values = SlotValues { more: [0.3, 0.0, 0.0, 0.0], ..SlotValues::DEFAULT };
        for (target, ptr) in [
            (home, params.comp_blend.as_ptr()),
            (duplicate, params.more_of_slot(SPARE).m1.as_ptr()),
        ] {
            host.set.lock().unwrap().clear();
            live.write(target, values);
            let set = host.set.lock().unwrap().clone();
            assert!(set.contains(&(ptr, 0.3)), "{target:?}: {set:?}");
        }
        assert_eq!(params.values_of(home).more, [0.0; MORE_KNOBS]);
        // The memory of a Comp taken out keeps it, and a project from before reads Off
        let chain = StoredChain::new();
        chain.memory().remember(EffectKind::Comp, values);
        assert_eq!(chain.memory().recall(EffectKind::Comp), Some(values));
        let old = StoredChain::new();
        PersistentField::set(&old, vec![format!("mem:comp:1:{}", knobs_only_text())]);
        assert_eq!(old.memory().recall(EffectKind::Comp).unwrap().more, [0.0; MORE_KNOBS]);
    }

    /// The EQ's cuts (#482) are More 1 and 2: a slot's EQ plays them as the pedal's own do, both
    /// Off at 0.0 (a slot from before), and written to the pedal or to a slot they are the same
    /// dial
    #[test]
    fn test_a_slot_eq_reads_its_cuts_from_more_1_and_2_and_writes_them_like_the_pedal() {
        let params = GuitarAmpParams::default();
        let told =
            |more| match params.block_settings_from(EffectKind::Eq, true, [0.5; KNOBS], more, None)
            {
                BlockSettings::Eq(eq) => eq,
                other => panic!("{other:?}"),
            };
        let off = told([0.0; MORE_KNOBS]);
        assert_eq!((off.low_cut, off.high_cut), (0.0, 0.0));
        let cut = told([0.25, 0.75, 1.0, 0.0]);
        assert_eq!((cut.low_cut, cut.high_cut), (0.25, 0.75));
        let host = crate::user_presets::tests::Host::default();
        let setter = nih_plug::prelude::ParamSetter::new(&host);
        let live = Live { params: &params, setter: &setter };
        let home = block(EffectKind::Eq, EffectKind::Eq.home().unwrap() as u8);
        let duplicate = block(EffectKind::Eq, SPARE as u8);
        let values = SlotValues { more: [0.3, 0.6, 0.0, 0.0], ..SlotValues::DEFAULT };
        for (target, ptrs) in [
            (home, [params.eq_low_cut.as_ptr(), params.eq_high_cut.as_ptr()]),
            (
                duplicate,
                [params.more_of_slot(SPARE).m1.as_ptr(), params.more_of_slot(SPARE).m2.as_ptr()],
            ),
        ] {
            host.set.lock().unwrap().clear();
            live.write(target, values);
            let set = host.set.lock().unwrap().clone();
            assert!(set.contains(&(ptrs[0], 0.3)), "{target:?}: {set:?}");
            assert!(set.contains(&(ptrs[1], 0.6)), "{target:?}: {set:?}");
        }
        assert_eq!(params.values_of(home).more, [0.0; MORE_KNOBS]);
        // The memory of an EQ taken out keeps its cuts
        let chain = StoredChain::new();
        chain.memory().remember(EffectKind::Eq, values);
        assert_eq!(chain.memory().recall(EffectKind::Eq), Some(values));
    }

    /// The Delay's Low cut, High cut and Ducker (#602) are More 1 to 3: a slot's Delay plays them
    /// as the pedal's own do, all Off at 0.0 (a slot from before), and written to the pedal or to
    /// a slot they are the same dials
    #[test]
    fn test_a_slot_delay_reads_its_three_dials_from_more_1_to_3_and_writes_them_like_the_pedal() {
        let params = GuitarAmpParams::default();
        let told = |more| match params.block_settings_from(
            EffectKind::Delay,
            true,
            [0.5, 0.4, 0.3, 0.0, 0.0],
            more,
            None,
        ) {
            BlockSettings::Delay(delay) => delay,
            other => panic!("{other:?}"),
        };
        let off = told([0.0; MORE_KNOBS]);
        assert_eq!((off.low_cut, off.high_cut, off.duck), (0.0, 0.0, 0.0));
        let set = told([0.25, 0.75, 1.0, 0.0]);
        assert_eq!((set.low_cut, set.high_cut, set.duck), (0.25, 0.75, 1.0));
        let host = crate::user_presets::tests::Host::default();
        let setter = nih_plug::prelude::ParamSetter::new(&host);
        let live = Live { params: &params, setter: &setter };
        let home = block(EffectKind::Delay, EffectKind::Delay.home().unwrap() as u8);
        let duplicate = block(EffectKind::Delay, SPARE as u8);
        let values = SlotValues { more: [0.3, 0.6, 0.9, 0.0], ..SlotValues::DEFAULT };
        let spare = params.more_of_slot(SPARE);
        for (target, ptrs) in [
            (
                home,
                [
                    params.delay_low_cut.as_ptr(),
                    params.delay_high_cut.as_ptr(),
                    params.delay_duck.as_ptr(),
                ],
            ),
            (duplicate, [spare.m1.as_ptr(), spare.m2.as_ptr(), spare.m3.as_ptr()]),
        ] {
            host.set.lock().unwrap().clear();
            live.write(target, values);
            let set = host.set.lock().unwrap().clone();
            for (ptr, value) in ptrs.into_iter().zip([0.3, 0.6, 0.9]) {
                assert!(set.contains(&(ptr, value)), "{target:?}: {set:?}");
            }
        }
        assert_eq!(params.values_of(home).more, [0.0; MORE_KNOBS]);
        // The memory of a Delay taken out keeps its three dials
        let chain = StoredChain::new();
        chain.memory().remember(EffectKind::Delay, values);
        assert_eq!(chain.memory().recall(EffectKind::Delay), Some(values));
    }

    /// The Reverb's Pre-delay, Low cut and High cut (#603) are More 1 to 3: a slot's Reverb plays
    /// them as the pedal's own do, all Off at 0.0 (a slot from before), and written to the pedal
    /// or to a slot they are the same dials
    #[test]
    fn test_a_slot_reverb_reads_its_three_dials_from_more_1_to_3_and_writes_them_like_the_pedal() {
        let params = GuitarAmpParams::default();
        let told = |more| match params.block_settings_from(
            EffectKind::Reverb,
            true,
            [0.5, 0.4, 0.0, 0.0, 0.0],
            more,
            None,
        ) {
            BlockSettings::Reverb(reverb) => reverb,
            other => panic!("{other:?}"),
        };
        let off = told([0.0; MORE_KNOBS]);
        assert_eq!((off.pre_delay, off.tail_low_cut, off.tail_high_cut), (0.0, 0.0, 0.0));
        let set = told([0.25, 0.75, 1.0, 0.0]);
        assert_eq!((set.pre_delay, set.tail_low_cut, set.tail_high_cut), (0.25, 0.75, 1.0));
        let host = crate::user_presets::tests::Host::default();
        let setter = nih_plug::prelude::ParamSetter::new(&host);
        let live = Live { params: &params, setter: &setter };
        let home = block(EffectKind::Reverb, EffectKind::Reverb.home().unwrap() as u8);
        let duplicate = block(EffectKind::Reverb, SPARE as u8);
        let values = SlotValues { more: [0.3, 0.6, 0.9, 0.0], ..SlotValues::DEFAULT };
        let spare = params.more_of_slot(SPARE);
        for (target, ptrs) in [
            (
                home,
                [
                    params.reverb_pre_delay.as_ptr(),
                    params.reverb_low_cut.as_ptr(),
                    params.reverb_high_cut.as_ptr(),
                ],
            ),
            (duplicate, [spare.m1.as_ptr(), spare.m2.as_ptr(), spare.m3.as_ptr()]),
        ] {
            host.set.lock().unwrap().clear();
            live.write(target, values);
            let set = host.set.lock().unwrap().clone();
            for (ptr, value) in ptrs.into_iter().zip([0.3, 0.6, 0.9]) {
                assert!(set.contains(&(ptr, value)), "{target:?}: {set:?}");
            }
        }
        assert_eq!(params.values_of(home).more, [0.0; MORE_KNOBS]);
        // The memory of a Reverb taken out keeps its three dials
        let chain = StoredChain::new();
        chain.memory().remember(EffectKind::Reverb, values);
        assert_eq!(chain.memory().recall(EffectKind::Reverb), Some(values));
    }

    /// A slot's Reverb reads its voicing from More 4 (#731): 0.0 is Room, so a slot from before
    /// plays as it did, and the three positions are the pedal's own parameter's normalized
    /// values; written to the pedal or to a duplicate it is the same value, and the memory of a
    /// Reverb taken out keeps it
    #[test]
    fn test_a_slot_reverb_reads_its_voicing_from_more_4_and_writes_it_like_the_pedal() {
        use crate::reverb::ReverbVoicing;
        let params = GuitarAmpParams::default();
        let voicing_of = |position: f32| match params.block_settings_from(
            EffectKind::Reverb,
            true,
            [0.5; KNOBS],
            [0.0, 0.0, 0.0, position],
            None,
        ) {
            BlockSettings::Reverb(reverb) => reverb.voicing,
            other => panic!("{other:?}"),
        };
        for (position, voicing) in [0.0, 0.5, 1.0].into_iter().zip(ReverbVoicing::ALL) {
            assert_eq!(voicing_of(position), voicing);
            assert_eq!(params.reverb_voicing.preview_normalized(voicing), position);
        }
        let host = crate::user_presets::tests::Host::default();
        let setter = nih_plug::prelude::ParamSetter::new(&host);
        let live = Live { params: &params, setter: &setter };
        let home = block(EffectKind::Reverb, EffectKind::Reverb.home().unwrap() as u8);
        let duplicate = block(EffectKind::Reverb, SPARE as u8);
        let values = SlotValues { more: [0.0, 0.0, 0.0, 0.5], ..SlotValues::DEFAULT };
        for (target, ptr) in [
            (home, params.reverb_voicing.as_ptr()),
            (duplicate, params.more_knobs_of_slot(SPARE)[3].as_ptr()),
        ] {
            host.set.lock().unwrap().clear();
            live.write(target, values);
            let set = host.set.lock().unwrap().clone();
            assert!(set.contains(&(ptr, 0.5)), "{target:?}: {set:?}");
        }
        let chain = StoredChain::new();
        chain.memory().remember(EffectKind::Reverb, values);
        let saved = PersistentField::map(&chain, |saved: &Vec<String>| saved.clone());
        let opened = StoredChain::new();
        PersistentField::set(&opened, saved);
        assert_eq!(opened.memory().recall(EffectKind::Reverb), Some(values));
        // A project from before the More sides, and one from before the fourth value, read Room
        for line in [knobs_only_text(), format!("{},0.3,0.6,0.9", knobs_only_text())] {
            let old = StoredChain::new();
            PersistentField::set(&old, vec![format!("mem:reverb:1:{line}")]);
            assert_eq!(old.memory().recall(EffectKind::Reverb).unwrap().more[3], 0.0);
        }
    }

    /// With Sync on the time is the note's at the song's tempo, as for the pedal
    #[test]
    fn test_a_slot_delay_follows_the_tempo_with_sync_on() {
        let params = GuitarAmpParams::default();
        let knobs = [0.5, 0.4, 0.3, 1.0, 0.0];
        let told = |tempo| match params.block_settings_from(
            EffectKind::Delay,
            true,
            knobs,
            [0.0; MORE_KNOBS],
            tempo,
        ) {
            BlockSettings::Delay(delay) => delay.time_ms,
            other => panic!("{other:?}"),
        };
        assert_eq!(told(None), told(None));
        assert!(told(Some(60.0)) != told(Some(120.0)));
        // Without Sync the tempo does not matter
        let free = |tempo| match params.block_settings_from(
            EffectKind::Delay,
            true,
            [0.5, 0.4, 0.3, 0.0, 0.0],
            [0.0; MORE_KNOBS],
            tempo,
        ) {
            BlockSettings::Delay(delay) => delay.time_ms,
            other => panic!("{other:?}"),
        };
        assert_eq!(free(Some(60.0)), free(Some(120.0)));
    }

    /// With Sync on the rate is the note's at the song's tempo, as for the pedal, for each of
    /// the five notes; a slot never set (Sync at the middle) plays as the pedal did before
    #[test]
    fn test_a_slot_tremolo_follows_the_tempo_with_sync_on_as_the_pedal_does() {
        use nih_plug::prelude::BoolParam;
        let rate = |params: &GuitarAmpParams, knobs: [f32; KNOBS], tempo| match params
            .block_settings_from(EffectKind::Tremolo, true, knobs, [0.0; MORE_KNOBS], tempo)
        {
            BlockSettings::Tremolo(tremolo) => tremolo.rate_hz,
            other => panic!("{other:?}"),
        };
        let params = GuitarAmpParams::default();
        // The slot's Rate knob where the pedal's is
        let at_rate = params.trem_rate.unmodulated_normalized_value();
        for (index, position) in [0.0, 0.25, 0.5, 0.75, 1.0].into_iter().enumerate() {
            let note = params.trem_note.preview_plain(position);
            assert_eq!(note.to_index(), index);
            for tempo in [Some(60.0), Some(120.0), Some(97.5), Some(300.0), None] {
                let pedal = GuitarAmpParams {
                    trem_sync: BoolParam::new("", true),
                    trem_note: nih_plug::prelude::EnumParam::new("", note),
                    ..GuitarAmpParams::default()
                };
                let told = rate(&params, [at_rate, 0.5, 1.0, position, 0.5], tempo);
                assert_eq!(told, pedal.settings(tempo).tremolo.rate_hz, "{note:?} at {tempo:?}");
                // The pedal's rate is its knob's where there is no tempo, and the slot's too
                if tempo.is_none() {
                    assert_eq!(told, params.trem_rate.value());
                }
            }
        }
        // A slot's Sync at the middle (where every slot starts) is Off, whatever the tempo
        let free = params.trem_rate.preview_plain(0.4);
        for tempo in [None, Some(60.0), Some(200.0)] {
            assert_eq!(rate(&params, [0.4, 0.5, 0.5, 0.5, 0.5], tempo), free);
        }
    }

    const SPARE: usize = 12;

    /// A slot's values are read for the blocks that stand on them, and for no others
    #[test]
    fn test_only_the_slots_of_blocks_off_their_pedal_are_read() {
        let params = GuitarAmpParams::default();
        let mut chain = Chain::default();
        let layout = Layout::of(&chain);
        assert!(params.slot_settings(&layout, None).iter().all(|s| *s == BlockSettings::None));
        let slot = chain.add(EffectKind::Reverb, Zone::Back, 0).unwrap();
        assert_eq!(slot as usize, SPARE, "the first slot that is no pedal's own");
        let layout = Layout::of(&chain);
        let told = params.slot_settings(&layout, None);
        assert!(matches!(told[slot as usize], BlockSettings::Reverb(_)));
        assert_eq!(told.iter().filter(|s| **s != BlockSettings::None).count(), 1);
    }
}
