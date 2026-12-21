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
/// is not started
const SEGMENTS: usize = 16;

/// A run of samples, counted from the head, that are still to be made right in both buffers
#[derive(Clone, Copy, Default)]
struct Segment {
    count: usize,
    /// The sample is right in the buffer that is live now (else in the kept one)
    good_is_live: bool,
}

pub(super) struct Kept {
    pub(super) kept_left: Vec<f32>,
    pub(super) kept_right: Vec<f32>,
    take: Take,
    segments: [Segment; SEGMENTS],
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
            segments: [Segment::default(); SEGMENTS],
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
        let rest = len.saturating_sub(self.pending);
        if rest > 0 {
            if self.used > 0 && self.segments[self.used - 1].good_is_live {
                self.segments[self.used - 1].count += rest;
            } else if self.used < SEGMENTS {
                self.segments[self.used] = Segment { count: rest, good_is_live: true };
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
        if self.segments[0].good_is_live {
            self.kept_left[pos] = live_l[pos];
            self.kept_right[pos] = live_r[pos];
        } else {
            live_l[pos] = self.kept_left[pos];
            live_r[pos] = self.kept_right[pos];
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
            segment.good_is_live = !segment.good_is_live;
        }
        self.take = if self.take == Take::Undo { Take::Redo } else { Take::Undo };
        self.fade = 0.0;
    }

    /// What the track plays at `pos`: the live version, crossfaded in from the other one after a
    /// swap. `step` is one step of the 5 ms ramp
    pub(super) fn mix(&mut self, live_l: f32, live_r: f32, pos: usize, step: f32) -> (f32, f32) {
        if self.fade >= 1.0 {
            return (live_l, live_r);
        }
        self.fade = (self.fade + step).min(1.0);
        let gain = self.fade;
        (
            live_l * gain + self.kept_left[pos] * (1.0 - gain),
            live_r * gain + self.kept_right[pos] * (1.0 - gain),
        )
    }
}
