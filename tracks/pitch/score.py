#!/usr/bin/env python3
"""The parts of the pitch track's scorecard that are not shell (tracks/pitch/score.sh calls them).

  score.py takes <corpus dir> <train|heldout|all> [<takes.txt>]
      prints the paths of the takes of the set, one per line
  score.py card --set <set> --t15 <log> --t50 <log> --keep4 <log> --keep6 <log> --quality <log> --ids <0|1> --no-alloc <0|1>
      prints the scorecard, {"target": {...}, "guards": {...}, "set": "..."}

The logs are the output of scripts/pitch-bench/run.sh (with its stderr) and of the `quality_report` test. Stdlib only.
"""
import argparse
import glob
import json
import os
import re
import sys

NUMBER = r"-?\d+(?:\.\d+)?|nan"
ROW = re.compile(rf"^(\S.*?)\s+((?:(?:{NUMBER})\s*){{7}})$")
RENDER = re.compile(r"^([\d.]+) s of audio in ([\d.]+) s")
FIELDS = ("tone", "fine", "junk", "shape", "attack", "level", "lag")


def takes(corpus, wanted, listing=None):
    """The dry takes of a set: guitar-di/ files that split.json puts in it, narrowed to the stems of a list when there is one."""
    with open(os.path.join(corpus, "split.json"), encoding="utf-8") as f:
        split = json.load(f)
    sets = ("train", "heldout") if wanted == "all" else (wanted,)
    rels = sorted(rel for s in sets for rel in split.get(s, []) if rel.startswith("guitar-di/"))
    if listing and os.path.exists(listing):
        with open(listing, encoding="utf-8") as f:
            stems = {line.strip() for line in f if line.strip() and not line.startswith("#")}
        rels = [r for r in rels if os.path.splitext(os.path.basename(r))[0] in stems]
    paths = [os.path.join(corpus, r) for r in rels]
    missing = [p for p in paths if not os.path.exists(p)]
    if missing or not paths:
        sys.exit(f"score.py: no takes for set {wanted}" if not paths else f"score.py: not on disk: {missing[0]}")
    return paths


def bench_rows(text):
    """Every table of run.sh's output: {(take, 'alone' or 'rig'): {field: number}} for the row of the render named `here`."""
    rows, key = {}, None
    for line in text.splitlines():
        head = re.match(r"^== (.+?), (-?\d+) semitones: (the pedal alone|through the rig)", line)
        if head:
            key = (head.group(1), "alone" if "alone" in head.group(3) else "rig")
            continue
        row = ROW.match(line.rstrip())
        if key and row and row.group(1).strip() == "here":
            rows[key] = dict(zip(FIELDS, (float(v) for v in row.group(2).split())))
    return rows


def mean(values):
    values = [v for v in values if v == v]
    if not values:
        sys.exit("score.py: a table has no number to average")
    return sum(values) / len(values)


def bench_mean(text, where, field):
    rows = bench_rows(text)
    return mean(r[field] for (take, w), r in rows.items() if w == where)


def cpu_percent(text):
    """Seconds spent per second of audio by pitch_render, in percent of one core."""
    audio = spent = 0.0
    for line in text.splitlines():
        m = RENDER.match(line.strip())
        if m:
            audio += float(m.group(1))
            spent += float(m.group(2))
    if not audio:
        sys.exit("score.py: pitch_render printed no timing")
    return 100.0 * spent / audio


def chord_artifacts(text):
    """E and Am at -5 and -12 semitones from quality_report's table of ringing strings (dB, lower is cleaner)."""
    lines = text.splitlines()
    start = next((i for i, l in enumerate(lines) if "ringing strings" in l), None)
    if start is None:
        sys.exit("score.py: no table of ringing strings in the quality report")
    header = next(i for i in range(start, len(lines)) if lines[i].split()[:1] == ["st"])
    names = lines[header].split()[1:]
    out = {}
    for line in lines[header + 1 :]:
        cells = line.split()
        if not cells:
            break
        if int(cells[0]) in (-5, -12):
            by_name = dict(zip(names, (float(c) for c in cells[1:])))
            for chord in ("E", "Am"):
                out[f"chord_{chord.lower()}_{'m' + str(-int(cells[0]))}_artifacts_lower"] = by_name[chord]
    if len(out) != 4:
        sys.exit("score.py: the quality report's chord rows are not as expected")
    return out


def card(a):
    read = lambda p: open(p, encoding="utf-8").read()
    t15, t50, k4, k6 = (read(p) for p in (a.t15, a.t50, a.keep4, a.keep6))
    target = {
        "rig_tone_t15": bench_mean(t15, "rig", "tone"),
        "rig_tone_t50": bench_mean(t50, "rig", "tone"),
        "rig_shape_t15": bench_mean(t15, "rig", "shape"),
        "rig_shape_t50": bench_mean(t50, "rig", "shape"),
        "keep_tone_m4": bench_mean(k4, "rig", "tone"),
        "keep_tone_m6": bench_mean(k6, "rig", "tone"),
    }
    guards = {
        "cpu_pct_lower": cpu_percent(t15),
        "lag_ms_lower": bench_mean(t15, "alone", "lag"),
        "ids_ok": float(a.ids),
        "no_alloc_ok": float(a.no_alloc),
    }
    guards.update(chord_artifacts(read(a.quality)))
    return {"target": {k: round(v, 3) for k, v in target.items()}, "guards": {k: round(v, 3) for k, v in guards.items()}, "set": a.set}


def main():
    if len(sys.argv) >= 4 and sys.argv[1] == "takes":
        print("\n".join(takes(sys.argv[2], sys.argv[3], sys.argv[4] if len(sys.argv) > 4 else None)))
        return
    if len(sys.argv) >= 2 and sys.argv[1] == "card":
        p = argparse.ArgumentParser()
        for name in ("set", "t15", "t50", "keep4", "keep6", "quality", "ids", "no-alloc"):
            p.add_argument(f"--{name}", required=True)
        print(json.dumps(card(p.parse_args(sys.argv[2:])), indent=1))
        return
    sys.exit(__doc__)


if __name__ == "__main__":
    main()
