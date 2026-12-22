//! The kept copy of a looper track (#611): the loop as it was before its last overdub, or, after an
//! Undo, the overdub itself, so Undo and Redo are a swap of two buffers and never a copy of a loop.
//!
//! Nothing copies the loop in one block. While an overdub runs, each sample is copied to the kept
//! buffer just before it is first written, and after the overdub ends the head goes on copying the
//! samples it did not touch until a whole loop has passed. The samples the head has not yet reached
//! hold the same value in both versions, in whichever buffer was live when the copying began
//! (`Segment::good_is_live`); a swap flips that, and the head makes both buffers right as it comes
//! to each sample, before the sample is read. A new overdub straight after an Undo adds a segment
//! for the samples the head has already passed, so what is still to be copied is always the next
//! `pending` samples from the head, in at most `SEGMENTS` runs. Nothing here allocates after
//! `allocate`.

/// What the Undo/Redo button of a track would do now (#611)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Take {
    /// Nothing overdubbed: Undo has nothing to take back
    None,
    /// The last overdub is in the loop; Undo takes it back
    Undo,
    /// The last overdub was taken back; Redo puts it back
    Redo,
}

impl Take {
    pub(super) fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Undo,
            2 => Self::Redo,
            _ => Self::None,
        }
    }
}

/// The most runs of samples waiting to be copied at once; a new overdub that would need one more
/// is not started, and the head does not turn round (Reverse) while more wait
const SEGMENTS: usize = 16;

/// What the list can hold: turning the head round (`turn`) maps each of at most `SEGMENTS` runs to
/// at most two (one that wraps round the loop's end) and puts a skip before and between them
const RUNS: usize = 3 * SEGMENTS + 1;

/// A run of samples, counted from the head, that are still to be made right in both buffers
#[derive(Clone, Copy, Default)]
struct Segment {
    count: usize,
    /// The sample is right in the buffer that is live now (else in the kept one)
    good_is_live: bool,
    /// Nothing to copy: the head has been over these samples already, and the two versions of them
    /// differ on purpose. Only `turn` makes such a run, to keep the count of samples in step
    skip: bool,
}

pub(super) struct Kept {
    pub(super) kept_left: Vec<f32>,
    pub(super) kept_right: Vec<f32>,
    take: Take,
    segments: [Segment; RUNS],
    used: usize,
    /// How many samples ahead of the head are still to be copied
    pending: usize,
    /// How far the 5 ms crossfade from the other version to the live one has come; 1.0 is done
    fade: f32,
}

impl Kept {
    pub(super) fn new() -> Self {
        Self {
            kept_left: Vec::new(),
            kept_right: Vec::new(),
            take: Take::None,
            segments: [Segment::default(); RUNS],
            used: 0,
            pending: 0,
            fade: 1.0,
        }
    }

    /// The buffers, for `capacity` samples: called from `set_sample_rate` and nowhere else
    pub(super) fn allocate(&mut self, capacity: usize) {
        if self.kept_left.len() != capacity {
            self.kept_left = vec![0.0; capacity];
            self.kept_right = vec![0.0; capacity];
        }
    }

    pub(super) fn take(&self) -> Take {
        self.take
    }

    /// Nothing to take back: the loop is empty or its track was cleared
    pub(super) fn reset(&mut self) {
        self.take = Take::None;
        self.used = 0;
        self.pending = 0;
        self.fade = 1.0;
    }

    /// The undo is gone (Clear), but the copying that keeps the playing loop right goes on
    pub(super) fn drop_undo(&mut self) {
        self.take = Take::None;
    }

    /// An overdub begins on a loop of `len` samples: from here the head copies every sample before
    /// the overdub first writes it. False when too many runs wait already (the overdub is not
    /// started)
    pub(super) fn begin(&mut self, len: usize) -> bool {
        // The samples a turn left alone are ones the head has been over: from here the live
        // version of them is what this overdub is to keep
        for segment in &mut self.segments[..self.used] {
            if segment.skip {
                *segment = Segment { count: segment.count, good_is_live: true, skip: false };
            }
        }
        let rest = len.saturating_sub(self.pending);
        if rest > 0 {
            if self.used > 0 && self.segments[self.used - 1].good_is_live {
                self.segments[self.used - 1].count += rest;
            } else if self.used < SEGMENTS {
                self.segments[self.used] = Segment { count: rest, good_is_live: true, skip: false };
                self.used += 1;
            } else {
                return false;
            }
            self.pending += rest;
        }
        self.take = Take::Undo;
        true
    }

    /// The head is at `pos`, before the sample is read or written: makes both buffers right there
    pub(super) fn tick(&mut self, live_l: &mut [f32], live_r: &mut [f32], pos: usize) {
        if self.used == 0 {
            return;
        }
        let first = self.segments[0];
        if !first.skip {
            if first.good_is_live {
                self.kept_left[pos] = live_l[pos];
                self.kept_right[pos] = live_r[pos];
            } else {
                live_l[pos] = self.kept_left[pos];
                live_r[pos] = self.kept_right[pos];
            }
        }
        self.pending -= 1;
        self.segments[0].count -= 1;
        if self.segments[0].count == 0 {
            self.segments.copy_within(1..self.used, 0);
            self.used -= 1;
        }
    }

    /// Undo or Redo, whichever is due: the two versions change places and a 5 ms crossfade starts
    pub(super) fn swap(&mut self, live_l: &mut Vec<f32>, live_r: &mut Vec<f32>) {
        if self.take == Take::None {
            return;
        }
        std::mem::swap(live_l, &mut self.kept_left);
        std::mem::swap(live_r, &mut self.kept_right);
        for segment in &mut self.segments[..self.used] {
            if !segment.skip {
                segment.good_is_live = !segment.good_is_live;
            }
        }
        self.take = if self.take == Take::Undo { Take::Redo } else { Take::Undo };
        self.fade = 0.0;
    }

    /// What the track plays at `pos`: the live version, crossfaded in from the other one after a
    /// swap. `step` is one step of the 5 ms ramp
    pub(super) fn mix(&mut self, live_l: f32, live_r: f32, pos: usize, step: f32) -> (f32, f32) {
        if self.fade < 1.0 {
            self.fade = (self.fade + step).min(1.0);
        }
        self.blend(live_l, live_r, pos)
    }

    /// `mix` without moving the ramp: what a second read of the same sample, at `pos`, plays now
    pub(super) fn blend(&self, live_l: f32, live_r: f32, pos: usize) -> (f32, f32) {
        if self.fade >= 1.0 {
            return (live_l, live_r);
        }
        let gain = self.fade;
        (
            live_l * gain + self.kept_left[pos] * (1.0 - gain),
            live_r * gain + self.kept_right[pos] * (1.0 - gain),
        )
    }
}

impl Kept {
    /// Whether the head may turn round now (`turn`): not while more than `SEGMENTS` runs wait
    pub(super) fn can_turn(&self) -> bool {
        self.used <= SEGMENTS
    }

    /// The head turns round, as Reverse reads the loop the other way (#611): the samples still to
    /// be copied are the same ones, but the head meets them in another order. `shift` is where the
    /// first of them falls in the new order: a run that began `a` samples from the head and holds
    /// `c` begins at `shift - a - c + 1` (round the loop of `len`) from it, running the other way.
    /// What the head will meet first or between them has been over already and is skipped
    pub(super) fn turn(&mut self, len: usize, shift: usize) {
        if self.used == 0 {
            return;
        }
        let mut arcs = [(0usize, 0usize, false); 2 * SEGMENTS];
        let mut count = 0;
        let mut from = 0;
        for segment in &self.segments[..self.used] {
            let at = (shift + len - (from + segment.count - 1) % len) % len;
            from += segment.count;
            let mut put = |start: usize, run: usize| {
                let mut slot = count;
                while slot > 0 && arcs[slot - 1].0 > start {
                    arcs[slot] = arcs[slot - 1];
                    slot -= 1;
                }
                arcs[slot] = (start, run, segment.good_is_live);
                count += 1;
            };
            if at + segment.count > len {
                put(at, len - at);
                put(0, at + segment.count - len);
            } else {
                put(at, segment.count);
            }
        }
        let mut turned = [Segment::default(); RUNS];
        let mut used = 0;
        let mut cursor = 0;
        let mut push = |segment: Segment, turned: &mut [Segment; RUNS]| {
            if used > 0
                && turned[used - 1].skip == segment.skip
                && turned[used - 1].good_is_live == segment.good_is_live
            {
                turned[used - 1].count += segment.count;
            } else {
                turned[used] = segment;
                used += 1;
            }
        };
        for &(start, run, good_is_live) in &arcs[..count] {
            if start > cursor {
                push(
                    Segment { count: start - cursor, good_is_live: false, skip: true },
                    &mut turned,
                );
            }
            push(Segment { count: run, good_is_live, skip: false }, &mut turned);
            cursor = start + run;
        }
        self.segments = turned;
        self.used = used;
        self.pending = cursor;
    }

    /// How many samples ahead of the head are still to be copied
    pub(super) fn pending(&self) -> usize {
        self.pending
    }
}
