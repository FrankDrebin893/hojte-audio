# The look of the rig

Moved unchanged from `plugins/amp/CLAUDE.md` (issue 370); the router there says when to read it. Read it before editing the files it names.

## Look: the rig

The style guide (`crates/suite_common/src/ui/STYLE.md`) applies; these are the rules for a window of several pedals, which only the amp has.

- **Rigs:** a plugin made of several components (the Guitar Amp) is the one exception to one
  pedal per plugin. Its window is a `rig`: a `slim_strip` across the top, the picture of a
  dark oxblood rack plate from edge to edge with the logo at its right end and the plugin's own controls on it (no jack captions, model number or name band); and under it one line in signal
  order: the gate, the pedals in front of the amp, the stack (two lanes, a head
  with its cabinet each) on a console against the wall, the pedals behind the cabinet. The pedals stand on the floor in front
  of the console, in one row under the amps. Each mini pedal has a paint of its own. On mini
  pedals the switches are `small_footswitch` and the LEDs `rig_led` (an unlit `led` disappears
  on dark paint), above the switch. A mini pedal holds two knobs of radius 24 side by
  side or two of radius 17 on a diagonal, three of radius 17 in a triangle, (the EQ) four of radius 15 in two rows, or (the Wah) the rocker with two knobs of radius 12 (`WAH_KNOB_RADIUS`) beside it. Everything else in this guide applies
- **What stands where on the strip**, in four dark glass capsules: at the left what comes in (the
  input meter, Input), then what is picked (the preset display, which is the tuner's display while
  tuning), in the middle the icons (metronome, looper, tuner, settings), and right of them what goes
  out (Width, Output, the output meter, Clip). The signal runs left to right along the window.
  Save is on the preset plate and On is nowhere in the window (**The strip is slim**, below).
  Nothing on the strip overlaps (a test holds it)
- **The stack is one lane or two** (#177, #474), side by side on the console (**The room**, below): each lane is a
  head (`LANE_HEAD_WIDTH`) with the cabinet that plays through that amp at its right (`LANE_CAB_WIDTH`). With one amp its lane
  stands alone in the middle of the console, with no empty slot drawn. Amp 2's dials, cabinet and Blend keep their values
  while hidden. The cabinet has no control plate: its choice is a nameplate at its foot (a `nameplate_opener` on
  brushed chrome: the name and one chrome button at its right, #448), and a double-click on the cabinet, or that button,
  opens the cabinets' drawer (below). The first lane's drawer offers the amp's own, the built-in cabinets and the
  files; the second's its own and the built-in ones (`cabinet2`, never a file)
- **The mixer** (`editor/mix.rs`) is one row on the panel in the console's front, `MIX_BAR_WIDTH` wide, in groups with
  engraved lines between them, left to right: `Amps` (`ui::amps_icon`, two small heads, one or two lit; one click
  switches `amp2_on`; with one amp also `Add Amp 2`), with two amps `Blend`, a `crossfader` from Amp 1 to Amp 2, then `Mic`,
  `Res`, the `Mic Type` stepper and the `Cabs` switch with its LED. Mic, Res, Mic Type and Cabs act on both
  amps' cabinets. The second amp has no `On` of its own, the Amps icon is it
- **Head and cabinet:** each amp has a head of its own (`looks.rs`, drawn by `ui::amp_head`),
  which changes the moment another amp is picked:

  | Amp | Covering | Grille | Panel, print | Knobs | Piping |
  |-----|----------|--------|--------------|-------|--------|
  | Clear | ivory, smooth | wheat cloth with a fine gold thread | brushed chrome, ink | chrome skirt | none |
  | Glow | lacquered tweed | oxblood-brown cloth, a gold stripe across it | dark wood, cream | cream chicken-head | none |
  | Roar | black levant | salt-and-pepper basketweave | brushed brass, ink | gold top | white |
  | Thunder | black bronco | perforated steel | black anodised, cream, one red line | black fluted | red |
  | Song | deep blue smooth | salt-and-pepper cloth | brushed brass, ink | black chicken-head | silver |
  | Rumble | dark green bronco | black felt | dark wood, cream | gold top | none |
  | Flat (#563) | light grey powder-coated steel | silver, horizontal slots | black brushed, white | chrome skirt | none |
  | Velvet (#563) | deep teal smooth | dark chocolate cloth, brass nameplate | rosewood, cream | cream chicken-head | none |

  | Pocket (#564) | sage green, ivory corners | oatmeal cloth, ivory nameplate | cream lacquer, dark | gold top | none |
  | Solid (#564) | graphite hammertone | black perforated metal, steel nameplate | black, orange | black fluted | none |
  | Bloom | deep purple levant, rose gold corners | purple cloth with a rose gold thread | brushed rose gold, dark plum | machined dark | rose gold |

  (Flat, Velvet, Pocket and Solid have pictures and baked layouts since #565. The pictures are the look: Flat is light grey powder-coated steel with a slotted silver grille, a black panel, a white-on-black nameplate and a green lamp; Velvet deep teal with a dark chocolate cloth, a brass nameplate, a rosewood panel and an amber lamp; Pocket sage green with ivory corners, an oatmeal cloth, a cream panel and a red lamp; Solid graphite with a black perforated grille, a steel nameplate, a black panel with orange print and an orange lamp. The covering, cloth and panel colours in `looks.rs` (burgundy, warm red, slate and the rest) are not what the pictures show: they are the values the code-drawn fallback and the tests that keep looks apart use, and the table rows above say what the pictures show.)

  (Bloom is purple with one metal: a purple cloth with a rose gold thread in every eighth row, and brushed rose gold for the
  panel, the nameplate, the piping, the corners and the handle's ends. Purple is the front and not only the edges: a grey
  cloth and a chrome panel in a purple box were turned down as "a big grey box with purple edges". The captions are the
  suite's Bebas Neue in dark plum, the names Marcellus; the cabinet has its plate at the foot, under two speakers seen
  through the cloth. Both pictures are rendered in 3D by `scripts/bloom-art.py`, which names the places that `baked_layout`
  has too; change the script and render them again, never paint on the PNGs. The cabinet's picture is square, as the lane
  shows it, so its speakers are round. A rose light comes up behind the cloth of the head as it is played, and the
  cabinet's cloth moves a little: of any cabinet's picture only the cloth (`pictured_grille`), since a bright rim is seen to jump.)

  (No amp is drawn by code today. A head without a picture still can be: it has the pictures' proportions, `GRILLE_HEIGHT`
  of it grille and the rest panel, its dials in an even row from the jack to the lamp (`editor::lane_dials`), and the
  drawer's miniature gets its knobs and nameplate from `drawer::paint_amp`.)

  The amp is picked from a drawer (#447, below): a double-click on the head opens it, and the
  `nameplate_opener` in the middle of the grille, its name on a plate of the panel's metal with one
  chrome button at its right, opens it with a single click. The panel holds, left to right, the input
  jack the cable from the pedals goes into, the six dials in the amp's cap, and the jewel pilot lamp. On a head with a
  picture (`baked_layout`) the `In`, the captions and the lamp, always lit, are in the picture: the code draws the jack
  over the picture's, the caps (`panel_knob_bare`, at the picture's own `knob_radius`, no scale and no value tape) and a glow
  over the lamp that follows the sound while the amp is On. Its nameplate and its own cabinet's `OWN` are in the pictures too,
  without the chrome button: a click on the head's plate, or a double-click anywhere on either, opens the drawer. On a head drawn by code the dials are `panel_knob`s (radius 15, `LANE_DIAL_RADIUS`, caption
  above, value tape under, in the panel's print), the jack has its `In` caption, and the lamp is lit while the amp is On. Tests hold every scale, caption and
  tape on the panel and apart, and the nameplate's buttons on the grille under the handle.

  The cabinet (`ui::cabinet`) looks as the cabinet that plays, and changes the moment another
  is picked (`looks::cab_look`, from the cabinet choice, the amp and what the loader says of
  the choice):

  | What plays | Covering | Grille | Speakers | Piping, corners |
  |------------|----------|--------|----------|-----------------|
  | `OWN`, Clear | ivory, smooth | wheat cloth | one 12" | none |
  | `OWN`, Glow | lacquered tweed | oxblood-brown cloth | two 12" | none |
  | `OWN`, Roar | black levant | basketweave | four 12" | white piping, chrome corners |
  | `OWN`, Thunder | black bronco | perforated steel | four 12" | steel corners |
  | `OWN`, Song | deep blue smooth | salt-and-pepper cloth | two 12" | silver piping |
  | `OWN`, Rumble | dark green bronco | black felt | four 12" | none |
  | `OWN`, Flat | light grey steel | silver slotted grille (vertical slots) | one 12" | none |
  | `OWN`, Velvet | deep teal smooth | dark chocolate cloth | one 15" | none |
  | `OWN`, Pocket | sage green, ivory corners | oatmeal cloth | one 8", set high (the picture shows one large speaker, centred) | none |
  | `OWN`, Solid | graphite hammertone | black perforated metal | two 10" (`Speakers::Two10`, #564; the picture shows no speaker shapes) | none |
  | `OWN`, Bloom | deep purple levant | purple cloth with a rose gold thread | two 12" | rose gold piping and corners |
  | `1X10 SMALL` | tan, smooth | wheat cloth | one 10", set high | none |
  | `1X12 OPEN` | cream levant | silver cloth | one 12" | none |
  | `2X12 OPEN` | grey levant | silver cloth | two 12" | none |
  | `4X10 CRISP` | black, smooth | silver cloth | four 10" | none |
  | `4X12 MID` | black levant | basketweave | four 12" | white piping |
  | `4X12 TIGHT` | black bronco | perforated steel | four 12" | none |
  | `1X15 DEEP` | navy levant | black felt | one 15" | none |
  | `1X8 TINY` | walnut tweed | faded brown cloth | one 8", set high | none |
  | `2X12 PUNCH` | green bronco | basketweave | two 12" | none |
  | `4X12 HEAVY` | black, smooth | dark felt | four 12" | none |
  | `1X12 CLEAR` | pale blue, smooth | salt-and-pepper cloth | one 12" | none |
  | `1X10 SNAP` | red levant | salt-and-pepper cloth | one 10", set high | none |
  | `2X12 CHIME` | pale tweed | silver cloth | two 12" | none |
  | `FULL RANGE` | grey, smooth | perforated steel | one 12" | none |
  | `1X12 SEAL` | black smooth | charcoal cloth | one 12" | grey-mauve corners |
  | `2X12 VINT` | oxblood-brown | aged wheat cloth, fine gold thread | two 12" | dark wood strip along the top |
  | `1X12 HUSH` | charcoal-grey felt-like | dark foam-textured grille | one 12" | dark corners |
  | a WAV file | charcoal, smooth | grey felt | one 12", a shadow behind the felt | none |

  A choice shown with `?` (missing, or a built-in cabinet of another build) or a file shown
  with `!` (unusable) plays the amp's own cabinet and shows its look. Switching the cabinet off
  does not change the look: its LED says so. A new built-in cabinet needs a look in
  `SPEAKER_CABS` (a test walks `SPEAKERS`), and no two built-in looks share covering, grille
  and speakers (the last three, from #562, have pictures since #565: `1X12 SEAL` black with grey-mauve corners, `2X12 VINT` oxblood with a wheat cloth and a wood strip along the top, `1X12 HUSH` charcoal felt with a dark foam grille, none with a nameplate: the editor draws the name). Every cabinet is the same size (a lane's, `LANE_CAB_WIDTH` wide and
  as tall as the lane); its controls are not on it but on its lane's head and the mixer's panel
  (above)
- **Pedal art:** every mini pedal has its own `PAINT_*` and its own `Motif`, all on one theme
  per rig (the Guitar Amp: northern weather and nature). Two coats and a print: a large motif
  in darker tones of the pedal's paint (`theme::shade`) that may run under the controls, with
  no fine detail under a caption, and a few `SILK` lines (2 px) and dots only in the clear
  paint beside the controls. The art keeps 5 px of plain paint to the edge of the face. No
  letters, numbers or cream triangles in it, and nothing that moves. A new paint goes in
  `PEDAL_PAINTS`, where tests hold it to cream print reading on it and to being clearly apart
  from the others; a new motif is drawn in `art.rs` for the layout of its pedal
- **The signal line** (#270, replacing "equal pedals, one row, 3204 px wide"): every block of the
  chain is a pedal `PEDAL_WIDTH` (180 px) wide and `GAP` (20 px) from the next, in signal order
  from the left: the gate that is always first, the blocks in front of the amps, the
  gap where the stack is in the order (`STACK_WIDTH`, 64 px: the stack itself stands on the console above), the blocks
  behind the cabinets. The line is as wide as its blocks (2684 px for the gate and twelve pedals. No saved
  value holds a width, so a project from before opens as that line) and is never stretched. A block draws from its own parameters where it
  stands on its pedal's slot and from its slot's `slot<n>_*` parameters otherwise (`editor::Src`:
  a slot's knob is told in the terms of the pedal's own parameter, at the same position), each
  kind with its own paint, art and size (a pair, a trio, a diagonal pair, the EQ's four, the
  wah's rocker, the delay's Sync); a duplicate looks as the original. A pedal with two knobs is
  either a pair side by side (radius 24) or on a diagonal (`SLIM_LED`, `SLIM_KNOBS`,
  `SLIM_SWITCH`): the LED where a trio's upper left knob is, the two radius-17 knobs upper right
  and lower left, as far from the middle as a pair's. The narrow motifs (`art.rs`, `NARROW_ART`)
  stand in the middle of the wider face and their paint runs out to both edges. In a row the
  LEDs and switches line up
- **The window scales and scrolls the line** (#270, replacing "fixed window size"): the layer is
  the line's width (not under `STRIP_MIN_WIDTH`, 2600) by 1064 (`WINDOW_HEIGHT`), and the window's zoom is the one
  that fits it wide and high, between 0.45 (`MIN_ZOOM`, the least that reads) and 1.0. Where
  0.45 does not fit the line the window shows part of it and the wheel over the line or the bar
  along the foot (`ui::scroll_bar`) scrolls it; the strip stays and stretches with the window,
  its right end and middle following the edges. No proportions are locked on the corner drag.
  Nothing wider than 8192 px is made: the strip is one picture (`artwork::RACK_STRIP`), stretched
  to the window. Tests hold the zoom, the scroll, the strip at its
  narrowest and widest, and snapshots show the line short, small, large, sixteen blocks and
  scrolled
- **The Wah's rocker:** the one control that is neither a knob nor a switch, `ui::rocker` (a
  variant of the crossfader: a tall slot with a ribbed chrome treadle, ticks both sides, the
  heel at the bottom and the toe at the top, drag the cap or the slot, Shift for fine,
  double-click for the default). It is the pedal's middle, with Bite over Sens in a column on
  the left, the LED, the rocker's value on tape and the Auto push button (a `chrome_button`
  with a `rig_led` above and a caption under, like the Delay's Sync) on the right. Toe, Heel
  and the rocker's caption (Rocker, and Rest while Auto is on) are `silk_label`s; the tape says
  the value as the parameter does. The look was picked out of three on #242 (a treadle in
  perspective, this slider, a face dial)
- **A line that can be rearranged:** a block is moved by dragging it by its title, across the amps too (the gate and the stack are fixed; a block keeps its slot, and its values with it)
  (`title_grip`); while it is held it is drawn `lifted` and last, the others glide to make
  room, and it lands in the nearest place it may have. No arrows, menus or lists. A pedal
  that cannot be moved has no grip
- **The room** (2026-12, replacing the flat wall, the thin shelf and the mixer that hung under it): the rig stands
  before one lit backdrop, a picture (`artwork::AMP_ROOM`, 3600 by 1900) that `scripts/amp-room.py` renders in 3D and
  `ui::artwork::paint_room` puts behind everything: a plain cream plaster wall, a long walnut console before it, and
  matt charcoal under the pedals. The strip's plate comes from the same script. These hold:
  - The amps stand on a surface with depth, never on the edge of a board: the console's top is seen from a little
    above, 16 points behind their feet and 15 before. `stands_on_the_console` throws their shadow on the wall and on
    the top (`paint_contact_shadow`: egui's `Shadow` leaves dark lines at the corners of a thing flatter than its blur), and `paint_reflection` a faint reflection in the lacquer. A pedal throws its own on the floor
  - The mixer's controls (`mix_plate`) are on the panel in the console's front, which is in the picture; the editor
    draws only the controls and the engraved lines between the groups, no plates of its own
  - It is a backdrop for the rig and not somebody's living room: no window, no lamps, no skirting, no floorboards
  - The wall's colour goes with the strip's red, which is the one strong colour of the window. Green fought it
  - Under the pedals is one even dark surface with no line that runs into the distance. The pedals are seen from
    straight above, and floated over boards that were seen from the front
  - The light comes from the upper left, so every shadow falls right and down and none stands above what throws it.
    The wall is bright, never a basement: an earlier dark one was turned down for that
  - The picture is drawn at its own size with its middle over the window's, so the console stays under the amps at
    every width; wider, the wall and ground go on as their own reflection (`room_tiles`), and a window higher than
    the picture fades into the charcoal's own colour. Nothing but even wall and ground may be in its outer 380 points
    (`ROOM_MARGIN`): no object, no blotch, which would be seen twice. The script evens the light
    there (`even_ends`) and `paint_room` lays one shade over the whole window from where they begin
  - A picture that stands in the room is cut to its own edge: black left round a pedal's corners or a handle's ends
    was hidden by a dark wall and shows on this one. Look at a new one on a light ground
  - The places in the script and the ones in `editor.rs` (`STACK_TOP`, `LANE_HEIGHT`, `TOP_BOARD_HEIGHT`,
    `PANEL_GAP`, `MIX_BAR_*`, `CONSOLE_FOOT`) are the same places: move one, render the room again
  - After a change, `LOOK_OUT=/tmp/look cargo test -p amp --lib look_shots -- --ignored` draws the window with light and
    dark amps, one and two, and in every shape a window has. Look at them all
- **The signal between the pieces:** a `coupler` between two pedals that stand side by side. The other cables are
  seen only where they would be (`hidden_cables`): from the last pedal in front of the amps up under the console and
  from under it down to the first pedal behind the cabinets, both in the gap in the middle of the pedals, and up
  from behind the console into each head's input jack. Where that gap is not in front of the console (a long line
  scrolled aside) the cable runs along the floor to it. They follow a pedal that is dragged; a pedal that is held has
  no couplers. Never a cable across the wall or over the furniture, but for the
  short lead from a head to the cabinet beside it
- **An order is never a parameter.** Keep it in a `#[persist]` field, as ids, like a preset
  or a file choice
- **The strip is slim** (`ui::slim_strip`, `SLIM_STRIP_HEIGHT`, picked as A "Signal Line" on #261): the rack
  plate with the logo and ♥ SUPPORT, no model number and no name band. What is on it stands on one line (`STRIP_Y`), in groups: from the left the input
  (meter with its caption over it, the Input gain beside it), the preset display; in the
  middle the metronome, looper, tuner and settings icons; from the right the output (the Width knob with
  its `Width` caption left of it on the line, the Output knob, meter with its caption, Clip lamp),
  the logo. Under the logo `slim_strip` prints the
  suite's ♥ SUPPORT (`ui::support`, opens the Ko-fi page), the pair centred on the line (`slim_print`,
  `SUPPORT_HEIGHT`; `test_the_logo_and_support_are_centred_on_the_line`), which `test_support_stands_clear_of_everything_else`
  holds clear of the rest of the window. Its knobs are `bare_param_knob_compact`s; the
  Input and Output knobs have no caption (the meter's caption names the pair, the name and value
  show as a hint), Width has its own (#612: `WIDTH_KNOB`, `WIDTH_CAPTION`, in the output capsule,
  which starts at `OUTPUT_LEFT`). The icons stand `ICON_PITCH` (124 since #612, 160 before) apart,
  centred between the preset display and `OUTPUT_LEFT`, so the update line keeps its room on the
  narrowest strip. **On is not on it:** the `bypass` parameter and `make_bypass()` stay for the
  host, nothing in the editor sets it (a rules test holds that). Tests hold that nothing on the
  strip overlaps, that all of it is on the face, and that the plates open under it. The input
  gain moved here from the Gate pedal, which is a pair of knobs now
- **Level meters:** a signal level (the amp's input and output) is a `level_meter_wide`, a row
  of lamps on label tape with a `silk_label` caption over it, on the strip. Same atomics and repaint rule as the signal lamps
- **The Delay's Sync:** the one on/off of the rig that is not a stomp switch. A second
  `small_footswitch` beside the On switch runs off the face, so Sync is a `chrome_button` with
  a `rig_led` above it and its `silk_label` above that, right of the Mix knob where the Gate
  has its lamp (#145). While it is lit the Time knob, in the same place, picks Delay Note and
  its tape shows the note
- **The Delay's Tap (#660):** a `chrome_button` and a `silk_label` above it, right of the footswitch (`TAP_BUTTON`,
  `TAP_CAPTION`), on the face where the More plate's foot (`MORE_PLATE_BOTTOM`) leaves it clear, so it is there with the
  plate open or shut. Its taps are `View::delay_taps`, a `TapTempo` of their own (the metronome's `beat.taps` is not
  touched); two taps write the Time knob (a slot's `k1`, normalized through `delay_time`) with `delay::tapped_time_ms`:
  the quarter note, or with Sync on the chosen note, halved into the knob's range. No parameter, no stored tempo
- **The Tremolo's Sync (#604):** the same stack on the slim face, in the lower right at the x of
  the first knob (`TREM_SYNC_CAPTION`, `_LED`, `_BUTTON` at the Delay's heights), drawn for the pedal
  and for a duplicate, not in the line's miniature. Lit, the Rate knob picks Tremolo Note
- **Signal lamps:** a light that follows the sound and not a switch (gate open, output clipping)
  is a `signal_lamp`, with a `silk_label` of size 13 centred 18 px under it, placed beside the
  control it belongs to. An LED above or beside a switch only ever says that the switch is on.
  Lamps are read from atomics the audio thread writes once per block; the editor asks for a
  repaint only when one changes, 20 times a second at most
- **The sound bank's LED display:** the preset display and the foot's name display are built-in
  LED displays (`suite_common::ui::led`): flat dark glass with a crisp white Plex Mono readout,
  no dot grid. It is `LED_HEIGHT` high and `led_width(chars)` wide: the strip's holds
  `PRESET_CHARS` characters (two are the marker's), the foot's `FOOT_CHARS`. The
  text is capitals from the left, so a name being typed grows to the right, with the `_` caret
  after it; what does not fit is cut. The font has every letter a name can hold. The
  tuner's display is the same glass
- **Pick one of many (presets):** the preset display is one click target that opens the preset
  plate (`drop_panel_with`: the banks and presets, a foot with the name display, Folder and Save).
  #705: the plate's letters are 18 pt, its rows 30 high and its columns 220 and 320 wide, measured so
  16 and 24 of the widest capitals fit; the looper plate (1.25x) and the rec preset picker (same panel)
  grew with it. There are no step arrows on it. A trailing `*` on the display means a control was moved since
  loading. Names have at most 15 characters and are our own words. While the tuner is on the
  display is the tuner's and opens nothing
- **Plates and the sheet** (#259, replacing "a list that drops open is for the preset banks and
  nothing else"): configuration that is not on show at all times is a **hardware plate** that
  opens from an icon or a display on the strip and drops under it (`ui::plate`; `drop_panel_with`
  for the preset plate), or a **sheet** that rises from below (the drawers of pedals, amps and
  cabinets, next). No other pop-ups, no dropdowns, and no widget of egui's own. A plate keeps the
  amp's plate look: dark with a chrome edge, label tape rows, steppers, lit lamps; its title is
  a `silk_label`. **One is open at a time:** `View.plate` is one field, so opening one closes
  the other (a test clicks through them). It closes on a click outside it (the icon or display
  that opens it is not outside: its click closes it, as Escape does), and while a name is typed on
  it escape drops the name first. It is drawn after everything else in the window, in a
  foreground layer, so nothing behind it answers a click while it is open, and it is kept inside
  the window. The four plates: presets (under the display, a row of columns of tape rows
  that show ten rows at a time with a chrome bar and the wheel), the metronome's (tempo, tap,
  sound, meter, click out, volume, Sync; its switch with a lamp that flashes on the beat is on
  the strip beside the icon), the looper's (a footswitch in a ring of lamps, Stop, Clear, Level; see DESIGN.md, Looper) and the settings' (the cabinet files, picked as on the head, and in
  the standalone program the machine's audio with Apply, MIDI learn and Cancel, three chrome buttons 110 points apart: the audio's choice opens with
  the plate and is let go when it closes; MIDI learn closes it and rings the knob that waits for a controller, #479). Icons are `ui::icon_switch`: a drawing, and where the
  thing can be on or off a lamp and a chrome switch; the tuner's is its switch
- **The pedals' drawer** (`bank.rs`, drawn by `editor/drawer/pedals.rs`; the effects bank of #272 and #445 until it got
  the amps' and cabinets' layout): the same sheet, cards and panel as the drawers below, titled `PEDALS`. Columns
  `Dirt`, `Shape`, `Movement`, `Space` (`guide::Use`), four cards to a column; a group with more goes on in a column
  beside it, and two groups stand further apart than two columns of one. As pedals come the cards get narrower, and when that would leave them under 230 points they get lower
  instead, up to seven to a column (`bank::Grid`; the panel keeps its room, and the 28 pedals planned fit in five
  columns: `pedals-planned.png` of `look_drawers` shows them). A card is a miniature pedal on the floor (`editor::paint_miniature` in `ui::miniature`: paint, art, LED,
  knobs at mid travel and footswitch), the name and two or three words, and a lamp for each one of the kind in the
  chain, lit when it is switched on. The panel has the pedal large with its dials named (`editor::paint_portrait`), how
  it stands in the chain, a sentence, what each dial and the More side does, and on the glass what it does to a sound
  (`trace.rs`, which picture is the pedal's `guide::Shows`). Against the sound without the pedal: the shape of a held
  note, with the three meters, for the Dirt group, and without them for the Pitch; the level of a note as it rings for
  the Comp, the Tremolo, the Delay and the Reverb. Against the pedal itself: the tone at both ends of the dials' travel
  for the EQ and the Wah, and at two moments for the Phaser, the Chorus and the Flanger
  - Three ways in: the plus in a gap (a click on a card **adds** there), the cross on a pedal (the same, with a note
    and Undo), and the chevron on a pedal's other corner or a double-click on its title (a click on a card **puts that
    pedal in its place**, `StoredChain::swap`, and the next click the next one; the pedal being swapped has the 2 px
    brass line on the board and on its card). A card can be dragged into any gap either way. A press in the first 0.4 s
    (`bank::SETTLED_S`) does nothing on a card: it is the second half of a double-click on what opened the drawer. What is picked comes in
    switched on, with the settings it had last, or as it comes
  - **The rig slides up** by `bank::lift` while the drawer is open, behind the strip, so the whole of every pedal stands
    over the sheet and can be played with there: a click on the pedals' row is not a click outside. In a window so high
    that there is room for both nothing moves. Whatever finds a place on the board from the window's own points has to
    take the lift off (`board::board` gets its window already moved)
- **The drawers, read first** (#447, #448, #778, `editor/drawer.rs`; its cards, panel and tone display in `editor/drawer/`): a
  sheet that rises from below (its look: `STYLE.md`, "A sheet, in detail"), `SHEET_HEIGHT` 576 points
  (the first lane's head stays in view above it), titled `AMPS` or `CABINETS` with a note naming the lane and Close. Compact
  cards in columns at the left, a large **panel** beside them in the rest of the sheet (`panel_rect`, up to 1700 points). The panel
  reads about the card under the pointer, and about the one playing when the pointer is on none; pointing changes the panel and
  never the sound. What it says about an amp or a cabinet is in `guide.rs`. A click on a card picks and the drawer stays open; it closes on Close,
  Escape, a click outside (a click on a head or cabinet is not outside) or the second double-click. With two amps a brass
  disc with `1` or `2` stands on the card of what each plays (the card of the amp's own cabinet marks the drawer's lane
  alone, as the other lane's own is another cabinet): full, with a 2 px brass line round the card, for the drawer's lane, a
  ring and a thin line for the other's. In a window wider than the panel's widest the lot stands in the middle
  (`contents_rect`). A pictured head gets its knobs
  (`drawer::paint_amp`). The panel has the picture in a niche, the group, a lamp when it plays, the name and a sentence, and
  under them one glass (`drawer/tone.rs`) whose meters and curve go to the next card's in 0.16 s
- **Amps**: columns `Clean`, `Crunch` (four down, then beside) and `High gain`, in the order of `guide::AMPS`
  (`amp_card_rect`); a card is a miniature head (`ui::amp_head` in `ui::miniature`, in the look of `looks::look`), the name
  and two or three words. A column holds six: a seventh wraps beside it and the layout test says when that runs into the next.
  The panel: three cabinets under `Cabinets to try`, each a card that plays it on the drawer's lane (the one playing is
  lit), and on the glass three meters (`Dirt`, `Low end`, `Bright`, ten segments and the number; Dirt set by hand in
  its group's band, the other two measured, all held by `chain/tests/guide_meters.rs`) and the tone curve of the amp's own cabinet. Opened by a double-click on a head (a hit area
  under the dials, jack and switch) or the nameplate's button; `View.drawer` is one more surface beside `plate` and `effects`
- **Cabinets**: columns `Small`, `One 12"`, `Two 12"`, `Big` (`cab_card_rect`, by `guide::CABS`), then under `Other` `Full range` and the
  amp's own (`made for` the amp), and for the first lane `Your files`: `Open folder` and under it the player's files, four in
  view, the wheel over the sheet moving them one at a time (`Drawer.row`, a thin bar beside them). A choice that is not there
  is the first of them, marked `?`, with a dashed line and nothing in its niche, and the amp's own, which plays for it, is the one that is lit
  (`Card.missing`); the panel says so while the pointer is on none, and picking it changes nothing. Every card has its miniature (`ui::cabinet`, no plate), a
  file's the plain cabinet a file plays through in the rig. The second lane has no files, and its panel their room. The
  panel's tone curve is computed from the cabinet's designed response (`cab::design_ir` at 48 kHz, 60 Hz to 10 kHz, evened out
  over a third of an octave, without the Mic and Resonance dials), with that of the cabinet playing on the lane dashed behind
  it and a legend; a file of the player's has no curve, which the glass says, and nothing is behind another's while a file
  plays. A click picks the choice as a step did (`params.cabinet` and the loader for the first lane,
  `cabinet_second.set_choice` for the second), a card already playing sets nothing
- **Typed text** is taken in two places only: the name of a new preset bank, on its row of the
  preset plate, and the name of a new preset, on the plate's foot after Save
  (`type_on_tape`, 24 letters, the last 15 shown). Both are `type_into`: the letters on the tape or display with a `_` after them,
  enter to keep it and escape to drop it. Nothing else in the suite is typed, and egui's text widget is never drawn.
  Nothing ever waits for the keyboard: a second click on the row (or a second press of Save) keeps the name as it stands,
  and an empty name is one the player did not give, so the mouse alone is enough
- **Asking for the keyboard.** An editor is a child window of the host's, and on Windows
  nothing gives it the keyboard focus by itself: a window that never asks hears no letters at
  all. The row or tape that takes a name asks egui for the keyboard (`ask_for_keyboard`, on a widget
  that is focusable, or egui takes the focus back in the same frame:
  `request_focus` and a `widget_info` that says it is a field with text), which is what
  egui-baseview's `windows_keyboard_workaround` watches for before it takes the focus for the
  window; the workspace turns that feature on (see the root `Cargo.toml`). Nothing else in the
  suite asks, so a knob or a footswitch never takes the keyboard from the host. The window
  keeps it until the player clicks the host again, which is the price of typing there.
  That is still not enough in REAPER, which takes a key press for a shortcut of its own unless
  the focused window answers `WM_GETDLGCODE` with `DLGC_WANTALLKEYS` (baseview's never does,
  and nih-plug's `IPlugView::on_key_down` says not implemented): `ask_for_keyboard` also calls
  `ui::host_keys::want_all_keys`, which puts that answer in front of the window (#132). The
  standalone does not show the difference, only a host does; try it in REAPER with "Send all
  keyboard input to plug-in" off (its default)
- **Steppers on the plate** (`Mic Type`): the
  `silk_label` caption above the tape, and the buttons clear of the next knob, caption or LED.
  The amp's is the nameplate on its head and each lane's cabinet's the nameplate at its foot,
  which need no caption: they say the name
- **Save (a preset):** a `chrome_button` (a stepper's push button with a dot in its cap) right
  of the name display in the preset plate's foot, its `silk_label` caption under it. It writes the
  sound into the bank showing and the display says `SAVED` (or `NOT SAVED`) for 1.5 s.
  Every save takes its name on the foot's display first, which starts as the name of the preset
  loaded out of the bank showing: kept as it is, that preset is written over. Renaming later is
  also done in the folder
- **A preset choice is never a parameter.** The editor sets the real parameters through the
  `ParamSetter` and keeps only the index in a `#[persist]` field
- **Pick a file (cabinets):** files are never picked in a dialog. They live in one folder and are
  picked from the cabinets' drawer (#448: a double-click on the cabinet or the one chrome button of its
  nameplate; a card for each file in name order), after the built-in
  choices: the amp's own (`OWN`), then the built-in cabinets. On the first lane's cabinet nameplate
  the name shows at most 10 characters (print size 15 on a 128 px plate): no extension, capitals, long names as the first 5 and last 4
  with `~` between. `!` in front of the name of a file that cannot be used, `?` in front of the name of one
  that is not there. Stepping on to `OWN` past where the files would be, with none in the folder,
  says `NO FILES` on the plate for 1.5 s (the settings plate's stepping; the cabinets' drawer has the folder card instead). The cabinets' drawer's
  `Open folder` card names the folder on hover and is the one thing on the head's side that opens it
- **A file choice is never a parameter.** Keep the file name (not the path) in a `#[persist]` field
- **Metronome:** an icon on the strip (`ui::icon_switch`) with a beat lamp (dim amber while it runs,
  amber on a beat, cream on the first of the bar, lit 90 ms: `beat_shown`) and the switch that
  starts it. The icon opens its plate (`editor/metronome.rs`), its controls `METRONOME_GAP` apart,
  left to right: the tempo on an LED display of three characters with a chrome button at each end
  (also dragged up and down, 3 points a beat per minute and a quarter of that with shift, scrolled,
  or double-clicked for 120), the Tap `chrome_button`, a `stepper` for the sound over two side by
  side, the time signature (`Meter`) and the click's output (`Click out`: Mixed or Separate, on a
  tape `OUT_WIDTH` wide that Separate fills; the standalone program has none), the Volume knob
  (radius 20) and Sync, a `chrome_button` with a `rig_led` above it. The window is drawn again
  every 20 ms while it runs (the lamp follows the sound) and not at all when off. Tests hold the
  plate's parts clear of each other and of its edges
- **Tuner:** an icon on the strip with a lamp and a switch, and a click on either turns it on or off.
  While it is on, a `tuner_display` (`ui::led`, the same glass as every display, no caption) stands in
  the place of the preset display: at the left the note's name with its octave (`E2`; `--` without a
  note), a thin divider, and in the rest a needle of 17 lamps, flat to the left and sharp to the
  right, two lamps sharing the light between their places. The name and the needle are in the
  display's pale white. The tall middle lamp is the one in another colour: lit green, and alone,
  within 2 cents. The cents are never a number. The editor repaints continuously only while the
  tuner is on

## A pedal's More side (#480)

- A kind with a More list (`EffectKind::more_count` > 0) wears an icon of three dots at the foot of its face, left of the footswitch; a kind without one has no icon, so no face changes by this pattern alone. A click on it raises a plate over the lower face (`editor/more.rs`): the pedal's own paint taken toward black, the More knobs on it, the upper knobs, the LED and the footswitch left in sight. The icon lights and takes it down
- The plate is drawn after the face and takes every click and drag over it, so the face's knobs under it answer nothing; it is under the tapes of a trio's upper knobs (`MORE_PLATE_TOP`)
- Which view shows is `PedalView { Face, More }`, held by the window per slot (`View::views`, `Views`), never stored and never a parameter: every pedal opens on its face, and a pedal taken out loses its view. A click asks for a repaint in the frame that draws the change (ADR 0006)
- A control of a More list is a knob or a row of positions (`MoreLists::steps`, labels per control; none means a knob). A row of positions is the Delay's Sync idiom (a lamp, a chrome push button and a label per position, the chosen one lit, under a title) and fills the plate, so a list that has one has it alone: the Drive's voicing is "Voicing" over Soft / Hard / Asym (`paint_steps`). A position `i` of `n` is the normalized value `i / (n - 1)` on the pedal's own parameter (`pedal_more` in `slots.rs`) and on a slot's More value alike, so one set of code serves a block on its own slot (`Src::Own`) and on a slot of its own (`slot<n>_m1..m4`); only a slot's knob is drawn for a plain control (`Pedals::more_layer`)
- The plate holds three knobs (`MORE_PLATE_KNOBS`), one fewer than a slot has More values: the Reverb's fourth control, its voicing (#731), is on no plate yet
- The icon's hit area is `MORE_ICON_HIT` (48) square, inside the pedal and about 21 pixels at `MIN_ZOOM`. The pedals' drawer's miniature shows the face with the icon, unlit, never the plate (`paint_miniature_listed`)
- The tests of the pattern give a Drive three knobs and a Comp two, in place of the lists they ship, with `Shared::more` (`MoreLists`), a thread-local in `editor/tests.rs`
