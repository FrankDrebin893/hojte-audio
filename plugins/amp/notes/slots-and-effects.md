# The chain: pedal order, slots, and effects on either side of the amp

Moved unchanged from `plugins/amp/CLAUDE.md` (issue 370); the router there says when to read it. Read it before editing the files it names.

- The pedal order (`order.rs`, held by the chain model `slots.rs`): Gate always first, amp and cabinet one block in the middle.
  Every pedal stands on either side of the amp (#268: Delay and Reverb in front, Drive, Pitch and
  Wah behind the cabinet, below); the gate is the one fixed place. Default: Pitch, Wah, Fuzz, Comp, Drive, Phaser, amp,
  Chorus, Flanger, Tremolo, EQ, Delay, Reverb, which with the new pedals off is the chain as it
  was, to the bit. A project saved before a pedal existed gets it where the default has it (the
  wah behind the pitch shifter, wherever the project put that). `Pedal::ALL` only ever grows at the
  end: the order is saved as a number of four bits a pedal too
- **Delay and reverb in front of the amp** (#268, the `front` instance inside `DelayEffect` and
  `ReverbEffect`, played from `AmpChain::homes`): one
  more `Delay` and `Reverb` made for the oversampled rate, so a pedal that changes sides
  allocates nothing (about 3 MB of lines for the delay at 192 kHz). Only the instance of the side
  the pedal stands on runs; the other is reset when the pedal crosses (`set_up_pedal`), so
  a tail does not come back. In front the effect is mono: the signal goes in on both channels of
  the stereo effect and the mean of the two comes out (`mono_through_stereo`), which leaves the
  dry signal as it was and gives the amp the repeats and the tail as a centred listener hears
  them, and the amp plays them. Behind the cabinet nothing changed, to the bit
  (`fingerprint_report` before and after). No latency in either place. `zone_report` prints the
  level, latency and cost of each effect on each side, `render_zones` writes them for listening
- **The Tremolo's Sync** (#604): the Tremolo has four knobs, on the pedal (`trem_rate`, `trem_depth`, `trem_sync`,
  `trem_note`) and on a slot (`k1` Rate, `k2` Depth, `k3` Sync, `k4` Note, both at 0.5 on a slot never set: Off and 1/8).
  Like `DelaySettings.time_ms`, `TremoloSettings.rate_hz` is what is played: `GuitarAmpParams::settings` and the table's
  slot closure put `tremolo_rate_hz` (the knob's Hz, or one turn per note at the host's tempo through
  `suite_common::dsp::note_rate_hz`) into it, and the tremolo keeps it to 0.25-24 Hz. `process` asks the host for the
  tempo only when `wants_tempo` says a Delay or Tremolo that plays follows it: the pedal's own Sync (the Delay's whether
  it is on or not, as its tail keeps its time; the Tremolo's with its switch on) or a block on a slot with its Sync knob
  up (and, for the Tremolo, its switch on). Before #604 a duplicated Delay with Sync on a slot was told no tempo
- **The song's bar** (#808): an effect that keeps time with the bar, not only the tempo, is told where the song is with
  `Effect::follow_song` before each piece it plays, and says what the editor lights with `Effect::lit_step`. Both do nothing by default.
  Where it comes from is in `notes/pedals.md`, the Slicer. The Delay's and the Tremolo's Sync read only the host's tempo, as before
- **Slot parameters** (#268, `layout.rs`, `extras.rs`, `slots.rs`): a block on a slot that is
  not its pedal's own (`Chain::is_home`), a second Delay, a Gate block, plays from
  `slot<n>_on` and `slot<n>_k<m>`. `GuitarAmpParams::slot_settings` turns the slot's 0..1 values
  into the kind's settings with the own parameter's range (`preview_plain` of the pedal's own
  knob `m`: the same order as `pedal_params`), so a value that moves between the pedal's own
  parameters and a slot's (`Memory`) means the same in both; a test holds the order, another that
  a slot plays as the pedal does, to the bit, on each side. The pedals keep their instances in
  `AmpChain` and read their own parameters: their sound did not change (`fingerprint_report`
  before and after, identical). The others are `extras::Pool`: `MAX_PER_KIND` (2) units of each
  kind, each with an instance for either side where the sides need one (as the pedals do; about
  11 to 12 MB in all, mostly the delays and reverbs: `pool_memory`), made in `set_sample_rate`. A unit is
  assigned to a block by kind and `rank` (the block's place among the blocks of its kind that
  are on slots of their own, by slot number), moves when the layout changes (the output fades
  as for any change of order, `follow_order`) and starts from rest on the side it comes in
  on. Told at the same reads as the dials (`tell_pool`), so a switch falls on the same sample
  whatever the block size. A pedal on a slot that is on in front of the amp and says so (`EffectSettings::pushes_the_amp`: the Drive, the
  Distortion, the Buzzsaw) pushes it as the Drive's own pedal does (`AmpChain::driven`). A pedal absent from the chain is put to rest and not run.
  `slot_report` prints, for each kind and side, whether it is the pedal's sound, its level,
  latency and cost
- **The More side** (#480 plumbing, #481 the first list): a slot has `MORE_KNOBS` (4) More values after its
  `KNOBS`, the parameters `slot<n>_m1` to `slot<n>_m3` (`SlotMoreParams`, fields `more1`..`more16`) and `slot<n>_m4`
  (#731, `SlotFourthParams`, fields `fourth1`..`fourth16`, in a struct of its own since no id may move; all four: `more_knobs_of_slot`;
  parameters of `GuitarAmpParams` named "Slot n More j"; 0.0 to 1.0, default 0.0, the position every kind maps to
  the sound it had before). `SlotValues::more` carries them through `Memory`, `StoredChain` and a preset's slot line
  (`<on>:<k1>..<k5>` and `,<m1>,<m2>,<m3>` only when one is not 0.0, and `,<m4>` only when that is not, so a line without More is the line of before; a
  line from before reads them 0.0). A kind says how many it uses with `more:` in the table (`more_count`, the one list of
  which kinds have a More side and how long it is): a kind with 0 has none handed out by `params_of`, its `tidy` keeps
  none, and its `slot:` closure ignores them. A pedal's own More parameters (a block on its own slot) are named
  in `pedal_more` (`slots.rs`), in the order of its list: the Drive's is `drive_voicing`, whose normalized values
  0, 0.5 and 1.0 are the positions a slot's `slot<n>_m1` holds as 0.0, 0.5 and 1.0, so `params_of` hands the
  pedal's and the slot's alike to `Memory`, `StoredChain`, presets and the dial memory, and a duplicate plays as
  the original. A stepped value is mapped from its 0..1 position by the kind in its `slot:` closure
  (`p.drive_voicing.preview_plain(m1)`, the nearest position), 0.0 being the sound from before. The
  view (face or More) is never a parameter.
  A slot's More values outlive the block that left them. `put_in` turns them Off for a new block with nothing
  remembered (#730). A kind that gets its More list later has projects already saved with another block's values
  there: `filter_state` sets them Off in a state from before (`blend_off_on_comp_slots`, the Comp's)

  **A kind that gets a More side touches, in this order:**
  1. `more:` in the table (`more_count`) and the kind's `slot:` closure, a field of the same table row in `effects.rs`
  2. `pedal_more` in `slots.rs`: the pedal's own parameters, so both sides (its own and `slot<n>_m<k>`) read alike
  3. `SHIPPED` in `editor/more.rs`
  4. the parameters and their `#[id]`s in `lib.rs`, appended last and never renamed, and the ids test (`UPDATE_IDS`, `files.md`)
  5. `presets.rs` and `user_presets.rs`: a preset line without the values plays the sound from before
  6. the slot test to copy, in `slots.rs`: `test_a_slot_eq_reads_its_cuts_from_more_1_and_2_and_writes_them_like_the_pedal`,
     or the Delay's `test_a_slot_delay_reads_its_three_dials_from_more_1_to_3_and_writes_them_like_the_pedal` beside it
  7. "Off is as before": an empty `fingerprint_report` diff (`chain/tests.rs`)
  8. the stale-list sweep: `grep -rn "More side\|have a More" plugins/amp/` and read each hit. Never write a list of the
     kinds that have one: name `more_count`
  9. each constant gets its own doc comment (the rule in `/next`, "The reviewer"), never one over several
- **Drive, wah and pitch shifter behind the cabinet** (#268, the `back` instances
  inside `DriveEffect`, `WahEffect` and `PitchEffect`, played from `AmpChain::homes`): made for the host's rate next to the ones in front, so a pedal that
  changes sides allocates nothing (the pitch shifter's buffers, about 1 MB, once a channel).
  Only the instance of the side the pedal stands on runs; the other is reset when it crosses,
  from rest. The wah and the pitch shifter are one instance a channel with the same settings,
  so a mono signal comes out the same on both sides; after a stereo effect (a chorus in front
  of them) each channel follows its own signal, which is what a stereo pedal pair would do. The
  drive raises the rate itself, like the fuzz (`drive::BackDrive`: two `Drive` and two
  oversamplers, 4x, 2x from 88.2 kHz) and crossfades to the untouched signal at the host's rate,
  so off it does not even pass the oversampler and leaves the signal alone, to the bit. A drive
  pedal behind the cabinet does not push the amp (`set_driven` is only for the pedal in front:
  `AmpChain::follow_drive_side`), and the second amp follows the same switch. In front of the amp
  nothing changed, to the bit (`fingerprint_report` before and after, with a pitch and a wah
  row added). The wah's and the pitch shifter's latency is what it is in front; the drive's is
  the oversampler's fraction of a millisecond, like the fuzz's. `zone_report` and `render_zones`
  cover these too

- The order is saved with the project (`chain-order`, a list of pedal ids with `amp` between
  the sides), not a parameter and not automatable. The chain reads it with the dials: the
  output fades to silence in 4.5 ms, the pedals change places, it fades back. A pedal that
  changes sides starts from rest. A list that is damaged or from another build is put right,
  never refused
