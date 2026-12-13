#!/usr/bin/env python3
"""The parts of the look track's scorecard that are not shell (tracks/look/score.sh calls them).

  score.py card --set <train|heldout|all> --log <audit log>... --ids <0|1> --snapshots <0|1>
      reads the `AUDIT` lines the editors' `audit_report` tests print and prints the scorecard,
      {"target": {...}, "guards": {...}, "set": "..."}; the per-state counts go to stderr

A line is `AUDIT <plugin> <state> <width>x<height> overlaps=N clipped=N faint=N small=N`
(crates/suite_common/src/ui/audit.rs). Every state of the set must be there exactly once, with whole numbers, and no state
that is in neither set's table may be there (a state of the other set is left out): anything else stops the run with a message, and nothing is dropped or made a number.
Stdlib only.
"""
import argparse
import json
import re
import sys

# The states that are drawn, and the set each belongs to. The held-out set is states the builder does not look at while it
# works: other pedals, and the amp's states that no train state shares a plate with.
STATES = {
    "train": {
        "bass": ("default", "update"),
        "pitch_shifter": ("default", "update"),
        "drums": ("default", "update"),
        "amp": ("default", "smallest", "update", "tuner", "metronome", "settings", "amp_drawer", "more"),
    },
    "heldout": {
        "pad": ("default", "update"),
        "bells": ("default", "update"),
        "amp": ("default_zoom", "dual", "wah", "looper", "audio_panel", "presets", "cabinet_drawer", "more_smallest"),
    },
}
COUNTS = ("overlaps", "clipped", "faint", "small")
LINE = re.compile(r"^AUDIT (\S+) (\S+) (\d+)x(\d+) overlaps=(\S+) clipped=(\S+) faint=(\S+) small=(\S+)\s*$")


def wanted(set_name):
    sets = ("train", "heldout") if set_name == "all" else (set_name,)
    return {(plugin, state) for s in sets for plugin, states in STATES[s].items() for state in states}


def parse(logs):
    """{(plugin, state): {count name: int}} from the text of the logs; stops on a line that is not whole."""
    found = {}
    for text in logs:
        for line in text.splitlines():
            if not line.startswith("AUDIT "):
                continue
            m = LINE.match(line)
            if not m:
                sys.exit(f"look score: not an audit line: {line!r}")
            plugin, state, width, height, *values = m.groups()
            if int(width) == 0 or int(height) == 0:
                sys.exit(f"look score: {plugin} {state} was drawn {width}x{height}")
            if not all(v.isdigit() for v in values):
                sys.exit(f"look score: {plugin} {state} has a count that is not a whole number: {line!r}")
            if (plugin, state) in found:
                sys.exit(f"look score: {plugin} {state} is in the logs twice")
            found[(plugin, state)] = dict(zip(COUNTS, map(int, values)))
    return found


def card(set_name, logs, ids, snapshots):
    found = parse(logs)
    need = wanted(set_name)
    missing = sorted(need - set(found))
    if missing:
        sys.exit("look score: not drawn: " + ", ".join(f"{p} {s}" for p, s in missing))
    extra = sorted(set(found) - wanted("all"))
    if extra:
        sys.exit("look score: drawn but not in the table of states: " + ", ".join(f"{p} {s}" for p, s in extra))
    for key in sorted(need):
        print(f"{key[0]:14s} {key[1]:14s} " + " ".join(f"{n}={found[key][n]}" for n in COUNTS), file=sys.stderr)
    target = {f"{n}_lower": float(sum(found[k][n] for k in need)) for n in COUNTS}
    guards = {"ids_ok": float(ids), "snapshots_ok": float(snapshots)}
    return {"target": target, "guards": guards, "set": set_name}


def main():
    if len(sys.argv) >= 2 and sys.argv[1] == "card":
        p = argparse.ArgumentParser()
        p.add_argument("--set", required=True, choices=("train", "heldout", "all"))
        p.add_argument("--log", action="append", required=True)
        p.add_argument("--ids", required=True, choices=("0", "1"))
        p.add_argument("--snapshots", required=True, choices=("0", "1"))
        a = p.parse_args(sys.argv[2:])
        logs = [open(path, encoding="utf-8").read() for path in a.log]
        print(json.dumps(card(a.set, logs, a.ids, a.snapshots), indent=1))
        return
    sys.exit(__doc__)


if __name__ == "__main__":
    main()
