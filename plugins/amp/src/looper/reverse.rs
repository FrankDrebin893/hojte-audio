//! Reverse (#611): a track that reads its loop backwards, in time with the others.
//!
//! The loop keeps its length and its place in time: the head counts on as before and only the
//! sample read is mirrored (`len - 1 - pos` where it read `pos`), so tracks 2 and 3, which count on
//! track 1's head, stay in time with it. An overdub writes where it reads. Switching either way
//! is a 5 ms crossfade between the two read positions. Recording is always forward: Reverse asked
//! for on a track that holds no loop is held (`wanted`) and takes effect once it plays.

use super::kept::Kept;

/// Which way a track reads its loop, and the crossfade between the two ways
pub(super) struct Direction {
    /// What the player asked for: a toggle, kept while the track holds no loop
    pub(super) wanted: bool,
    /// The way the loop is read now
    reading: bool,
    /// How far the 5 ms crossfade from the other way to `reading` has come; 1.0 is done
    mix: f32,
}

impl Direction {
    pub(super) const fn new() -> Self {
        Self { wanted: false, reading: false, mix: 1.0 }
    }

    /// Forward again, as a track is after Clear
    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }

    pub(super) fn toggle(&mut self) {
        self.wanted = !self.wanted;
    }

    /// The loop is read the other way than the one asked for
    pub(super) fn must_turn(&self) -> bool {
        self.wanted != self.reading
    }

    fn at(reading: bool, pos: usize, len: usize) -> usize {
        if reading {
            len - 1 - pos
        } else {
            pos
        }
    }

    /// The sample of the loop the head at `pos` reads (and writes) now
    pub(super) fn index(&self, pos: usize, len: usize) -> usize {
        Self::at(self.reading, pos, len)
    }

    /// While the crossfade runs: the sample the other way reads, and the weight of this one
    pub(super) fn crossfade(&mut self, pos: usize, len: usize, step: f32) -> Option<(usize, f32)> {
        if self.mix >= 1.0 {
            return None;
        }
        self.mix = (self.mix + step).min(1.0);
        Some((Self::at(!self.reading, pos, len), self.mix))
    }

    /// Whether the head can turn round now: the kept copy's list is short enough to be mapped
    pub(super) fn can_turn(&self, kept: &Kept) -> bool {
        kept.can_turn()
    }

    /// Turns the head round at `pos` in a loop of `len`, with a crossfade of `fade` samples. The
    /// `fade` samples the other way reads while it fades out are made right first, as the head
    /// would have made them, and the samples still to be copied are kept in step (`Kept::turn`)
    pub(super) fn turn(
        &mut self,
        kept: &mut Kept,
        left: &mut [f32],
        right: &mut [f32],
        pos: usize,
        len: usize,
        fade: usize,
    ) {
        let was = self.reading;
        let ahead = fade.min(len);
        if kept.pending() > 0 {
            for step in 0..ahead {
                kept.tick(left, right, Self::at(was, (pos + step) % len, len));
            }
            let shift = (len as isize - 1 - 2 * pos as isize - ahead as isize)
                .rem_euclid(len as isize) as usize;
            kept.turn(len, shift);
        }
        self.reading = !was;
        // A turn within the crossfade of the last one starts from where that had come
        self.mix = if self.mix < 1.0 { 1.0 - self.mix } else { 0.0 };
    }
}
