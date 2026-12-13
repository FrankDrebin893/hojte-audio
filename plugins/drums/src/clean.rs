//! The clean-sound track's scorecard for the drums (`tracks/clean/README.md`)

use crate::drum_kit::DrumKit;
use crate::kit::Kit;
use suite_common::clean::{self, Card, Voiced, RATE};

/// What the plugin's `process` hands the kit once per block
#[derive(Clone, Copy)]
struct DrumSettings {
    kit: Kit,
    tune: f32,
    damping: f32,
    /// The hi-hat pedal, 0.0 shut, 1.0 open
    hat: f32,
}

impl DrumSettings {
    const fn on(kit: Kit) -> Self {
        Self { kit, tune: 0.0, damping: 0.0, hat: 1.0 }
    }
}

struct Player(DrumKit);

impl Voiced for Player {
    type Settings = DrumSettings;
    fn create() -> Self {
        let mut kit = DrumKit::new();
        kit.set_sample_rate(RATE);
        Self(kit)
    }
    fn apply(&mut self, settings: &DrumSettings) {
        self.0.set_kit(settings.kit);
        self.0.set_tune(settings.tune);
        self.0.set_damping(settings.damping);
        self.0.set_hat_openness(settings.hat);
    }
    fn note_on(&mut self, note: u8, velocity: f32) {
        self.0.note_on(note, velocity);
    }
    fn note_off(&mut self, note: u8) {
        self.0.note_off(note);
    }
    fn next(&mut self) -> f32 {
        let (left, right) = self.0.process();
        0.5 * (left + right)
    }
}

/// The notes of the General MIDI map the kits play, as the hits of the click probes: a kick, a
/// snare, a hi-hat closed and open, a tom, a crash and a ride
const HITS: [u8; 7] = [36, 38, 42, 46, 45, 49, 51];

#[test]
#[ignore = "the scorecard of tracks/clean: cargo test -p drums --release --lib -- --ignored clean_scorecard --nocapture"]
fn clean_scorecard() {
    let mut card = Card::new("drums");
    let (mut on, mut off) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    let (mut jump, mut rms, mut dc) = (f32::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for kit in Kit::ALL {
        let base = DrumSettings::on(kit);
        let (kit_on, kit_off) = clean::note_clicks_db::<Player>(&base, &HITS);
        on = on.max(kit_on);
        off = off.max(kit_off);
        // Each dial at its ends, over a ring that it can click: the hi-hat shut on an open hat
        // (a choke), the others on a crash, which rings the longest
        let ends = [
            (46, DrumSettings { hat: 0.0, ..base }),
            (49, DrumSettings { tune: -6.0, ..base }),
            (49, DrumSettings { tune: 6.0, ..base }),
            (49, DrumSettings { damping: 1.0, ..base }),
        ];
        for (note, to) in ends {
            jump = jump.max(clean::jump_click_db::<Player>(note, &base, &to));
        }
        let (kit_rms, kit_dc) = clean::after_the_note_db::<Player>(&base, 36, 0.1, 30.0);
        rms = rms.max(kit_rms);
        dc = dc.max(kit_dc);
    }
    card.put("click_on_db_lower", on as f64);
    card.put("click_off_db_lower", off as f64);
    card.put("click_jump_db_lower", jump as f64);
    card.put("noise_db_lower", rms);
    card.put("dc_db_lower", dc);
    // A kick, a snare, a closed hat and a crash at once: each is one voice
    card.put(
        "cpu_us_lower",
        clean::micros_per_block_per_voice::<Player>(
            &DrumSettings::on(Kit::Rock),
            &[36, 38, 42, 49],
        ),
    );
    card.print();
}
