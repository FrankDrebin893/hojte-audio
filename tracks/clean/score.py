#!/usr/bin/env python3
"""Parsing for tracks/clean/score.sh: folds the six plugins' `CLEAN` lines into the scorecard.

    score.py card --set <train|heldout|all> --work <dir>

<dir> holds, per plugin, <plugin>.log (the output of its `clean_scorecard` test), <plugin>.ids.log and
<plugin>.no_alloc.log (the output of its `ids` and `no_alloc` tests). Anything missing, any number that is not
finite, any name that is not in EXPECTED, and any name of EXPECTED that is not there stops with a message and a
non-zero exit: a failed measurement is never left out of the card or counted as a number.
"""
import argparse
import json
import math
import re
import sys

# What each plugin must print (tracks/clean/README.md). Every name ends in _lower: all are better when lower
EXPECTED = {
    "pitch_shifter": ["alias_db_lower", "alias_mean_db_lower", "click_on_db_lower", "click_off_db_lower",
                      "click_jump_db_lower", "noise_db_lower", "dc_db_lower", "cpu_us_lower"],
    "drums": ["click_on_db_lower", "click_off_db_lower", "click_jump_db_lower", "noise_db_lower",
              "dc_db_lower", "cpu_us_lower"],
    "bass": ["click_on_db_lower", "click_off_db_lower", "click_jump_db_lower", "noise_db_lower",
             "dc_db_lower", "evenness_db_lower", "cpu_us_lower"],
    "pad": ["click_on_db_lower", "click_off_db_lower", "click_jump_db_lower", "noise_db_lower",
            "dc_db_lower", "evenness_db_lower", "cpu_us_lower"],
    "bells": ["click_on_db_lower", "click_jump_db_lower", "noise_db_lower", "dc_db_lower",
              "evenness_db_lower", "cpu_us_lower"],
    "amp": ["alias_db_lower", "alias_mean_db_lower", "click_on_db_lower", "click_off_db_lower",
            "click_jump_db_lower", "noise_db_lower", "dc_db_lower", "cpu_us_lower", "cpu_default_us_lower"],
}


def read(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            return f.read()
    except OSError as e:
        sys.exit(f"clean score: cannot read {path}: {e}")


def reject_constant(name):
    # json.loads would take NaN, Infinity and -Infinity: they are failed measurements
    raise ValueError(f"{name} is not a number")


def numbers(plugin, log):
    """The numbers of the one CLEAN line of the plugin's log, checked against EXPECTED."""
    lines = [l for l in log.splitlines() if l.startswith(f"CLEAN {plugin} ")]
    if len(lines) != 1:
        sys.exit(f"clean score: {plugin} printed {len(lines)} CLEAN lines, not 1")
    try:
        found = json.loads(lines[0][len(f"CLEAN {plugin} "):], parse_constant=reject_constant)
    except ValueError as e:
        sys.exit(f"clean score: {plugin}: the CLEAN line is not JSON of numbers: {e}")
    if not isinstance(found, dict):
        sys.exit(f"clean score: {plugin}: the CLEAN line is not an object")
    want, got = set(EXPECTED[plugin]), set(found)
    if want != got:
        sys.exit(f"clean score: {plugin}: missing {sorted(want - got)}, unexpected {sorted(got - want)}")
    for name, value in found.items():
        if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
            sys.exit(f"clean score: {plugin}.{name} is {value!r}, not a finite number")
    return found


def passed(log):
    """1.0 when the test run of `log` ran at least one test and all passed, else 0.0."""
    results = re.findall(r"test result: (ok|FAILED)\. (\d+) passed; (\d+) failed", log)
    ran = [r for r in results if r[0] == "ok" and int(r[1]) >= 1 and int(r[2]) == 0]
    return 1.0 if ran and len(ran) == len(results) else 0.0


def card(set_name, work):
    target, guards = {}, {}
    for plugin in EXPECTED:
        for name, value in numbers(plugin, read(f"{work}/{plugin}.log")).items():
            target[f"{plugin}_{name}"] = float(value)
        guards[f"ids_ok_{plugin}"] = passed(read(f"{work}/{plugin}.ids.log"))
        guards[f"no_alloc_ok_{plugin}"] = passed(read(f"{work}/{plugin}.no_alloc.log"))
    return {"target": target, "guards": guards, "set": set_name}


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["card"])
    parser.add_argument("--set", dest="set_name", required=True, choices=["train", "heldout", "all"])
    parser.add_argument("--work", required=True)
    args = parser.parse_args(argv)
    json.dump(card(args.set_name, args.work), sys.stdout, indent=1, allow_nan=False)
    print()


if __name__ == "__main__":
    main(sys.argv[1:])
