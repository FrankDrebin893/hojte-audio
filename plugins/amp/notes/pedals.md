# The pedals: pitch shifter, EQ, wah, fuzz, distortions, swell, freeze, compressor and cost

Moved unchanged from `plugins/amp/CLAUDE.md` (issue 370); the router there says when to read it. Read it before editing the files it names.

- In front of the amp a pedal runs on one channel at the oversampled rate, behind the cabinet
  on two at the host's rate (chorus, flanger and phaser a quarter turn apart left and right).
  Either way without latency (but for the pitch shifter and the swell, below). The pedals that clip are the exception behind the
  cabinet: the drive, the fuzz and the two distortions raise the rate themselves for it (as the amp does: 4x, 2x from
  88.2 kHz), which delays them by the oversampler's fraction of a millisecond while they are on
- The tremolo (`mods/tremolo.rs`): its rate is what it is told, the Rate knob's or, with Sync (#604), one turn per note at the
  host's tempo, kept to `SYNC_MIN_HZ` to `SYNC_MAX_HZ` (0.25 to 24 Hz) so a 1/16 over 180 bpm stays on the beat; the LFO's own
  50 ms glide takes a tempo that changes, and its phase is not locked to the bar. The knobs and the tempo rule are in
  `slots-and-effects.md`
- What the gate does not take for playing, wherever its threshold is (`gate.rs`), measured on real takes of a guitar with single
  coils, where the drone between phrases was mostly not the mains (-72 to -93 dBFS peak) but open strings ringing on at -55 to -65 dBFS after the
  hand had stopped the chord, which Thunder at Gain 7 plays 8 dB under the playing:
  - `Stop`: a fall of 15 dB under a level that falls 60 dB a second is a hand on the strings. The gate then opens only over 24 dB under
    the playing before it (never more than -50 dBFS, `REST_MAX_DB`, so a quiet note after a loud one opens it) and closes 3 dB lower, until
    the level is 6 dB over that. A note that fades by itself never meets it and closes at the threshold as before. After a stop, once
    the level is 40 dB under the playing (`STOP_HOLD_UNDER_DB`), the hold is 10 ms (`STOP_HOLD_MS`), not 40: a high-gain amp plays the hold as
    hum about as loud as the note. Without the 40 dB fast palm mutes are chopped (`test_fast_palm_mutes_are_held_together_however_loud`):
    between two of them the level falls by less
  - `LateGate`: the pitch pedal in front of the amp plays 5 to 43 ms later than the gate, so what it gives out was let through that much
    earlier and hum was heard after the gate had shut. Right behind the pedal the chain turns the signal down by what the gate has closed
    since (its gain now over its gain a lag ago, never over 1), so it is as quiet as without the pedal. Not done behind a Delay or Reverb in
    front of the amp that plays: their repeats and tail are to ring on after the gate. The Pitch Shifter plugin in front of the amp needs
    none of it: the gate hears what it gives out
  - `NoiseFloor`: what stands still is noise. Hum is known by repeating after one period of 50 or 60 Hz and after 100 ms for eight 40 ms
    blocks (0.4 s with the buffer; no string of a tuned guitar does both), hiss by two seconds of peaks within 3.3 dB. The gate opens 6 dB
    and closes 3 dB over its peaks, until something 5 dB under them is heard
  - `Squeal` (#755): a pickup squeal (the speaker's sound back into the pickup) is loud, steady and pure, and the level alone takes it for playing. The
    detector hears the dry signal (before Hum and Listen) through a 12 kHz low-pass, at the gate's own (oversampled) rate, and every 10 ms
    looks at the last 20 ms: the frequency from the zero crossings and the share of the energy at that one frequency (a quadrature
    correlation, only when the window is over -66 dBFS). Four looks in a row at least 95 % pure, over 1.4 kHz (the 24th fret is near 1.32 kHz),
    within 28 Hz of each other and not 3 dB falling make a squeal; the gate then closes in 5 ms (`SQUEAL_CLOSE_MS`, not Release) and is held shut
    until the level has fallen under the reopening level (3 dB under the squeal, never over 12 dB under the playing before it, never under the
    gate's closing level), after which anything over it lifts the hold and the gate opens as before. Always on with the gate, no control; the
    window is sized in `set_sample_rate`. A squeal under 1.4 kHz and string feedback are left alone on purpose (at the pickup a held note
    looks the same). `chain/tests/squeal.rs` holds it, with a closed loop (Thunder, Gain 7, a delay and a 2.7 kHz resonance) that stays loud
    in the rests without the detector
- The gate's More side (`gate.rs`: `GateSettings::hum`, `listen`, `floor`; the plate is drawn for the always-first gate under
  `more::GATE_SLOT`, the 17th place among the views, and `own_knob` gives its three knobs): all Off at 0.0. Hum is a `HumCanceller`: a
  synchronous average of one period of the mains (50 or 60 Hz, the dial's two halves, `hum_hz`), kept in bins for the detector and for the
  signal, and taken out of both, every harmonic of it. It learns only while its own `NoiseFloor` says that nothing but noise is heard: learning
  from anything quiet, as it did first, took ringing strings for hum and on real takes put 10 dB more noise into the playing. It follows a
  mains off by up to 1% by nudging the period from the learned shape's slope. While it does not learn, the mains drifts off it, so it is
  trusted for 1.5 s, is out after 3 s (`HUM_TRUST_S`, `HUM_FORGET_S`) and is learned anew in the next pause: under long playing the hum is
  there, as without the dial. It comes in and goes out by a 20 ms crossfade, relearns from nothing when it comes in, and is out of the signal
  while the gate is switched off. Notches did not work: they left the high harmonics, and coloured notes. Listen (a Q 0.707 high-pass in
  front of the detector, `listen_hz`) stays for hum with no high harmonics. Floor (`floor_db`) rests the gain at -60 to -6 dB instead of 0;
  `Gate::gain` reports it from that floor to open so the lamp reads as before.
- The Delay's More side (#602, `DelaySettings::low_cut`, `high_cut`, `duck`; `delay_low_cut`, `delay_high_cut`, `delay_duck`, a slot's
  More 1 to 3, all Off at 0.0 and then the delay is the delay it was, to the bit): Low cut and High cut move the corners of the two
  one-pole filters every repeat already has (`low_cut_hz` 170 to 800 Hz, `high_cut_hz` 4 kHz down to 1 kHz, log scale; the dials are
  smoothed like Feedback and Mix and the coefficients redone every 32 samples counted across blocks), so they only thin and darken. At
  full, a one-pole high-pass at 800 Hz is already 2 dB down at 1 kHz: the dials are tested at 100 Hz and 4 kHz. The Ducker (`duck_db`,
  -3 to -24 dB) is a peak follower on the delay's input (30 ms fall) behind a soft knee from -36 to -12 dBFS (`KNEE_DB`, set from
  `duck_report`), driving a gain on the repeats that are heard only (attack 5 ms, release 350 ms, a one-pole on the gain, so it is back
  within 0.5 dB three release times after any depth): what is fed back is untouched (`test_the_ducker_acts_on_what_is_heard_and_not_on_what_is_fed_back`
  compares the lines), and the idle rules are unchanged. `duck_report` prints the held dB of a phrase at three positions, front and back
- The Reverb's More side (#603, `ReverbSettings::pre_delay`, `tail_low_cut`, `tail_high_cut`; `reverb_pre_delay`, `reverb_low_cut`,
  `reverb_high_cut`, a slot's More 1 to 3, all Off at 0.0 and then the reverb is the reverb it was, to the bit). Pre-delay (`pre_delay_ms`,
  1 to 100 ms, linear) is a buffer of `PRE_DELAY_MAX_MS` made in `set_sample_rate`, on the mono input after the fade and in front of
  the 150 Hz cut; the read point (`pre_now`, in samples) moves at most `PRE_DELAY_SLEW` (0.25) samples a sample (`pre_stage`), so a turn
  bends the pitch of what enters the tail by at most a quarter and never steps (a smoothing of the dial itself, as for Decay, would have
  read at up to 2.7 times the speed). At Off the buffer is neither written nor read. Idle counts the buffer too, but only while
  it is in use (`pre_quiet_run`, `pre_dirty`): at Off the idle rule is the old one to the sample, since a later idle would move the
  modulation's phase at the next note. Low cut and High cut are one-poles on the tail after the network (`tail_low_cut_hz` 120 to
  800 Hz, `tail_high_cut_hz` 10 kHz down to 1.5 kHz, log scale; the high-pass is the tail less its low-pass, so at full it is 1.1 dB
  down at 2 kHz and 0.5 dB at 6 kHz), smoothed like Mix with the coefficients redone every `TICK`. A cut comes in over the first
  `CUT_RAMP` of a turn above Off, and the filters follow the tail while a cut is Off, so Off to the first turn does not step
- The Reverb's voicing (#731, `ReverbSettings::voicing`, `reverb_voicing`, a slot's More 4): a row of `REVERB_VOICINGS` each, line and
  diffuser lengths, damping, the top, how the lines are heard and how loud (`Heard`, one for behind the cabinet and one for in front of the amp); the audio path asks the row, never the voicing. Room is the reverb from before
  to the bit (`test_room_is_the_reverb_that_was_to_the_bit`, hashes taken before the change). Plate: shorter lines (11 to 79 ms), a shelf of 6 dB
  from 3.5 kHz on what goes into them and less damping. Spring (`springs: true`): four lines of 29 to 37 ms that each feed only
  themselves, no diffusers, and in every line's loop the `Chirp`, 24 allpasses stretched to hold back what is near 3.7 kHz, so 3 kHz comes
  4.8 to 5.5 ms after 500 Hz in the first echo (44.1 to 192 kHz, `effects_report`), and the second has been through it twice. Its stages hand over a sample late and so run side by side: one after
  the other they cost 1.4 to 2.1 times Room. The level is set at Mix 20 %, where the limiter on the tail does nothing (at Mix 100 % it hides the
  differences). In front of the amp the two sides are averaged into one channel, and half of the lines would cancel in it: there (`Reverb::on_one_channel`)
  Plate and Spring put all their lines on both sides, `PLATE_FRONT` and `SPRINGS_FRONT`, with levels of their own; Room cannot change. Against Room at Mix 20 % (`effects_report`)
  both are within 1.2 dB at hosts of 44.1 and 48 kHz, front and back, and within 1.7 dB at hosts of 96 and 192 kHz (88.2 and 176.4 kHz in front only): the lines ring at other notes at each rate. A change of voicing: the tail fades out in 10 ms (`FADE_MS`), the buffers are emptied in that block (`clear`, what `reset`
  costs) and the new one builds from silence; an idle reverb takes it at once. Every voicing's filters are made in `set_sample_rate`
- The pitch shifter (`pitch.rs`, the algorithm of the Pitch Shifter plugin in
  `suite_common::dsp::pitch`) stands on either side of the amp (behind the cabinet since #268, one
  instance a channel at the host's rate); in front it is on one channel at the amp's
  oversampled rate, and it is first in front of the amp by default (the gate stays in front of
  everything: it listens to the guitar as it arrives). Its buffers (about 1 MB) are made with
  the chain and cleared when the pedal wakes, never resized: the `no_alloc` tests hold it.
  Off it is skipped and the signal is bit-identical; switching crossfades in 20 ms, and a
  pedal that has faded out is idle (`is_idle`, so it never keeps the host awake). On it adds
  latency: a shift of 0 passes the input 2 samples of the oversampled rate late, and a shift
  up or down lags the input by a fixed time whatever the note, the largest of 5.3, 10.7, 21 and
  43 ms that fits under Tracking (a plucked 110 Hz string starts 10 ms later with Tracking
  15 ms, 5.5 ms with 2 ms, 40 ms with 50 ms; the dry part of Blend is not delayed). Nothing is
  reported to the host. Flat to 0.0 dB: the note that comes out is as loud as the amp playing it
  itself. The shifter works at 44.1 to 48 kHz whatever the oversampled rate (it steps down and
  up again), so the guitar comes out of it band-limited to 21 kHz. Cost: 3 to 5 % of a core
  over the amp (shift 0: nothing), in a frame every 2.7 ms that takes about a tenth of a
  64-sample block at 48 kHz and half of one at 192 kHz; the report is `pitch_report`
- The EQ's cuts (#482, `EqSettings::low_cut` and `high_cut`, on its More side: `eq_low_cut`/`eq_high_cut`, a slot's
  More 1 and 2): a high-pass and a low-pass of Q 0.707 (12 dB an octave) in front of the three bands, run in that
  order, Off at a dial under 0.01 and then skipped, so with every band flat and both cuts Off the pedal is still
  bit-identical to the signal. The corner is `low_cut_hz` (30 to 400 Hz) and `high_cut_hz` (16 kHz to 2 kHz) on a log scale,
  the High cut's falling as the dial rises. A cut comes in and goes out by a 20 ms crossfade between the signal and
  the filter standing at its corner, not by gliding its coefficients from the identity: a 30 Hz high-pass or a 2 kHz
  low-pass has its poles so near the unit circle that the glide let the filter's state out as a step larger than the
  signal's own (1.7 times for the low-pass thrown on at 192 kHz); the crossfade stays under it (a test holds it at 44.1
  and 192 kHz, both ends, from Off and to Off). A cut that moves while on glides its corner like the bands
- The EQ's three bands (`eq.rs`, after the two cut filters above) are three biquads of `dsp/filters.rs` in f64, each gliding to a new setting
  over 20 ms so a dial turned while playing does not click: Low a shelf at 100 Hz, Mid a bell of
  Q 0.9 centred 200 Hz to 5 kHz on a log scale (Freq 5 is 1 kHz), High a shelf at 4 kHz, each
  -12 to +12 dB with the dial's 5 flat (a dial within 0.01 dB of flat is flat). A flat band is
  skipped, so with all three flat the signal passes untouched, to the bit; a band that has
  just become flat runs on a few samples until its state is empty. On either side of the amp
  (one channel at the oversampled rate, or two at the host's), without latency; switching
  crossfades in 10 ms and an off, faded-out pedal is idle. Nothing in it allocates (`no_alloc`
  holds it). Cost (`eq_report`, the pedal by itself, median of a block of 64 host samples as a
  share of the time it lasts): with all three bands flat 0.01 to 0.1 % of a core; with every
  band moved 0.06 to 0.11 % at 48 kHz (behind the cabinet / in front of the amp) and 0.25 to
  0.26 % at 192 kHz, 99th percentile under 0.4 %. `is_idle` is only for the tests: the chain's
  own `is_idle` leaves the EQ out, since a filter's ring is a few milliseconds and keeps no tail
- The wah (`wah.rs`, #240) stands on either side of the amp (behind the cabinet since #268, one
  instance a channel at the host's rate); in front it is on one channel at the oversampled
  rate, and is second there by default, ahead of the fuzz and the drive. A resonant band-pass: one
  state-variable filter in the topology-preserving form (f64, stable at any sweep speed and from
  44.1 kHz to the 4x rate of a host at 96 kHz and over), its centre by `wah_pedal` on a log
  scale from 350 Hz (0, heel) to 2.2 kHz (10, toe), its Q by `wah_q` ("Bite") from 3 to 9 on a log
  scale. A band-pass has no low end and loses level, so the output adds 12 % of the same
  filter's low-pass, and a makeup gain (`MAKEUP_ROCKER_DB` across the rocker, `MAKEUP_BITE_DB`
  across Bite) holds the level through the whole sweep within 3 dB of the pedal off for a guitar
  at `PEDAL_DI_DB` (a test holds it, for riffs and for clean playing). The rocker and Bite are
  worked out once per 32 samples of the stream (whatever the blocks) and followed in 3 ms (`mods::Dial`), the switch crossfades in
  10 ms (`mods::Fade`), and an off, faded-out pedal is idle and costs nothing. Pedal mode: the
  rocker is `wah_pedal`, which a host automates (a controller or an expression pedal mapped to
  it; there is no MIDI input of its own, #240). Auto mode: an envelope follower on the input
  (attack 5 ms, release 150 ms, on the rectified signal) moves the centre up from the rocker's
  resting position by `wah_sens` of the sweep at the level `ENV_FULL` (-14 dBFS) and in
  proportion below it: a note at -12 dBFS opens it 75 % of the way in 16 ms and it is back
  in about 280 ms at Sens 5 (360 ms at Sens 9). The wah has no latency to report (the
  filter's own delay is a few samples). Nothing in it allocates (`no_alloc` holds it). Cost
  (`wah_report`, the pedal by itself in front of the amp at 192 kHz, median of a block of 64
  host samples): 0.15 % of a core in Pedal mode, 0.17 % in Auto, 99th percentile under 0.2 %. Factory presets
  switch it off with the rocker and Bite at 5 and Pedal mode; it is not part of a sound. It has
  no pedal on the board yet (#242, #243): `board.rs` leaves it out and keeps it where the
  order has it, and the editor shows nothing of it

- The pedals were matched for a guitar at -24 dBFS RMS (`PEDAL_DI_DB`), the amps' reference
  before #131. The compressor's Level at 5 is as loud as the pedal off (within 0.3 LU at that
  level); Sustain 10 adds at most 20 dB to what is quiet, hiss included
- The Comp's More side (#730, `CompSettings::blend`, `comp_blend`, a slot's `slot<n>_m1`): parallel compression. The
  untouched and the compressed sample differ only by the compressor's gain, so the mix is one gain,
  `level * (gain + share * (1 - gain))`, with no buffer, delay or phase between the two; at share 0 it is `level * gain`
  to the bit. The share is smoothed like Sustain and Level. `comp_report` prints what Blend does
- The drive's voicing (#481, `DriveVoicing`, `drive_voicing`): Soft is the pedal as it was, to the bit
  (`fingerprint_report` before and after identical); Hard clips with a knee (`HardClipper` in `dsp/shaper.rs`,
  `knee + width * u / sqrt(1 + u^2)` past the knee: straight with unit slope to the knee, smooth there, closed-form
  integrals, second order antialiased like the soft one; its `process_pair` is the two samples one after the other, so
  it is the same to the bit but no faster); Asymmetric is the soft clipper with limits well apart (0.25 up, 0.75
  down) and a bias before it (#590). Each voicing also has its own high-pass corner in front of the clipping (`body_hz`:
  Soft 720, Hard 1250, Asymmetric 200), a factor on the Tone corner (`tone_scale`: 1.0, 1.0, 0.5) and a `bias` (0.0,
  0.0, 0.3) whose response in the clipper is taken off again (no offset); Hard's corner is held under about 1.3 kHz by
  `test_the_voicings_have_characters_of_their_own` and its Tone by the aliasing tests. A voicing change crossfades the
  clippers, hands the new high-pass the state of the old one and glides the Tone coefficient over the fade.
  `DRIVE_VOICINGS` holds each one's shape and trim in dB across Drive, set by `drive_report` so a voicing is
  as loud as Soft within 0.3 LU at every Drive, pedal alone (through an amp Hard is up to 0.7 LU louder and Asymmetric up to 2 LU quieter) (Soft's own is the old trim, in the Level; the others differ from it
  by `voicing_gain`, exactly 1.0 for Soft). Each voicing has a clipper of its own with its limits fixed for good,
  and a change of voicing crossfades the two clippers over the pedal's 10 ms fade, the trim gliding with it (a
  change asked for during a fade waits for it): no click. A pedal that is off takes the voicing at once. On a slot
  the voicing is More 1 (`slot<n>_m1`, the nearest of three positions, 0.0 Soft); the pedal's own is
  `drive_voicing`; both are shown by the Drive's More plate (#481)
- The drive's heavy half and Tone's tilt (#681): `HEAVY_FROM` (Drive 6) up to Drive 10 the high-pass corner of each voicing
  glides from its `body_hz` down to its `heavy_body_hz` (Soft 40, Hard 60, Asymmetric 30 Hz), a low shelf of the signal going
  in (`HEAVY_LOW_LIFT`, `LIFT_HZ`) puts back the low end a dense signal loses in the clipping, and the clean signal added back
  to the clipped one loses what is under `DRY_LOWS_HZ`; `heavy_trim_db` holds Level 5 where it was. Tone also tilts what goes
  into the clipping about `TILT_PIVOT_HZ` (`TONE_TILT_DB` between the ends, flat at 5). Both run in `process_heavy`; while
  Drive is at 6 or under and Tone at 5 (`heavy_active` false) the pedal takes the old paths and is the pedal that was, to the
  bit (`test_under_drive_6_with_tone_5_the_pedal_is_as_it_was`, golden hashes). `drive_reach_report` and
  `chain/tests/drive_reach.rs` hold how far each dial reaches in front of every amp. The gain of the clipped path is still
  `DRIVE_DB` (42 dB at 10): Tone 2 to 8 moves the 2 to 8 kHz bands of the gain amps by only 1.1 to 1.9 dB (3 asked; 24 dB of tilt or a 3 kHz pivot gave 1.4 to 2.5), the lows are where it is heard. The spec's second clipping stage and 60 dB were not needed to reach -4.7 dB of distortion on Clear
- A pedal's More list has two sides, and a change to one is a change to both: the pedal's own slot (its own parameters,
  named in `pedal_more` in `slots.rs`) and a duplicated slot (`slot<n>_m<k>`). Positions take the same normalized values on
  both sides unless the spec says why not
- The fuzz's voicing (#483): `FuzzVoicing` (Smooth, Gated, Wide open; ids `smooth`, `gated`, `wide_open`) is a row of
  `FuzzTuning` in `FUZZ_VOICINGS` (limits, bias pull, rectifier mix, gate threshold, trim across Fuzz). Smooth is the pedal
  as it was, to the bit (`test_smooth_is_the_pedal_that_was`; `fingerprint_report` before and after identical): do not touch
  it. Gated is the same clipper behind a downward expander on the driven signal (a peak follower, 1 ms attack, 40 ms
  release; a smoothstep gain under `gate_threshold`, soft knee) and a higher bias pull, so a dying note is cut off and
  starves through the clipper. Wide open has limits far apart (0.2 up, 1.0 down), a low bias pull and a part of the
  rectified conditioned input (`RECTIFY_DB` louder than the input, not the whole Fuzz gain: a rectified wave at the full
  gain is too steep and folds back, -38 dB at 4 kHz) added in front of the clipper, which turns it into even harmonics.
  Each voicing has its own `AsymClipper`; a change crossfades the two over the pedal's 10 ms, the trim moving with it,
  and a pedal that is off takes the voicing at once. Every voicing is within 0.3 LU of Smooth at any Fuzz and Tone, and
  folds back no more than Smooth's floor. `fuzz_voicing_report` prints the numbers the trims and limits were set from.
  On a slot the voicing is More 1 (`slot<n>_m1`), the pedal's own is `fuzz_voicing`; the More plate shows it as
  Smooth / Gated / Wide open
- The fuzz has no Level knob: it is as loud as the pedal off for a guitar at `PEDAL_DI_DB`,
  within 0.3 LU at any Fuzz and Tone (within 1 LU held by a test). Everything that is
  not a harmonic is at least 80 dB under the note at any setting and rate (about -92 dB at
  44.1 kHz flat out), and flat out in front of any amp at full gain at most -72 dB, as with
  the drive. It costs about 0.6 % of a core at 48 kHz in front of the amp and 1.2 % behind
  the cabinet, where it runs two channels and its own oversampling
- The Distortion and the Buzzsaw (#803, `distortion.rs`, `buzzsaw.rs`) share `stomp.rs`: a `Stomp<V>` is everything of a
  distortion pedal but its sound (the switch's 10 ms crossfade, dials that glide and are read every 32 samples counted across
  blocks, a channel and no oversampler in front of the amp, two channels with an oversampler each behind the cabinet), and the
  sound is a `Voice`, one a channel. A new distortion pedal is a new `Voice`
  - Distortion: a second-order Tight high-pass, then gain that lifts the mids over the lows (`LOW_DB`, `EDGE_DB`) and loses its
    top as Dist goes up (`GAIN_BANDWIDTH_HZ`), a `HardClipper`, Tone (a one-pole low-pass) and a fixed fizz filter. No dry signal
  - Buzzsaw: Tight, a mid push, two asymmetric clippers in a row, then `CORE`: the clipped signal less itself held under a small
    limit, so what is small is taken out altogether. That notch is the buzz on a note, and Dist
    decides how soon a dying note falls into it: up to Dist 5, hum that peaks at -80 dBFS is
    gone (50 to 900 Hz; 150 Hz at -70 dBFS too), and at Dist 10 it comes out 38 dB louder (the Gate is for that).
    Low and High are peaks behind it: one at 105 Hz (-4 to 18 dB), two side by
    side at 960 and 1300 Hz (-4 to 9 dB each)
  - Their trims (`DIST_TRIM_DB` and the others; `BOTH_TRIM_DB` is what the Buzzsaw's Low and High do to each
    other) are matched with `guitar_di` at 48 kHz and `PEDAL_DI_DB`: at the amp's raised
    rate the same made-up guitar measures 1 to 2 LU different. `stomp/tests.rs` holds the loudness, the aliasing (80 dB) and
    what each dial does; `chain/tests/distortions.rs` that each is its own sound through an amp
  - Cost at 48 kHz, in front of the amp and behind the cabinet: Distortion 0.8 and 1.2 % of a core, Buzzsaw 1.9 and 3.4 % (most
    of it its two second-order clippers; first-order ones fold back at -77.6 dB, over the limit)
- The Swell (#810, `swell.rs`) is one gain that follows the guitar as it arrives at the plugin (`Effect::hear`), not what reaches the
  pedal: behind a clipper the level says nothing about a new note. `Follower` makes the gain: a pick shuts it in `SHUT_MS`, it
  opens over Rise as the share of Rise to the power `RISE_POWER`, and after `QUIET_MS` of a quiet guitar it shuts until something is
  heard again, pick or not. Held notes stay open
  - The signal is held back `HOLD_BACK_MS` = 3 ms while the pedal is on, since a pick is over before it can be known. On four
    dry recordings the pick (over 900 Hz) is a median 7 dB softer without that and 19 dB with 2 to 3 ms; more adds little. Like the
    pitch pedal's lag it is not reported to the host. When the pedal wakes up, the fade to it waits until the lines are full
  - Over a note that rings the pedal has to hear the pick first: with synthetic strings at Sens 5 it is shut 3 ms after the pick for
    nine in ten, 5 ms after it for all it hears, and it misses at most one in sixty
  - Behind a pitch pedal the gains wait for the signal: `hear` gets the sum of the lags ahead (`front_lag`, `back_lag`) as `lag`. A new
    pedal that answers late has to give both
  - Plucked strings that beat 1 to 8 times a second do not start it up to Sens 9. Two made-up tones whose harmonics are all as loud and in
    step do, already at Sens 5: then every band falls silent between the beats
  - In front of a high gain amp the fade is lost: on one of those recordings a note 100 ms after its pick at Rise 5 is 26 dB under itself behind Thunder at Gain 7
    and 2 dB in front of it (Bloom at Gain 5: 26 and 17 dB; Clear the same on both sides)
  - Cost at 44.1 kHz: about 0.9 % of a core in front of the amp, 0.6 % behind the cabinet
- `Strikes` (`strike.rs`) hears a pick: three bands from 300 Hz to 7 kHz, and every half millisecond how far the level of each is over
  the loudest it was from 80 to 5 ms ago, clamped and added up. The loudest and not the mean, so that beats, vibrato and the waves of a
  low string are no picks. Against 180 picks marked by hand in four dry recordings (single notes over ringing ones, bends, chords) the
  Swell misses 25 and finds 2 too many at Sens 0, 4 and 8 at Sens 5, 2 and 23 at Sens 10; 20 dB quieter 14 and 5 at Sens 5, 1 and 9 at
  Sens 10. Soft notes on a low string while three others ring loud are the hard ones
- The Freeze (#816, `freeze.rs`) holds what rings when it is switched on, or in silence the next chord that is struck. It listens at
  44.1 to 48 kHz whatever it is called at, keeps the last 0.4 s, and decides once a `HOP` (5.3 to 5.8 ms)
  - Which chord: a strike (`Strikes`, in the guitar as it arrived, later by the lag ahead) begins one, and the first `SKIP` hops after it
    are left out for the noise of the pick. A whole piece is `FULL` samples (0.34 to 0.37 s); the next strike or stopped strings end it
    sooner (`SHORT`, `SHORTEST`). A strike within `EARLY` (80 ms) after the switch means that chord and not the one that still rang: what
    had begun is cut. After that nothing that is played changes what is held, until the pedal is switched off and on
  - Why not every new chord by itself: on real takes a strummed chord and a single note over it could not be told apart, in the guitar or
    behind the amp, often enough. A wrong guess puts the solo in the place of the chord
  - Reading it (`freeze/chord.rs`): one transform of the piece in `PARTS` parts and a few more steps, one a tick of 64 samples, so no
    block does it all. Each peak that is not a side of the window about a louder one is a tone, with its level on each side and its
    phase. At most `TONES` are taken, the loudest of each third of an octave first, and a third is lifted to the level all of it had by
    6 dB at most: a distorted chord is thousands of tones and lost its top without that. Hiss has no tones and is not held (`LEAST_TONAL`)
  - Playing it (`freeze/pad.rs`): a sine for each tone from the phase the string is at, so nothing repeats. Motion moves each in level,
    pitch and, behind the cabinet, between the sides, over 3 to 14 s. Tone is a cut from either end, with the loss of level made up for
  - It is as loud as the chord was lately (`lately`, which forgets 2 dB a second) and not as it is when it is caught, by 12 dB at most.
    Level at 5 is 6 dB under that
  - Measured (`freeze_report`) on 24 strummed chords of two dry takes, each caught 0.27 s after its strike: the thirds of an octave of what
    is held are a median 1.2 to 2.1 dB (RMS) from what rang behind Clear, Bloom, Roar and Thunder, 7.0 at the worst, and 0.9 to 2.5 in
    front of them, 7.6 at the worst. Its level stays within 0.4 dB over four seconds behind the cabinet and 2 dB in front of the amp
  - In front of a high gain amp the chord and the solo distort together, so behind the cabinet is the place for it
  - Cost (`freeze_cost_report`) at 44.1 and 48 kHz: 0.3 % of a core off or less, 0.3 to 0.9 % holding a chord; up to 2.2 % at 192 kHz with two
    chords at once. The longest block of 64 samples, while a chord is read, is 5 % of its time at 48 kHz and 20 % at 192 kHz
- Cost with everything on but the fuzz (Thunder; the fuzz is the line above): about 2.0 % of
  a core at 48 kHz, 2.6 % at 96 kHz, 5.5 % at 192 kHz, on a fast core. The cores of a machine differ (1.33 times on the development
  machine): the reports pin their thread (`test_util::pin_thread`)
