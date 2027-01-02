# Parameters

Moved unchanged from `plugins/amp/CLAUDE.md` (issue 370); the router there says when to read it. Read it before editing the files it names.

- `lib.rs` takes every parameter default and range from `AmpSettings::default` and the limits in
  the DSP modules; a test pins the values
- A new id goes at the end. Its place is held by the order test in `lib.rs`
  (`test_the_amp_has_a_stereo_metronome_output_and_the_click_switch_comes_before_the_eq`) and by `plugins/amp/ids.txt`, so
  the rows below never say where an id sits: a claim of position goes stale with the next id (`check.sh notes` refuses it)

| Parameter (id) | Range | Default | Description |
|----------------|-------|---------|-------------|
| Bypass (`bypass`) | on / off | off | The host's bypass; nothing in the editor sets it |
| Input (`in_gain`) | -24 to +24 dB | 0 dB | Gain in front of everything except the gate's detector |
| Gate (`gate_on`) | on / off | on | Noise gate on the input |
| Gate Threshold (`gate_thresh`) | -80 to -20 dB | -60 dB | Input level that opens the gate (closes 3 dB lower); after a stop, and over steady hum or hiss, the gate sets it higher by itself (`pedals.md`) |
| Gate Release (`gate_release`) | 20-500 ms | 100 ms | Time to close after a 40 ms hold (10 ms once stopped strings are 40 dB under the playing) |
| Gate Hum, Listen, Floor (`gate_hum`, `gate_listen`, `gate_floor`) | Off, 0.1-10.0 (Hum: Off, then 50 Hz in the lower half and 60 Hz in the upper) | Off, Off, Full (0.0) | The Gate's More side, the three ids before the Delay's (a second Gate block: `slot<n>_m1` to `_m3`). Hum: learns the mains hum and all its harmonics and takes it out of the signal and the detector, 50 or 60 Hz; Listen: a 12 dB/octave high-pass on the detector, 100 Hz to 1 kHz; Floor: the gate closes to -60 dB (0.1) up to -6 dB (10.0) instead of all the way |
| Comp (`comp_on`) | on / off | off | Compressor pedal |
| Comp Sustain (`comp_sustain`) | 0.0-10.0 | 5.0 | How much it evens out: threshold and ratio together |
| Comp Level (`comp_level`) | 0.0-10.0 | 5.0 | The pedal's output, -12 to +12 dB around as loud as off |
| Comp Blend (`comp_blend`, #730) | Off, 0.1-10.0 | Off (0.0) | The Comp's More side (a second Comp block: `slot<n>_m1`): the share of the untouched signal mixed in front of Level (`comp::blend_share`, none under 0.01 of a turn). Off is the compressor alone, 10 the untouched signal alone through Level. In presets (every factory preset Off; a file or project from before loads Off) |
| Drive (`drive_on`) | on / off | off | Overdrive pedal, in front of the amp or behind the cabinet |
| Drive Gain (`drive_gain`) | 0.0-10.0 | 3.0 | Amount of clipping in the pedal |
| Drive Tone (`drive_tone`) | 0.0-10.0 | 5.0 | The pedal's top end, 1.5 to 7 kHz |
| Drive Level (`drive_level`) | 0.0-10.0 | 5.0 | The pedal's output, -20 to +20 dB into the amp |
| Drive Voicing (`drive_voicing`) | Soft, Hard, Asymmetric | Soft | How the pedal clips (#481): Soft is the pedal as it was; Hard a sharper knee and a firmer ceiling; Asymmetric the two halves at clearly different levels (even harmonics). Level-matched to Soft within 0.3 LU with the pedal alone (through an amp Hard is up to 0.7 LU louder and Asymmetric up to 2 LU quieter, since the trims are the pedal's, not the amp's). Variant ids `soft`, `hard`, `asymmetric`; a new one goes at the end. In presets (a preset without it plays Soft). Not on the face: it is the Drive's More side (the icon on the pedal), and on a slot `slot<n>_m1` |
| Fuzz (`fuzz_on`) | on / off | off | Fuzz pedal, either side of the amp |
| Fuzz Amount (`fuzz_fuzz`) | 0.0-10.0 | 5.0 | Gain into the clipper, 26 to 56 dB |
| Pitch (`pitch_on`) | on / off | off | Pitch shifter pedal, in front of the amp or behind the cabinet |
| Pitch Semitones (`pitch_semitones`) | -12 to +12 | 0 | Whole semitones: the guitar down an octave to up one. Shown `-5`, `0`, `+7`; double-click returns to 0 |
| Pitch Blend (`pitch_blend`) | 0-100 % | 100 % | The guitar as it comes in (0) to the shifted guitar alone (100). The dry part is not delayed |
| Pitch Tracking (`pitch_latency`) | 2-50 ms | 15 ms | The most the shifted guitar may lag behind the input. The lag is fixed, whatever the note: the largest of 5.3, 10.7, 21 and 43 ms that fits (5.3 ms under that). Longer is cleaner |
| Fuzz Voicing (`fuzz_voicing`) | Smooth, Gated, Wide open | Smooth | How the fuzz sounds (#483): Smooth is the pedal as it was; Gated cuts a dying note off and spits; Wide open an octave-like top and a looser low end. Level-matched to Smooth within 0.3 LU. Variant ids `smooth`, `gated`, `wide_open`; a new one goes at the end. In presets (a preset without it plays Smooth). Not on the face: the Fuzz's More side, and on a slot `slot<n>_m1` |
| Fuzz Tone (`fuzz_tone`) | 0.0-10.0 | 5.0 | Dark (a low-pass at 650 Hz) to bright (a high-pass at 1.1 kHz), the mids scooped in between |
| Amp (`amp`) | Clear / Roar / Thunder / Glow / Song / Rumble / Crack / Spark / Sharp / Edge / Wood / Snap / Flat / Velvet / Pocket / Solid / Bloom / Folk / Sting | Roar | Amp and its cabinet. Variant ids (frozen, the old Danish names) `klar`, `brol`, `torden`, `glod`, `sang`, `dron`, `knald`, `gnist`, `skarp`, `hvas`, `trae`, `smaeld`, `flad`, `floejl`, `lomme`, `massiv`, `blomst`, `folk`, `stik`. New amps go at the end: a project remembers its amp by its number |
| Gain, Bass, Mid, Treble, Presence, Master (`gain`, `bass`, `mid`, `treble`, `presence`, `master`) | 0.0-10.0 | 5.0 | The amp's dials |
| Amp 2 (`amp2_on`) | on / off | off | The second amp, beside the first behind the same front pedals. Off, it is not run at all |
| Amp 2 Model (`amp2`) | the same nineteen, same variant ids as `amp` | Clear | The second amp's own choice |
| Amp 2 Gain, Bass, Mid, Treble, Presence, Master (`amp2_gain`, `amp2_bass`, `amp2_mid`, `amp2_treble`, `amp2_presence`, `amp2_master`) | 0.0-10.0 | 5.0 | The second amp's dials |
| Amp Blend (`amp_blend`) | 0.0-10.0 | 5.0 | 0 is the first amp alone, 10 the second alone. Not heard while Amp 2 is off |
| EQ (`eq_on`) | on / off | off | EQ pedal, either side of the amp |
| EQ Low, Mid, High (`eq_low`, `eq_mid`, `eq_high`) | 0.0-10.0 | 5.0 | -12 to +12 dB, 5 is flat: Low and High shelves at 100 Hz and 4 kHz, Mid a bell |
| EQ Freq (`eq_freq`) | 0.0-10.0 | 5.0 | The centre of Mid, 200 Hz to 5 kHz on a log scale (5 is 1 kHz) |
| EQ Low Cut, EQ High Cut (`eq_low_cut`, `eq_high_cut`, #482) | Off, 0.1-10.0 | Off (0.0) | The EQ's More side. Off under 0.01 of a turn; above it the corner of a 12 dB/octave high-pass sweeps 30 Hz to 400 Hz and of a low-pass 16 kHz down to 2 kHz, on a log scale. On a slot they are `slot<n>_m1` and `_m2` |
| Wah (`wah_on`) | on / off | off | Wah pedal, in front of the amp or behind the cabinet |
| Wah Pedal (`wah_pedal`) | 0.0-10.0 | 5.0 | The rocker: 0 is the heel (350 Hz), 10 the toe (2.2 kHz), on a log scale. Map a controller or an expression pedal to it in the host. In Auto mode, where the rocker rests |
| Wah Bite (`wah_q`) | 0.0-10.0 | 5.0 | The resonance, Q 3 to 9: a wider, woofier peak to a narrow, vocal one |
| Wah Mode (`wah_mode`) | Pedal / Auto | Pedal | Pedal: the rocker is where the dial puts it. Auto: the playing opens it up from the resting position |
| Wah Sens (`wah_sens`) | 0.0-10.0 | 5.0 | Auto only: how far a loud note opens the pedal, as a share of the sweep |
| Chorus, Phaser, Flanger, Tremolo (`chorus_on`, `phaser_on`, `flanger_on`, `trem_on`) | on / off | off | Modulation pedals |
| Chorus Rate (`chorus_rate`) | 0.1-6 Hz | 0.8 Hz | Speed of the sweep, 7 to 12 ms |
| Phaser Rate (`phaser_rate`) | 0.1-8 Hz | 0.5 Hz | Speed of the sweep, 200 Hz to 1.6 kHz |
| Flanger Rate (`flanger_rate`) | 0.05-5 Hz | 0.3 Hz | Speed of the sweep, 0.5 to 6 ms |
| Tremolo Rate (`trem_rate`) | 0.5-12 Hz | 5 Hz | Speed of the volume wobble |
| Tremolo Sync (`trem_sync`, #604) | on / off | off | The wobble follows the song's tempo: the Rate knob picks Tremolo Note, and the rate is `bpm / (60 * beats)` Hz (one dip and return per note), kept to 0.25-24 Hz (`mods/tremolo.rs` `SYNC_MIN_HZ`, `SYNC_MAX_HZ`; the knob stays 0.5-12 Hz). With no tempo from the host, the Rate knob's Hz. The phase is not locked to the bar. On a duplicated Tremolo it is the third knob (`slot<n>_k3`, on above 0.5, so a slot at the middle is Off). Factory presets set it off |
| Tremolo Note (`trem_note`, #604) | 1/4, 1/8 dotted, 1/8, 1/8 triplet, 1/16 | 1/8 | The note value while Sync is on (`NoteValue`, the Delay's, same variant ids). On a duplicated Tremolo it is the fourth knob (`slot<n>_k4`; 0.5 is 1/8, the default) |
| Depth (`chorus_depth`, `phaser_depth`, `flanger_depth`, `trem_depth`) | 0-100 % | 50 % | Width of the sweep; for chorus and flanger also the level of the voice |
| Cabinet (`cab_on`) | on / off | on | Off passes the amp at about the same level, for a cabinet elsewhere |
| Cab Mic (`cab_mic`) | 0.0-10.0 | 5.0 | Darker to brighter microphone position: a high shelf of 7 dB, as it was over the middle half of the dial (2.5 to 7.5); over the last quarter at either end its corner comes down by up to 15 % and, at the bright end, 0.5 dB of trim is added, so the ends move 4 kHz by 5.7 to 11.6 dB between them, by cabinet, 0 to 1.1 dB more than before (#591) |
| Cab Mic Type (`cab_mic_type`) | Dynamic, Ribbon, Condenser, Close, Air | Dynamic | Which microphone hears the cabinet (`MicType` in `cab.rs`): Dynamic leaves it as designed; Close is dark with the lows up, Air bright with the lows let go. New ones go at the end, a project stores the position |
| Cab Resonance (`cab_res`) | 0.0-10.0 | 5.0 | Less or more low thump: a bell of 6 dB at the cabinet's resonance, as it was over the middle half of the dial; over the last quarter its Q falls by up to 15 % so it is wider, not taller (#591) |
| Delay (`delay_on`) | on / off | off | Stereo delay behind the cabinet, or mono in front of the amp |
| Delay Time (`delay_time`) | 20-1000 ms | 350 ms | Time between repeats |
| Delay Feedback (`delay_feedback`) | 0-90 % | 35 % | Level of each repeat against the one before |
| Delay Mix (`delay_mix`) | 0-100 % | 25 % | Level of the repeats |
| Delay Low Cut, High Cut, Ducker (`delay_low_cut`, `delay_high_cut`, `delay_duck`, #602) | Off, 0.1-10.0 | Off (0.0) | The Delay's More side, the three ids before the Reverb's (a second Delay block: `slot<n>_m1` to `_m3`). Low cut: the repeats' high-pass corner sweeps 170 to 800 Hz; High cut: their low-pass sweeps 4 kHz down to 1 kHz; Ducker: the repeats heard are turned down while you play, about -3 to -24 dB, and come back in about 350 ms |
| Delay Sync (`delay_sync`) | on / off | off | The repeats follow the song's tempo: the Time knob picks Delay Note, and the time is `60000 / bpm` times the note's beats, kept to 20-1000 ms. With no tempo from the host, the Time knob's ms. Factory presets set it off |
| Delay Note (`delay_note`) | 1/4, 1/8 dotted, 1/8, 1/8 triplet, 1/16 | 1/8 dotted | The note value while Sync is on (`suite_common::dsp::NoteValue`). Variant ids `quarter`, `dotted_eighth`, `eighth`, `eighth_triplet`, `sixteenth`; a new one goes at the end |
| Reverb (`reverb_on`) | on / off | off | Stereo reverb behind the delay, or mono in front of the amp |
| Reverb Decay (`reverb_decay`) | 0.3-6.0 s | 1.5 s | Time for the tail to fall by 60 dB |
| Reverb Mix (`reverb_mix`) | 0-100 % | 20 % | Level of the tail |
| Reverb Pre-delay, Low Cut, High Cut (`reverb_pre_delay`, `reverb_low_cut`, `reverb_high_cut`, #603) | Off, 1-100 ms; Off, 0.1-10.0; Off, 0.1-10.0 | Off (0.0) | The Reverb's More side, three ids (a second Reverb block: `slot<n>_m1` to `_m3`). Pre-delay: the tail starts that much later than the voicing's own first echo (about 15 ms in Room, 11 ms in Plate, 30 ms in Spring), the dry never; Low cut: a high-pass on the tail, 120 to 800 Hz; High cut: a low-pass on the tail, 10 kHz down to 1.5 kHz |
| Reverb Voicing (`reverb_voicing`, #731) | Room, Plate, Spring | Room | The Reverb's fourth More control (a second Reverb block: `slot<n>_m4`, at 0.0, 0.5 and 1.0). Room: the reverb as it always was; Plate: bright and dense; Spring: a short bounce that repeats, its highs after its lows. Variant ids `room`, `plate`, `spring`; a new one goes at the end. A change fades the tail out in 10 ms and starts the new one from silence. Not on the pedal's plate yet: only in the host's list |
| Output (`out_level`) | -30 to +6 dB | 0 dB | Output level, in front of the safety clip |
| Width (`width`, #612) | Off, 0.1-10.0 | Off (0.0) | The finished sound spread into stereo (`width.rs`, `Widener`), in front of the Output level: the mid through six allpass sections and a 24 dB/octave high-pass at 250 Hz (`WIDTH_LOW_CUT_HZ`), added to the left and taken from the right, so the mono fold is the mid turned down by `a = sqrt(1 - 0.2 t^2)` (0.97 dB at 10) and flat. At 10 the stereo level is up at most about 0.47 dB by the gain law (`10 log10(a^2 + g^2)`, with the spread taken as the mid's full power; the high-pass leaves it less), measured +0.41 dB through Clear and +0.28 dB through Roar on the guitar recording (`width_report`); the left-right correlation from 1 to 5 kHz is 0.44, measured on white noise through Clear and Roar. Off under 0.01 of a turn, and a mono layout never runs it. Smoothed with the dials; turned to Off the lines ring out 60 ms before the stage stops. On the strip, left of Output. In presets (every factory preset Off; a file or project from before loads Off) |
| Tuner (`tuner`) | on / off | off | Silent tuning. Not automatable, not in presets, not changed when a project is loaded |
| Looper Level (`looper_level`) | -60 to +6 dB | 0 dB | The loop against the live sound; -60 is silence. Not in presets. The looper's buttons are commands, not parameters |
| Looper Bars (`looper_bars`) | Free, 1, 2, 4, 8 bars | Free | How long a loop is, in bars of the click (#450). Variant ids `free`, `bars1`, `bars2`, `bars4`, `bars8`. Needs the click on, else it reads Free. Not in presets |
| Looper Click (`looper_click`) | Always, Rec only | Always | Whether the click sounds while the loop plays, overdubs or is muted (Always) or only while the looper is empty or recording (Rec only). Variant ids `always`, `recording`. Not in presets |
| Looper Count-in (`looper_count_in`) | Off, 1 bar, 2 bars | Off | Bars of the click played before a recording starts (#451). Variant ids `off`, `bar1`, `bars2`. Needs the click on. Not in presets |
| Looper Level 2, 3 (`looper_level_2`, `looper_level_3`) | -60 to +6 dB | 0 dB | The level of tracks 2 and 3 of the looper against the live sound (#452), as `looper_level` is track 1's. Not in presets |
| Metronome (`metronome_on`) | on / off | off | The click, on top of the finished sound. Not in presets |
| Metronome Tempo (`metronome_bpm`) | 40-300 bpm | 120 | Beats a minute: quarter notes, in 6/8 eighths |
| Metronome Sync (`metronome_sync`) | on / off | off | Follow the host's tempo and position; silent while the host is stopped. With no tempo from the host, the Tempo knob's |
| Metronome Time Signature (`metronome_time_sig`) | 2/4, 3/4, 4/4, 6/8 | 4/4 | Clicks to the bar. Variant ids `two_four`, `three_four`, `four_four`, `six_eight` |
| Metronome Volume (`metronome_volume`) | -60 to 0 dB | -12 dB | The click's level; -60 is silence |
| Metronome Sound (`metronome_sound`) | Woodblock, Beep, Click | Woodblock | Variant ids `woodblock`, `beep`, `click` |
| Metronome Output (`metronome_out`) | Mixed, Separate | Mixed | Where the click is heard: Mixed on the main output; Separate alone on the auxiliary stereo output `Metronome`, the main output the amp alone (mixed in where the host gives no usable such output, always in the standalone program). Variant ids `mixed`, `separate`. Not in presets |

Dials are stored 0.0-1.0 and shown as 0.0-10.0.
