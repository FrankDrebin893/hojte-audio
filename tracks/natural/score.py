#!/usr/bin/env python3
"""The measures of the natural track (tracks/natural/score.sh calls them). Needs numpy, scipy and soundfile.

  score.py bass <score.txt> <render.wav> [<render of the same line with Drive 0>]
      prints a JSON object of the line's measurements: repetition distances, re-pluck dip and click, the low share of the drive
  score.py strings <score.txt> <render.wav>
      prints decay times and inharmonicity of the isolated notes of a strings file
  score.py drums <render.wav>
      prints the repetition distances of the rock beat (tracks/natural/README.md says how its hits are found)
  score.py card --set <set> --bass <json>... --strings <json>... --drums <name>=<json>... [--cost k=v ...] [--ok k=0|1 ...]
      prints the scorecard

A measurement that cannot be made (no pair of identical hits, a partial that is not there, a nan) stops the run with a message:
nothing is dropped or turned into a good number.
"""
import argparse
import json
import math
import sys

import numpy as np
import soundfile as sf
from scipy import signal

# Where the repetition counts as played: the distance between consecutive identical hits, in dB (RMS over third-octave bands).
# Below LO is a machine gun, above HI is unsteady. Chosen, not measured on players: tracks/natural/README.md, "The bands".
BASS_BAND = (2.0, 6.0)
DRUM_BAND = {"kick": (2.0, 6.0), "snare": (2.0, 6.0), "hat": (5.0, 9.0)}
# Inharmonicity B (f_k = k f0 sqrt(1 + B k^2)) of a bass string: tracks/natural/README.md, "The bands"
INHARM_OPEN = (2e-5, 3e-4)
INHARM_FRET = (2e-5, 3e-3)
T60_BAND = (1.5, 15.0)
FLOOR_DB = -100.0


def fail(message):
    sys.exit(f"natural score: {message}")


def read_mono(path):
    x, sr = sf.read(path, dtype="float64", always_2d=True)
    x = x.mean(axis=1)
    if not np.all(np.isfinite(x)):
        fail(f"{path} has a nan or an infinity")
    return x, sr


def read_score(path):
    """[(start s, length s, midi, velocity)] of a text score, and its settings lines."""
    notes = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            w = line.split()
            if w and w[0] == "note":
                notes.append((float(w[1]), float(w[2]), int(w[3]), int(w[4])))
    if not notes:
        fail(f"{path} has no notes")
    return notes


def band_levels(x, sr, lo, hi):
    """Levels (dB) of the third-octave bands from lo to hi Hz in a Hann-windowed piece of signal."""
    n = len(x)
    spec = np.abs(np.fft.rfft(x * np.hanning(n), 1 << int(math.ceil(math.log2(max(n, 2)))) + 1)) ** 2
    freqs = np.fft.rfftfreq(2 * (len(spec) - 1), 1 / sr)
    edges = lo * 2 ** (np.arange(0, math.ceil(3 * math.log2(hi / lo)) + 1) / 3)
    out = []
    for a, b in zip(edges[:-1], edges[1:]):
        power = spec[(freqs >= a) & (freqs < b)].sum()
        out.append(max(10 * math.log10(power + 1e-30), FLOOR_DB))
    return np.array(out)


def distance(a, b, sr, lo, hi, window):
    """RMS over the bands of the dB difference between two pieces of signal; the number is never nan."""
    d = float(np.sqrt(np.mean((band_levels(a, sr, lo, hi) - band_levels(b, sr, lo, hi)) ** 2)))
    if not math.isfinite(d):
        fail(f"a distance came out {d} ({window})")
    return d


def share_in(values, band, what):
    if not values:
        fail(f"{what}: no pair of identical hits to measure")
    return sum(1 for v in values if band[0] <= v <= band[1]) / len(values)


def mean(values, what):
    if not values:
        fail(f"{what}: nothing to measure")
    m = float(np.mean(values))
    if not math.isfinite(m):
        fail(f"{what} came out {m}")
    return m


def repeated_pairs(notes):
    """Indices (i, j) of consecutive notes of the same pitch and velocity."""
    return [(i, i + 1) for i in range(len(notes) - 1) if notes[i][2] == notes[i + 1][2] and notes[i][3] == notes[i + 1][3]]


def rms(x):
    return float(np.sqrt(np.mean(np.square(x)))) + 1e-12


def repluck(x, sr, at):
    """(dip, click) in dB at a pluck on the sample `at`: the dip is how far the level (envelope) falls below what it was 40 to 20 ms
    before in the 10 ms before the pluck and 2 ms after it, 0 when it does not; the click is the high-passed (above 1 kHz) peak from
    0.5 ms before to 1 ms after the pluck against the RMS of the 20 ms before."""
    ms = sr / 1000
    before = x[int(at - 40 * ms):int(at - 20 * ms)]
    if at < 60 * ms or int(at + 5 * ms) > len(x):
        fail("a pluck is too close to the start or end of the render")
    # The envelope is the Hilbert one: a window of RMS is shorter than a period of the low notes and would read the phase
    env = np.abs(signal.hilbert(x[int(at - 60 * ms):int(at + 10 * ms)]))
    k0 = int(60 * ms)
    ref = float(np.mean(env[int(k0 - 40 * ms):int(k0 - 20 * ms)])) + 1e-12
    low = float(np.min(env[int(k0 - 10 * ms):int(k0 + 2 * ms)])) + 1e-12
    dip = max(0.0, 20 * math.log10(ref / low))
    sos = signal.butter(4, 1000, "highpass", fs=sr, output="sos")
    hp = signal.sosfilt(sos, x[int(at - 60 * ms):int(at + 5 * ms)])
    k = int(60 * ms)
    peak = float(np.max(np.abs(hp[int(k - 0.5 * ms):int(k + ms)])))
    click = 20 * math.log10(peak / rms(hp[int(k - 20 * ms):k]))
    return dip, click


def low_share(driven, clean, sr):
    """Share of the power the drive added that is below 120 Hz. What it added is the driven render less the clean one at the gain
    that fits best; a line that the drive did not change at all fails (nothing to share)."""
    n = min(len(driven), len(clean))
    d, c = driven[:n], clean[:n]
    gain = float(np.dot(d, c) / (np.dot(c, c) + 1e-30))
    added = d - gain * c
    f, p = signal.welch(added, sr, nperseg=8192)
    total = p.sum()
    if not total > 1e-20:
        fail("the drive added nothing to the line (is Drive 0 in the score?)")
    return float(p[f < 120].sum() / total)


def bass(score, render, clean_render=None):
    notes = read_score(score)
    x, sr = read_mono(render)
    out = {}
    pairs = repeated_pairs(notes)
    win = min(0.09, min(n[1] for n in notes))
    dists = []
    for i, j in pairs:
        a0, b0 = int(notes[i][0] * sr), int(notes[j][0] * sr)
        w = int(win * sr)
        dists.append(distance(x[a0:a0 + w], x[b0:b0 + w], sr, 60, 6000, f"bass notes {i} and {j}"))
    out["repeat_dists"] = dists
    # Only a re-pluck on a string that is still sounding: the previous note ends where this one starts (to 1 ms)
    plucks = [j for i, j in pairs if abs(notes[i][0] + notes[i][1] - notes[j][0]) < 0.001]
    if not plucks:
        fail(f"{score} has no note struck again on the same pitch where the one before ends")
    dips, clicks = zip(*[repluck(x, sr, int(round(notes[j][0] * sr))) for j in plucks])
    out["dips"], out["clicks"] = list(dips), list(clicks)
    if clean_render:
        out["low_share"] = low_share(x, read_mono(clean_render)[0], sr)
    return out


def peak_near(spec, freqs, lo, hi):
    sel = np.where((freqs >= lo) & (freqs <= hi))[0]
    if len(sel) == 0:
        fail("a search band holds no bin")
    k = sel[int(np.argmax(spec[sel]))]
    if 0 < k < len(spec) - 1:  # parabolic interpolation on the log magnitude
        a, b, c = np.log(spec[k - 1] + 1e-30), np.log(spec[k] + 1e-30), np.log(spec[k + 1] + 1e-30)
        k = k + 0.5 * (a - c) / (a - 2 * b + c + 1e-30)
    return float(np.interp(k, np.arange(len(freqs)), freqs)), float(spec[int(round(k))])


def strings(score, render):
    notes = read_score(score)
    x, sr = read_mono(render)
    rows = []
    open_strings = [28, 33, 38, 43]
    for start, length, midi, _ in notes:
        string = max(s for s in open_strings if s <= midi)
        fret = midi - string
        seg = x[int((start + 0.1) * sr):int((start + length - 0.5) * sr)]
        spec = np.abs(np.fft.rfft(seg * np.hanning(len(seg)), 1 << 20))
        freqs = np.fft.rfftfreq(1 << 20, 1 / sr)
        nominal = 440 * 2 ** ((midi - 69) / 12)
        f0, level0 = peak_near(spec, freqs, nominal * 2 ** (-50 / 1200), nominal * 2 ** (50 / 1200))
        # Inharmonicity from the 6th to 9th partials that are there: the comb of the pickup takes out one partial in five and
        # moves with the fret, so a partial more than 60 dB under the fundamental is skipped; fewer than two left fails the run
        bs = []
        for k in (6, 7, 8, 9):
            fk, lk = peak_near(spec, freqs, k * f0 * 2 ** (-10 / 1200), k * f0 * 2 ** (150 / 1200))
            if lk >= level0 * 10 ** (-60 / 20):
                bs.append(((fk / (k * f0)) ** 2 - 1) / k ** 2)
        if len(bs) < 2:
            fail(f"note {midi}: fewer than two of the partials 6 to 9 are within 60 dB of the fundamental: nothing to measure")
        # T60 of the fundamental: its band (3 % either side) 0.2 to 2.5 s after the pluck, a line through the level in dB
        sos = signal.butter(4, [f0 * 0.97, f0 * 1.03], "bandpass", fs=sr, output="sos")
        env = np.abs(signal.hilbert(signal.sosfiltfilt(sos, x[int(start * sr):int((start + length) * sr)])))
        t = np.arange(len(env)) / sr
        sel = (t >= 0.2) & (t <= 2.5)
        slope = np.polyfit(t[sel], 20 * np.log10(env[sel] + 1e-12), 1)[0]
        if not slope < 0:
            fail(f"the fundamental of note {midi} does not decay (slope {slope:.2f} dB/s)")
        rows.append({"midi": midi, "string": string, "fret": fret, "f0": f0, "b": float(np.mean(bs)), "t60": -60 / float(slope)})
    for r in rows:
        if not (math.isfinite(r["b"]) and math.isfinite(r["t60"])):
            fail(f"note {r['midi']} came out with B {r['b']} and T60 {r['t60']}")
    return {"notes": rows}


# The rock beat of plugins/drums/src/render_test.rs, at 120 bpm, 48 kHz, eighths of 12000 samples
EIGHTH = 12000
HITS = {  # name: (steps of a bar, velocity of that step or a rule, filter band Hz, window s)
    "kick": ((0, 4, 5), lambda s: 0.9, ("lowpass", 200), 0.08),
    "snare": ((2, 6), lambda s: 0.85, ("bandpass", (800, 5000)), 0.08),
    "hat": (tuple(range(8)), lambda s: 0.7 if s % 2 == 0 else 0.5, ("highpass", 6000), 0.05),
}


def drums(render):
    x, sr = read_mono(render)
    if sr != 48000:
        fail(f"{render} is at {sr} Hz, not 48000")
    bars = 4
    out = {}
    for name, (steps, vel, (kind, edge), window) in HITS.items():
        sos = signal.butter(4, edge, kind, fs=sr, output="sos")
        y = signal.sosfilt(sos, x)
        # Not the first bar: the crash rings there and the hits under it are not repeats of the others
        hits = sorted((b * 8 + s) * EIGHTH for b in range(1, bars) for s in steps)
        starts = []
        for nominal in hits:
            lo, hi = max(0, nominal - int(0.002 * sr)), nominal + int(0.015 * sr)
            seg = np.abs(y[lo:hi])
            peak = seg.max()
            if not peak > 1e-5:
                fail(f"no {name} where the beat has one (sample {nominal})")
            starts.append(lo + int(np.argmax(seg > 0.1 * peak)))
        steps_of = [(h // EIGHTH) % 8 for h in hits]
        w = int(window * sr)
        dists = []
        for i in range(len(hits) - 1):
            if name != "hat" and vel(steps_of[i]) == vel(steps_of[i + 1]):
                dists.append(distance(y[starts[i]:starts[i] + w], y[starts[i + 1]:starts[i + 1] + w], sr, 100 if name != "hat" else 6000,
                                      20000 if name == "hat" else 8000, f"{name} {i}"))
        if name == "hat":  # hits of the same velocity are two eighths apart; not where the snare (steps 2 and 6) sounds over them
            dists = [distance(y[starts[i]:starts[i] + w], y[starts[i + 2]:starts[i + 2] + w], sr, 6000, 20000, f"hat {i}")
                     for i in range(len(hits) - 2)
                     if hits[i + 2] - hits[i] == 2 * EIGHTH and steps_of[i] not in (2, 6) and steps_of[i + 2] not in (2, 6)]
        out[name] = dists
    return out


def card(args):
    bass_rows = [json.load(open(p)) for p in args.bass]
    string_rows = [r for p in args.strings for r in json.load(open(p))["notes"]]
    target = {}
    rep = [d for r in bass_rows for d in r["repeat_dists"]]
    target["bass_repeat_in_band"] = share_in(rep, BASS_BAND, "bass repetition")
    inband = [(INHARM_OPEN if r["fret"] == 0 else INHARM_FRET)[0] <= r["b"] <= (INHARM_OPEN if r["fret"] == 0 else INHARM_FRET)[1]
              for r in string_rows]
    target["string_inharmonicity_in_band"] = sum(inband) / len(inband)
    target["string_decay_in_band"] = sum(T60_BAND[0] <= r["t60"] <= T60_BAND[1] for r in string_rows) / len(string_rows)
    lows = [r["low_share"] for r in bass_rows if "low_share" in r]
    target["metal_low_share_lower"] = mean(lows, "the low share of the drive")
    target["repluck_dip_db_lower"] = mean([d for r in bass_rows for d in r["dips"]], "re-pluck dips")
    target["repluck_click_db_lower"] = mean([d for r in bass_rows for d in r["clicks"]], "re-pluck clicks")
    guards = {}
    drum = {}
    for item in args.drums:
        name, path = item.split("=", 1)
        drum[name] = json.load(open(path))
    for level in ("human100", "human0"):
        rows = [(k, d) for name, r in drum.items() if name.endswith(level) for k, ds in r.items() for d in ds]
        if not rows:
            fail(f"no drum render at {level}")
        if level == "human100":
            shares = [share_in([d for k2, d in rows if k2 == k], DRUM_BAND[k], f"{k} repetition") for k in DRUM_BAND]
            target["drums_repeat_in_band"] = float(np.mean(shares))
        else:  # Human 0 must stay what it is: a grid, whose hits repeat to the bit
            guards["drums_human0_repeat_dist_db_lower"] = mean([d for _, d in rows], "Human 0 repetition")
    for item in args.cost or []:
        k, v = item.split("=", 1)
        guards[k] = float(v)
    for item in args.ok or []:
        k, v = item.split("=", 1)
        if v not in ("0", "1"):
            fail(f"{k} is 0 or 1, not {v}")
        guards[k] = float(v)
    for section in (target, guards):
        for k, v in section.items():
            if not math.isfinite(v):
                fail(f"{k} came out {v}")
    print(json.dumps({"target": {k: round(v, 4) for k, v in target.items()}, "guards": {k: round(v, 4) for k, v in guards.items()},
                      "set": args.set}, indent=1))


def main():
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("bass")
    b.add_argument("score")
    b.add_argument("render")
    b.add_argument("clean", nargs="?")
    s = sub.add_parser("strings")
    s.add_argument("score")
    s.add_argument("render")
    d = sub.add_parser("drums")
    d.add_argument("render")
    c = sub.add_parser("card")
    c.add_argument("--set", required=True)
    c.add_argument("--bass", nargs="+", required=True)
    c.add_argument("--strings", nargs="+", required=True)
    c.add_argument("--drums", nargs="+", required=True)
    c.add_argument("--cost", nargs="*")
    c.add_argument("--ok", nargs="*")
    a = p.parse_args()
    if a.cmd == "bass":
        print(json.dumps(bass(a.score, a.render, a.clean)))
    elif a.cmd == "strings":
        print(json.dumps(strings(a.score, a.render)))
    elif a.cmd == "drums":
        print(json.dumps(drums(a.render)))
    else:
        card(a)


if __name__ == "__main__":
    main()
