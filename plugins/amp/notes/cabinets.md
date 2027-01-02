# Cabinets: built-in and the player's own

Moved unchanged from `plugins/amp/CLAUDE.md` (issue 370); the router there says when to read it. Read it before editing the files it names.

- Besides its own cabinet an amp can play through any of the seventeen built-in cabinets
  (`SPEAKERS` in `amp/model.rs`: `1X10 SMALL`, `1X12 OPEN`, `2X12 OPEN`, `4X10 CRISP`,
  `4X12 MID`, `4X12 TIGHT`, `1X15 DEEP`, `1X8 TINY`, `2X12 PUNCH`, `4X12 HEAVY`, and the clear ones of the cabinets work that followed the ten: `1X12 CLEAR`, `1X10 SNAP`, `2X12 CHIME` and `FULL RANGE`, a woofer and a tweeter for clean and acoustic sounds, the one that is no guitar speaker, and the three of #562: `1X12 SEAL` (ids `1x12-closed`; a sealed single 12", tight at 95 Hz, honk at 1.5 kHz, bite at 3 kHz, top gone by 6 kHz), `2X12 VINT` (`2x12-vintage`; soft 85 Hz, thick 250 Hz, clear 1 kHz honk, wool-like top from 4.5 kHz, a lot of breakup) and `1X12 HUSH` (`1x12-hush`; no honk, a steep smooth top from about 4 kHz, breakup under 1 dB, a fizz-tamer); the names are at most ten letters, as the nameplate shows them; designs of their own, not the amps'), picked from
  the cabinets' drawer (a double-click on the cabinet, or the button on its nameplate at its foot, #446 and #448) after `OWN` (the second amp's has no file, only its own amp's
  cabinet and these). What the drawer says about each (its column, words and sentence) is in `guide::CABS`: a new cabinet takes an entry. A built-in cabinet is stored as `speaker:<id>` in the cabinet choice;
  the ids are frozen (a test holds them), the order may change. One this build does not have
  plays the amp's own and is shown with `?`. Picking the cabinet that already plays changes
  nothing, to the bit. The chain designs them all when the sample rate is set
- Besides a built-in cabinet an amp can play through a WAV impulse response from
  `Documents/Hojt Audio/Cabinets` (or the folder in `HOJT_CABINETS_DIR`), picked on the cabinet.
  Mono or the left channel of stereo, 8/16/24/32-bit integer or 32/64-bit float, any rate; resampled,
  trimmed so the sound arrives within 0.2 ms, cut to 40 ms, levelled like the built-in ones.
  Latency stays the same
- The cabinet choice is a persisted file name or built-in id, not a parameter and not part of
  a preset. It stays when another amp is picked. A missing or unusable file plays the amp's own
  cabinet
- Files are read on a background task (`initialize` only asks for one, which the first block hands to the host's background thread), never on the audio thread; the taps
  reach it through `CabStage` without allocating, freeing or waiting
- The folder is created the first time it is looked for with a stepper (the settings plate) or opened from the drawer's `Open folder` card, not by loading the plugin
- A 40 ms cabinet adds about 0.1 % of a core against the amp's own at any rate. Its late part is
  convolved in FFT partitions whose work is spread over the samples of a block: no added latency,
  the worst block as with the amp's own cabinet, output independent of the host's block size
- A swap to a long cabinet of the player's own starts its crossfade once its late part is there:
  about the length of the response after a short or built-in cabinet, two blocks after another
  long one. The cabinet before plays on meanwhile

- A built-in cabinet is heard on the tuning bench with `amp_bench --speaker <id>` (to the bit as the chain plays
  it, a test holds it), and `tools/amp_opt/optimize.py diagnose|run --speaker <id>` (`run` with `--mode cab`)
  scores or tunes one; the case files are `bench/cases/speaker_*.json`. Against one reference render per family
  the optimiser added low mids and lows and pulled the cabinets towards each other, so its results were not
  applied: the cabinets' tightening of #521 is a small hand-set cut (resonance Q, and the filters between 150
  and 650 Hz). Check a change with `speaker_report`: no pair of cabinets should come 1 dB closer on average
- A cabinet can be a body and not a speaker: up to three notes of its own (`CabModel.modes`, each Hz, Q and dB), which ring longer than the
  impulse response can. They are bells behind it, on with the cabinet they belong to, and `magnitude` counts them, so the curves and levels
  are right; a cabinet with `NO_MODES` skips them and is the same to the bit. Folk's own is the one that has them (#802); why they are 5.5 and
  9 dB high, and between two semitones, is in `DESIGN.md`, Cabinet. A higher or a narrower one howls on the note nearest to it
  (`test_no_note_of_the_neck_howls_for_the_body` holds each note of the neck to within 3 dB of the next). The bench changes them as `cab.mode0` to `cab.mode2`
- A built-in guitar speaker stops at about 5 kHz or lower, and one that reaches 4.6 kHz or more does it with `air_ratio` 1.0,
  the steepest: one that reaches further lets an amp's fizz through and sounds gritty. Brightness comes from the bite, not the
  roll-off. `test_a_built_in_guitar_speaker_hides_the_fizz` holds each to more than 23 dB down at 8 kHz; `FULL RANGE` is the
  exception. The measurements are in `DESIGN.md`, Cabinet. Eight bench cases (`speaker_*.json`) still score a cabinet against
  the clean acoustic reference, which is open above 5 kHz: tuning to it pulls the roll-off up again, so keep it fixed there
- Whether recorded responses should ship as cabinets is evaluated in `docs/recorded-cabinets.md` (so far: ship none
  yet, the shortlist is unheard)
- The built-in cabinets are designed at 48 kHz and resampled for every other rate (within
  0.05 dB of each other from 60 Hz to 10 kHz). A rate is designed once and kept
