//! The allocator of the `no_alloc` tests sees what the audio thread allocates, frees and
//! resizes, and lets the rest through

use suite_common::host::{assert_allocates_nothing, NoAlloc};

#[global_allocator]
static ALLOC: NoAlloc = NoAlloc;

#[test]
fn test_nothing_allocated_passes() {
    let mut numbers = [0.0f32; 64];
    let sum = assert_allocates_nothing("Adding up", || {
        numbers.iter_mut().enumerate().for_each(|(i, n)| *n = i as f32);
        numbers.iter().sum::<f32>()
    });
    assert_eq!(sum, 2016.0);
}

#[test]
#[should_panic(expected = "allocated")]
fn test_an_allocation_fails() {
    assert_allocates_nothing("Making a buffer", || std::hint::black_box(vec![0u8; 16]).len());
}

#[test]
#[should_panic(expected = "freed")]
fn test_freeing_fails() {
    let buffer = std::hint::black_box(vec![0u8; 16]);
    assert_allocates_nothing("Dropping a buffer", || drop(buffer));
}

#[test]
#[should_panic(expected = "resized")]
fn test_growing_fails() {
    let mut buffer = std::hint::black_box(Vec::<u8>::with_capacity(4));
    assert_allocates_nothing("Growing a buffer", || buffer.extend_from_slice(&[0; 64]));
}

#[test]
fn test_allocating_after_a_failure_is_allowed_again() {
    let failed = std::panic::catch_unwind(|| {
        assert_allocates_nothing("Making a buffer", || std::hint::black_box(vec![0u8; 16]).len())
    });
    assert!(failed.is_err());
    assert_eq!(std::hint::black_box(vec![1u8; 16]).len(), 16);
    assert_allocates_nothing("Nothing", || {});
}

/// A plugin that panics in `process`, or reads the host's transport there, to play through the
/// host of the tests
mod plugin {
    use nih_plug::prelude::*;
    use std::num::NonZeroU32;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::sync::Arc;

    #[derive(Params, Default)]
    pub struct NoParams {}

    /// What the plugin was told by the host in each block, as bits (a slot is written, never grown)
    #[derive(Default)]
    pub struct Seen {
        pub tempo_bits: [AtomicU64; 8],
        pub has_tempo: [AtomicBool; 8],
        pub playing: [AtomicBool; 8],
        pub blocks: AtomicUsize,
    }

    #[derive(Default)]
    pub struct Probe {
        pub params: Arc<NoParams>,
        pub seen: Arc<Seen>,
        pub panic_in_process: bool,
        pub ask_the_transport: bool,
    }

    impl Plugin for Probe {
        const NAME: &'static str = "Probe";
        const VENDOR: &'static str = "Test";
        const URL: &'static str = "";
        const EMAIL: &'static str = "";
        const VERSION: &'static str = "0";
        const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
            main_input_channels: None,
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        }];
        type SysExMessage = ();
        type BackgroundTask = ();

        fn params(&self) -> Arc<dyn Params> {
            self.params.clone()
        }

        fn process(
            &mut self,
            buffer: &mut Buffer,
            _aux: &mut AuxiliaryBuffers,
            context: &mut impl ProcessContext<Self>,
        ) -> ProcessStatus {
            if self.panic_in_process {
                panic!("the probe broke on purpose");
            }
            if self.ask_the_transport {
                let transport = context.transport();
                let n = self.seen.blocks.fetch_add(1, Ordering::Relaxed) % 8;
                self.seen.tempo_bits[n]
                    .store(transport.tempo.unwrap_or(0.0).to_bits(), Ordering::Relaxed);
                self.seen.has_tempo[n].store(transport.tempo.is_some(), Ordering::Relaxed);
                self.seen.playing[n].store(transport.playing, Ordering::Relaxed);
            }
            for channel in buffer.as_slice() {
                channel.fill(0.25);
            }
            ProcessStatus::Normal
        }
    }
}

/// A plugin that panics under the guard fails the test with its own message, and does not hang
#[test]
#[should_panic(expected = "the probe broke on purpose")]
fn test_a_panic_in_process_fails_with_its_own_message() {
    let mut probe = plugin::Probe { panic_in_process: true, ..Default::default() };
    suite_common::host::assert_process_allocates_nothing("Probe", &mut probe, 4, &[]);
}

/// A panic that formats its message (which allocates) under the guard fails too
#[test]
#[should_panic(expected = "broke at 7 of 9")]
fn test_a_panic_with_a_formatted_message_fails_with_it() {
    assert_allocates_nothing("Formatting", || {
        let (a, b) = (std::hint::black_box(7), std::hint::black_box(9));
        panic!("broke at {a} of {b}");
    });
}

/// After such a panic the thread may allocate again
#[test]
fn test_allocating_after_a_panic_in_the_guard_is_allowed_again() {
    let failed = std::panic::catch_unwind(|| {
        assert_allocates_nothing("Formatting", || {
            let a = std::hint::black_box(7);
            panic!("broke at {a}");
        })
    });
    assert!(failed.is_err());
    assert_eq!(std::hint::black_box(vec![1u8; 16]).len(), 16);
}

/// The host tells the tempo and whether it plays, block by block, and counts that the plugin asked
#[test]
fn test_the_host_gives_the_tempo_and_the_playing_flag_it_was_set_to() {
    use suite_common::host::{
        assert_process_allocates_nothing_with_transport, TestTransport, SAMPLE_RATE,
    };
    let mut probe = plugin::Probe { ask_the_transport: true, ..Default::default() };
    let told = |block: usize| match block {
        0 => TestTransport { tempo: Some(120.0), playing: true },
        1 => TestTransport { tempo: None, playing: false },
        _ => TestTransport { tempo: Some(133.3), playing: false },
    };
    let asked = assert_process_allocates_nothing_with_transport(
        "Probe",
        &mut probe,
        SAMPLE_RATE,
        512,
        3,
        &[],
        told,
    );
    assert_eq!(asked, 3);
    let seen = &probe.seen;
    use std::sync::atomic::Ordering::Relaxed;
    let tempo = |n: usize| {
        seen.has_tempo[n].load(Relaxed).then(|| f64::from_bits(seen.tempo_bits[n].load(Relaxed)))
    };
    assert_eq!(tempo(0), Some(120.0));
    assert_eq!(tempo(1), None);
    assert_eq!(tempo(2), Some(133.3));
    assert!(seen.playing[0].load(Relaxed));
    assert!(!seen.playing[1].load(Relaxed));
}

/// The entry points without a transport give a host with no song, and count nothing asked of a
/// plugin that does not ask
#[test]
fn test_the_plain_entry_points_give_no_tempo() {
    let mut probe = plugin::Probe { ask_the_transport: true, ..Default::default() };
    suite_common::host::assert_process_allocates_nothing("Probe", &mut probe, 2, &[]);
    use std::sync::atomic::Ordering::Relaxed;
    assert!(!probe.seen.has_tempo[0].load(Relaxed));
    assert!(!probe.seen.playing[0].load(Relaxed));
}
