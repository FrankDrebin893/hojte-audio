# Track: clean

Make all six plugins sound clean: no aliasing, no clicks, no hiss or DC, even notes across a range, and no wasted CPU. Track issue: #620
(parent #614). The loop is `.claude/skills/track/SKILL.md`; how a scorecard is read is `scripts/README.md`, "Tracks".

## What is scored, exactly

`score.sh --set train|heldout|all` runs, for each of the six plugins, the ignored test `clean_scorecard` of its crate
(`cargo test -p <plugin> --release --lib -- --ignored clean_scorecard --nocapture`) and the plugin's `ids` and `no_alloc` tests. Everything is
**made up in the tests**: sines, bursts and notes played through the plugin's own DSP (`suite_common::clean`) at 48 kHz, so the three sets are
the same card and no corpus is needed. Every target is better when lower, and every name ends in `_lower`. A number that is not finite, a
missing or extra name, a plugin that prints no line or two, or an `ids`/`no_alloc` run that ran no test, stops the run with a message;
nothing is left out of a mean (`score.py`, tested by `python3 -I tracks/clean/test-score.py`).

The plugins are played through the settings their `process` reads once per block, not through a host: the plugins' own smoothers (Volume, the
drums' Gain, the pitch shifter's Blend glide, which the test copies as 20 ms) and MIDI handling are not in the numbers. A "jump of a
parameter" is therefore a jump of the DSP's setting.

### Targets (`<plugin>_<name>`)

| Name | Plugins | What |
|------|---------|------|
| `alias_db_lower` | amp, pitch_shifter | Sine at each of 1245, 2093, 3136, 4186, 5919, 7459, 9397 and 11840 Hz (none divides 48 kHz) at -15 dBFS, three quarters of a second, the last two thirds read: the energy that is not at a harmonic of the output tone, against the whole, in dB (`measure::alias_level_db`). The **worst** tone of the worst setting. Amp: each of the 16 amps at Gain full with the drive pedal on and its Gain full, and the fuzz pedal alone at full in its three voicings. Pitch shifter: -4 and +5 semitones |
| `alias_mean_db_lower` | amp, pitch_shifter | The same numbers, **averaged** over all tones and settings: steadier than the worst, which is one tone of one setting. At the top of the sweep the cabinet takes the amp's fundamental away, so the figure is large there (the worst is about -1 dB) |
| `click_on_db_lower`, `click_off_db_lower` | all (bells: on only) | The largest sample-to-sample jump after a 4 kHz high-pass (`measure::click_db`, dB of full scale) at the start and at the end of a note: instruments over a few notes of their range (the drums over seven hits), effects over a 400 Hz burst of 60 whole waves. It reads **everything above 4 kHz in the window, the note's own bright content too** (the drums' hits and the bells' strike are bright, so theirs are high): it tells a click from none in the same note, it does not rate the note |
| `click_jump_db_lower` | all | The same, over a held note (effects: a held tone) while one setting is jumped from its start to the other end and back; the worst setting. Instruments: each knob of the pedal at both ends (the bass and the drums over each voice and kit; the drums' Tune, Damping and the hi-hat pedal; not Volume). Amp: each switch and dial from the default (about 25, listed in `amp/src/clean.rs`). Pitch shifter: Bypass, the shift's ends, Max Latency, Smoothness, Blend. Where the jump is smaller than the note's own bright content, it is hidden under it |
| `noise_db_lower` | all | RMS level (dB of full scale, -200 for silence) of the second after the last note has died (instruments: 30 to 40 s for the pad, bells and drums, whose tails are long; 8 s for the bass), or of the second after 2 s of digital silence in (effects; the amp at its hottest: Gain full, drive and fuzz on, no gate, delay and reverb on) |
| `dc_db_lower` | all | The level of the mean of that same second |
| `evenness_db_lower` | bass, pad, bells | The loudest note's K-weighted loudness (`measure::loudness_k`) minus the quietest's, in dB, over the range: bass E1 to G4 (every note, both voices, first second), pad C2 to C6 (every second note, first 4 s), bells C3 to C7 (every second note, first 2 s), each alone at velocity 0.8. The drums have no range |
| `cpu_us_lower`, `cpu_default_us_lower` | all | Microseconds of one 128-sample block at 48 kHz, **per sounding note** for the instruments (the bass plays one string; the pad and the bells four notes, the drums a kick, a snare, a closed hat and a crash), the fastest of 5 runs. Amp: its hottest settings and (`cpu_default_us_lower`) its default. Wall clock, so noisy: read it with its spread |

`noise_db_lower` and `dc_db_lower` are at the floor, -200, in the baseline: a tail that has underflowed to zero. They are there to catch a
plugin that starts to hiss or drift, and cannot get better.

### Guards

| Name | What |
|------|------|
| `ids_ok_<plugin>`, `no_alloc_ok_<plugin>` | 1 when the plugin's `ids` and `no_alloc` tests ran (at least one test) and passed, else 0 |

Not scored: the plugins' sound reports (`scripts/sound-reports.sh`) stay the check of the `Sound` workflow on a pull request that changes a
plugin; the pull request says where they differ and why.

## Baseline

`baseline.json` is the card scored on `main` when the track was made (`scripts/scorecard.sh clean --set all --repeat 3`, means). The numbers
are deterministic except the CPU ones, so their spread is 0 and any change counts (the file keeps full precision for that reason); the CPU numbers are the noise: on a shared cloud machine their spread was a third to a half of the value, so a CPU change under that is not a change. Only the cloud's CPU was measured: a baseline on the PC (`scripts/scorecard.sh clean --set all --repeat 3`, on the standing issue "Checks on a real machine") is the one to trust for CPU.

## Trade-offs for the coach

A fix to aliasing may cost CPU (oversampling): `CLAUDE.md` says low latency over audio quality, so the coach chooses per plugin which to
favour and says it in the plan.

## Don't try again

Nothing yet.
