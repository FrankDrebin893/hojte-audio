//! The gate and the pitch pedal: the pedal plays later than the gate, and what the strings and the
//! pickup make after a stop is not to be heard for longer because of it

use super::*;

/// Muted chugs on the low E, one every 0.4 s and stopped after 0.15 s, over the hum of a pickup:
/// what a high-gain amp makes a drone of between them. Where each stop is, in samples
fn chugs(sample_rate: f32) -> (Vec<f32>, Vec<usize>) {
    let at = |seconds: f32| (seconds * sample_rate) as usize;
    let mut input = hiss(-88.0, at(2.4));
    for (harmonic, level_db) in [(1, -74.0), (3, -78.0), (5, -82.0), (9, -86.0)] {
        let hum = sine(50.0 * harmonic as f32, db_to_gain(level_db), sample_rate, input.len());
        input.iter_mut().zip(hum).for_each(|(sum, sample)| *sum += sample);
    }
    let mut stops = Vec::new();
    for chug in 1..6 {
        let from = at(0.4 * chug as f32);
        let stop = from + at(0.15);
        let mut note = pluck(82.41, Pluck::OPEN, 5, sample_rate, at(0.25));
        let top = peak(&note);
        for (index, sample) in note.iter_mut().enumerate() {
            // The hand takes it down by 600 dB a second
            let past = index.saturating_sub(at(0.15)) as f32 / sample_rate;
            *sample *= 0.1 / top * db_to_gain(-600.0 * past);
        }
        input[from..].iter_mut().zip(&note).for_each(|(sum, sample)| *sum += sample);
        stops.push(stop);
    }
    (input, stops)
}

fn shifted(semitones: i32, latency_ms: f32) -> AmpSettings {
    AmpSettings {
        gate_thresh_db: -63.0,
        gate_release_ms: 90.0,
        pitch: PitchSettings { on: semitones != 0, semitones, blend: 1.0, latency_ms },
        comp: CompSettings { on: true, sustain: 0.42, level: 0.39, blend: 0.0 },
        ..with_amp(Amp::Thunder, 0.5)
    }
}

/// How long after each stop the output is over 40 dB under the playing, the mean in ms
fn heard_ms(output: &[f32], stops: &[usize], sample_rate: f32) -> f32 {
    let block = (0.002 * sample_rate) as usize;
    let playing = rms(&output[stops[0] - (0.1 * sample_rate) as usize..stops[0]]);
    let total: usize = stops
        .iter()
        .map(|&stop| {
            let last = output[stop..stop + (0.24 * sample_rate) as usize]
                .chunks(block)
                .rposition(|chunk| rms(chunk) > 0.01 * playing);
            last.map_or(0, |last| (last + 1) * block)
        })
        .sum();
    total as f32 / stops.len() as f32 / sample_rate * 1000.0
}

#[test]
fn test_the_pitch_pedal_does_not_play_on_after_the_gate_has_shut() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0] {
        let (input, stops) = chugs(sample_rate);
        let plain = heard_ms(&run(&shifted(0, 15.0), &input, sample_rate), &stops, sample_rate);
        assert!(plain < 130.0, "{sample_rate} Hz: heard for {plain} ms without the pedal");
        for (semitones, latency_ms) in [(-4, 15.0), (-4, 25.0), (-4, 50.0), (-12, 15.0), (5, 15.0)]
        {
            let output = run(&shifted(semitones, latency_ms), &input, sample_rate);
            let heard = heard_ms(&output, &stops, sample_rate);
            // The longest lag cuts a little into the note itself, faded in, so it is not cut short
            let more = if latency_ms > 25.0 { 15.0 } else { 8.0 };
            assert!(
                heard < plain + more,
                "{sample_rate} Hz, {semitones} semitones, {latency_ms} ms: heard for {heard} ms after a \
                 stop, {plain} without the pedal"
            );
        }
    }
}

/// While the gate is open the pedal is as loud as with the gate switched off, from its first note
/// on. (Not the same to the bit: the shifter's phases are those it started with)
#[test]
fn test_a_shifted_note_under_an_open_gate_is_left_alone() {
    let input = decaying_note(SAMPLE_RATE, 1.5);
    let settings = shifted(-4, 50.0);
    let gated = run(&settings, &input, SAMPLE_RATE);
    let open = run(&AmpSettings { gate_on: false, ..settings }, &input, SAMPLE_RATE);
    for (index, (gated, open)) in gated.chunks(4800).zip(open.chunks(4800)).enumerate() {
        let off_db = 20.0 * (rms(gated) / rms(open)).log10();
        assert!(off_db.abs() < 0.5, "{} ms: {off_db} dB off", index * 100);
    }
}

/// A delay in front of the amp rings on after the gate has shut, and a pitch pedal behind it does
/// not cut its repeats
#[test]
fn test_repeats_in_front_of_the_pitch_pedal_are_not_cut() {
    let (input, stops) = chugs(SAMPLE_RATE);
    let mut settings = shifted(-4, 15.0);
    settings.delay = DelaySettings { on: true, time_ms: 200.0, ..settings.delay };
    let order = ChainOrder::default().moved(Pedal::Delay, Zone::Front, 0);
    settings.layout = order.into();
    let output = run(&settings, &input, SAMPLE_RATE);
    // The end of the last chug's repeat, by when the gate has shut
    let from = stops[4] + (0.18 * SAMPLE_RATE) as usize;
    let repeat = rms(&output[from..from + 1920]);
    let playing = rms(&output[stops[4] - 4800..stops[4]]);
    assert!(repeat > 0.05 * playing, "The repeat is at {repeat}, the playing at {playing}");
}
