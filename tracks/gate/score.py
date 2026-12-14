#!/usr/bin/env python3
"""The parts of the gate track's scorecard that are not shell (tracks/gate/score.sh calls them). Needs numpy only.

  score.py card --set <set> --mode corpus|synthetic [--corpus <dir>] --bench <amp_bench exe> --work <dir>
                [--cpu <log of gate_cpu_report>] [--ok name=0|1 ...]
      plays every take of the set through the gate and a high-gain amp (amp_bench --gate-thresh-db), at each Gain and each threshold
      position, and prints the scorecard, {"target": {...}, "guards": {...}, "set": "..."}. A table per take goes to stderr.

What is measured (tracks/gate/README.md has the table): on the dry take, the gaps (stretches of 100 ms or more, from 250 ms after a note, more than 40 dB under its
loudest notes) and the onsets of its notes; on the two renders of the take through the amp, with the gate and without, the gaps' energy,
the first 20 ms after each onset, how long each note lasts, and on the gate's gain trace how often it reopens inside a note.
A take that cannot be scored (no gap, no onset, a file that is not there, a sample rate that differs, a nan) stops the run with a
message: nothing is left out of a median.
"""
import argparse
import json
import math
import os
import re
import subprocess
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.join(ROOT, "tools", "amp_opt"))
sys.path.insert(0, os.path.join(ROOT, "scripts"))

AMP = "thunder"
"""The high-gain amp the takes are played through: Thunder, modern tight high gain (plugins/amp/CLAUDE.md)."""
GAINS = (0.7, 1.0)
POSITIONS = (("default", -60.0), ("low", -70.0), ("high", -50.0))
"""The gate's threshold in dBFS: the default of the plugin (settings.rs), and one position either side of it. Release stays at its
default, 100 ms."""
RELEASE_MS = 100.0
GAP_BELOW_DB = 40.0
GAP_MIN_MS = 100.0
GAP_SETTLE_MS = 250.0
ONSET_RISE_DB = 6.0
ONSET_WITHIN_DB = 35.0
ONSET_SPACING_MS = 80.0
ATTACK_MS = 20.0
NOTE_MAX_S = 2.0
TAIL_ABOVE_DB = 12.0
TAIL_CUT_DB = 6.0
REOPEN_AFTER_MS = 30.0
HISS_CAP_DB = 60.0
NAMES = ("hiss_out_db", "attack_loss_db_lower", "tail_lost_ms_lower", "chatter_per_note_lower")


def fail(message):
    sys.exit(f"gate score: {message}")


# ---- what is found on the dry take ----

def frame_db(x, n):
    """Level in dB of each block of n samples (rms), with a floor of -200 dB."""
    k = len(x) // n
    if k == 0:
        fail("a take shorter than one frame")
    rms = np.sqrt(np.mean(x[: k * n].astype(np.float64).reshape(k, n) ** 2, axis=1))
    return 20 * np.log10(np.maximum(rms, 1e-10))


def gap_frames(dry, sr):
    """The 10 ms frames of the stretches that are more than GAP_BELOW_DB under the loudest notes of the take (the 99th percentile of its
    10 ms levels), without the first GAP_SETTLE_MS of a stretch (the note still dying away) and only where GAP_MIN_MS or more is left.
    Returns a boolean per frame."""
    n = int(sr * 0.01)
    level = frame_db(dry, n)
    quiet = level < np.percentile(level, 99) - GAP_BELOW_DB
    need = int(GAP_MIN_MS / 10)
    settle = int(GAP_SETTLE_MS / 10)
    out = np.zeros(len(level), dtype=bool)
    i = 0
    while i < len(quiet):
        if not quiet[i]:
            i += 1
            continue
        j = i
        while j < len(quiet) and quiet[j]:
            j += 1
        if j - i - settle >= need:
            out[i + settle:j] = True
        i = j
    if not out.any():
        fail("the take has no gap more than 40 dB under its loudest notes")
    return out


def onsets(dry, sr):
    """Sample indices where a note starts: a 5 ms frame at least ONSET_RISE_DB over everything in the 20 ms before it, within
    ONSET_WITHIN_DB of the loudest notes, and at least ONSET_SPACING_MS after the last onset."""
    n = int(sr * 0.005)
    level = np.concatenate([np.full(4, -200.0), frame_db(dry, n)])  # silence before the take, so a note at its very start is found
    top = np.percentile(level, 99)
    found = []
    for i in range(4, len(level)):
        if level[i] < top - ONSET_WITHIN_DB or level[i] - level[i - 4:i].max() < ONSET_RISE_DB:
            continue
        if found and (i - found[-1]) * n < sr * ONSET_SPACING_MS / 1000:
            continue
        found.append(i)
    if not found:
        fail("the take has no note onset")
    return [(i - 4) * n for i in found]


# ---- what is measured on the renders ----

def energy_db_ratio(before, after):
    """10 log10 of the energy before over the energy after: how far down it went (negative when it came up)."""
    return 10 * math.log10((float(np.sum(before.astype(np.float64) ** 2)) + 1e-12) / (float(np.sum(after.astype(np.float64) ** 2)) + 1e-12))


def hiss_out_db(plain, gated, gaps, sr):
    """How far the gate took down what the amp played in the gaps, in dB (capped at HISS_CAP_DB so a gate that closes all the way does not
    set the number by the floor of the arithmetic)."""
    n = int(sr * 0.01)
    mask = np.repeat(gaps, n)
    mask = np.concatenate([mask, np.zeros(len(plain) - len(mask), dtype=bool)])
    return min(HISS_CAP_DB, energy_db_ratio(plain[mask], gated[mask]))


def attack_loss_db(plain, gated, starts, sr):
    """The mean over the onsets of what the gate cost in the first ATTACK_MS of the note, in dB (0 where it cost nothing)."""
    n = int(sr * ATTACK_MS / 1000)
    return float(np.mean([max(0.0, energy_db_ratio(plain[s:s + n], gated[s:s + n])) for s in starts]))


def note_spans(starts, length, sr):
    return [(s, min(starts[i + 1] if i + 1 < len(starts) else length, s + int(NOTE_MAX_S * sr))) for i, s in enumerate(starts)]


def tail_lost_ms(plain, gated, dry, gaps, starts, sr):
    """The mean over the notes of how long the gate had the note more than TAIL_CUT_DB down while the note was still clearly there: the
    10 ms frames of the note (to the next onset, at most NOTE_MAX_S) in which the dry take is more than TAIL_ABOVE_DB over the take's own
    hiss (the median level of its gaps) and the render with the gate is more than TAIL_CUT_DB under the render without it. What the amp
    makes of the hiss after the note has gone is not a tail: the dry take says where the note ends."""
    n = int(sr * 0.01)
    level = frame_db(dry, n)
    floor = float(np.median(level[gaps]))
    env_p, env_g = frame_db(plain, n), frame_db(gated, n)
    lost = []
    for a, b in note_spans(starts, len(plain), sr):
        fa, fb = a // n, min(b // n, len(level), len(env_p), len(env_g))
        if fb - fa < 3:
            continue
        there = level[fa:fb] > floor + TAIL_ABOVE_DB
        cut = env_g[fa:fb] < env_p[fa:fb] - TAIL_CUT_DB
        lost.append(10.0 * float(np.sum(there & cut)))
    if not lost:
        fail("no note long enough to measure a tail")
    return float(np.mean(lost))


def chatter_per_note(trace, starts, sr):
    """The mean over the notes of how often the gate went back to open after the first 30 ms of the note (not counting the last 30 ms,
    where the next note opens it): an opening and closing more than once inside one note."""
    guard = int(sr * REOPEN_AFTER_MS / 1000)
    open_ = trace >= 0.5
    rises = np.flatnonzero(~open_[:-1] & open_[1:]) + 1
    counts = []
    for a, b in note_spans(starts, len(trace), sr):
        counts.append(int(np.sum((rises > a + guard) & (rises < b - guard))))
    return float(np.mean(counts))


def score_take(plain, gated, trace, dry, sr):
    """The four numbers of one take at one Gain and one threshold."""
    gaps, starts = gap_frames(dry, sr), onsets(dry, sr)
    n = min(len(plain), len(gated), len(trace))
    plain, gated, trace = plain[:n], gated[:n], trace[:n]
    return {
        "hiss_out_db": hiss_out_db(plain, gated, gaps, sr),
        "attack_loss_db_lower": attack_loss_db(plain, gated, starts, sr),
        "tail_lost_ms_lower": tail_lost_ms(plain, gated, dry, gaps, starts, sr),
        "chatter_per_note_lower": chatter_per_note(trace, starts, sr),
    }


def aggregate(rows):
    """rows: [(take, gain, position, {name: value})]. The median over the takes, then the mean over the Gains, per position and name:
    `<position>_<name>`."""
    target = {}
    for position, _ in POSITIONS:
        for name in NAMES:
            per_gain = []
            for gain in GAINS:
                values = [r[3][name] for r in rows if r[1] == gain and r[2] == position]
                if not values:
                    fail(f"no take at Gain {gain} and the {position} threshold")
                per_gain.append(float(np.median(values)))
            target[f"{position}_{name}"] = float(np.mean(per_gain))
    return target


# ---- the takes ----

SYNTHETIC = (("train", "a", 6, 1.2), ("train", "b", 4, 1.6), ("heldout", "c", 5, 1.4), ("heldout", "d", 4, 1.0))
HISS_DB = -78.0


def made_up_take(name, notes, spacing, sr=48000):
    """A made-up take: `notes` plucks (eight partials, fast decay, a click at the start) one `spacing` seconds apart, the last one with
    1.5 s to ring out, over steady hiss at HISS_DB (rms). The loudest notes peak at -12 dBFS. Seeded by the name."""
    rng = np.random.default_rng(ord(name))
    out = np.zeros(int(sr * (notes * spacing + 1.5)))
    t = np.arange(int(sr * 0.8)) / sr
    for i in range(notes):
        f0 = 82.41 * 2 ** (rng.integers(0, 12) / 12)
        note = sum(np.sin(2 * np.pi * f0 * k * t + rng.uniform(0, 6.28)) * np.exp(-t * (4 + 2 * k)) / k for k in range(1, 9))
        note = note + rng.standard_normal(len(t)) * np.exp(-t * 200) * 0.3
        start = int(i * spacing * sr)
        out[start:start + len(t)] += note
    out = out / np.max(np.abs(out)) * 10 ** (-12 / 20)
    hiss = rng.standard_normal(len(out))
    hiss *= 10 ** (HISS_DB / 20) / np.sqrt(np.mean(hiss ** 2))
    return (out + hiss).astype(np.float32)


def synthetic_takes(work):
    import audio
    takes = []
    for s, name, notes, spacing in SYNTHETIC:
        path = os.path.join(work, f"take_{name}.wav")
        audio.write_mono_wav(path, made_up_take(name, notes, spacing), 48000)
        takes.append({"name": name, "set": s, "di": path})
    return takes


def corpus_takes(corpus):
    """The rhythm and solo takes of guitar-di/ (kinds by the name, as scripts/corpus.py does), each in the set split.json gives it."""
    import corpus as corpus_py
    with open(os.path.join(corpus, "split.json"), encoding="utf-8") as f:
        split = json.load(f)
    takes = []
    for s in ("train", "heldout"):
        for rel in sorted(split.get(s, [])):
            if not rel.startswith("guitar-di/"):
                continue
            kind = corpus_py.kind_of(os.path.basename(rel), corpus_py.KIND_TOKENS)
            if kind in ("rhythm", "solo"):
                takes.append({"name": os.path.splitext(os.path.basename(rel))[0], "set": s, "di": os.path.join(corpus, rel), "kind": kind})
    missing = [t["di"] for t in takes if not os.path.exists(t["di"])]
    if missing:
        fail(f"not on disk: {missing[0]}")
    return takes


def select(takes, wanted):
    chosen = [t for t in takes if wanted == "all" or t["set"] == wanted]
    if not chosen:
        fail(f"no take in the set {wanted}")
    return chosen


# ---- the renders ----

def bench(exe, di, out, gain, gate=None, trace=None):
    cmd = [exe, "--amp", AMP, "--di", di, "--out", out, "--gain", f"{gain:.4f}"]
    if gate is not None:
        cmd += ["--gate-thresh-db", f"{gate:.4f}", "--gate-release-ms", f"{RELEASE_MS:.4f}", "--gate-trace", trace]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        fail(f"amp_bench failed on {di}: {r.stderr.strip()}")


def measure(exe, take, work):
    """[(gain, position, numbers)] of one take."""
    import audio
    dry, sr = audio.read_mono_wav(take["di"])
    rows = []
    for gain in GAINS:
        plain_path = os.path.join(work, f"plain_{take['name']}_{gain}.wav")
        bench(exe, take["di"], plain_path, gain)
        plain, plain_sr = audio.read_mono_wav(plain_path)
        for position, threshold in POSITIONS:
            out, trace_path = (os.path.join(work, f"{kind}_{take['name']}_{gain}_{position}.wav") for kind in ("gated", "trace"))
            bench(exe, take["di"], out, gain, threshold, trace_path)
            gated, gated_sr = audio.read_mono_wav(out)
            trace, trace_sr = audio.read_mono_wav(trace_path)
            if not (sr == plain_sr == gated_sr == trace_sr):
                fail(f"{take['name']}: the sample rates differ ({sr}, {plain_sr}, {gated_sr}, {trace_sr})")
            numbers = score_take(plain, gated, trace, dry, sr)
            if not all(math.isfinite(v) for v in numbers.values()):
                fail(f"{take['name']}: a measure came out nan or infinite")
            rows.append((gain, position, numbers))
    return rows


# ---- the guards ----

def cpu_ns(text):
    m = re.search(r"^gate_cpu_ns_per_sample\s+([\d.]+)", text, re.M)
    if not m:
        fail("the gate_cpu_report log has no gate_cpu_ns_per_sample line")
    return float(m.group(1))


def card(args):
    if args.mode == "synthetic":
        takes = synthetic_takes(args.work)
    else:
        if not (args.corpus and os.path.exists(os.path.join(args.corpus, "split.json"))):
            fail("the corpus mode needs --corpus <dir> with split.json")
        takes = corpus_takes(args.corpus)
    chosen = select(takes, args.set)
    rows = []
    print(f"{'take':16} {'Gain':>4} {'position':8} " + " ".join(f"{n:>24}" for n in NAMES), file=sys.stderr)
    for take in chosen:
        for gain, position, numbers in measure(args.bench, take, args.work):
            rows.append((take["name"], gain, position, numbers))
            print(f"{take['name']:16} {gain:4} {position:8} " + " ".join(f"{numbers[n]:24.3f}" for n in NAMES), file=sys.stderr)
    target = aggregate(rows)
    guards = {}
    if args.cpu:
        with open(args.cpu, encoding="utf-8") as f:
            guards["gate_cpu_ns_per_sample_lower"] = cpu_ns(f.read())
    for item in args.ok or []:
        k, v = item.split("=", 1)
        if v not in ("0", "1"):
            fail(f"{k} is 0 or 1, not {v}")
        guards[k] = float(v)
    for section in (target, guards):
        for k, v in section.items():
            if not math.isfinite(v):
                fail(f"{k} came out {v}")
    print(json.dumps({"target": {k: round(v, 4) for k, v in target.items()},
                      "guards": {k: round(v, 4) for k, v in guards.items()}, "set": args.set}, indent=1))


def main():
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("card")
    c.add_argument("--set", required=True, choices=("train", "heldout", "all"))
    c.add_argument("--mode", required=True, choices=("corpus", "synthetic"))
    c.add_argument("--corpus")
    c.add_argument("--bench", required=True)
    c.add_argument("--work", required=True)
    c.add_argument("--cpu", metavar="LOG")
    c.add_argument("--ok", nargs="*")
    card(p.parse_args())


if __name__ == "__main__":
    main()
