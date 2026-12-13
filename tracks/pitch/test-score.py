#!/usr/bin/env python3
"""Tests tracks/pitch/score.py on made-up logs and a made-up corpus listing. Run by hand:

  python3 -I tracks/pitch/test-score.py
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import score  # noqa: E402


def bench_log(alone_tone, rig_tone, rig_shape, lag, keep=False):
    out = []
    for take in ("a", "b"):
        for where, tone, shape in (("the pedal alone", alone_tone, 0.6), ("through the rig", rig_tone, rig_shape)):
            out.append(f"== {take}, -4 semitones: {where}")
            out.append(f"{'':22s} {'tone':>6s} {'fine':>6s} {'junk':>6s} {'shape':>6s} {'attack':>6s} {'level':>6s} {'lag':>5s}")
            out.append(f"{'here':22s} {tone:6.1f} {tone:6.1f}    7.0 {shape:6.2f}     95   -0.3 {lag:5.0f}")
        out.append("1.0 s of audio in 0.04 s")
    return "\n".join(out)


QUALITY = """Artifacts in dB, ringing strings (stiff, each partial with its own decay) and
equal-tempered chords of them, at 15 ms
  st      82     110     196     330     659      E5       E      Am
 -12    20.0    21.0    22.0    23.0    24.0    10.0    11.0    12.0
  -5    30.0    31.0    32.0    33.0    34.0    13.0    14.0    15.0
   0    99.0    99.0    99.0    99.0    99.0    99.0    99.0    99.0

The same per latency setting
"""


def check(name, ok):
    if not ok:
        sys.exit(f"FAIL: {name}")


def main():
    log = bench_log(14.0, 7.0, 0.5, 14)
    check("rig tone", score.bench_mean(log, "rig", "tone") == 7.0)
    check("alone lag", score.bench_mean(log, "alone", "lag") == 14.0)
    check("shape", abs(score.bench_mean(log, "rig", "shape") - 0.5) < 1e-9)
    check("cpu", abs(score.cpu_percent(log) - 4.0) < 1e-9)
    chords = score.chord_artifacts(QUALITY)
    check("chords", chords == {"chord_e_m12_artifacts_lower": 11.0, "chord_am_m12_artifacts_lower": 12.0,
                              "chord_e_m5_artifacts_lower": 14.0, "chord_am_m5_artifacts_lower": 15.0})
    with tempfile.TemporaryDirectory() as tmp:
        files = {"t15": bench_log(14, 7, 0.5, 14), "t50": bench_log(15, 10, 0.8, 14),
                 "keep4": bench_log(9, 12, 0.5, 14), "keep6": bench_log(9, 11, 0.5, 14), "quality": QUALITY}
        for name, text in files.items():
            with open(os.path.join(tmp, name), "w") as f:
                f.write(text)
        args = ["python3", "-I", os.path.join(HERE, "score.py"), "card", "--set", "train", "--ids", "1", "--no-alloc", "1"]
        for name in files:
            args += [f"--{name}", os.path.join(tmp, name)]
        card = json.loads(subprocess.run(args, check=True, capture_output=True, text=True).stdout)
        check("card target", card["target"]["rig_tone_t50"] == 10.0 and card["target"]["keep_tone_m6"] == 11.0)
        check("card guards", card["guards"]["ids_ok"] == 1.0 and card["guards"]["lag_ms_lower"] == 14.0)
        check("card set", card["set"] == "train")

        # the corpus listing: the set decides, takes.txt narrows
        os.makedirs(os.path.join(tmp, "c", "guitar-di"))
        for n in ("a", "b", "c"):
            open(os.path.join(tmp, "c", "guitar-di", n + ".wav"), "w").close()
        with open(os.path.join(tmp, "c", "split.json"), "w") as f:
            json.dump({"train": ["guitar-di/a.wav", "guitar-di/b.wav"], "heldout": ["guitar-di/c.wav"]}, f)
        names = lambda ps: [os.path.basename(p) for p in ps]
        check("train", names(score.takes(os.path.join(tmp, "c"), "train")) == ["a.wav", "b.wav"])
        check("heldout", names(score.takes(os.path.join(tmp, "c"), "heldout")) == ["c.wav"])
        check("all", len(score.takes(os.path.join(tmp, "c"), "all")) == 3)
        with open(os.path.join(tmp, "takes.txt"), "w") as f:
            f.write("# comment\nb\nc\n")
        check("takes.txt", names(score.takes(os.path.join(tmp, "c"), "all", os.path.join(tmp, "takes.txt"))) == ["b.wav", "c.wav"])
    print("ok")


main()
