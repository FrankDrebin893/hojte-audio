//! Where the song is: its tempo and, where something keeps it, the place in the bar. The plugin
//! works it out once per block (`Song::followed`), from the host while its song plays and from
//! the click otherwise, and the chain moves it along and passes it on with every piece, so a
//! pedal that keeps time with the bar (the Slicer) is on it to the sample.

use nih_plug::prelude::Transport;

/// The tempos a pedal is asked to follow. A host gives others for an empty or a broken project
pub const BPM: [f64; 2] = [20.0, 999.0];

/// A bar where the host says where the song is, but not in which time: 4/4
const BAR_QUARTERS: f64 = 4.0;

/// The tempo, and where the song is at one sample
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Song {
    /// Quarter notes a minute
    pub bpm: f64,
    /// `None` while nothing keeps the place: the host's song is stopped and the click is off
    pub place: Option<Place>,
}

/// A place in a song
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Quarter notes since the bar began, 0.0 up to `bar`
    pub into_bar: f64,
    /// How long the bar is, in quarter notes: 4.0 in 4/4, 3.0 in 6/8
    pub bar: f64,
    /// Which bar it is, counted from 0. Under 0 in a count-in
    pub number: i64,
}

impl Place {
    /// The place `into` quarter notes after the start of bar `number`, whichever bar that is in
    pub fn new(into: f64, bar: f64, number: i64) -> Self {
        let whole = (into / bar).floor();
        // What is a rounding error short of a bar line is on it
        let into_bar = into - whole * bar;
        if bar - into_bar < 1e-9 * bar {
            return Self { into_bar: 0.0, bar, number: number + whole as i64 + 1 };
        }
        Self { into_bar: into_bar.max(0.0), bar, number: number + whole as i64 }
    }

    /// The place at `position`, in quarter notes since the song began, in a bar that starts at
    /// `bar_start` (on a multiple of the bar where nothing says so), in `time` (4/4 likewise).
    /// The bars are counted from where the bar starts, so it has one number all the way through,
    /// whatever time the song was in before it
    pub fn in_song(position: f64, bar_start: Option<f64>, time: Option<(i32, i32)>) -> Self {
        let bar = match time {
            Some((beats, unit)) if beats > 0 && unit > 0 => {
                f64::from(beats) / f64::from(unit) * 4.0
            }
            _ => BAR_QUARTERS,
        };
        let start = bar_start
            .filter(|start| start.is_finite())
            .unwrap_or_else(|| (position / bar).floor() * bar);
        Self::new(position - start, bar, (start / bar).round() as i64)
    }

    /// Where a host's song is, if it plays and says so
    pub fn of_host(transport: &Transport) -> Option<Self> {
        Self::while_playing(
            transport.playing,
            transport.pos_beats(),
            transport.bar_start_pos_beats(),
            transport.time_sig_numerator.zip(transport.time_sig_denominator),
        )
    }

    /// The same from what the host says, which a test cannot put in a `Transport`: a song that is
    /// stopped has no place, though most hosts go on saying where the cursor is
    fn while_playing(
        playing: bool,
        position: Option<f64>,
        bar_start: Option<f64>,
        time: Option<(i32, i32)>,
    ) -> Option<Self> {
        let position = position.filter(|position| playing && position.is_finite())?;
        Some(Self::in_song(position, bar_start, time))
    }
}

impl Default for Song {
    fn default() -> Self {
        Self { bpm: f64::from(crate::metronome::BPM_DEFAULT), place: None }
    }
}

impl Song {
    /// The tempo of a host that gives one
    pub fn host_bpm(transport: &Transport) -> Option<f64> {
        transport
            .tempo
            .filter(|bpm| bpm.is_finite() && *bpm > 0.0)
            .map(|bpm| bpm.clamp(BPM[0], BPM[1]))
    }

    /// What a pedal that keeps time with the bar follows: the host's song while it plays; the
    /// click while that is on; and otherwise a tempo with no place, the host's or, where there is
    /// none, the one on the metronome's own knob
    pub fn followed(
        host_bpm: Option<f64>,
        host_place: Option<Place>,
        click: Option<Song>,
        knob_bpm: f32,
    ) -> Self {
        match (host_bpm, host_place) {
            (Some(bpm), Some(_)) => Self { bpm, place: host_place },
            _ => {
                click.unwrap_or(Self { bpm: host_bpm.unwrap_or(f64::from(knob_bpm)), place: None })
            }
        }
    }

    /// Quarter notes a sample
    pub fn quarters_per_sample(&self, sample_rate: f32) -> f64 {
        self.bpm.clamp(BPM[0], BPM[1]) / (60.0 * f64::from(sample_rate))
    }

    /// The song `samples` later
    pub fn after(&self, samples: usize, sample_rate: f32) -> Self {
        let moved = samples as f64 * self.quarters_per_sample(sample_rate);
        let place =
            self.place.map(|place| Place::new(place.into_bar + moved, place.bar, place.number));
        Self { place, ..*self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(tempo: f64) -> Transport {
        let mut transport = Transport::new(48_000.0);
        transport.playing = true;
        transport.tempo = Some(tempo);
        transport
    }

    #[test]
    fn test_a_song_is_moved_along_over_the_bar_lines() {
        let song = Song { bpm: 120.0, place: Some(Place::new(3.5, 4.0, 6)) };
        // Half a quarter note at 120 is 12000 samples: the next bar line, to the sample
        let on_the_line = song.after(12_000, 48_000.0).place.unwrap();
        assert_eq!((on_the_line.number, on_the_line.into_bar), (7, 0.0));
        let before = song.after(11_999, 48_000.0).place.unwrap();
        assert_eq!(before.number, 6);
        assert!(before.into_bar > 3.9999 && before.into_bar < 4.0);
        // Several bars on, and from before the start of the song
        let later = song.after(480_000, 48_000.0).place.unwrap();
        assert_eq!((later.number, later.into_bar), (11, 3.5));
        let count_in = Song { bpm: 120.0, place: Some(Place::new(-1.0, 4.0, 0)) };
        assert_eq!(count_in.place, Some(Place { into_bar: 3.0, bar: 4.0, number: -1 }));
        // With no place there is only the tempo
        assert_eq!(Song::default().after(500, 48_000.0), Song::default());
    }

    #[test]
    fn test_a_tempo_no_song_has_is_kept_in_range() {
        for (bpm, heard) in [(Some(0.0), None), (Some(f64::NAN), None), (None, None)] {
            let mut transport = playing(120.0);
            transport.tempo = bpm;
            assert_eq!(Song::host_bpm(&transport), heard);
        }
        let mut transport = playing(5000.0);
        assert_eq!(Song::host_bpm(&transport), Some(BPM[1]));
        transport.tempo = Some(87.5);
        assert_eq!(Song::host_bpm(&transport), Some(87.5));
    }

    #[test]
    fn test_a_song_that_plays_goes_before_the_click_and_the_click_before_the_knob() {
        let here = Place { into_bar: 1.0, bar: 4.0, number: 3 };
        let click = Song { bpm: 90.0, place: Some(Place { into_bar: 2.0, bar: 3.0, number: 0 }) };
        let followed = Song::followed;
        assert_eq!(
            followed(Some(140.0), Some(here), Some(click), 100.0),
            Song { bpm: 140.0, place: Some(here) }
        );
        // The song is stopped, or there is no host at all
        assert_eq!(followed(Some(140.0), None, Some(click), 100.0), click);
        assert_eq!(followed(None, None, Some(click), 100.0), click);
        assert_eq!(followed(Some(140.0), None, None, 100.0), Song { bpm: 140.0, place: None });
        assert_eq!(followed(None, None, None, 100.0), Song { bpm: 100.0, place: None });
        // A place without a tempo is none to follow
        assert_eq!(followed(None, Some(here), None, 100.0), Song { bpm: 100.0, place: None });
    }

    #[test]
    fn test_the_place_is_counted_from_where_the_bar_starts() {
        let place = |into_bar, bar, number| Place { into_bar, bar, number };
        // 4/4, 3/4 and 6/8, with and without what the host says of the bar
        assert_eq!(Place::in_song(9.5, Some(8.0), Some((4, 4))), place(1.5, 4.0, 2));
        assert_eq!(Place::in_song(9.5, None, Some((4, 4))), place(1.5, 4.0, 2));
        assert_eq!(Place::in_song(7.0, Some(6.0), Some((3, 4))), place(1.0, 3.0, 2));
        assert_eq!(Place::in_song(7.0, Some(6.0), Some((6, 8))), place(1.0, 3.0, 2));
        assert_eq!(Place::in_song(7.0, None, None), place(3.0, 4.0, 1));
        assert_eq!(Place::in_song(7.0, Some(f64::NAN), Some((0, 4))), place(3.0, 4.0, 1));
        // In 4/4 after one bar of 3/4 the bars start on 3, 7, 11: each has one number throughout
        for (start, number) in [(3.0, 1), (7.0, 2), (11.0, 3)] {
            for into in [0.0, 0.5, 1.0, 2.0, 3.5] {
                let heard = Place::in_song(start + into, Some(start), Some((4, 4)));
                assert_eq!(heard, place(into, 4.0, number));
            }
        }
    }

    #[test]
    fn test_a_host_that_is_stopped_or_says_no_place_has_none() {
        let said =
            |playing, position| Place::while_playing(playing, position, Some(8.0), Some((4, 4)));
        let here = Place { into_bar: 1.5, bar: 4.0, number: 2 };
        assert_eq!(said(true, Some(9.5)), Some(here));
        // The cursor of a stopped song is somewhere too, and nothing moves there
        assert_eq!(said(false, Some(9.5)), None);
        assert_eq!(said(true, None), None);
        assert_eq!(said(true, Some(f64::NAN)), None);
        // A `Transport` made here has no position: only a host's wrapper can give it one
        assert_eq!(Place::of_host(&playing(120.0)), None);
    }
}
