use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::Arc;

#[cfg(test)]
mod clean;
mod drum_kit;
mod dsp;
mod editor;
mod engines;
mod human;
mod kit;
#[cfg(test)]
mod no_alloc;
#[cfg(test)]
mod render_test;
mod reverb;
#[cfg(test)]
mod test_util;
mod voices;
use drum_kit::{DrumKit, Stems, STEM_COUNT};
use human::{Event, Humanizer};
use kit::Kit;

const LEVEL_MIN_DB: f32 = -30.0;
const LEVEL_MAX_DB: f32 = 6.0;
// MIDI's foot controller, which electronic kits send from the hi-hat pedal
const HAT_PEDAL_CC: u8 = 4;

pub struct DrumSynthPlugin {
    params: Arc<DrumSynthParams>,
    drums: DrumKit,
    // Samples played before the current block
    played: u64,
    // Human: delays and shades the hits. Not touched while Human is 0 and nothing waits in it
    human: Humanizer,
}

#[derive(Params)]
pub struct DrumSynthParams {
    // Key changed with the pedal layout, so that projects saved with the old window size open at the new one
    #[persist = "editor-state-pedal"]
    pub editor_state: Arc<EguiState>,

    /// The update check's settings (its off switch, when it last asked, the newest version it
    /// found, the version whose line was closed): saved with the project, never a parameter
    #[persist = "update"]
    pub update: Arc<std::sync::Mutex<suite_common::update::UpdateSettings>>,

    #[id = "kit"]
    pub kit: EnumParam<Kit>,

    #[id = "gain"]
    pub gain: FloatParam,

    #[id = "room"]
    pub room: FloatParam,

    #[id = "tune"]
    pub tune: FloatParam,

    #[id = "damping"]
    pub damping: FloatParam,

    #[id = "kick"]
    pub kick: FloatParam,

    #[id = "snare"]
    pub snare: FloatParam,

    #[id = "toms"]
    pub toms: FloatParam,

    #[id = "hihat"]
    pub hihat: FloatParam,

    #[id = "cymbals"]
    pub cymbals: FloatParam,

    // A note-off on a cymbal that was held for a moment damps it. Off: note-offs are ignored
    #[id = "choke"]
    pub choke: BoolParam,

    // Every hit a little late and a little louder or softer, by a different amount each time.
    // 0: the hits are handled where they arrive. Last, as new parameters go
    #[id = "human"]
    pub human: FloatParam,
}

impl Default for DrumSynthPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(DrumSynthParams::default()),
            drums: DrumKit::new(),
            played: 0,
            human: Humanizer::new(),
        }
    }
}

impl Default for DrumSynthParams {
    fn default() -> Self {
        Self {
            editor_state: editor::default_state(),
            update: Arc::default(),

            kit: EnumParam::new("Kit", Kit::Rock),

            gain: level_param("Gain", -6.0),

            room: percent_param("Room", 0.25).with_smoother(SmoothingStyle::Linear(20.0)),

            tune: FloatParam::new("Tune", 0.0, FloatRange::Linear { min: -6.0, max: 6.0 })
                .with_step_size(0.1)
                .with_unit(" st")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),

            damping: percent_param("Damping", 0.0),

            kick: level_param("Kick", 0.0),
            snare: level_param("Snare", 0.0),
            toms: level_param("Toms", 0.0),
            hihat: level_param("Hi-Hat", 0.0),
            cymbals: level_param("Cymbals", 0.0),
            choke: BoolParam::new("Choke", false),
            human: percent_param("Human", 0.0),
        }
    }
}

/// Gain parameter shown in dB
fn level_param(name: &str, default_db: f32) -> FloatParam {
    FloatParam::new(
        name,
        util::db_to_gain(default_db),
        FloatRange::Skewed {
            min: util::db_to_gain(LEVEL_MIN_DB),
            max: util::db_to_gain(LEVEL_MAX_DB),
            factor: FloatRange::gain_skew_factor(LEVEL_MIN_DB, LEVEL_MAX_DB),
        },
    )
    .with_smoother(SmoothingStyle::Logarithmic(20.0))
    .with_unit(" dB")
    .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
    .with_string_to_value(formatters::s2v_f32_gain_to_db())
}

/// 0.0-1.0 parameter shown as a percentage
fn percent_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

/// What a drum does with an event at sample `due`: the kit tells time from it
fn play(drums: &mut DrumKit, due: u64, event: Event) {
    drums.set_time(due);
    match event {
        Event::NoteOn { note, velocity } => drums.note_on(note, velocity),
        Event::NoteOff { note } => drums.note_off(note),
        Event::Pedal { openness } => drums.set_hat_openness(openness),
    }
}

impl DrumSynthPlugin {
    /// What the drums make of a MIDI event, if anything
    fn drum_event(event: NoteEvent<()>, choke: bool) -> Option<Event> {
        match event {
            // A note-on of velocity 0 is how some MIDI sources say note-off
            NoteEvent::NoteOn { note, velocity, .. } if velocity <= 0.0 && choke => {
                Some(Event::NoteOff { note })
            }
            NoteEvent::NoteOn { note, velocity, .. } => Some(Event::NoteOn { note, velocity }),
            NoteEvent::NoteOff { note, .. } if choke => Some(Event::NoteOff { note }),
            // The foot controller: 127 is the pedal shut, as electronic kits send it
            NoteEvent::MidiCC { cc: HAT_PEDAL_CC, value, .. } => {
                Some(Event::Pedal { openness: 1.0 - value })
            }
            _ => None,
        }
    }
}

impl Plugin for DrumSynthPlugin {
    const NAME: &'static str = "Hojt Drum Synth";
    const VENDOR: &'static str = suite_common::VENDOR;
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // The main output is the whole kit. A host that wants the pieces apart can also take the
    // six stems, each a stereo pair on an output of its own
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[new_nonzero_u32(2); STEM_COUNT],
        names: PortNames {
            layout: Some("Stereo, with stems"),
            main_input: None,
            main_output: Some("Stereo Out"),
            aux_inputs: &[],
            aux_outputs: &["Kick", "Snare", "Hi-Hat", "Toms", "Cymbals", "Room"],
        },
    }];

    // CC4 is the hi-hat pedal
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.params.editor_state.clone())
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.drums.set_sample_rate(buffer_config.sample_rate);
        self.human.set_sample_rate(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.played = 0;
        self.drums.reset();
        self.human.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // These only affect the next hits, so once per block is enough
        self.drums.set_kit(self.params.kit.value());
        self.drums.set_tune(self.params.tune.value());
        self.drums.set_damping(self.params.damping.value());

        let human = self.params.human.value();
        let choke = self.params.choke.value();
        let mut next_event = context.next_event();

        for (sample_id, mut frame) in buffer.iter_samples().enumerate() {
            let now = self.played + sample_id as u64;

            // Handle all events that land on this sample
            while let Some(event) = next_event {
                if event.timing() > sample_id as u32 {
                    break;
                }
                let timing = event.timing() as u64;
                if let Some(event) = Self::drum_event(event, choke) {
                    if human > 0.0 || !self.human.is_empty() {
                        // Kept until it is due, which is now or later. With Human just turned
                        // down to 0 what waits still goes first, in its order
                        let at = self.played + timing;
                        if let Some((due, event)) = self.human.push(at, event, human) {
                            play(&mut self.drums, due, event);
                        }
                    } else {
                        play(&mut self.drums, now, event);
                    }
                }
                next_event = context.next_event();
            }
            while let Some((due, event)) = self.human.pop_due(now) {
                play(&mut self.drums, due, event);
            }

            let mix = &mut self.drums.mix;
            mix.kick = self.params.kick.smoothed.next();
            mix.snare = self.params.snare.smoothed.next();
            mix.toms = self.params.toms.smoothed.next();
            mix.hihat = self.params.hihat.smoothed.next();
            mix.cymbals = self.params.cymbals.smoothed.next();
            mix.room = self.params.room.smoothed.next();

            let gain = self.params.gain.smoothed.next();
            let mut stems = Stems::default();
            let (left, right) = self.drums.process_stems(&mut stems);

            for (channel, sample) in frame.iter_mut().enumerate() {
                *sample = if channel == 0 { left } else { right } * gain;
            }
            // Only the outputs the host has connected have anything to write to
            for (output, pair) in aux.outputs.iter_mut().zip(stems.pairs) {
                if let [stem_left, stem_right, ..] = output.as_slice() {
                    if let (Some(l), Some(r)) =
                        (stem_left.get_mut(sample_id), stem_right.get_mut(sample_id))
                    {
                        *l = pair.0 * gain;
                        *r = pair.1 * gain;
                    }
                }
            }
        }

        self.played += buffer.samples() as u64;
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for DrumSynthPlugin {
    const CLAP_ID: &'static str = "com.guitarpitchshifter.drum-synth";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A self-contained synthesized drum kit");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Drum,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for DrumSynthPlugin {
    // Frozen: DAW projects find the plugin by this ID. Never change it
    const VST3_CLASS_ID: [u8; 16] = *b"SuiteDrumSyn0002";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

nih_export_clap!(DrumSynthPlugin);
// vst3-sys's `vtable` macro, which `nih_export_vst3!` expands, ends an expression with a
// semicolon, which Rust is phasing out (rust-lang/rust#79813). It is in vst3-sys, pinned by
// nih-plug, not in our code: a fixed vst3-sys, pinned through our nih-plug fork, removes this.
// An `allow` on the macro call itself is ignored, so it is on a module around it; the
// factory's `#[no_mangle]` functions are exported from inside a module all the same
#[allow(semicolon_in_expressions_from_non_local_macros)]
mod vst3_export {
    use super::*;
    nih_export_vst3!(DrumSynthPlugin);
}

#[cfg(test)]
mod ids {
    /// Bundle name, plugin ids and every parameter id stay as saved projects know them
    #[test]
    fn ids() {
        suite_common::ids::check::<super::DrumSynthPlugin>(
            env!("CARGO_MANIFEST_DIR"),
            include_str!("../../../bundler.toml"),
            "drums",
        );
    }
}
