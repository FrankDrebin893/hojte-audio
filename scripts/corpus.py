#!/usr/bin/env python3
"""The private audio corpus of the improvement loop: choose takes, split them, list them, make the REAPER render job.

    corpus.py select <takes dir> [--count 40] [--kinds kinds.json] [--out selection.json] [--copy-to <dir>]
    corpus.py split <corpus dir>
    corpus.py list <corpus dir> [--train-cases cases.json ...] [--jobs jobs.json] [--min-refs N]
    corpus.py reaper-job <selection.json> <template.rpp> <out dir> [--tones name,name]

The corpus is never in the repository (tracks/README.md). Only the standard library is used: a WAV is read with
`struct`/`array`, 16, 24 and 32 bit integer and 32 bit float, little endian.
"""
import argparse
import array
import hashlib
import json
import math
import os
import re
import shutil
import struct
import sys

CLIP_LEVEL = 0.999
"""A sample at or above this fraction of full scale counts as clipped."""
CLIP_SAMPLES = 5
"""A take with at least this many clipped samples is skipped as clipped."""
SILENT_PEAK_DB = -60.0
"""A take whose peak is below this level (dBFS) is skipped as silent."""
TRAIN_PERCENT = 70
"""Of every 100 hash values, the ones below this go to `train`; the rest are `heldout`."""
REF_SEPARATOR = "__"
"""A reference render is named `<take stem>__<tone>.wav`; it goes to the set of its take."""

KIND_TOKENS = {
    "palm": ["palm", "palmmute", "palmmutes", "mute", "muted", "pm"],
    "chord": ["chord", "chords"],
    "note": ["note", "notes", "single", "singles", "pluck"],
    "acoustic": ["acoustic", "acou", "nylon"],
    "solo": ["solo", "lead"],
    "rhythm": ["rhythm", "strum", "riff", "riffs"],
}
"""Name tokens (the name split on anything that is not a letter or a digit) that put a take in a kind. Earlier wins."""


def read_wav(path):
    """Returns (samples as floats in -1..1 as a list, sample rate, channels)."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise ValueError(f"{path}: not a RIFF WAVE file")
    fmt = None
    pcm = None
    pos = 12
    while pos + 8 <= len(data):
        cid = data[pos : pos + 4]
        size = struct.unpack("<I", data[pos + 4 : pos + 8])[0]
        body = data[pos + 8 : pos + 8 + size]
        if cid == b"fmt ":
            tag, channels, rate, _, _, bits = struct.unpack("<HHIIHH", body[:16])
            if tag == 0xFFFE and len(body) >= 26:
                tag = struct.unpack("<H", body[24:26])[0]
            fmt = (tag, channels, rate, bits)
        elif cid == b"data":
            pcm = body
        pos += 8 + size + (size & 1)
    if fmt is None or pcm is None:
        raise ValueError(f"{path}: no fmt or data chunk")
    tag, channels, rate, bits = fmt
    if tag == 1 and bits == 16:
        pcm = pcm[: len(pcm) // 2 * 2]
        a = array.array("h")
        a.frombytes(pcm)
        samples = [x / 32768.0 for x in a]
    elif tag == 1 and bits == 24:
        n = len(pcm) // 3
        buf = bytearray(4 * n)
        buf[1::4] = pcm[0 : 3 * n : 3]
        buf[2::4] = pcm[1 : 3 * n : 3]
        buf[3::4] = pcm[2 : 3 * n : 3]
        a = array.array("i")
        a.frombytes(bytes(buf))
        samples = [x / 2147483648.0 for x in a]
    elif tag == 1 and bits == 32:
        pcm = pcm[: len(pcm) // 4 * 4]
        a = array.array("i")
        a.frombytes(pcm)
        samples = [x / 2147483648.0 for x in a]
    elif tag == 3 and bits == 32:
        pcm = pcm[: len(pcm) // 4 * 4]
        a = array.array("f")
        a.frombytes(pcm)
        samples = list(a)
    else:
        raise ValueError(f"{path}: format tag {tag} with {bits} bits is not read")
    return samples, rate, channels


def to_db(x):
    return -200.0 if x <= 1e-10 else 20.0 * math.log10(x)


def measure(path):
    """Length in seconds, RMS and peak in dBFS, and the clipped-sample count of a WAV."""
    samples, rate, channels = read_wav(path)
    if not samples:
        return {"seconds": 0.0, "rms_db": -200.0, "peak_db": -200.0, "clipped": 0}
    peak = max(max(samples), -min(samples))
    rms = (sum(x * x for x in samples) / len(samples)) ** 0.5
    clipped = sum(1 for x in samples if abs(x) >= CLIP_LEVEL)
    return {
        "seconds": round(len(samples) / channels / rate, 3),
        "rms_db": round(to_db(rms), 2),
        "peak_db": round(to_db(peak), 2),
        "clipped": clipped,
    }


def skip_reason(m):
    """Why a measured take is not chosen, or None."""
    if m["peak_db"] < SILENT_PEAK_DB:
        return "silent"
    if m["clipped"] >= CLIP_SAMPLES:
        return "clipped"
    return None


def name_hash(name):
    """0..99 from a hash of the file name alone: the same name always lands on the same number."""
    return int(hashlib.sha256(name.encode("utf-8")).hexdigest()[:8], 16) % 100


def kind_of(name, kinds):
    tokens = set(re.split(r"[^a-z0-9]+", os.path.splitext(name)[0].lower()))
    for kind, words in kinds.items():
        if tokens & set(words):
            return kind
    return "other"


def wavs_under(root):
    """Relative paths (forward slashes) of every .wav under root, sorted."""
    found = []
    for base, _, files in os.walk(root):
        for f in files:
            if f.lower().endswith(".wav"):
                found.append(os.path.relpath(os.path.join(base, f), root).replace(os.sep, "/"))
    return sorted(found)


def select(src, count, kinds):
    """Picks up to `count` takes, taking in turn from each kind (the order of a name's hash inside a kind) so every
    kind that has a usable take is covered; a take of no kind only fills what the kinds leave. Returns (chosen, skipped, missing kinds)."""
    names = {}
    skipped = []
    pools = {k: [] for k in list(kinds) + ["other"]}
    for rel in wavs_under(src):
        base = os.path.basename(rel)
        if base in names:
            raise ValueError(f"two takes are named {base}: {names[base]} and {rel}")
        names[base] = rel
        m = measure(os.path.join(src, rel))
        why = skip_reason(m)
        if why:
            skipped.append({"name": base, "why": why})
            continue
        pools[kind_of(base, kinds)].append({"name": base, "source": rel, "kind": kind_of(base, kinds), **m})
    for pool in pools.values():
        pool.sort(key=lambda t: (name_hash(t["name"]), t["name"]))
    chosen = []
    order = list(kinds)
    while len(chosen) < count and any(pools[k] for k in order):
        for k in order:
            if pools[k] and len(chosen) < count:
                chosen.append(pools[k].pop(0))
    chosen.extend(pools["other"][: count - len(chosen)])
    missing = [k for k in order if not any(t["kind"] == k for t in chosen)]
    return chosen, skipped, missing


def set_of(rel, existing, di_sets):
    """The set of a file not yet in split.json: a reference follows its take, anything else the hash of its name."""
    base = os.path.basename(rel)
    stem = os.path.splitext(base)[0]
    if REF_SEPARATOR in stem:
        take = stem.split(REF_SEPARATOR)[0] + ".wav"
        if take in di_sets:
            return di_sets[take]
    return "train" if name_hash(base) < TRAIN_PERCENT else "heldout"


def split(corpus):
    """Adds each new file to split.json. A file already in it keeps its set, whatever the hash says now."""
    path = os.path.join(corpus, "split.json")
    sets = {"train": [], "heldout": []}
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            loaded = json.load(f)
        sets = {"train": list(loaded.get("train", [])), "heldout": list(loaded.get("heldout", []))}
    existing = {rel: s for s, rels in sets.items() for rel in rels}
    di_sets = {os.path.basename(r): s for r, s in existing.items() if r.startswith("guitar-di/")}
    for folder in ("guitar-di", "amp-ref"):  # takes first, so a new reference can follow its take
        for rel in wavs_under(os.path.join(corpus, folder)) if os.path.isdir(os.path.join(corpus, folder)) else []:
            rel = f"{folder}/{rel}"
            if rel in existing:
                continue
            s = set_of(rel, existing, di_sets)
            existing[rel] = s
            sets[s].append(rel)
            if folder == "guitar-di":
                di_sets[os.path.basename(rel)] = s
    out = {"train": sorted(sets["train"]), "heldout": sorted(sets["heldout"])}
    with open(path, "w", encoding="utf-8") as f:
        json.dump(out, f, indent=2)
        f.write("\n")
    return out


def listing(corpus, train_cases, jobs, min_refs):
    """Prints a table of the corpus and returns the list of problems (empty when it passes)."""
    problems = []
    split_path = os.path.join(corpus, "split.json")
    if not os.path.exists(split_path):
        return ["no split.json (run `corpus.py split`)"]
    with open(split_path, encoding="utf-8") as f:
        loaded = json.load(f)
    of = {}
    for s in ("train", "heldout"):
        for rel in loaded.get(s, []):
            if rel in of:
                problems.append(f"{rel} is in both sets")
            of[rel] = s
    files = [f"{d}/{r}" for d in ("guitar-di", "amp-ref") if os.path.isdir(os.path.join(corpus, d)) for r in wavs_under(os.path.join(corpus, d))]
    print(f"{'file':44} {'set':8} {'sec':>7} {'rms dB':>8} {'peak dB':>8}")
    for rel in files:
        m = measure(os.path.join(corpus, rel))
        s = of.get(rel)
        print(f"{rel:44} {s or '-':8} {m['seconds']:7.2f} {m['rms_db']:8.2f} {m['peak_db']:8.2f}")
        if s is None:
            problems.append(f"{rel} has no set")
    for rel in sorted(set(of) - set(files)):
        problems.append(f"{rel} is in split.json but not on disk")
    heldout = {os.path.basename(r) for r, s in of.items() if s == "heldout"}
    for case_file in train_cases:
        with open(case_file, encoding="utf-8") as f:
            cases = json.load(f)
        for case in cases:
            for key in ("di", "ref"):
                if key in case and os.path.basename(case[key]) in heldout:
                    problems.append(f"{case_file}: case {case.get('name', '?')} trains on held-out {case[key]}")
    refs = [r for r in files if r.startswith("amp-ref/")]
    if min_refs and len(refs) < min_refs:
        problems.append(f"{len(refs)} references in amp-ref, {min_refs} wanted")
    if jobs:
        with open(jobs, encoding="utf-8") as f:
            job = json.load(f)
        for take in job["takes"]:
            stem = os.path.splitext(take["name"])[0]
            have = [r for r in refs if os.path.basename(r).startswith(stem + REF_SEPARATOR)]
            if len(have) < len(job["tracks"]):
                problems.append(f"{take['name']}: {len(have)} of {len(job['tracks'])} renders")
    print(f"{len(files)} files: {sum(1 for r in files if of.get(r) == 'train')} train, {sum(1 for r in files if of.get(r) == 'heldout')} heldout")
    return problems


def parse_blocks(lines):
    """Index of the line that closes the block opened at lines[0] (a line starting `<` opens, a line `>` closes)."""
    depth = 0
    for i, line in enumerate(lines):
        s = line.strip()
        if s.startswith("<"):
            depth += 1
        elif s == ">":
            depth -= 1
            if depth == 0:
                return i
    raise ValueError("a block is never closed")


def track_name(block):
    for line in block:
        m = re.match(r'\s*NAME\s+("([^"]*)"|(\S+))', line)
        if m:
            return m.group(2) if m.group(2) is not None else m.group(3)
    return ""


def item_block(take_path, name, seconds):
    return [
        "    <ITEM",
        "      POSITION 0",
        f"      LENGTH {seconds}",
        "      LOOP 0",
        "      PLAYRATE 1 1 0 -1 0 0.0025",
        f'      NAME "{name}"',
        "      <SOURCE WAVE",
        f'        FILE "{take_path}"',
        "      >",
        "    >",
    ]


def make_project(template_lines, take, tones):
    """The template with only the tone tracks kept (selected, each with its FX chain), their items replaced by the take."""
    out = []
    i = 0
    kept = []
    while i < len(template_lines):
        line = template_lines[i]
        if line.startswith("  <TRACK"):
            end = parse_blocks(template_lines[i:]) + i
            block = template_lines[i : end + 1]
            name = track_name(block)
            if tones is None or name in tones:
                kept.append(name)
                out.extend(strip_items_and_select(block, take))
            i = end + 1
            continue
        out.append(line)
        i += 1
    return out, kept


def strip_items_and_select(block, take):
    """One track: its own items dropped, SEL 1 set, the take's item put before the closing line."""
    result = []
    i = 0
    sel_done = False
    while i < len(block) - 1:
        line = block[i]
        if line.startswith("    <ITEM"):
            i += parse_blocks(block[i:]) + 1
            continue
        if re.match(r"\s*SEL\s", line):
            line = "    SEL 1"
            sel_done = True
        result.append(line)
        i += 1
    if not sel_done:
        result.insert(1, "    SEL 1")
    result.extend(item_block(take["path"], take["name"], take["seconds"]))
    result.append(block[-1])
    return result


def reaper_job(selection, template, out_dir, tones):
    with open(selection, encoding="utf-8") as f:
        takes = json.load(f)["takes"]
    with open(template, encoding="utf-8") as f:
        template_lines = f.read().splitlines()
    os.makedirs(out_dir, exist_ok=True)
    tracks = None
    for take in takes:
        lines, kept = make_project(template_lines, take, tones)
        if tracks is None:
            tracks = kept
        stem = os.path.splitext(take["name"])[0]
        with open(os.path.join(out_dir, stem + ".rpp"), "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines) + "\n")
    if not tracks:
        raise ValueError("no track of the template matches --tones (or the template has none)")
    jobs = {"takes": [{"name": t["name"]} for t in takes], "tracks": tracks}
    with open(os.path.join(out_dir, "jobs.json"), "w", encoding="utf-8") as f:
        json.dump(jobs, f, indent=2)
        f.write("\n")
    return jobs


def main(argv):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("select")
    s.add_argument("src")
    s.add_argument("--count", type=int, default=40)
    s.add_argument("--kinds")
    s.add_argument("--out", default="selection.json")
    s.add_argument("--copy-to")
    s = sub.add_parser("split")
    s.add_argument("corpus")
    s = sub.add_parser("list")
    s.add_argument("corpus")
    s.add_argument("--train-cases", nargs="*", default=[])
    s.add_argument("--jobs")
    s.add_argument("--min-refs", type=int, default=0)
    s = sub.add_parser("reaper-job")
    s.add_argument("selection")
    s.add_argument("template")
    s.add_argument("out")
    s.add_argument("--tones")
    a = p.parse_args(argv)

    if a.cmd == "select":
        kinds = KIND_TOKENS
        if a.kinds:
            with open(a.kinds, encoding="utf-8") as f:
                kinds = json.load(f)
        chosen, skipped, missing = select(a.src, a.count, kinds)
        takes = [{**t, "path": os.path.abspath(os.path.join(a.src, t["source"]))} for t in chosen]
        with open(a.out, "w", encoding="utf-8") as f:
            json.dump({"takes": takes, "skipped": skipped, "kinds_without_take": missing}, f, indent=2)
            f.write("\n")
        if a.copy_to:
            os.makedirs(a.copy_to, exist_ok=True)
            for t in takes:
                shutil.copyfile(t["path"], os.path.join(a.copy_to, t["name"]))
        for k in list(kinds) + ["other"]:
            print(f"{k:9} {sum(1 for t in chosen if t['kind'] == k)}")
        print(f"{len(chosen)} chosen, {len(skipped)} skipped (silent or clipped)")
        if missing:
            print("no take for: " + ", ".join(missing), file=sys.stderr)
            return 1
        return 0
    if a.cmd == "split":
        out = split(a.corpus)
        print(f"{len(out['train'])} train, {len(out['heldout'])} heldout")
        return 0
    if a.cmd == "list":
        problems = listing(a.corpus, a.train_cases, a.jobs, a.min_refs)
        for pr in problems:
            print("PROBLEM: " + pr, file=sys.stderr)
        return 1 if problems else 0
    jobs = reaper_job(a.selection, a.template, a.out, a.tones.split(",") if a.tones else None)
    print(f"{len(jobs['takes'])} projects, {len(jobs['tracks'])} tracks each: {', '.join(jobs['tracks'])}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
