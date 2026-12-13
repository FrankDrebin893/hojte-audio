#!/usr/bin/env python3
"""Tests scripts/corpus.py on small synthetic WAVs made here (no audio is kept in the repository).

    python3 -I scripts/test-corpus.py
"""
import array
import contextlib
import io
import importlib.util
import json
import math
import os
import struct
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("corpus", os.path.join(HERE, "corpus.py"))
corpus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(corpus)

RATE = 8000


def quiet_listing(*args):
    with contextlib.redirect_stdout(io.StringIO()):
        return corpus.listing(*args)


def write_wav(path, samples, bits=16, float_fmt=False):
    """Writes mono samples (floats, -1..1) as a WAV of the given kind."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    if float_fmt:
        tag, body = 3, array.array("f", samples).tobytes()
    elif bits == 16:
        tag, body = 1, array.array("h", [int(max(-1, min(1, x)) * 32767) for x in samples]).tobytes()
    else:
        tag = 1
        body = b"".join(struct.pack("<i", int(max(-1, min(1, x)) * 8388607))[:3] for x in samples)
    fmt = struct.pack("<HHIIHH", tag, 1, RATE, RATE * bits // 8, bits // 8, bits)
    chunks = b"fmt " + struct.pack("<I", len(fmt)) + fmt + b"data" + struct.pack("<I", len(body)) + body
    with open(path, "wb") as f:
        f.write(b"RIFF" + struct.pack("<I", 4 + len(chunks)) + b"WAVE" + chunks)


def tone(level, seconds=1.0, hz=220.0):
    return [level * math.sin(2 * math.pi * hz * i / RATE) for i in range(int(seconds * RATE))]


class Measure(unittest.TestCase):
    def test_levels_and_lengths_in_each_format(self):
        with tempfile.TemporaryDirectory() as d:
            for name, kw in (("a16", {}), ("a24", {"bits": 24}), ("a32f", {"float_fmt": True, "bits": 32})):
                p = os.path.join(d, name + ".wav")
                write_wav(p, tone(0.5, 2.0), **kw)
                m = corpus.measure(p)
                self.assertAlmostEqual(m["seconds"], 2.0, places=2, msg=name)
                self.assertAlmostEqual(m["peak_db"], 20 * math.log10(0.5), delta=0.1, msg=name)
                self.assertAlmostEqual(m["rms_db"], 20 * math.log10(0.5 / math.sqrt(2)), delta=0.1, msg=name)
                self.assertIsNone(corpus.skip_reason(m), name)

    def test_silent_and_clipped_are_skipped(self):
        with tempfile.TemporaryDirectory() as d:
            write_wav(os.path.join(d, "s.wav"), tone(0.00001))
            write_wav(os.path.join(d, "c.wav"), [max(-1, min(1, x * 4)) for x in tone(0.5)])
            self.assertEqual(corpus.skip_reason(corpus.measure(os.path.join(d, "s.wav"))), "silent")
            self.assertEqual(corpus.skip_reason(corpus.measure(os.path.join(d, "c.wav"))), "clipped")


def make_takes(root, names):
    for n in names:
        write_wav(os.path.join(root, "sub", n), tone(0.3, 0.5))


class Select(unittest.TestCase):
    def test_covers_each_kind_and_skips_bad_files(self):
        names = []
        for kind in ("rhythm", "solo", "acoustic", "note", "chord", "palm_mute"):
            names += [f"{kind}_{i}.wav" for i in range(6)]
        names += [f"take_{i}.wav" for i in range(10)]
        with tempfile.TemporaryDirectory() as d:
            make_takes(d, names)
            write_wav(os.path.join(d, "solo_silent.wav"), tone(0.00001))
            write_wav(os.path.join(d, "rhythm_clip.wav"), [max(-1, min(1, x * 4)) for x in tone(0.5)])
            chosen, skipped, missing = corpus.select(d, 12, corpus.KIND_TOKENS)
            self.assertEqual(missing, [])
            self.assertEqual(len(chosen), 12)
            for kind in corpus.KIND_TOKENS:
                self.assertEqual(sum(1 for t in chosen if t["kind"] == kind), 2, kind)
            self.assertEqual({s["name"]: s["why"] for s in skipped}, {"solo_silent.wav": "silent", "rhythm_clip.wav": "clipped"})
            again, _, _ = corpus.select(d, 12, corpus.KIND_TOKENS)
            self.assertEqual([t["name"] for t in chosen], [t["name"] for t in again])

    def test_unclassified_only_fill_and_missing_kind_reported(self):
        with tempfile.TemporaryDirectory() as d:
            make_takes(d, ["rhythm_1.wav", "take_1.wav", "take_2.wav"])
            chosen, _, missing = corpus.select(d, 3, corpus.KIND_TOKENS)
            self.assertEqual(chosen[0]["name"], "rhythm_1.wav")
            self.assertEqual(len(chosen), 3)
            self.assertIn("solo", missing)

    def test_duplicate_names_are_refused(self):
        with tempfile.TemporaryDirectory() as d:
            write_wav(os.path.join(d, "a", "x.wav"), tone(0.3))
            write_wav(os.path.join(d, "b", "x.wav"), tone(0.3))
            with self.assertRaises(ValueError):
                corpus.select(d, 5, corpus.KIND_TOKENS)


def fill_corpus(root, di, refs=()):
    for n in di:
        write_wav(os.path.join(root, "guitar-di", n), tone(0.3, 0.2))
    for n in refs:
        write_wav(os.path.join(root, "amp-ref", n), tone(0.3, 0.2))


class Split(unittest.TestCase):
    def test_about_70_30_and_new_file_never_moves_old(self):
        names = [f"take_{i:03}.wav" for i in range(200)]
        with tempfile.TemporaryDirectory() as d:
            fill_corpus(d, names[:150])
            first = corpus.split(d)
            self.assertEqual(len(first["train"]) + len(first["heldout"]), 150)
            share = len(first["train"]) / 150
            self.assertTrue(0.6 < share < 0.8, share)
            fill_corpus(d, names)
            second = corpus.split(d)
            self.assertEqual(len(second["train"]) + len(second["heldout"]), 200)
            self.assertTrue(set(first["train"]) <= set(second["train"]))
            self.assertTrue(set(first["heldout"]) <= set(second["heldout"]))

    def test_an_old_assignment_survives_a_changed_hash_rule(self):
        with tempfile.TemporaryDirectory() as d:
            fill_corpus(d, ["a.wav", "b.wav"])
            first = corpus.split(d)
            flipped = {"train": first["heldout"], "heldout": first["train"]}
            with open(os.path.join(d, "split.json"), "w") as f:
                json.dump(flipped, f)
            fill_corpus(d, ["a.wav", "b.wav", "c.wav"])
            again = corpus.split(d)
            self.assertTrue(set(flipped["train"]) <= set(again["train"]))
            self.assertTrue(set(flipped["heldout"]) <= set(again["heldout"]))

    def test_a_reference_follows_its_take(self):
        names = [f"take_{i}.wav" for i in range(30)]
        refs = [f"take_{i}__toneA.wav" for i in range(30)]
        with tempfile.TemporaryDirectory() as d:
            fill_corpus(d, names, refs)
            out = corpus.split(d)
            of = {r: s for s, rs in out.items() for r in rs}
            for i in range(30):
                self.assertEqual(of[f"amp-ref/take_{i}__toneA.wav"], of[f"guitar-di/take_{i}.wav"])


class Listing(unittest.TestCase):
    def test_passes_and_catches_a_heldout_file_in_training_cases(self):
        with tempfile.TemporaryDirectory() as d:
            fill_corpus(d, [f"t{i}.wav" for i in range(20)])
            out = corpus.split(d)
            self.assertEqual(quiet_listing(d, [], None, 0), [])
            held = os.path.basename(out["heldout"][0])
            train = os.path.basename(out["train"][0])
            ok = os.path.join(d, "ok.json")
            bad = os.path.join(d, "bad.json")
            with open(ok, "w") as f:
                json.dump([{"name": "c", "di": f"bench/di/{train}", "ref": "bench/ref/x.wav"}], f)
            with open(bad, "w") as f:
                json.dump([{"name": "c", "di": f"corpus/guitar-di/{held}", "ref": "x.wav"}], f)
            self.assertEqual(quiet_listing(d, [ok], None, 0), [])
            problems = quiet_listing(d, [bad], None, 0)
            self.assertEqual(len(problems), 1)
            self.assertIn("held-out", problems[0])

    def test_catches_a_file_without_a_set_and_too_few_references(self):
        with tempfile.TemporaryDirectory() as d:
            fill_corpus(d, ["a.wav"])
            corpus.split(d)
            write_wav(os.path.join(d, "guitar-di", "new.wav"), tone(0.3, 0.2))
            problems = quiet_listing(d, [], None, 3)
            self.assertTrue(any("new.wav has no set" in p for p in problems), problems)
            self.assertTrue(any("0 references" in p for p in problems), problems)


TEMPLATE = """<REAPER_PROJECT 0.1 "7.0"
  RENDER_FILE ""
  <TRACK
    NAME "Clean"
    SEL 0
    <FXCHAIN
      <VST "VST3: Amp"
        QUJDREVG
      >
    >
    <ITEM
      POSITION 3
      <SOURCE WAVE
        FILE "old.wav"
      >
    >
  >
  <TRACK
    NAME "Drums"
    <ITEM
      POSITION 0
    >
  >
  <TRACK
    NAME "Lead"
    SEL 1
    <FXCHAIN
    >
  >
>
"""


class ReaperJob(unittest.TestCase):
    def test_one_project_per_take_with_only_the_tone_tracks_and_the_take(self):
        with tempfile.TemporaryDirectory() as d:
            tpl = os.path.join(d, "t.rpp")
            with open(tpl, "w") as f:
                f.write(TEMPLATE)
            sel = os.path.join(d, "sel.json")
            takes = [{"name": "a.wav", "path": "/x/a.wav", "seconds": 1.5}, {"name": "b.wav", "path": "/x/b.wav", "seconds": 2}]
            with open(sel, "w") as f:
                json.dump({"takes": takes}, f)
            jobs = corpus.reaper_job(sel, tpl, os.path.join(d, "out"), ["Clean", "Lead"])
            self.assertEqual(jobs["tracks"], ["Clean", "Lead"])
            text = open(os.path.join(d, "out", "a.rpp")).read()
            self.assertNotIn("Drums", text)
            self.assertNotIn("old.wav", text)
            self.assertIn("QUJDREVG", text)
            self.assertEqual(text.count("<ITEM"), 2)
            self.assertEqual(text.count('FILE "/x/a.wav"'), 2)
            self.assertEqual(text.count("SEL 1"), 2)
            self.assertNotIn("SEL 0", text)
            self.assertEqual(text.count("<"), text.count("\n  >") + text.count("\n    >") + text.count("\n      >") + text.count("\n        >") + text.count("\n>"))
            self.assertTrue(os.path.exists(os.path.join(d, "out", "b.rpp")))
            with open(os.path.join(d, "out", "jobs.json")) as f:
                self.assertEqual(len(json.load(f)["takes"]), 2)

    def test_renders_are_checked_against_the_jobs(self):
        with tempfile.TemporaryDirectory() as d:
            fill_corpus(d, ["a.wav"], ["a__Clean.wav"])
            corpus.split(d)
            jobs = os.path.join(d, "jobs.json")
            with open(jobs, "w") as f:
                json.dump({"takes": [{"name": "a.wav"}], "tracks": ["Clean", "Lead"]}, f)
            self.assertEqual(len(quiet_listing(d, [], jobs, 0)), 1)
            fill_corpus(d, [], ["a__Lead.wav"])
            corpus.split(d)
            self.assertEqual(quiet_listing(d, [], jobs, 0), [])


if __name__ == "__main__":
    unittest.main()
