# Look and style

Every plugin is drawn as a painted stompbox. Shapes, print and art are vector, drawn with egui's painter in
`crates/suite_common/src/ui/`. Lit surfaces (enclosure, knobs, screws) are rendered per pixel by a small
software renderer, `raster.rs`, and cached as textures; there are no image files.

- `theme.rs` - Colours, the three embedded fonts (`install`), text helpers. One paint colour per plugin,
  one per mini pedal of a rig (`PEDAL_PAINTS`), and `shade` for darker tones of a paint
- `widgets.rs` - `param_knob` (fluted knob, name, value on label tape; `param_knob_as` for a knob whose value is told in the terms of another parameter, `scroll_bar` for a line wider than the window; `param_knob_with` for another
  `KnobCap` and print colour), `panel_knob` (a knob on an amp head's panel: name above, value tape under,
  where there is room for one line of controls; `panel_knob_rect` is the room it takes),
  `nameplate_stepper` (a name on a plate with a chrome step button each side; `nameplate_stepper_sized` for print of another size), `nameplate_opener` (the name on a plate with one chrome button at its right, a chevron up, that opens a drawer: the amp's head, a cabinet's foot),
  `footswitch`, `led`,
  `small_footswitch`, `rig_led` and `param_switch` (the switch and LED of a rig, bound to an on/off
  parameter), `stepper` (label tape with a chrome button at each end, for picking one of many),
  `menu_stepper` (one whose tape drops a list open instead of stepping on) and `led_stepper` (the
  same on an LED display) with `drop_panel` and `drop_panel_with` (the plate of tape rows that
  list, the amp's preset banks, is picked from, with a foot of its own) and `type_into`
  (a name typed on a row or the foot of it, the places in the suite that take typed text; a space
  that arrives only as the space bar's key press is a space too),
  `level_meter_wide` (the level meter lying down, for a slim strip), `bare_param_knob` (a knob
  with no caption, for a slim strip), `beat_lamp_sized`,
  `chrome_button` (one such button alone, for an action such as Save), `crossfader` (a vertical
  slot with ticks on both sides and a chrome cap, for a parameter that is a balance between two
  things: 0 at the top, 1 at the bottom; drag the cap or the slot, Shift for fine, double-click
  for the default), `rocker` (the wah's heel-and-toe control: a tall slot with a ribbed chrome treadle,
  1 at the top and 0 at the bottom, dragged as the crossfader is),
  `cents_meter` (a row of lamps on label tape), `level_meter` (a column of ten lamps on label tape for a signal level, the
  lowest lit from -45 dBFS, the top one at full scale), `value_knob` and `value_switch` (a knob
  and a rig switch for a plain value that is not a parameter),
  `signal_lamp` (a small lamp with no switch, for what the sound is doing),
  `silk_frame`, `silk_label` (`print_label` for a caption in `INK` on metal), and `badge` (the Højte logo, H Ø J T E on a black plate: the Ø is a knob, its slash the pointer; its letters stand where `scripts/make_badge.py` puts them for `site/hojt.svg`)
- `frame.rs` - `pedal`: enclosure, screws, jack captions, tilted name band, model number, logo.
  A plugin describes itself with a `PedalStyle`. For a window with several enclosures: `rig`
  (the bare bench), `strip` (shallow enclosure with the jack captions, model number and logo of a pedal,
  and no name band), `slim_strip` (the amp's rack plate, a picture, `SLIM_STRIP_HEIGHT` high, for a rig whose controls are few:
  the logo with ♥ SUPPORT under it, no jacks and no model number) and `mini_pedal` (small enclosure with only a title), each
  mini pedal described by a `MiniStyle`; `coupler` and `patch_cable` carry the signal between them
- `sheet.rs` - the sheet that rises from below and the plus, the cross and the dashed place of a rig's chain
- `ring.rs` - `lamp_ring`: 32 lamps on a circle round a control, from the top clockwise, for a loop. A `Ring` says what burns: nothing, the first part filled (red while a loop is recorded) or a head with one dimmer lamp behind it (green playing, amber overdubbing). It is a display, never a control; the amp's looper stands its footswitch in it. The looper's three tracks are three round tabs (a lamp in the state's colour with the track's number, a brass ring on the selected one) on the plate's title line; the ring shows the selected track
- `learn.rs` - MIDI learn's hook on the controls (#479): the editor tells the knobs and `param_switch`es once a frame (`begin`) whether learn is on, which control waits for a controller and which have one, every one of them reports a click (learn on) or a right-click (bound) on itself and draws its ring (bright amber, 3 pt, 4 pt outside the cap, for the one that waits; a dim 1.5 pt one for a bound one while learn is on), and the editor reads what was asked with `finish`. A window that never calls `begin` is drawn and answers as before
- `plate.rs`, `icons.rs` - `plate` (a hardware plate in a layer above the window, closing on a click outside it or escape; the caller owns which is open) `icon_switch` (a drawing that opens a plate, with a lamp and a chrome switch where the thing can be on or off), and `amps_icon` (the mode icon of a rig that holds one amp or two: a silk frame titled Amps with two small amp-head drawings, the second lit with two amps, one click flipping the mode; a tall frame stacks the drawings and says "Add Amp 2"; `amps_glyphs` gives where the drawings stand)
- `version_link.rs` - `version_link`: which release or commit the build is (`suite_common::build_info`), in small mono print
  that opens its GitHub page. The amp has it at the right of its settings plate's title; the plugin's `build.rs` says what the build is
- `update_line.rs` - `update_line`: the one line of label tape that says a newer version is out ("0.4.0 IS OUT",
  an underlined DOWNLOAD that opens the page, OFF, and a cross), drawn from an `update::UpdateCheck`; nothing when there is
  nothing to say. It is mono 10 on the tape at `TAPE_TEXT`, dimmed until hovered: no new surface, never a pop-up. Each
  editor gives it a place of its own where no control, caption or art detail is under it: on a pedal between the jack
  captions (`UPDATE_LINE_AT`, 33 px down), on the amp's strip in the room between the icons' capsule and the output capsule, which
  starts left of the Width caption (`update_line_at`). Each editor has a test that it is drawn when a newer version is known and not when off or closed
- `audio_lamp.rs` - `audio_lamp` and `audio_lamp_left`: the red `signal_lamp` in a cream ring (so it is not taken for a footswitch's LED, which
  is the same red) with NO AUDIO under it (24 px down, size 15 in `SILK` drawn heavier on whole pixels so it reads at 1x; the amp's strip drops the caption below a zoom of 0.7 and keeps the lamp and its hover), drawn from a `ui::AudioNotice`
  (`AudioNotice::current()` reads the fork's `nih_standalone_audio_status()` through `notice_for`, a plain function of `HostAudio`
  that the tests reach without the standalone feature: `Some` only while the standalone runs on the dummy backend). The reason is
  the hover hint, never a pop-up; nothing is drawn with audio or in a DAW. The status is set before the window opens and does not
  change in it, so the lamp is still and asks for no repaint. Each editor gives it a place of its own where no art is under it:
  on a pedal over the model number in the lower left (`NO_AUDIO_AT`; lamp, caption and model number 18 px apart, caption and model
  number on one left edge, `MODEL_LEFT`; `make-art.py`'s `CLEAR` keeps the art out of that corner on the Pitch Shifter and the Bass
  Synth), the Drum Synth under its Mixer frame at the left with the caption beside the lamp (its Rock footswitch stands too close to the corner), the Glass Bells between its Sync and Reverb switches (a bell stands in each lower corner), on the amp's strip right of
  the settings icon (`AUDIO_LAMP`), where a click opens the Audio panel and the update line gives it room (and on the
  narrowest strips gives way to it, `update_line_fits`). Each editor has a test that it is drawn on the dummy and not otherwise
- `raster.rs` - Per-pixel lit surfaces (signed distance field + one fixed light): `box_image`, `knob_image`
  (a `KnobCap`: `Fluted`, the pedals' knob, `ChickenHead`, `CreamChickenHead`, `GoldTop`, `ChromeSkirt`), `screw_image`, and for the
  half stack `tolex_image` (`Tolex`), `grille_image` (`Grille`, cloth or mesh with the speakers behind it) and
  `plate_image` (`Plate`); `paint_*` cache them as textures. To look at them without a window:
  `RASTER_PREVIEW=out.raw cargo test -p suite_common --release preview -- --ignored`
- `artwork.rs` - Loads the PNGs of `assets/art/`, covers the top face with one, cuts it to the corners.
  Keep the middle of each picture clear for the controls, and keep it out from under every label
  (`CLEAR` in `make-art.py` leaves it out of the Pitch Shifter's and the Bass Synth's lamp corner). The pictures are compiled into each plugin, and
  `cargo xtask check-art` fails a bundle that does not carry its pictures: a plugin without its art was
  built from other sources than this checkout's. Made by `scripts/make-art.py`, a two-ink screen print
  (halftone, misregistration, paper dropout), or replaced by a painted or generated PNG at the same path.
  `paint_room` puts a picture of a room behind a rig `paint_contact_shadow` the shadow under a thing and `paint_reflection` a sprite's reflection (the amp's; `plugins/amp/notes/look.md`, The room)
- `hardware.rs` - Lit footswitch, indicator light, label tape, the paper of the name band
- `led.rs` - The built-in display: flat near-black glass with a hairline border and a faint lit top
  edge, and a readout in Plex Mono in cool white, capitals from the left, no dot grid and no glow
  (`led_display`, `led_width`, `LED_HEIGHT`, and the `tuner_display` on it, with a needle of
  17 thin lamps, green when in tune; the amp's tempo display
  is one too). Readouts are capitals from the left
- `art.rs` - `Motif`: what is painted on a mini pedal under its controls
- `amp.rs` - The half stack of a rig: `amp_head` (handle, tolex, grille with piping and a stripe if it has
  them, panel with a printed line if it has one, jewel pilot lamp lit or not; `head_faces` says where its faces go)
  and `cabinet` (tolex, chrome or steel `Corners` if it has them, piping if it has it, control plate, grille
  with the `Speakers` behind it, set high or in the middle; `cab_faces` says where its faces go), each described
  by a `HeadStyle` or `CabStyle` and returning the faces the controls go on. `mounted_plate` is a plate with a
  screw in each corner, for a small plate of the caller's (the cabinet's jack plate)

Controls are placed at fixed positions relative to the window's top left corner. Knobs: drag up and
down, Shift for fine steps, double-click for the default.

An editor's update runs with every frame, but the window is painted only on input, when the host
changes a parameter, in the first second after it opens, and when the editor asks with
`request_repaint` (or `request_repaint_after`). Anything an editor shows that changes on its own
(meters, lamps, the tuner, a gliding pedal, a file read in the background) asks for a repaint when
it changes, in the frame that draws it, and only then: painting every frame costs a good part of a core

## Style guide

Every plugin, existing and new, follows these. Copy `plugins/pitch_shifter/src/editor.rs` (few
controls, portrait) or `plugins/drums/src/editor.rs` (many controls, landscape) as the starting point.

- **One pedal per plugin.** The whole window is one enclosure from `ui::pedal`. No panels, tabs,
  menus or default egui widgets on top of it
- **Plates and sheets** (the rule of the Guitar Amp's rig, #259, for any rig): configuration that
  is not on show at all times is a hardware plate that opens from an icon or a display and drops
  under it (`ui::plate`, `ui::icon_switch`), or a sheet that rises from below (the amp's effects
  bank, `ui::sheet`: a handle on its top edge, closing on a click outside, escape or its handle, with
  `ui::plus_button` in a gap of the line that opens it, `ui::cross_button` on a block that takes it out
  and `ui::dashed_frame` for the place a dragged card will land in; the amp's `bank.rs`; its cards
  are miniatures of the real pedals, painted at full size into `ui::miniature`'s scaled layer, which
  answers no clicks, with their captions and value tapes left off; the amp's picker drawer, `editor/drawer.rs`, is the same sheet read
  first (#778): compact cards in headed columns, outlined in brass for what plays, and a large panel at the right that reads
  about the card under the pointer, else the one playing. A card is a name and two or three words, with a miniature on a
  light backing for an amp or a built-in guitar cabinet; the amp's own cabinet, full range and the player's files have none,
  and `Open folder` is drawn as a button. With two amps a brass disc with `1` or `2` marks what each plays (the amp's own
  cabinet marks the drawer's lane alone). The sheet stays open after a click, and only the player's files scroll, by the
  wheel, a row at a time. Its words, sentences, note and axis labels are `mono` (IBM Plex Mono) on the dark metal, its
  names and headings the display face). No other pop-ups, no menus or dropdowns, no widgets of egui's own. A
  plate keeps the amp's plate look: a dark plate with a chrome edge, label-tape rows, steppers
  and lit lamps. One is open at a time; it closes on a click outside it, on escape, or on its
  icon
- **Paint:** each plugin has its own saturated paint colour, a `PAINT_*` constant in `theme.rs`.
  Taken: orange (Pitch Shifter), teal (Drum Synth), oxblood red (Guitar Amp), cobalt (Bass Synth),
  plum (Shimmer Pad), pine green (Glass Bells). A new one must be clearly different from those
  and dark enough for cream print to read on it; it goes in `PLUGIN_PAINTS`, where a test holds it to both
- **Print on the paint is always `SILK` (cream).** Black is only for knobs, label tape and the logo plate.
  The one exception is the half stack of a rig (`amp.rs`): head and cabinet are covered, not painted (tolex,
  grille cloth or mesh, plates instead of powder coat), and print on a plate is the `print` of its style:
  `SILK` on a dark plate, `INK` on metal. Each amp has a head of its own and the cabinet looks as the
  cabinet that plays, all from `plugins/amp/src/looks.rs`
  The one other thing on paint is the second coat of a mini pedal's art, in `shade`s of its own paint.
  `BRAND_ORANGE` is only the pointer in the logo
- **The badge** spells Højte in one row, H Ø J T E, on a black plate (65.5 by 30.8 at 22 px of letter, so
  `BADGE_WIDTH` sizes wide and 1.4 high) with a cream silk frame and a 3 px shadow. The letters are Bebas Neue's
  own; the Ø is a ring as high as the capitals with the orange pointer slash across it at -55 degrees. Spacing is
  by rule, not by eye: H, J, T and E stand 1.1 px (at 22 px) apart ink to ink, the ring twice that from H's stem
  and from J's hook, the whole line centred. `scripts/make_badge.py` holds the rules and writes
  `site/hojt.svg`, the favicon and the social and touch images (`--png`); `badge` in `widgets.rs` prints the same
  positions, and `scripts/make-icon.py` draws the installer icons from them. Change the rules in the script,
  run it, copy the new letter origins into `badge`
- **♥ SUPPORT** (`ui::support`, `support.rs`) is small print by the badge that opens `SUPPORT_URL`, the Ko-fi page:
  a drawn heart and SUPPORT in `display` 12, in the print's own ink (`SILK`; the amp strip's light print on its
  strip), brighter and underlined under the pointer, a pointing hand over it. Never a key, a lamp or a tape: it
  must not read as a setting of the pedal. `ui::pedal` prints it 6 px over the badge on the badge's right edge
  (`SupportAt::OverLogo`), or 5 px under it, 4 px in from that edge to clear the corner screw, where a control
  stands over the badge (`SupportAt::UnderLogo`, the Drums' Choke); `slim_strip` prints it centred under its
  logo, the pair centred on the strip's line. Each editor's `test_support_stands_clear_of_everything_else` holds it apart from the rest of the window
- **Fonts, by role:** `display` (Bebas Neue) for every caption, in capitals; `model` (Bowlby One SC)
  only for the name on the band; `mono` (IBM Plex Mono) only for values on label tape (and for the small print and sentences of the amp's picker drawer)
- **Top to bottom:** jack captions, knobs, name band, footswitches. Model number bottom left and
  the logo badge bottom right come from `ui::pedal` and stay there
- **Knobs:** every continuous parameter is a `param_knob`. Radius about 48 for the one main control,
  about 30 for normal ones, about 19 for a row of secondary ones inside a `silk_frame` with a title.
  The value is always shown on label tape under the name, formatted by the parameter itself.
  The one exception is an amp head's panel (`panel_knob`): one line of knobs, the name above, the tape under
- **Footswitches:** every on/off or pick-one-of-few parameter is a `footswitch` with an `led` above
  it (lit = on or selected) and, when there are several, a `silk_label` below
- **Name band:** the plugin's plain name (what it does, two short words), with an `Ornament` that
  hints at it. Add a new `Ornament` variant in `frame.rs` for a new plugin
- **Model number:** two letters from the name and a number, like `PS-10`, `DS-2` and `BA-1`.
  It is print, not the version, and does not change with releases
- **Jack captions** say what really goes in and out (`In`, `MIDI In`, `Stereo Out`)
- **Window size:** fixed, sized to the controls. Portrait about 400 wide for up to four controls,
  landscape about 660 wide for more. The one exception is a rig whose line the player builds (the
  Guitar Amp, #270): its window is dragged to any size, the line is scaled to fit it between the
  zoom that reads and full size, and scrolled sideways below that
- **Clean factory paint:** no wear or dirt. Surfaces are lit, not flat: powder-coat flake, bevels, brushed and knurled metal come from `ui/raster.rs`, never from image files
- **New shared pieces go in `suite_common::ui`,** not in a plugin's editor, so every plugin gets them
- **Rigs** (a window of several pedals, as the Guitar Amp has): the rules for the strip, the stack, mini pedals, pedal art, the signal line (blocks of one width, a scaled and scrolled window), signal lamps, presets, file choices and the tuner are in `plugins/amp/notes/look.md`, "Look: the rig". Read them before drawing a second rig

After changing an editor, run it standalone (see `CLAUDE.md`, Build Commands) and look at it before bundling.

Each editor also has a snapshot test (`suite_common::ui::snapshot`), which draws it off screen with
every parameter at its default and compares the picture with `plugins/<name>/tests/snapshots/editor.png`
(the amp has `tuner.png`, `preset_menu.png`, `metronome.png`, `settings.png` and `audio_panel.png`, each a plate open, too). After changing an editor:

- Run its tests (`cargo test -p <name> editor`). A change of look fails them and leaves
  `<scene>.new.png` and `<scene>.diff.png` beside the reference: open both and look
- Accept it with `scripts/update-snapshots.sh <name>` (every snapshot of the plugin, never a filtered run), and only after looking at the
  new picture. A pull request that changes a reference says why; its diff shows the before and after
- The references are drawn on Linux with Mesa's software Vulkan driver (`mesa-vulkan-drivers`), and
  the tests are only built there: on Windows their wgpu does not build beside nih-plug. A tolerance
  (`SnapshotOptions`) is raised per test when it must be, never for all
- Anything that moves on its own (meters, lamps, the tuner) is drawn at rest, or from a fixed input
