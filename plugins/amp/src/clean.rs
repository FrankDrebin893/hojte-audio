//! The clean-sound track's scorecard for the amp (`tracks/clean/README.md`)

use crate::amp::model::Amp;
use crate::chain::{AmpChain, AmpSettings, IN_GAIN_DB};
use crate::comp::CompSettings;
use crate::delay::DelaySettings;
use crate::drive::DriveVoicing;
use crate::fuzz::{FuzzSettings, FuzzVoicing};
use crate::pitch::PitchSettings;
use crate::reverb::ReverbSettings;
use suite_common::clean::{self, Card, Processed, RATE};

struct Player(AmpChain);

impl Processed for Player {
    type Settings = AmpSettings;
    fn create() -> Self {
        let mut chain = AmpChain::new();
        chain.set_sample_rate(RATE);
        Self(chain)
    }
    fn process(&mut self, settings: &AmpSettings, block: &mut [f32]) {
        self.0.process(settings, block, None);
    }
}

/// The amp at its hottest: Gain full, the drive pedal on with its Gain full, the fuzz on, the
/// compressor on, the delay and the reverb on, no gate
fn hottest(amp: Amp) -> AmpSettings {
    AmpSettings {
        amp,
        gain: 1.0,
        master: 1.0,
        gate_on: false,
        drive_on: true,
        drive_gain: 1.0,
        drive_tone: 1.0,
        drive_level: 1.0,
        fuzz: FuzzSettings { on: true, fuzz: 1.0, tone: 1.0, voicing: FuzzVoicing::Smooth },
        comp: CompSettings { on: true, sustain: 1.0, level: 1.0, blend: 0.0 },
        delay: DelaySettings {
            on: true,
            time_ms: 350.0,
            feedback: 0.9,
            mix: 1.0,
            ..Default::default()
        },
        reverb: ReverbSettings { on: true, decay_s: 6.0, mix: 1.0, ..Default::default() },
        ..AmpSettings::default()
    }
}

/// What the aliasing is measured on: the amp at Gain full with the drive pedal on, each of the amps; then the fuzz pedal alone, in each voicing
fn clipping_settings() -> Vec<AmpSettings> {
    let mut all: Vec<AmpSettings> = Amp::ALL
        .iter()
        .map(|&amp| AmpSettings {
            amp,
            gain: 1.0,
            gate_on: false,
            drive_on: true,
            drive_gain: 1.0,
            drive_voicing: DriveVoicing::Soft,
            ..AmpSettings::default()
        })
        .collect();
    for voicing in [FuzzVoicing::Smooth, FuzzVoicing::Gated, FuzzVoicing::WideOpen] {
        all.push(AmpSettings {
            gate_on: false,
            fuzz: FuzzSettings { on: true, fuzz: 1.0, tone: 1.0, voicing },
            ..AmpSettings::default()
        });
    }
    all
}

/// Each switch and dial of the amp from one end to the other, from the amp as it starts: the name
/// and the settings at the other end
fn ends() -> Vec<(&'static str, AmpSettings)> {
    let start = AmpSettings { drive_on: true, ..AmpSettings::default() };
    let with = |name, change: &dyn Fn(&mut AmpSettings)| {
        let mut to = start;
        change(&mut to);
        (name, to)
    };
    let mut all = vec![
        with("bypass", &|s| s.bypass = true),
        with("in_gain_low", &|s| s.in_gain_db = IN_GAIN_DB[0]),
        with("in_gain_high", &|s| s.in_gain_db = IN_GAIN_DB[1]),
        with("gate", &|s| s.gate_on = !s.gate_on),
        with("drive_on", &|s| s.drive_on = false),
        with("drive_gain", &|s| s.drive_gain = 1.0),
        with("drive_tone", &|s| s.drive_tone = 1.0),
        with("drive_level", &|s| s.drive_level = 1.0),
        with("gain_low", &|s| s.gain = 0.0),
        with("gain_high", &|s| s.gain = 1.0),
        with("bass_high", &|s| s.bass = 1.0),
        with("mid_high", &|s| s.mid = 1.0),
        with("treble_high", &|s| s.treble = 1.0),
        with("presence_high", &|s| s.presence = 1.0),
        with("master_low", &|s| s.master = 0.0),
        with("master_high", &|s| s.master = 1.0),
        with("cab_on", &|s| s.cab_on = false),
        with("cab_mic_high", &|s| s.cab_mic = 1.0),
        with("cab_res_high", &|s| s.cab_res = 1.0),
        with("out_level_low", &|s| s.out_level = 10f32.powf(-30.0 / 20.0)),
        with("out_level_high", &|s| s.out_level = 10f32.powf(6.0 / 20.0)),
        with("fuzz_on", &|s| s.fuzz = FuzzSettings { on: true, ..FuzzSettings::default() }),
        with("comp_on", &|s| s.comp = CompSettings { on: true, ..CompSettings::default() }),
        with("pitch_on", &|s| {
            s.pitch = PitchSettings { on: true, semitones: -4, ..Default::default() }
        }),
        with("delay_on", &|s| s.delay = DelaySettings { on: true, ..DelaySettings::default() }),
        with("reverb_on", &|s| s.reverb = ReverbSettings { on: true, ..ReverbSettings::default() }),
    ];
    // The two ends of the amp dial
    let (first, last) = (Amp::ALL[0], Amp::ALL[Amp::ALL.len() - 1]);
    all.push(with("amp_last", &|s| s.amp = if s.amp == last { first } else { last }));
    all
}

#[test]
#[ignore = "the scorecard of tracks/clean: cargo test -p amp --release --lib -- --ignored clean_scorecard --nocapture"]
fn clean_scorecard() {
    let mut card = Card::new("amp");

    let mut alias = Vec::new();
    for settings in clipping_settings() {
        alias.extend(clean::alias_sweep_db::<Player>(&settings, 1.0));
    }
    card.put("alias_db_lower", alias.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    card.put("alias_mean_db_lower", alias.iter().sum::<f64>() / alias.len() as f64);

    let (on, off) = clean::burst_clicks_db::<Player>(&AmpSettings::default());
    card.put("click_on_db_lower", on as f64);
    card.put("click_off_db_lower", off as f64);
    let start = AmpSettings { drive_on: true, ..AmpSettings::default() };
    let jump = ends()
        .iter()
        .map(|(_, to)| clean::effect_jump_click_db::<Player>(&start, to))
        .fold(f32::NEG_INFINITY, f32::max);
    card.put("click_jump_db_lower", jump as f64);

    let (rms, dc) = clean::silence_db::<Player>(&hottest(Amp::Roar), 2.0);
    card.put("noise_db_lower", rms);
    card.put("dc_db_lower", dc);
    card.put("cpu_us_lower", clean::micros_per_block::<Player>(&hottest(Amp::Roar)));
    card.put("cpu_default_us_lower", clean::micros_per_block::<Player>(&AmpSettings::default()));
    card.print();
}
