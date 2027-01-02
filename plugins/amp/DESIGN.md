# Guitar Amp: why it is the way it is

The reasons behind choices that the code alone does not explain. What it does is in
`CLAUDE.md` (or `CLAUDE.md`) next to this file; what is open is the `plugin:amp` issues. Dates are 2026.

## Targets (set with Rasmus)

- Thunder: modern tight metal, tight low end, fast attack, clear in drop tunings, meant to be
  boosted by the drive. Clear: glassy, lots of headroom, slightly scooped. Roar: mid-forward
  stack crunch that cleans up with picking dynamics
- Presets: good defaults first, a browser later. Cabinets: our own at first, a loader later
- The window is one rig: a strip over one line in signal order, the half stack (head on cabinet)
  among the pedals, each pedal with its own paint and art (#96)
- The strip's print is 13 points or more (about 9 px at 0.68, the zoom it opens at on a 1920 screen) and its meters are
  lit green, amber (-10 dBFS) and red (-5 and 0), with the unlit state visible. The strip's knobs
  keep no value readout (`bare_param_knob_compact`; the hover hint says it, a double click sets the default). At zoom
  0.4 the print is about 5 px: too small to read, so the line is never scaled below 0.45 (`MIN_ZOOM`; #270, below). The plus on the strip is #272's
- The cabinet looks as the cabinet that plays (#100), but its box keeps one size for all
  twelve looks (a lane's, since #177): the pedals stand beside the stack as tall as it, and
  the cables, the controls and every click stay where they are whatever is picked. A real 1x10 and 4x12 differ in size; here only the speakers behind
  the grille do. What a missing or unusable choice shows is the amp's own cabinet, because that is
  what plays. The cabinet is not dimmed while switched off: nothing else in the rig changes
  look when off, and the LED on its plate says it

## Signal and numerics

- Amp and cabinet are mono (a stereo input is averaged); delay and reverb make stereo
- Clippers are antialiased (first-order antiderivative, f64) on top of oversampling; plain 4x
  measured about -40 dB aliasing at full gain, this gives -87 dB or better. Second order only
  where it pays (Thunder's second and third stages, the drive); everywhere cost twice as much
  for the same figures. With a pedal that pushes the amp on
  (the Drive, a distortion), a stage that would be hit by square waves clips at twice the rate
  instead (`finer_when_driven`)
- Oversampling is minimum-phase IIR half-bands: 4x at 44.1 and 48 kHz, 2x from 88.2 kHz
- Biquads are f64: at 4 x 192 kHz a 100 Hz filter sits too close to the unit circle for f32
- A 1e-20 constant in every feedback path keeps denormals away (tests run without
  flush-to-zero)
- A preamp stage takes its operating point from the previous sample, which breaks the chain
  of divisions and saves a quarter of the preamp's time. The preamp runs one stage over the
  whole block and then the next (same output, a third less time)
- Two samples at a time through the clippers as an SSE2 pair, bit-identical. Rejected: block
  passes for auto-vectorising (slower), plain pairs of numbers in release, an own logarithm
  (not bit-identical; issue #22)
- nih-plug does not smooth parameters; `AmpChain` does, per 32-sample tick counted across host
  blocks, so tests that drive the chain behave like the plugin and the output does not depend
  on block size
- Latency target under 1 ms, nothing reported to the host (0.1 to 0.3 ms)

## Amps and levels

- Amps are matched by loudness (LUFS) for a guitar at -24 dBFS RMS, not by RMS: a clean amp
  follows the guitar dB for dB and a clipping one hardly does, so they can only meet at one
  level. Roar and Thunder are themselves 3.3 LU apart at -30, so "within 3 LU from -30 to -18"
  cannot be met; held is 3 LU at the reference and 5 LU 6 dB either side
- Clear's power stage holds peaks with its own curve (`clean_to`: straight up to a knee, then
  bending), because the old curve bent from the start and gave -36 dB of distortion on a held
  note at the reference level (now -61)
- Roar below Gain 5 is made up in front of its power stage so Gain 0 is clean on pick attacks
  and the safety clip is not what holds the peaks
- Switching amp fades out over 4.5 ms in front of the cabinet, switches at the silent sample,
  fades in; the cabinet crossfades over 10 ms. Two amps never run side by side
  while switching within a slot (double the oversampled cost); the one exception is the second
  amp (#177), a slot of its own that runs beside the first only while it is switched on, so a
  heavy and a clean amp can be mixed, and costs nothing while off. The six dials are shared
  parameters; each amp's own positions are kept by the editor (`amp-dials` and `amp2-dials`,
  atomics because nih-plug restores state on the audio thread)
- Cost figures are from a fast core; cores 2 to 9 of the development machine take 1.33 times
  as long, so the reports pin their thread

## Cabinet

- Designed at 48 kHz and resampled for other rates, so the sound matches across rates; the
  response is normalised to 0 dB average power from 100 Hz to 4 kHz
- The speaker resonance is a biquad behind a short IR (5 to 10 ms), fitted to the old 20 ms
  response within 0.4 dB from 60 Hz to 8 kHz. It is not applied to the player's own cabinets
- Folk's cabinet is the body of a small steel-string guitar, and what makes that one is that it
  rings. Measured between the strings and a microphone in front of one (GuitarSet, CC BY 4.0: 40
  recordings by two players, a hexaphonic pickup and a microphone at once), the air in the body
  lifts about 105 Hz and the top about 195 Hz, each by some 17 dB over 700 to 1400 Hz with a Q of 11
  to 13, the wood under 1 kHz takes up to 9 dB out round 630 Hz, and there is a smaller peak
  round 1.1 kHz. Such a note rings for 100 ms and more, which no 10 ms response holds, so a cabinet
  can have up to three (`CabModel.modes`), each a biquad behind the IR as the speaker's resonance
  is. A cabinet without them skips them and is the same to the bit. Folk has them 5.5 and 9 dB high,
  not 17: an electric guitar already has far more of its level down there, and at full height two
  notes of the neck drown the rest. At that height and their
  Q no note of the neck is 3 dB over the next. They were moved to 101 and 190.5 Hz, between two
  semitones each, as a maker tunes a body, which takes up to 0.5 dB more off the loudest note. The result, on eight
  six-second pieces of the same recordings with the pickup's top taken down to an electric
  guitar's: 7.2 to 9.5 dB from the microphone dry, 5.8 to 7.5 through Wood, 4.0 to 5.9 through
  Folk (third octaves, 100 Hz to 8 kHz, each piece's level fitted). Clear, bright and scooped, is
  as near by this count (4.1 to 6.1); what it does not do is ring
- Mic is a shelf pair and Resonance a bell after the IR, skipped at 5.0 so the default is
  bit-identical
- Seventeen cabinets besides the amps' own are built in (`SPEAKERS`), picked
  in the same drawer as files (each lane's, since #177; a drawer of miniature cabinets since #448, opened by a double-click on the cabinet or the button on its nameplate, before that a stepper), between `OWN` and the files.
  Not a parameter, like the file: one stored choice. Each is a `CabModel` like the amps' own, so it
  is designed, levelled and resampled alike and the dials work on its own frequencies.
  They are not the amps' own: those were tuned with their amps and lie within 1 to 2 dB of
  each other per octave band, too close to be heard as a choice. Every two built-in ones
  are at least 3 dB apart in some octave band of a guitar (a test holds it;
  `speaker_report` prints how far), and the amps' own stay as they were
- Where the blur comes from (measured for the four clear cabinets, `clarity_report`): two held
  notes a major third apart at the reference level come out of Clear with what lies between
  their harmonics at -86 dB at Master 3 and -20 dB at Master 5, cabinet off, and -25 to -27 dB
  out of Roar and Glow at Gain 0, Master 5: the power stage's knee is under the peaks of a
  chord. A cabinet cannot take that out, only weigh it: across the built-in ones the figure
  moves by about 4 dB, and a bright cabinet shows more of it, a dark one less. So the clear
  cabinets (`1X12 CLEAR`, `1X10 SNAP`, `2X12 CHIME`) are for the lean low mids the ten
  before them lacked, with a bite at 2.2, 1.3 and 3.8 kHz, not a cure for a chord that an amp
  has already blurred; that is the amps' work
- Where the grit came from: what hides the fizz of a clipping amp is that a speaker's cone stops
  at about 5 kHz, and steeply. Nine of the built-in cabinets rolled off at 5.2 to 7.8 kHz instead
  and were only 6 to 23 dB down at 8 kHz against 500 Hz to 2 kHz, where the bench's two driven
  reference renders, crunch and metal, are 24 and 26 dB down (the cabinet alone: each render
  against the same one without a cabinet). The third, clean acoustic, is 6 dB up there: it is an
  open, acoustic sound with no fizz to hide, so it says nothing about a guitar speaker's top.
  `4X12 MID`, `4X12 HEAVY` and `1X15 DEEP` were 35 to 48 dB down and were heard as free of grit;
  `4X12 TIGHT` was 20 dB down, as `2X12 OPEN` was, and is one of the nine. Now every built-in
  guitar speaker is more than 23 dB down there
  (`test_a_built_in_guitar_speaker_hides_the_fizz`), its voice up to 3 kHz left as it was
  (within 0.4 dB) and up to 2 dB less at 4 kHz. A bright cabinet is made bright with its bite,
  never with its roll-off
- `FULL RANGE` is the one built-in cabinet that is no guitar speaker: a woofer and a tweeter,
  60 Hz to 12 kHz, no cone breakup, for an acoustic or a clean sound. The tests that hold a
  cabinet to a guitar speaker's shape leave it out by its id (`FULL_RANGE_ID`). It hides no
  fizz, on purpose: a driven amp sounds gritty through it
- No file dialog (the style guide forbids pop-ups): files in one folder, picked from a drawer of cards (stepped through before #448). The
  folder is found through the Windows known-folder call by a hand-written FFI declaration (it
  follows OneDrive), no crate. The choice is a persisted file name, not a parameter, not in
  presets, and stays when the amp changes
- Player cabinets are cut to 40 ms at every rate, trimmed to arrive within 0.2 ms, levelled
  like the built-in ones. Long ones run as a zero-latency two-stage convolver (head of two
  blocks direct, the rest in FFT partitions, spectra made off the audio thread); a tail at a
  decimated rate was measured and cannot beat it
- Taps reach the audio thread through one pre-allocated buffer with an atomic state; a swap to
  a long cabinet waits for its tail (the old one plays on)

## Pedals

- Gate: hard, 3 dB hysteresis, 0.5 ms opening ramp, 40 ms hold, no lookahead, its detector
  reads before the input gain. One threshold cannot both shut on open strings that ring after a
  stop (-55 dBFS on a real guitar) and let a note fade to -63, so the gate tells the two apart by
  how fast the level fell, and knows hum and hiss by their standing still. Preset gates: -54 dB is the highest threshold that leaves palm
  mutes at -30 dBFS alone; release, not threshold, sets how tight the rests are
- Drive: 720 Hz high-pass (each voicing its own) into a soft clipper with the dry signal
  added back, in the oversampled region before the preamp. That holds up to Drive 6; above it
  (#681) the high-pass corner glides down to 30 to 60 Hz, the lows of the dry signal (under
  300 Hz) are no longer added back, the lows going in are lifted, and
  Tone also tilts what goes into the clipping (it is not only a low-pass after it)
- Fuzz (#11): a slim pedal with Fuzz and Tone only. Its level is matched inside instead of a
  third knob (a slim pedal holds two), so it is as loud as off at any setting. The window grew
  by one slim pedal rather than the rows changing. Gain of 26 to 56 dB into the asymmetric
  clipper of the drive (second-order antialiased), whose own average is fed back against its
  bias: hard playing moves the operating point and a dying note breaks up. Behind the cabinet
  it oversamples itself, since nothing else there does. What held its aliasing at -70 dB was
  not the clipper but a square wave's harmonics in the decimator's transition band (20 to
  28 kHz at 48 kHz), folding back just under the host's half rate: a fourth-order low-pass at
  6 kHz in front of the decimator took it to -92 dB. Clipping at twice the rate again was
  measured and gained nothing, at twice the cost
- Delay and reverb are additive (the dry signal is never scaled, so mix 0 and off are
  bit-transparent). The delay's two lines feed each other so the left-right offset does not
  grow; its odd repeats lose 3 dB in mono by design (#36). Bypass cuts the tails in 10 ms
- The chain reports `KeepAlive` while a tail rings, since `Tail(n)` needs the length ahead of
  time. VST3 hosts read the tail once, so the amp, pad and bells set `VST3_INFINITE_TAIL` in
  our nih-plug fork: a host that suspends silent plugins never suspends these (about 2 % of a
  core on silence)
- A mono host layout gets the left effect channel only: the sum combs by up to 6.7 dB
- The order is saved as ids, never a parameter. A new order fades out in 4.5 ms, swaps at the
  silent sample, fades in; a pedal that changes sides starts from rest

## Pitch shifter

- #179: the Pitch Shifter plugin's algorithm as a pedal, so the rig is self-contained for drop
  tunings. It moved to `suite_common::dsp::pitch` (tests and reports with it) so both use one
  copy. It stands in front of the amp by default (it can stand behind the cabinet since #268), first: pitch tracking works best on the
  raw guitar, and the gate stays first (it listens to the guitar as it arrives). It runs in the
  oversampled region like the other front pedals; a splice at 4x costs under 50 us, which a
  block at 192 kHz absorbs. A third pedal of three knobs is a wide one, so the window grew
  by one pedal (2747 px, the strip's gaps with it) and the persisted editor size key became
  `editor-state-rig6`, as before. Its paint is the Pitch Shifter plugin's orange (`PAINT_ORANGE`,
  added to `PEDAL_PAINTS`): the amp's other pedals leave no room between the ochre and the
  ember for a darker orange at the distance the paint test asks for. Its art is the midnight sun on the sea
- Not in the factory presets: they switch it off, as they do every pedal they do not use

## EQ

- #215: a free-standing tone control, because the amps' and cabinets' dials cannot fix a thin
  single-coil or a boomy bridge pickup or a room. Three simple bands and not a parametric:
  Low and High shelves, Mid a bell with a sweepable centre (Freq); the dials are 0 to 10 around
  a flat 5, like the amp's. Behind the cabinet by default (where a room or a speaker is put
  right), draggable in front of the amp (to cut mud before high gain). Shelves with Butterworth
  slope (Q 0.707), the bell Q 0.9: wide enough for a tone control, not a notch. Dials glide
  over 20 ms rather than snapping, and a band that is flat is not run at all, so the pedal at
  rest changes no bit
- Look: four knobs make a pedal of the equal width with its knobs in two rows (radius 17); Low
  over High on the left (the shelves), Mid over Freq on the right (the bell and its centre), the
  LED between the upper two where a trio has it. Its paint is the spare brown (`PAINT_BARK`)
  and its art basalt columns of different heights, the bars of an equaliser. The window grew
  by one pedal (3204 px, `editor-state-rig8`) and the strip's gaps with it; the print of the
  amp's art was regenerated for the new width. Not in the factory presets: they switch it off
- Its knobs are radius 15 (a trio's are 17) so the two rows have room between their tapes and
  ticks and above the switch; the columns are hexagonal prisms (a light top and two faces,
  the left darker) at staggered heights, kept under the lower captions and no white print
  in them, so nothing reads as a mark of the interface
- Rejected: Freq and Q per band (a real parametric: too much for the pedal's job); a pedal
  of its own paint (the spare brown was there); dials shown in dB and kHz (the amp's dials are
  0 to 10 and the host sees the same)

## Tuner

- Muting is the behaviour: the amp's input and its output fade in 10 ms so tails are silent
  and a tuned string does not end up in the delay. `filter_state` drops `tuner` from a loaded
  state so a project never opens muted. Bypass wins while tuning (the dry signal is heard)
- Detector at about 5.5 kHz: normalised difference function for the rough period, a harmonic
  check against octave errors and chords, then the phase advance of the first three harmonics
  for the exact pitch (interpolating the difference function cannot reach a cent on high notes
  at that rate). The median of three readings is shown
- A note is shown only after a pluck (a 25 ms frame 12 dB over the quieter of the two before
  it; 6 dB to change notes). 25 ms is 1.5 periods of 60 Hz and 1.25 of 50 Hz: with 10 ms
  frames hum swung 5 dB from frame to frame. Hum that sets in at once must also fall 3 dB from
  0.2 s to 1 s, or the note is let go (#18; what remains is #44)

## Metronome

- #181: a click for practice, added to the output after the chain (not before Output as the
  spec's first words had it: the Output knob would then turn the click with the amp, and the
  safety clip would act on it; after the chain the click has its own Volume and never
  distorts). Bypass leaves it alone so a player can practise with the amp off; the tuner
  silences it. It is not a pedal and not in presets: a preset is a sound, a click is the room
- One clock for both modes: a count of samples to the next beat in `f64`. Following the host,
  each block is placed afresh from the host's position (exact), so a loop or a jump is followed
  and no state can disagree with the host. Rejected: a phase locked loop on the host's position
  (needless, positions are exact) and a clock in beats (a tempo change would shift the beats
  already placed)
- 6/8 clicks eighths (six to the bar) with one accent: simple and what a player expects of a
  click; no medium accent on the fourth
- The tempo is whole bpm in the display and by tap; the parameter is a float so a host can
  automate between. The Sync button is shown in the standalone program too: nih-plug's
  standalone has a transport (120 bpm, running) that it follows
- On the strip it is one icon between the preset display and the output, so the strip's order
  reads: what is picked, the practice tools, what goes out. Its controls were a cluster on the
  strip until they moved to the icon's plate (#258)

- The click's own signal (follows #181: "unaffected by the currently running preset"): presets
  already never touch the click's settings, so what was left was that the click shared the main
  output with the amp. It now can have an output of its own, `metronome_out`: Mixed (default,
  nothing changes) or Separate, on an auxiliary stereo output `Metronome` that the DAW routes by
  itself, with the main output the amp alone. Decided without asking: a switch and not a
  second plugin or always-on aux, because a host that cannot use aux outputs keeps working;
  Separate falls back to mixing where there is no usable such output (always in the standalone program, which has no aux output and whose Click out stepper is left out), because
  a click you cannot hear is worse than one in the wrong place. Not a channel pair of the
  main output: a host would have to route the amp's own pair to the same place. The stepper
  stands under the sound beside the meter, because the column had no room for a third row
  without growing the strip (the controls stood on it then; they are on a plate now)

## Looper

- #280, milestone 2 (the look): the plate was explored in three directions (a deck with a display, a
  loop pedal with three state lamps, a ring) and the owner picked the ring: the footswitch stands in
  a ring of 32 lamps (`ui::ring`) that is the loop itself. While recording the ring fills red against
  the buffer (the loop is as long as the part of the 60 s, or 40 s above 96 kHz, it has used), because
  the loop has no length yet; once it plays, one lamp goes round in the loop's own length with one
  dimmer lamp behind it, green playing and amber overdubbing. Empty and muted it is dark. The state is
  printed in the ring over the switch and what a press does next under it, so a player never has to
  guess what the big button will do. Stop reads Mute while the loop sounds and Resume while it is
  muted. The strip icon is a small ring of dots; its lamp is cream while recording, dim amber playing,
  amber overdubbing and dark otherwise, and its switch is the big button's press
- The strip now holds four icons (metronome, looper, tuner, settings) in the room three had: the
  pitch is 160 instead of 240, so no other part of the strip moved (124 since #612, below). A plate is 500
  wide, the metronome's width, under the looper's icon
- #612 (Width): the Width knob joined the output capsule, left of Output, and the icon pitch went
  from 160 to 124 points, the switch of one icon ending 20 points before the next. With any knob in
  the output capsule the update line lost its room at the narrowest strip (2600): it had 4.8 points
  to spare, and Width with its caption takes about 55. The icons are now centred between the preset
  display and the output group's left end (`OUTPUT_LEFT`), so the update line's room runs from the
  icons' capsule to the output capsule
- #280, milestone 3 (the clock): with the metronome on, the first Record press waits for the next
  downbeat and the loop closes on the nearest whole bar, so a loop recorded over the click starts on
  the beat and repeats in step with it. No count-in at first (#451 added one; the player hears the click and presses when
  ready) and no sync to the host's transport: the loop keeps its own count of samples, as in the
  standalone program, so it is the same everywhere. The plate does not show the wait: it was not
  part of the picked look, and the metronome's beat lamp already shows the beat to press on
- Gave up: the plate is the tallest (264 since #450, which added the click row, 312 since #589, which added the Rec preset row), and the playhead is a small lamp rather than a position
  on a display, so a player reads where in the loop they are by its colour and place, not by a number
- #451, the count-in: Count-in is a stepper (Off, 1 bar, 2 bars) under Clear, and Bars moved under the
  Level knob, so the two stand either side of the ring at one height and the plate stays 264 high (the
  window has no room for a taller one, and the click row had no room for a third stepper). While it counts, the ring
  lights the bar's beats round the circle in amber, a quarter to a beat of four, and the words read
  Count 1 to Count 4 (once a bar, for two bars); the recording then fills red from the top as ever
- #452, three tracks: the spec's recommendations stood (nobody answered the questions): tabs over one ring, all tracks the
  length of track 1, three tracks, three full buffers. The plate stays 264 high, so the tabs (three round lamps with their
  number, brass ring on the selected one) sit on the title's line at the left, not above the ring as the spec drew them: the
  ring, the click row and the side steppers use every point below it. The footswitch, ring, Stop, Clear and Level act on the
  selected track. A track 2 or 3 press waits for the loop to come round (a red head goes round) and then fills the ring red
  as the loop goes round. Alternatives not taken: three concentric rings (every state at once, harder to read), three
  footswitches side by side (800 wide), tracks of 2x or 4x the first (a ring each)
- #589, a recording preset: a row under the click row picks the preset the amp plays with while a loop records (Same as rig, or any preset),
  so the plate grew from 264 to 312 (`LOOPER_HEIGHT`). The 264 in the entries above (#451, #452) is what the plate was then. The preset
  switches at the Record press and the rig comes back when the loop closes; a missing file shows `?`

## Wah

- #240, #243: a wah on the board, in front of the amp (and behind the cabinet since #268; `wah_pedal` is the rocker, 0 heel to
  10 toe). Look picked on #242 out of three: a treadle drawn in perspective, a slider with a
  chrome cap, and one very large knob; the owner chose the slider. It is a variant of the
  crossfader (`ui::rocker`): the treadle is wider than a fader's cap and ribbed, the toe is at
  the top and the heel at the bottom, as the foot would have it, and the ticks are the same
  every tenth. Not a perspective treadle (the closest to a real wah, the most to draw, the only
  one that could move by itself in Auto and so cost repaints) and not a big knob
- The pedal's own paint is brass (`PAINT_BRASS`), the nearest hue to the pick's mock-up that is
  at least 45 apart from every paint of the board and holds cream print; the art is a waterfall
  (`Motif::Foss`) at the foot, left of the switch, so the middle (Heel) and the corner (Auto)
  stay bare. Bite over Sens in a column on the left at radius 12, smaller than a trio's, as the
  slot takes the middle; on the right the lamp, the rocker's value on tape and the Auto push
  button (the Delay's Sync idiom) with its lamp above it and its caption under it
- Auto is a push button, not a stepper or a second switch: it is one of two modes of one
  pedal, the footswitch stays the pedal's On. The rocker's caption says Rest while Auto is on,
  since the cap is then where the pedal comes back to and not where it is; the cap does not move
  by itself (a moving cap would need a repaint every frame, against the style guide's rule)
- The window grew by one pedal (3411 px: the gap between pedals is the same 27 px, so the
  window grew by a pedal and a gap, `editor-state-rig11`); the strip's wide gaps with it, the
  print of the amp's art regenerated for the new width. The default zoom was still 0.55 then,
  so the opening size on a 1920 px screen was 1876 x 358 (today 0.68, 1876 x 723). Not in the factory presets: they switch it off

## Look

- Two lanes, not a tower (#177, picked by the owner out of three: two heads on one cabinet, one
  head with a flip, two lanes): each amp is a lane of its own, a head with the cabinet it plays
  through beside it, because the player mixes any amp with any cabinet in each branch, and the
  lanes meet where the signal does, on a black plate with the Blend as a crossfader, the one
  control that is a balance between two paths. The window grew 250 px for it
  (`editor-state-rig7`) and the strip's gaps with it, the print of its art regenerated for the new
  width. The dials went to radius 15 and the cabinet to 120 px to fit one lane beside the plate. The
  cabinet's Speaker and Mic Type, which stood on its plate, moved: the cabinet's choice to its
  lane's line under the dials, the microphone to the shared plate. The second amp's cabinet is
  its own or a built-in one: a file is the first amp's only
- The plate has four zones, ruled apart (#474 added the first). Amps leads: the icon that says
  one amp or two (below). Blend, with two amps only: a silk frame of its own, a fader with the
  biggest cap in the rig (the slot is 38 long since #474 made room for the icon, it was 80),
  large Amp 1 and Amp 2 at its ends and its value on a tape beside the slot, so it cannot be
  read as Amp 2's. Under it a frame, Cabinets, for what both
  cabinets share: Mic, Res, Mic Type and the Cab switch, whose LED says whether both cabinets
  are in the signal. Last, under a rule, the plate's one output jack, its own zone, so the
  cable that leaves is the plate's. Mic and Res are radius 15, the lane dials' size, not the 19 of a
  secondary row in a frame: the plate is 148 px wide and two 19s with their ticks do not fit
  inside a frame. All four screws are on, as `mounted_plate` puts them
- Amp 1 has no switch and Amp 2 has none on its head either (#474): the first amp is always in
  the signal, and the one switch for the second is the Amps icon at the top of the plate, a silk
  frame with two small heads, one or two lit, so one control says one amp or two. Most players
  use one amp, so with one the window shows that lane alone, centred in the stack's height with no
  empty slot drawn and no Blend (picked on #474 out of an empty-slot, a grown-lane and a
  short-window layout: the first, with the amp centred); adding the second moves the first up. The
  window, the cables' ends and the output jack stay where they were, so a flip never resizes the
  window. In two-amp mode the Blend frame is 120 high and its fader 38 long, to make room for the icon
- The Amps zone is on top in both modes. With two amps it is a low frame with the two drawings side by side. With one it is tall and takes Blend's place too, so the plate has no bare stretch: the drawings one over the other at twice the size, the second unlit, and "Add Amp 2" under them
- A lane's captions (Cabinet, In) are 15 px, as large as the head's panel lets them be

- The amp was first picked with a stepper, not a switch per amp, as three switches left no room for a
  fourth amp (the drawer that replaced it is in the next point). Output stays on the strip next to the output meter and Clip:
  it is the plugin's level, not the amp's (#97)
- Each amp has a head of its own, so the amp that plays is seen at a glance as on a real
  stage, and stepping through them shows what changes before it is heard. The looks are in
  `looks.rs`, apart from `amp/model.rs`: tuning a sound never touches a look, and the other way
  round. They are all our own: no maker's logo, script or plate shape. The amp is picked on a
  nameplate on the grille, which replaces the Amp stepper of #97: the name is the control. Since #447 stepping is
  gone: a drawer with a miniature head of every amp (a double-click on the head, or the nameplate's one button,
  because a double-click alone cannot be found) replaces the two arrows, so all twelve are seen before one is heard. The
  panel's one line of knobs left no room for full scales at radius 19 with the jack and the
  pilot lamp beside them, so the dials went to radius 18 then (15 today on a head drawn by
  code, the picture's own on the others), and a scale is measured by where its
  ticks end, not by a circle round it (#99)
- Looks alone did not say which to pick (#778), so the drawers group the amps by how each is described and played (Acoustic since #802, Clean,
  Crunch, High gain) and the cabinets by size, and a panel reads about the one under the pointer. The words are a table
  beside the looks (`guide.rs`), the tone curves come from the cabinet as designed and Low end and Bright are measured, so
  neither drifts from the sound. Dirt is set by hand in a band for each group: measured distortion at Gain 5 read Roar (a
  crunch amp) dirtier than most high gain ones
- The window's size is persisted under a key of its own (`editor-state-rig12`); it is renamed
  whenever the default size changes, so a project saved before opens at the new size. The key
  is not renamed for #270: a saved size is still a size, and it is clamped to the screen at
  open. The line is drawn in a layer of its own width on `ui::rig_layer()` (2684 x 1064 points for
  the gate and the twelve pedals of today's chain; each block more is 200 points more)
  and scaled by a layer transform, the zoom that fits the layer in the window wide and high,
  kept between 0.45 (`MIN_ZOOM`) and 1.0 (#270). Opening is sized to the screen (at most `2760 x 1064`,
  `1876 x 723` on a `1920 x 1080` screen). The corner handle drags to any size from
  1171 x 479, no proportions locked: a chain that grows is a line that grows. The slim strip
  (#267) made the layer 66 points lower than the 650 it was then; the stack on its console above the pedals made it higher since
- **The line scales and scrolls (#270).** A block keeps its size and the gap between two is
  20 points always (`GAP`), so the line is as wide as its blocks (`board::Line::width`) and never
  stretched to the window. Zoom 0.45 (`MIN_ZOOM`) is the least that reads (about 6 px for the 13-point
  captions; at 0.4 the tapes and captions are a few pixels high and blur). Under it the window shows part of the line and the wheel over the line,
  or a bar along the foot, scrolls it sideways: the strip stays where it is and stretches with
  the window (what is at its right end moves with the edge, the icons stay in the middle, from
  2600 points up, `STRIP_MIN_WIDTH`). Sixteen blocks are 3484 points: they fit whole in a window
  1568 wide or more, and scroll in a narrower one. The strip is one picture, 2760
  pixels wide (`artwork::RACK_STRIP`), stretched to the window, so a drag of
  the corner makes no new picture and none is wider than a graphics card's 8192-pixel texture
- **Decisions of #270 the spec left to the build** (recommendation taken, recorded on the issue):
  the minimum zoom was 0.5, since lowered to 0.45 (the alternative was today's 0.4, which the 1366 laptop window shows
  whole but unreadable); the opening size stayed 0.55 on the 12-pedal width, clamped to the
  screen (0.68 today, `DEFAULT_ZOOM`); the block order can still be changed by dragging a block by its title (the spec amends
  "a board that can be rearranged" to the line, and #272 adds the bank and the drag from it, so
  taking the title drag away now would take a capability away until then); the stack draws the
  two lanes the chain has today, lanes three and four come with their parameters in #269
- The strip is slim (`SLIM_STRIP_HEIGHT`, 64 px when it was picked; #261 direction A "Signal Line"): the controls that were on it all
  at once are behind icons and plates (#258, #259): presets, the metronome and the settings open
  as hardware plates under the strip, one at a time; the Output knob's caption is over its meter
  (the pair is named once, as the input's is), where the pick has it over the knob, because the
  slim strip has no room for a caption over a knob with its scale. Width (#612) has no meter to
  stand its caption over, and the slim strip has no room for one over its knob either, so its
  `WIDTH` caption stands beside the knob, on the line to its left (`WIDTH_CAPTION`): over the Output
  meter it would name the wrong knob
- **#272 (plus, bank and drag; picks #261 A, #262 option 1) and what the build did differently from the
  frames.** The explore's window is 650 high with the pedals in the middle; the build's was 584 high with
  the heads standing over the pedals, so the sheet (196 high) covers the lower half of the pedals and
  the plus of the gap the bank was opened from stands above it (it stands at the plug's height
  otherwise). The cards are drawn flat in the pedal's paint with a lighter upper half, a card in
  the air is straight (the frame tilts it) and is a small pedal-sized one so the place it opens
  stays in view and is held above the pointer; the note that a block was taken out is in the sheet's header with its Undo (frame 7 floats it over the line, where it covered pedals). The cards print cream on the pedal's paint taken a third toward the sheet's metal (a test holds the contrast to the pedal's), with the name and "in chain" count only: the parameter lists of the frame were too small to read at the opening size. The Gate
  has no card (it is the line's first piece and cannot go), where frames 5 to 7 show one; an empty
  chain keeps the gate before the dashed place where frame 8 shows none. The "ADD HERE" caption is
  above the pedals, where there is room, not under them. The plus that adds an amp (frame 2) shows under the amps while the chain has fewer lanes than
  the engine has (`MAX_AMPS`, two: the chain is limited to two amps, #269): the stack still draws both lanes, so a chain with
  both has no amp to add and nothing shows; no lane has a cross yet (amp 1 never will), taking one
  out is not planned, since a chain of two keeps both lanes (the chain is limited to two amps)
- The gate's `OPEN` lamp is its own small lamp: a half-lit pedal LED was built and rejected
  because at 30 % the lens is about the colour of the paint
- Rigs use `rig_led` (black socket, darker unlit lens): a plain unlit `led` disappears on dark paint
- **The room (2026-12).** The background was a flat grey wall with orange slats, the amps stood on the edge of a
  thin board that nothing held up, and the mixer hung under it as a row of boxes with cables looped round them. Three
  rooms were drawn with the real window over them: a walnut console before a green wall in the sun, a flight
  case before a red stage curtain, and a wide sill under a window over a fjord. The console was built: it is the one that every
  covering (black, cream, tweed, blue) stands out from, and the one that pulls least from the controls. The curtain
  swallows the tweed and red-brown amps; the view draws the eye. What all three share, and what mended the look, is a
  thing with depth for the amps to stand on and to hold the mixer, one light over everything, and cables that go where cables go,
  behind the furniture. The room is a rendered picture and not egui shapes, because soft light on plaster and
  wood is what made it look like a place, and it costs one texture
- **From a living room to a backdrop.** The console stayed; what was round it was built three times. An olive wall in
  low sun with dim lamps looked like a sad basement. A sunny morning, with a sage wall, a window's light, lit lamps and
  oak boards, was bright, but the green fought the strip's red, the pedals floated on boards seen in perspective and a
  living room is a strong opinion for a plugin to have. Then a plain wall over charcoal, drawn in cream, in dark red
  and in warm grey: cream was picked, since the red becomes the accent and it is the brightest. The lighter wall
  showed black that was baked into the pictures, at the ends of seven amps' handles and the corners of every pedal:
  it was cut away
- The strip across the top is a dark oxblood plate from the same light; its place and controls did not change

## Not yet exercised

Some of this was only run on synthetic signals or in the standalone window; #21 is the check in
a real DAW: mouse clicks on the stepper, saving and restoring the preset index and the cabinet
file in a project, the background task in VST3/CLAP hosts, macOS and Linux folders, a
OneDrive-redirected Documents folder, `non_automatable` and the tuner state filter, the
repaint rate of lamps and tuner, and host undo (#16).
