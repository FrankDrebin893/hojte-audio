#!/usr/bin/env python3
"""The parts of the amp track's scorecard that are not shell (tracks/amp/score.sh calls them). Needs numpy only.

  score.py card --set <set> --mode corpus|synthetic [--corpus <dir>] --bench <amp_bench exe> --work <dir>
                [--spectrum <reference.txt> <amp_report log>] [--cpu <amp_report log>] [--ok name=0|1 ...]
      renders every case of the set through amp_bench and scores it against its reference with tools/amp_opt/loss.py,
      and prints the scorecard, {"target": {...}, "guards": {...}, "set": "..."}

The cases (tracks/amp/README.md says where they come from) are a dry take, an amp, a Gain position and a reference. A case that cannot be
scored (a file that is not there, a tone with no entry in tones.json, a group with no case in the set, a sample rate that differs, a nan)
stops the run with a message: nothing is left out of a median.
"""
import argparse
import glob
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

GROUPS = ("clean", "crunch", "metal")
DIALS = ("in_gain_db", "gain", "bass", "mid", "treble", "presence", "master")


def fail(message):
    sys.exit(f"amp score: {message}")


# ---- the cases ----

def group_of_di(path):
    """The group of a bench take, from its file name: di_clean.wav, di_crunch.wav, di_metal.wav."""
    stem = os.path.splitext(os.path.basename(path))[0]
    for group in GROUPS:
        if stem.endswith(group):
            return group
    fail(f"the take {path} is not clean, crunch or metal by its name")


def bench_cases(root):
    """The training cases of bench/cases/*.json: the takes the amps were tuned on. A case file is `<amp>_head.json` (the amp without its
    cabinet, `cab_off`) or `<amp>_cab.json`. speaker_*.json tune a built-in cabinet and name no amp: they are not scored here."""
    cases = []
    for path in sorted(glob.glob(os.path.join(root, "bench", "cases", "*.json"))):
        stem = os.path.splitext(os.path.basename(path))[0]
        if stem.startswith("speaker_"):
            continue
        m = re.fullmatch(r"([a-z0-9]+)_(head|cab)", stem)
        if not m:
            fail(f"{path}: the file is named neither <amp>_head nor <amp>_cab nor speaker_*")
        with open(path, encoding="utf-8") as f:
            entries = json.load(f)
        for entry in entries:
            case = {k: entry[k] for k in DIALS if k in entry}
            case.update(name=entry["name"], amp=m.group(1), set="train", group=group_of_di(entry["di"]),
                        di=os.path.join(root, entry["di"]), ref=os.path.join(root, entry["ref"]),
                        cab_off=bool(entry.get("cab_off", False)))
            cases.append(case)
    if not cases:
        fail("bench/cases holds no case of an amp")
    return cases


def corpus_cases(corpus, tones_path):
    """The cases of the private corpus: amp-ref/<take>__<tone>.wav is the dry take guitar-di/<take>.wav played through the tone <tone>.
    tones.json says, per tone, the amp, the group and the dials that tone corresponds to; a tone it does not know stops the run."""
    with open(os.path.join(corpus, "split.json"), encoding="utf-8") as f:
        split = json.load(f)
    with open(tones_path, encoding="utf-8") as f:
        tones = json.load(f)["tones"]
    di_set = {rel: s for s in ("train", "heldout") for rel in split.get(s, []) if rel.startswith("guitar-di/")}
    cases = []
    for s in ("train", "heldout"):
        for rel in sorted(split.get(s, [])):
            if not rel.startswith("amp-ref/"):
                continue
            stem = os.path.splitext(os.path.basename(rel))[0]
            if "__" not in stem:
                continue  # one of the bench's own references, not a render of a take
            take, tone = stem.split("__", 1)
            if tone not in tones:
                fail(f"{rel}: the tone '{tone}' has no entry in tones.json (the amp, group and dials it was made with)")
            tone_def = tones[tone]
            di_rel = next((r for r in di_set if os.path.splitext(os.path.basename(r))[0] == take), None)
            if di_rel is None:
                fail(f"{rel}: no dry take guitar-di/{take}.wav in split.json")
            if di_set[di_rel] != s:
                fail(f"{rel} is in {s} but its take is in {di_set[di_rel]}")
            if tone_def.get("group") not in GROUPS:
                fail(f"tones.json: the group of '{tone}' is clean, crunch or metal, not {tone_def.get('group')}")
            case = {k: tone_def[k] for k in DIALS if k in tone_def}
            case.update(name=stem, amp=tone_def["amp"], set=s, group=tone_def["group"], di=os.path.join(corpus, di_rel),
                        ref=os.path.join(corpus, rel), cab_off=bool(tone_def.get("cab_off", False)))
            cases.append(case)
    return cases


def select(cases, wanted):
    sets = ("train", "heldout") if wanted == "all" else (wanted,)
    chosen = [c for c in cases if c["set"] in sets]
    for group in GROUPS:
        if not any(c["group"] == group for c in chosen):
            fail(f"no {group} case in the set {wanted}")
    return chosen


# ---- the made-up cases, for a session that has no corpus ----

# (set, take, group, the amp scored, the amp that plays the reference, Gain). The reference is another amp of ours at the same Gain: the
# numbers prove the plumbing, not the sound (tracks/amp/README.md, "Baseline")
SYNTHETIC = (
    ("train", "a", "clean", "wood", "clear", 0.5),
    ("train", "a", "crunch", "crack", "song", 0.5),
    ("train", "a", "metal", "edge", "thunder", 0.8),
    ("train", "b", "crunch", "spark", "glow", 0.3),
    ("heldout", "c", "clean", "snap", "clear", 0.5),
    ("heldout", "c", "crunch", "crack", "song", 0.7),
    ("heldout", "c", "metal", "edge", "thunder", 0.8),
)
TAKE_NOTES = {"a": (40, 43, 47, 45), "b": (38, 45, 50, 43), "c": (41, 46, 48, 40)}


def made_up_take(name, sr=48000):
    """Four plucked notes of eight decaying partials, 0.7 s each, a little noise at each pluck, peaking at -12 dBFS. Seeded by the take's name."""
    rng = np.random.default_rng(ord(name))
    out = np.zeros(int(sr * 0.7) * len(TAKE_NOTES[name]) + sr // 2, dtype=np.float64)
    t = np.arange(int(sr * 0.7)) / sr
    for i, midi in enumerate(TAKE_NOTES[name]):
        f0 = 440 * 2 ** ((midi - 69) / 12)
        note = sum(np.sin(2 * np.pi * f0 * k * t + rng.uniform(0, 6.28)) * np.exp(-t * (3 + k)) / k for k in range(1, 9))
        note = note + rng.standard_normal(len(t)) * np.exp(-t * 80) * 0.2
        start = i * len(t)
        out[start:start + len(t)] += note
    return (out / np.max(np.abs(out)) * 10 ** (-12 / 20)).astype(np.float32)


def synthetic_cases(work, exe):
    import audio  # tools/amp_opt
    from optimize import run_amp_bench
    cases = []
    for s, take, group, amp, ref_amp, gain in SYNTHETIC:
        di = os.path.join(work, f"take_{take}.wav")
        if not os.path.exists(di):
            audio.write_mono_wav(di, made_up_take(take), 48000)
        ref = os.path.join(work, f"ref_{take}_{group}_{ref_amp}_{gain}.wav")
        if not os.path.exists(ref):
            run_amp_bench(exe, ref_amp, di, ref, gain=gain)
        cases.append({"name": f"{take}_{group}_{amp}_gain{gain}", "amp": amp, "set": s, "group": group, "di": di, "ref": ref,
                      "cab_off": False, "gain": gain})
    return cases


# ---- the measures ----

def measure(exe, case, out_wav):
    """(mr_stft, envelope dB, {band: |delta| dB}) of the amp of a case against its reference."""
    import audio
    from loss import evaluate_pair
    from optimize import run_amp_bench
    run_amp_bench(exe, case["amp"], case["di"], out_wav, cab_off=case["cab_off"], **{k: case[k] for k in DIALS if k in case})
    ref, ref_sr = audio.read_mono_wav(case["ref"])
    cand, cand_sr = audio.read_mono_wav(out_wav)
    if ref_sr != cand_sr:
        fail(f"{case['name']}: the reference is at {ref_sr} Hz, the render at {cand_sr} Hz")
    m = evaluate_pair(ref, cand, ref_sr)
    row = (m["mr_stft"], m["envelope_db"], {k: abs(v) for k, v in m["bands_db"].items()})
    if not (math.isfinite(row[0]) and math.isfinite(row[1]) and all(math.isfinite(v) for v in row[2].values())):
        fail(f"{case['name']}: a measure came out nan or infinite")
    return row


def aggregate(rows):
    """rows: [(group, mr_stft, envelope_db, {band: |delta|})]. Per group, the median of the multi-resolution STFT loss, the median of the
    10 ms envelope loss, and the largest over the seven bands of a band's median absolute delta (a median per band, so one odd case does
    not set the number; the largest, so that no band is hidden by the others)."""
    target = {}
    for group in GROUPS:
        rs = [r for r in rows if r[0] == group]
        if not rs:
            fail(f"no {group} case to score")
        target[f"{group}_mr_stft_lower"] = float(np.median([r[1] for r in rs]))
        target[f"{group}_envelope_db_lower"] = float(np.median([r[2] for r in rs]))
        bands = rs[0][3].keys()
        target[f"{group}_band_db_lower"] = float(max(np.median([r[3][b] for r in rs]) for b in bands))
    return target


# ---- the guards ----

def cpu_lines(text):
    """{amp: percent of a core at 48 kHz, the amp playing chords} from amp_report's block-time table."""
    out = {}
    for line in text.splitlines():
        m = re.match(r"^(\S+)\s+48000(?:\.0)?\s+Hz\s+playing\s+[\d.]+ us\s+([\d.]+) %", line)
        if m:
            out[m.group(1).lower()] = float(m.group(2))
    if not out:
        fail("amp_report's log has no 'playing' line at 48000 Hz")
    return out


def worst_spread_loss(reference_text, report_text):
    """The most any pair of amps lost of its difference in an octave band of amp_report's Spectrum section (averaged over the Gain rows),
    against the committed reference; 0 when no pair came closer. The limit is 1 dB (tools/amp_opt/blend.py check_limit says which pair)."""
    import blend
    try:
        edges, ref = blend.parse_spectrum(reference_text)
        _, now = blend.parse_spectrum(report_text)
    except blend.BlendError as e:
        fail(str(e))
    if set(ref) != set(now):
        fail("the Spectrum reference and the report hold different amps")
    mean_r = {n: blend._mean_rows(r) for n, r in ref.items()}
    mean_n = {n: blend._mean_rows(r) for n, r in now.items()}
    names = sorted(mean_r)
    worst = 0.0
    for i, x in enumerate(names):
        for y in names[i + 1:]:
            for bx, by, ax, ay in zip(mean_r[x], mean_r[y], mean_n[x], mean_n[y]):
                worst = max(worst, abs(bx - by) - abs(ax - ay))
    return worst


def card(args):
    if args.mode == "synthetic":
        cases = synthetic_cases(args.work, args.bench)
    else:
        if not (args.corpus and os.path.exists(os.path.join(args.corpus, "split.json"))):
            fail("the corpus mode needs --corpus <dir> with split.json")
        cases = bench_cases(ROOT) + corpus_cases(args.corpus, os.path.join(HERE, "tones.json"))
        missing = [p for c in cases for p in (c["di"], c["ref"]) if not os.path.exists(p)]
        if missing:
            fail(f"not on disk: {missing[0]}")
    chosen = select(cases, args.set)
    rows = []
    for i, case in enumerate(chosen):
        stft, env, bands = measure(args.bench, case, os.path.join(args.work, f"cand_{i}.wav"))
        rows.append((case["group"], stft, env, bands))
    target = aggregate(rows)
    guards = {}
    if args.spectrum:
        with open(args.spectrum[0], encoding="utf-8") as f, open(args.spectrum[1], encoding="utf-8") as g:
            guards["spread_worst_loss_db_lower"] = worst_spread_loss(f.read(), g.read())
    if args.cpu:
        with open(args.cpu, encoding="utf-8") as f:
            for amp, pct in sorted(cpu_lines(f.read()).items()):
                guards[f"cpu_{amp}_pct_lower"] = pct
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
    c.add_argument("--spectrum", nargs=2, metavar=("REFERENCE", "REPORT"))
    c.add_argument("--cpu", metavar="REPORT")
    c.add_argument("--ok", nargs="*")
    a = p.parse_args()
    card(a)


if __name__ == "__main__":
    main()
