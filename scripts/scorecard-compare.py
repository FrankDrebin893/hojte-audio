#!/usr/bin/env python3
"""Compares two scorecards of one track and says what changed.

    scorecard-compare.py <before.json> <after.json>

Each file is a scorecard made by scripts/scorecard.sh, or a plain score.sh object / baseline.json (a number
with no spread has a spread of 0). A number moved only when its mean changed by more than twice the larger of
the two spreads. A name ending in `_lower` is better when it is lower, any other when it is higher.

Verdict, the last line:
  guard broken: <name>   a guard got worse past the noise; the exit code is 1
  worse: <name>          no guard broke, but a target got worse past the noise
  better                 a target got better past the noise and none got worse
  no change              nothing moved past the noise
"""
import json
import sys


def load(path):
    with open(path, encoding="utf-8") as f:
        card = json.load(f)
    for part in ("target", "guards"):
        if not isinstance(card.get(part), dict):
            sys.exit(f"{path}: no object under \"{part}\"")
    return card


def cell(value):
    if isinstance(value, dict):
        return float(value["mean"]), float(value.get("spread", 0.0))
    return float(value), 0.0


def judge(name, before, after):
    """Returns (mean before, mean after, threshold, state) with state better, worse or same."""
    b, sb = cell(before)
    a, sa = cell(after)
    threshold = 2 * max(sb, sa)
    delta = a - b
    if abs(delta) <= threshold:
        return b, a, threshold, "same"
    lower_is_better = name.endswith("_lower")
    good = delta < 0 if lower_is_better else delta > 0
    return b, a, threshold, "better" if good else "worse"


def table(title, before, after):
    rows = []
    states = {}
    for name in sorted(set(before) | set(after)):
        if name not in before or name not in after:
            sys.exit(f"{title}: {name} is in only one of the two scorecards")
        b, a, th, state = judge(name, before[name], after[name])
        states[name] = state
        rows.append((name, f"{b:.4g}", f"{a:.4g}", f"{a - b:+.4g}", f"{th:.4g}", state))
    head = (title, "before", "after", "change", "noise x2", "")
    widths = [max(len(r[i]) for r in rows + [head]) for i in range(6)] if rows else [len(h) for h in head]
    for r in [head] + rows:
        print("  ".join(c.ljust(widths[i]) for i, c in enumerate(r)).rstrip())
    print()
    return states


def main(argv):
    if len(argv) != 3:
        sys.exit(__doc__)
    before, after = load(argv[1]), load(argv[2])
    if before.get("set") != after.get("set"):
        sys.exit(f"the scorecards are of different sets: {before.get('set')!r} and {after.get('set')!r}")
    targets = table("target", before["target"], after["target"])
    guards = table("guard", before["guards"], after["guards"])
    broken = [n for n, s in guards.items() if s == "worse"]
    worse = [n for n, s in targets.items() if s == "worse"]
    if broken:
        print(f"guard broken: {broken[0]}")
        return 1
    if worse:
        print(f"worse: {worse[0]}")
    elif any(s == "better" for s in targets.values()):
        print("better")
    else:
        print("no change")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
