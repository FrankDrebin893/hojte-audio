# Files of the amp

Moved unchanged from `plugins/amp/CLAUDE.md` (issue 370); the router there says when to read it. Read it before editing the files it names.

- `src/lib.rs` - Plugin entry point, parameters. Reads them once per block into `AmpSettings`
- `src/chain.rs` - `AmpChain`: the whole chain, dial smoothing, bypass crossfade, amp switching
- `src/gate.rs`, `src/drive.rs` - Noise gate; overdrive pedal
- `src/fuzz.rs` - Fuzz pedal: clipper with a bias that moves with the playing, Tone, its level
  matched inside, three voicings (`fuzz/tests.rs` holds its tests)
- `src/stomp.rs`, `src/distortion.rs`, `src/buzzsaw.rs` - The Distortion and the Buzzsaw (#803): `Stomp`, all of a distortion
  pedal but its sound, and the two sounds (`Voice`); the tests of both are in `src/stomp/tests.rs` and `chain/tests/distortions.rs`
- `src/harmony.rs` - The Harmony (#819): its dials, Spread, Loose and its `Effect`. Under it `harmony/listen.rs` (`Listener`: which note is
  played), `harmony/scale.rs` (`Key`, `Scale`, `Interval`, `Harmonies`: how far the harmony is from each note, `Follower`: the same through a
  bend), `harmony/voice.rs` (`Voice`: the second guitar) and `harmony/tests.rs`
- `src/amp/` - `model.rs` (`Amp` and one `AmpModel` of constants per amp; `SPEAKERS`, the
  built-in cabinets), `preamp.rs`,
  `tonestack.rs`, `poweramp.rs`
- `src/cab.rs` - Cabinet: impulse response designed in code at 48 kHz and resampled for other
  rates, direct FIR; a player's response of 641 taps or more keeps its first two blocks as a
  direct FIR and runs the rest through the `Tail`; the body's own notes of a cabinet that has them (`CabModel.modes`, Folk's), Mic and Resonance filters behind it (on the frequencies of the built-in cabinet that plays, or on `NEUTRAL_CAB` while a file is picked)
- `src/user_cab.rs` - The player's own cabinets: folder, WAV reading, resampler, trim, cut, level
- `src/cab_stage.rs` - `CabStage` (lock-free hand-off of a cabinet to the audio thread) and
  `CabLoader` (reads the chosen file on a background task)
- `src/delay.rs`, `src/reverb.rs` - Stereo delay; stereo reverb (feedback delay network in three voicings, `REVERB_VOICINGS`; its tests are in `src/reverb/tests.rs`)
- `src/comp.rs` - Compressor pedal
- `src/eq.rs` - EQ pedal: Low cut and High cut, Low and High shelves, Mid bell with a sweepable centre (`Eq`, `EqSettings`); its tests are in `src/eq/tests.rs`
- `src/width.rs` - Width (#612): `Widener`, the finished pair spread into stereo in front of the
  Output level, the mono fold flat by construction; `gains` is the law. Its scorecard tests and
  `width_report` are in `chain/tests/width.rs`
- `src/wah.rs` - Wah pedal: a resonant band-pass (`Wah`, `WahSettings`, `WahMode`), the rocker by
  hand or by the playing (Auto)
- `src/pitch.rs` - Pitch shifter pedal: `suite_common::dsp::pitch::PitchShifter` (the Pitch Shifter
  plugin's algorithm) as a stage in front of the amp, with its switch fade
- `src/mods/` - `chorus.rs`, `flanger.rs`, `phaser.rs`, `tremolo.rs`, with `lfo.rs` and `line.rs`
  (the modulated delay line of chorus and flanger)
- `src/order.rs` - `ChainOrder`: which of the twelve pedals stand in front of the amp and which
  behind the cabinet, in what order, and the rules of where each may stand (none now: every
  pedal stands on either side, #268). It is the view of the chain the board draws and a project
  saves for an older build; the audio reads `layout.rs`
- `src/slots.rs` - The chain model (#252, #266): `Chain` (up to 16 blocks, `EffectKind` and a slot
  each, in two zones, and the amp lanes, the first of which cannot be removed), `StoredChain`
  (the chain as the editor sets it and the audio reads it, lock-free, saved as `chain`; also the
  `Memory` of the values of blocks taken out, by kind), `LegacyOrder` (the older `chain-order`) and
  the 16 `SlotParams` (`slot<n>_on`, `slot<n>_k1` to `_k5`: K = 5, the delay's knobs) and the 16 `SlotMoreParams` (`slot<n>_m1` to `_m3`, #480; `_m4` is `SlotFourthParams`, #731). Rules:
  a block on the slot of its own pedal (`Chain::is_home`: slot n of `Pedal::ALL`) keeps its values
  in that pedal's parameters, which hosts and old projects know, so automation of them keeps
  working; any other block (a duplicate, anything on slots 13 to 16) keeps them in its slot's
  parameters, which the audio reads (`layout.rs`, `extras.rs`, #268). A kind made since the twelve (the Distortion and the
  Buzzsaw, #803, and the Harmony, #819) has no pedal (`EffectKind::only_on_a_slot`) and always plays from a slot's parameters, on either side. At most `MAX_PER_KIND` = 2 blocks of a kind (`AddError::TooMany`). A
  state with no `chain` (every project and preset from before) opens as the twelve pedals in the
  order of its `chain-order`; with both, `chain` wins (keys are read in alphabetical order, so
  `LegacyOrder` skips the `chain-order` that follows a `chain`). Slot ids are frozen
- `src/layout.rs` - `Layout`: the line as the audio plays it (#268), made from the chain by
  `Layout::of`: `Voice::Home(pedal)` for a block on its pedal's own slot (the pedal plays from its
  own parameters, as it always did) and `Voice::Slot { kind, slot, rank }` for any other. A pedal
  the chain does not hold is not in it, so it is not played, whatever its switch says
- `src/effect.rs`, `src/effects.rs` - One seam for a pedal (#371, milestone 1): `Effect` (the trait: `new`,
  `set_sample_rate`, `set_up`, `reset`, `is_idle`, `tell`, `process_front`, `process_back`, and its
  `Settings`), implemented next to each pedal's own code (a pedal with an instance a side keeps both inside
  its `Effect` type: `DriveEffect`, `PitchEffect`, `WahEffect`, `DelayEffect`, `ReverbEffect`), and the
  `effects!` table of `effects.rs`, one line a pedal, from which `BlockSettings`, `Body` and the dispatch
  (a `match`: no `dyn`, no heap) are made. **To add a pedal** (seven production files, one new; a scratch pedal showed it): its own module with its
  `Effect` impl; one line in the table (its `id`, knob count, how a slot's knobs make its settings, how its own
  parameters do, its `Pedal` and `EffectKind`; the line's position sets its bank card's position); its
  parameters in `lib.rs` (the nih-plug derive needs the fields) and its field in `settings.rs`'s `AmpSettings`;
  in `slots.rs` its `EffectKind` variant, its place in `ALL` and its row in `pedal_params`; in `order.rs` its
  `Pedal` variant, its place in `ALL` and in the default order (these lists are frozen ids and orders, each
  held by its `ids` test, so they stay outside the table); its look in `editor.rs` (two `match`es on the kind,
  and its picture); and its tests, where the helpers of `no_alloc.rs` and `chain/tests.rs` that name every
  kind need one arm each (by design: exhaustive matches, a forgotten pedal fails to compile). `chain.rs`,
  `extras.rs`, `layout.rs` and `bank.rs` stay untouched.
  **The short way, for a pedal that is not to be in the default chain** (#803; what the Distortion, the Buzzsaw and the Harmony are): no
  `Pedal`, no parameters in `lib.rs`, no field in `settings.rs` and nothing in `order.rs`. It is its module with its `Effect`
  impl (for one that distorts a `Voice` in `stomp.rs` is enough), its line in the table with `pedal: None`, its `EffectKind`
  at the end of `ALL` in `slots.rs`, its look in `editor.rs` (`kind_look`, the miniature's knobs, its captions; `more.rs` for a
  More side), its paint in `theme.rs`, its motif in `art.rs` and its picture (`artwork.rs`; `scripts/pedal-art.py` renders one),
  its name in `PEDAL_TYPES` of `tests/rules.rs`, and the same arms in the test helpers. Its card in the bank comes by itself, a slot
  that never held one starts with every knob in the middle, and old projects cannot hold it, so they do not change. A dial
  of steps (the Harmony's Key, Scale and Interval) is an enum whose variant in the middle is the one it starts on (`harmony::at`), drawn
  with a static `EnumParam` for its words (`harmony::steps`); the order of its variants is frozen, since a saved dial is a place in it.
  The table also gives `slots.rs` an effect kind's id, knob count, pedal and settings from a slot
  (`effects::id_of`, `knobs_of`, `pedal_of`, `slot_settings`), `order.rs` a pedal's id and `bank.rs` its
  `CARDS`. From milestone 2 `AmpChain`
  holds its twelve pedals through it too (`homes` and `home_settings`, by `Pedal::index`; a row of the table also
  says how the pedal's settings are read from `AmpSettings`, `home`), and `Voice::Home` and `Voice::Slot` play
  through the same `Body::process_front` and `process_back`. What a pedal on its own parameters does differently
  from the same pedal as a slot's block is in its `Effect` impl, kept as it was and never tidied (`set_up_home`,
  `put_away`, `rest`, `rest_with_amp`, `tell_home`). `chain.rs`, `layout.rs` and `extras.rs` name no pedal type
  and nothing there is a `dyn` or a `Box` (`tests/rules.rs`)
- **Adding an amp** (what a new amp must satisfy, in order). A new amp is a variant at the
  end of `Amp` and one `AmpModel` of constants, and the compiler asks for no more: everything else below is found by a test.
  Each guard carries a marker: **seen** (it failed in a full run on a scratch amp) or **named** (listed from reading the code, not seen to
  fail in that run). Do it in this order, and run the guard command at the end of the list before any `*_report`, because a guard may force a constant
  to change and a report measured on the old one is thrown away:
  1. `amp/model.rs`: the variant (`#[id]` and `#[name]`, at the end), `Amp::ALL` (its length), `Amp::model`, the `AmpModel` static, its
     `CabModel` (and `SPEAKERS` if it plays a built-in cabinet of its own: `notes/cabinets.md`), and the list in `test_amp_ids_are_frozen`
     (the `ids` test of `Amp`; `ids.txt` is for parameters and takes `UPDATE_IDS=1 cargo test -p amp ids`)
  2. Guards that refuse a value of the constants.
     `test_sag_lowers_sustained_peaks_and_recovers` (named; `amp/poweramp.rs`: an amp with
     `sag` 0 is named in its `matches!`, every other amp must sag), `test_gain_dial_adds_distortion` (named) and `test_level_is_consistent_across_the_gain_dial` (seen; `chain/tests.rs`:
     `level_db`, `makeup_db` and, on Flat, Velvet, Wood and Folk, `gain_lift_db` (the output is turned down by it) keep the level the same across the dial),
     `test_snap_keeps_the_attack_better_than_every_other_amp` (named; `chain/tests.rs`: every amp but those named in its `matches!` has a lower crest than Snap),
     `test_ir_has_the_shape_of_a_guitar_speaker` (named; `cab.rs`: the `CabModel`), and the click tests (named) of switching into the amp:
     `test_switching_amps_does_not_click`, `test_switching_amps_with_the_pedals_on_does_not_click` and
     `test_switching_back_and_forth_quickly_does_not_click` (`chain/tests.rs`). Each amp family also has a test file of its own
     (`chain/tests/flat_and_velvet.rs`, `chain/tests/pocket_and_solid.rs`, `acoustic.rs`): the new amp's own claims go in one
  3. `looks.rs`: its `Look` in `LOOKS` and its cabinet in `OWN_CABS` (both arrays have a length written in them; `Amp::ALL`'s length is
     compared to them by `test_every_amp_has_its_own_look` and `test_every_amp_has_a_cabinet_of_its_own`, both seen), with `test_the_cab_looks_as_what_plays` (named)
     and `test_the_print_on_every_panel_reads` (named); `notes/look.md` says what a look needs. Until it has one, any editor test that draws a
     head panics on the index, so `test_a_miniature_head_has_the_look_of_its_amp`, `test_the_head_panel_holds_the_jack_the_dials_and_the_lamp_in_a_row`,
     `test_the_line_under_the_dials_holds_the_name_and_stays_on_the_panel` and
     `test_the_nameplate_and_its_button_sit_on_the_grille_clear_of_the_handle` (`editor/tests.rs`) fail (seen), and each reads the new head
  4. `guide.rs`: its entry in `AMPS` (the group, two or three words, a sentence, three meters, three cabinets to try; seen:
     `test_every_amp_and_every_built_in_cabinet_has_one_entry`). Dirt is a hand-set number in its group's band
     (`test_the_dirt_meter_is_in_the_band_of_the_amps_group`); Low end and Bright are measured:
     `test_the_low_end_and_bright_meters_are_what_each_amp_measures` (`chain/tests/guide_meters.rs`) prints the numbers to write.
     An amp in the Acoustic or the Clean column bends nothing at Gain 5. The amps' drawer has its place from the table
     (`test_every_amp_card_and_the_panel_lie_on_the_sheet_apart_and_clear_of_close`). The editor's `match` on an amp's
     id (`editor.rs`, where the drawer's card sets the amp) takes the id too
  5. Two factory presets in `presets.rs`: `test_every_amp_has_presets` wants at least two, and
     `test_presets_are_about_as_loud_as_each_other` settles their `Master` values (both seen; measure
     with `preset_report` and set the Master once, not by trial)
  6. The bench cases, `bench/cases/<amp>_head.json` and `<amp>_cab.json` (two gains each, copied from an amp of the same kind,
     `cab_off` on the head's), and the report that holds the amp (`notes/reports.md`: one `*_report` per family, listing its amps)
  7. The pages and the count: `plugins/amp/CLAUDE.md` (the sentence that counts the amps), `plugins/README.md`, `README.md`,
     `CHANGELOG.md`
  8. The guard command, run before any report, in the background and waited with `scripts/wait-check.sh`
     (`scripts/run-report.sh <log> <this command>`): `cargo +<pin> test -p amp --lib -- amp:: cab:: presets:: looks::
     test_gain_dial_adds_distortion test_level_is_consistent test_snap_keeps test_switching_ guide amp_drawer amp_card a_click_on_each_card
     a_miniature_head head_panel_holds line_under_the_dials nameplate_and_its_button` (`<pin>` is read from `ci.yml` as `/next`
     says, never written down). It does not run the whole suite, only these filters, and passes on `main` (the size and time of the last run are in `scripts/check.sh`'s output). Every snapshot test in it
     fails until the images are regenerated (step 4), and that is not a guard. The full `scripts/check.sh` still runs once at the end
- `src/settings.rs` - `AmpSettings`, what the plugin tells the chain once per block (it was in `chain.rs`)
- `src/extras.rs` - The effects that play from a slot's parameters (#268): `Unit` (one effect of the table,
  made for either side as the pedals are, with where it stands) and `Pool` (`MAX_PER_KIND` units of each kind, made with the chain by
  `AmpChain::set_sample_rate`, so putting a block in the chain allocates nothing). Units are
  assigned by the layout (`Pool::follow`): one that is put in or moves to the other side starts
  from rest
- `src/dsp/` - `filters.rs` (f64 biquads), `oversample.rs` (minimum-phase IIR half-bands),
  `shaper.rs` (antialiased clippers), `resample.rs` (windowed-sinc resampler for cabinets),
  `pair.rs` (two samples' divisions and square roots as one SSE2 pair), `fft.rs` (radix-2 real
  FFT), `partitioned.rs` (`Tail`: the late part of a long impulse response in FFT partitions)
- `src/presets.rs` - Factory presets as plain data, and `preset_report`
- `src/user_presets.rs` - The player's own presets: one text file per preset in
  `Documents/Hojt Audio/Presets` (or `HOJT_PRESETS_DIR`), and the banks they are kept in,
  which are the factory presets, that folder itself and the folders the player made in it:
  read, written, listed and stepped through
- `src/second.rs` - The second amp (#177): `Second` (its preamp, tone stack, power amp and
  cabinet, its dial smoothing, its switch and amp-switch fades), `SecondSettings`, `Timing` and
  `BLEND_LAW`. `chain.rs` runs it and mixes it in
- `src/dial_memory.rs` - Each amp's six dial positions, kept by the editor and saved with the
  project (`amp-dials` for the first amp, `amp2-dials` for the second)
- `src/lamps.rs` - Gate-open and clip lamps and the input and output level meters: what the
  chain tells the editor, and how long the editor shows it
- `src/tuner.rs` - Tuner: pitch detector on the mono input, `TunerReading` (one atomic shared
  with the editor), `Note`
- `src/midi.rs` - `MidiInbox`: program changes from `process` to the editor (#479), the latest value of each of the 128 controllers (`drain_controllers`: a pedal swept faster than the window paints loses no end point), the channel choice (Omni, 1 to 16) and the thread that wakes the editor
- `src/midi_map.rs` - MIDI learn (#479, milestone 2): `Bindings` (controller number to parameter id, the text in `Prefs::midi_bindings`), `Learn` (off, waiting for a click on a knob, a knob armed) and `MidiMap`, which binds the next control change to the knob picked and moves what a control change is bound to as one gesture (a switch toggles on a press)
- `src/metronome.rs` - Metronome: the click on a clock of its own or the host's (`Metronome`,
  `MetronomeSettings`), its three sounds, `BeatReading` (what the editor's lamp reads) and `TapTempo`
- `src/looper.rs` - Looper (#280): records the finished sound, plays it back and overdubs (`Looper`,
  `LooperSettings`, `LooperControl`, `State`). The audio and its commands (milestone 1) and, from
  milestone 2, the plate under the strip's looper icon (`editor/looper.rs`, `looper_plate`, ring picked on #280); `src/looper/tracks_tests.rs` - the tests of tracks 2 and 3 (#452); `src/looper/kept.rs` - the kept copy of a track and `Take`, for Undo and Redo (#611), and `src/looper/undo_tests.rs` its tests; `src/looper/reverse.rs` - Reverse, a track's read direction and its crossfade (#611), and `src/looper/reverse_tests.rs` its tests

- `src/editor/` - the editor's plates, each a child module of `editor.rs`, moved out of it unchanged (#378): `looper.rs`, `metronome.rs`, `settings.rs`, `mix.rs` (the mixer's controls on the console's panel), `more.rs` (a pedal's More side, #480: the icon, the plate, `PedalView`, the session's `Views`), `preset_display.rs` (the preset display and its bank and preset lists; not `presets.rs`, which is the factory presets), and `tests.rs`
- `src/editor.rs` - egui GUI (the signal line in a layer 1064 high and as wide as the chain, 2684 for today's twelve pedals; opened scaled to the screen up to 2760 x 1064, 1876 x 723 on a 1920 x 1080 screen, resizable freely from 1171 x 479 by its corner handle, scaled to fit between 0.45 (`MIN_ZOOM`) and 1.0 and scrolled sideways below that, `Fit`): the slim oxblood strip
  across the top (`SLIM_STRIP_HEIGHT`) with the input (meter and Input gain), the preset display that opens
  the bank and preset plate, or the tuner display in its place, the metronome, looper, tuner and
  settings icons in the middle, and the output (the Width and Output knobs, meter, Clip) with the logo and ♥ SUPPORT at
  its right; the plates that open under it (`View.plate`: presets, metronome, looper, settings); the stack (two lanes, one per amp: its head
  with nameplate and dials, and the cabinet it plays through beside it, on the console of the room's picture; the mixer's controls on its panel); each pedal in its own paint with its own art
- `src/looks.rs` - What each amp's head looks like: a `Look` (its `HeadStyle` and knob cap) per
  amp, in the order of `Amp::ALL`. The sound stays in `amp/model.rs`
- `src/board.rs` - The signal line under the strip, from the chain model (`Line`): the gate, the
  blocks in front of the amps, the stack, the blocks behind, each a `Piece`, the couplers between them, the cables that go under the console, and dragging a block by its title to another place (`Chain::move_block`), the plus in each gap (hover) that opens the bank, the dashed place a dragged card opens, the cross on a block's corner that takes it out, and the two dashed sides of an empty chain (#272)
- `src/editor/drawer.rs` - The picker drawer (#447, #778): the bank's kind of sheet with compact cards in columns and a panel
  that reads about one; the amps' (`show_amps`), the cabinets' (`show_cabs`: the player's files, a `?` card, an `Open folder`
  card): where things stand, what a click does, what a card says. `View.drawer` holds the open one. How it is drawn is in
  `src/editor/drawer/`: `card.rs` (the cards, the niches, headings and lamps), `panel.rs` (the panel) and `tone.rs` (the
  glass with the meters and the tone curve)
- `src/guide.rs` - What the drawers say about each amp and built-in cabinet: group, words, sentence, meters, cabinets to
  try. Words only, no sound; read `notes/look.md` before editing it
- `src/bank.rs` - The effects bank (#272): the sheet that rises from the bottom of the window over the line
  (`ui::sheet`; `Sheet` is held by the editor's `View` as `effects`: one open at most, and opening it closes
  a plate and the other way round). A card for each effect but one, fourteen (the Gate is the line's first piece and
  has none), one row, each a miniature pedal at half size (`editor::paint_miniature` drawn through
  `ui::miniature`, a scaled layer that takes no clicks; captions, value tapes, Sync and the Wah's
  Auto button are left off it) with how many of it are in the chain under it, any number of times. A click on a card adds it in the gap the
  bank was opened from (and moves that gap on, so the next card follows it); a card dragged out opens a place in
  the nearest gap of the line (`Line::drop_target`) and lands there when it is let go over the line, over the
  sheet it goes back; the cross on a block (`Pedals::take_out`, `StoredChain::take_out`) opens the bank with a
  note that its settings are kept and an Undo. What plays: the audio plays the pedal on its own slot, so a
  second block of a kind, or one off its pedal's slot, is drawn, kept and saved but silent until #268's last
  piece; taking out a pedal on its own slot switches its parameter off (`Chain::order` puts the pedal back, so
  only its switch keeps it silent) and putting it in again brings the values and the switch back
  (kept by kind, `Memory`). The plus under the amps (`Chain::add_amp`) shows while the chain has fewer lanes than `MAX_AMPS` (two: the chain is limited to two amps, by the engineer's decision on #269 after four amps cost 7.8 to 9.0 % of a core at Gain 10, over the 8 % limit); the stack always draws both lanes, so today it only shows for a chain saved with one, and amp lanes have no cross yet (amp 1 never)
