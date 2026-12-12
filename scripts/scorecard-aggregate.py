#!/usr/bin/env python3
"""Folds the runs of one track's score.sh into one scorecard: the mean and the spread of every number.

    scorecard-aggregate.py <track> <set> <run.json> [<run.json> ...]

Each run is the JSON object score.sh prints: {"target": {...}, "guards": {...}, "set": "train|heldout"}.
The spread of a number is its largest value minus its smallest over the runs (0 for one run). The scorecard goes
to stdout as {"track", "set", "repeat", "target": {name: {"mean", "spread"}}, "guards": {...}}.
"""
import json
import sys


def load(path):
    with open(path, encoding="utf-8") as f:
        run = json.load(f)
    for part in ("target", "guards"):
        if not isinstance(run.get(part), dict):
            sys.exit(f"{path}: no object under \"{part}\"")
        for name, value in run[part].items():
            if isinstance(value, bool) or not isinstance(value, (int, float)):
                sys.exit(f"{path}: {part}.{name} is not a number")
    return run


def fold(runs, part):
    names = set(runs[0][part])
    for run in runs:
        if set(run[part]) != names:
            sys.exit(f"the runs do not name the same numbers under \"{part}\"")
    out = {}
    for name in sorted(names):
        values = [run[part][name] for run in runs]
        out[name] = {"mean": sum(values) / len(values), "spread": max(values) - min(values)}
    return out


def main(argv):
    if len(argv) < 4:
        sys.exit(__doc__)
    track, wanted, paths = argv[1], argv[2], argv[3:]
    runs = [load(p) for p in paths]
    for p, run in zip(paths, runs):
        if run.get("set") != wanted:
            sys.exit(f"{p}: score.sh printed set {run.get('set')!r}, wanted {wanted!r}")
    card = {
        "track": track,
        "set": wanted,
        "repeat": len(runs),
        "target": fold(runs, "target"),
        "guards": fold(runs, "guards"),
    }
    json.dump(card, sys.stdout, indent=2, sort_keys=True)
    print()


if __name__ == "__main__":
    main(sys.argv)
