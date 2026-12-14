# Track: gate

Make the amp's gate take out more of the hiss between phrases while keeping every pick attack and the tail of every note, measured on the
corpus's dry rhythm and solo takes played through the gate and a high-gain amp. Track issue: #622 (parent #614). The loop is
`.claude/skills/track/SKILL.md`; how a scorecard is read is `scripts/README.md`, "Tracks". The gate is `plugins/amp/src/gate.rs`
(read `plugins/amp/notes/levels.md` before editing it). A change here is a change of the gate's constants or its detector: never a new
parameter or More item (that needs its own spec), never an id.

## What is scored

A take is played through the gate and the amp **Thunder** with `amp_bench` (profile `optimised`, built by the script itself) at **Gain 0.7 and
1.0**, the dials at 5, the cabinet on. The gate comes in front of the input gain, as in the chain (`bench::render_buffer`; its detector
hears the take as it is). Its release is the plugin's default, 100 ms. Its threshold has three positions: the plugin's default
**-60 dBFS** (`default`), **-70** (`low`) and **-50** (`high`). Without the gate the same take is rendered once per Gain, and the gate's
gain per sample is written by `amp_bench --gate-trace`.

Where the takes come from: the corpus's `guitar-di/` takes whose names say rhythm or solo (`scripts/corpus.py`, `KIND_TOKENS`), each
in the set `split.json` gives it. Without the corpus (`GATE_TRACK_SYNTHETIC=1`) they are four made-up takes (`made_up_take` in
`score.py`: plucked notes over hiss at -78 dBFS).

Found on the **dry take**:

- **Gaps**: the 10 ms frames in stretches more than 40 dB under the take's loudest notes (the 99th percentile of its 10 ms levels),
  leaving out the first 250 ms of a stretch (the note still dying away) and only where 100 ms or more is left
- **Onsets**: a 5 ms frame at least 6 dB over everything in the 20 ms before it, within 35 dB of the loudest notes, 80 ms after the last

### Target: for each threshold position `<position>` in `default`, `low`, `high`

Each number is the median over the take's of the set, then the mean over the two Gains.

| Name | What | Better |
|------|------|--------|
| `<position>_hiss_out_db` | How far the gate took down what the amp plays in the gaps: the energy with the amp alone over the energy with the gate, in dB, capped at 60 | higher |
| `<position>_attack_loss_db_lower` | The mean over the onsets of what the gate cost in the first 20 ms of the note, in dB (0 when it cost nothing) | lower |
| `<position>_tail_lost_ms_lower` | The mean over the notes of how long the gate had the note more than 6 dB down while the dry take was still more than 12 dB over its own hiss (the median level of its gaps). What the amp makes of hiss after the note has gone is not a tail: the dry take says where the note ends | lower |
| `<position>_chatter_per_note_lower` | The mean over the notes of how often the gate went back to open (gain through 0.5) after the first 30 ms of the note and before its last 30 ms: opened and closed more than once inside one note | lower |

A take with no gap or no onset, a file that is not there, a sample rate that differs, an `amp_bench` that fails or a nan stops the run
with a message; nothing is left out of a median. Read the per-take table of a run (`score.sh` prints it on stderr) before a pull request
says what it kept: the numbers of `heldout` are shown per take.

The `hiss_out_db` of a position saturates at 60 when the gate closes all the way: there is nothing to win in it then, and a change
must not pay for it elsewhere. The `low` position is where hiss that peaks above -70 dBFS keeps the gate open: more hiss out there
comes from the detector, not from a higher threshold.

### Guards (may not get worse)

| Name | What |
|------|------|
| `gate_tests_ok` | 1 when the gate's tests (`gate::tests`) and the chain's (`chain::tests::test_gate*`, `test_the_gate*`) pass |
| `ids_ok`, `no_alloc_ok` | 1 when the amp's `ids` and `no_alloc` tests pass |
| `gate_cpu_ns_per_sample_lower` | `gate_cpu_report` (`gate.rs`): nanoseconds a sample at 48 kHz, the best of seven runs. Wall clock, so read it with its spread; the comparator calls it worse past twice its own noise |

`python3 -I tracks/gate/test-score.py` tests the finding of gaps and onsets, each measure and the aggregation on made-up signals (not yet a
step of `check.sh`: a scorecard change comes alone, so wiring it in is a pull request of its own). A run needs python with numpy and a Rust
toolchain; about half a minute warm.

## Baseline

`baseline.json` is scored **synthetically** (`GATE_TRACK_SYNTHETIC=1 scripts/scorecard.sh gate --set all --repeat 3`), because the corpus is
not reachable from a cloud session. It proves the plumbing and the guards, not the sound: the made-up takes have no pick noise, no
sustain and no room. The real baseline is the first PC step, on the standing issue "Checks on a real machine":
`CORPUS_DIR=<listen/corpus> scripts/scorecard.sh gate --set all --repeat 3`, on `main`, committed as `baseline.json`.

The card does not record which mode made it. `GATE_TRACK_SYNTHETIC=1` wins over `CORPUS_DIR`, so the nightly run must not set it once the real
baseline has replaced the synthetic one; comparing a synthetic card with a real baseline, or the reverse, means nothing. Until then a
nightly run in the cloud has no corpus: it sets the variable only to prove the plumbing, never to judge a change of sound.

## Don't try again

Nothing yet.
