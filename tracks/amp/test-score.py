#!/usr/bin/env python3
"""Tests of tracks/amp/score.py on made-up numbers, files and logs (no amp_bench): python3 -I tracks/amp/test-score.py"""
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import score  # noqa: E402

BANDS = [f"b{i}" for i in range(7)]


def row(group, stft, env, delta):
    return (group, stft, env, {b: delta for b in BANDS})


class Aggregate(unittest.TestCase):
    def test_medians_per_group_and_the_largest_band(self):
        rows = [row("clean", 1.0, 2.0, 1.0), row("clean", 3.0, 4.0, 3.0), row("clean", 2.0, 9.0, 2.0)]
        rows += [row("crunch", 5.0, 5.0, 1.0), row("metal", 6.0, 6.0, 1.0)]
        rows[0][3]["b3"] = 70.0  # one odd case moves a band's median, not the band to 70
        t = score.aggregate(rows)
        self.assertEqual(t["clean_mr_stft_lower"], 2.0)
        self.assertEqual(t["clean_envelope_db_lower"], 4.0)
        self.assertEqual(t["clean_band_db_lower"], 3.0)  # band b3: median of 70, 3, 2
        self.assertEqual(t["metal_mr_stft_lower"], 6.0)
        self.assertEqual(len(t), 9)

    def test_a_group_with_no_case_stops_the_run(self):
        with self.assertRaises(SystemExit):
            score.aggregate([row("clean", 1, 1, 1), row("crunch", 1, 1, 1)])


class Cases(unittest.TestCase):
    def corpus(self, tones, files):
        d = tempfile.mkdtemp()
        split = {"train": [], "heldout": []}
        for s, rel in files:
            split[s].append(rel)
            os.makedirs(os.path.dirname(os.path.join(d, rel)), exist_ok=True)
        with open(os.path.join(d, "split.json"), "w") as f:
            json.dump(split, f)
        tp = os.path.join(d, "tones.json")
        with open(tp, "w") as f:
            json.dump({"tones": tones}, f)
        return d, tp

    def test_a_reference_names_its_take_and_tone(self):
        tone = {"amp": "crack", "group": "crunch", "gain": 0.6}
        d, tp = self.corpus({"lead": tone}, [("heldout", "guitar-di/t1.wav"), ("heldout", "amp-ref/t1__lead.wav"),
                                             ("train", "amp-ref/fx_crunch.wav")])
        (case,) = score.corpus_cases(d, tp)
        self.assertEqual((case["set"], case["amp"], case["group"], case["gain"]), ("heldout", "crack", "crunch", 0.6))
        self.assertTrue(case["di"].endswith("guitar-di/t1.wav"))

    def test_an_unknown_tone_stops_the_run(self):
        d, tp = self.corpus({}, [("train", "guitar-di/t1.wav"), ("train", "amp-ref/t1__lead.wav")])
        with self.assertRaises(SystemExit):
            score.corpus_cases(d, tp)

    def test_a_reference_in_another_set_than_its_take_stops_the_run(self):
        d, tp = self.corpus({"lead": {"amp": "crack", "group": "crunch"}},
                            [("train", "guitar-di/t1.wav"), ("heldout", "amp-ref/t1__lead.wav")])
        with self.assertRaises(SystemExit):
            score.corpus_cases(d, tp)

    def test_select_by_set(self):
        cases = [{"set": s, "group": g} for s in ("train", "heldout") for g in score.GROUPS]
        self.assertEqual(len(score.select(cases, "heldout")), 3)
        self.assertEqual(len(score.select(cases, "all")), 6)
        with self.assertRaises(SystemExit):
            score.select([c for c in cases if c["group"] != "metal"], "train")

    def test_bench_cases_are_train_and_speakers_are_left_out(self):
        cases = score.bench_cases(score.ROOT)
        self.assertTrue(all(c["set"] == "train" for c in cases))
        self.assertTrue({c["group"] for c in cases} == set(score.GROUPS))
        self.assertFalse(any(c["amp"] == "speaker" for c in cases))


class Guards(unittest.TestCase):
    def test_cpu_lines(self):
        text = "Time per block\nWood      48000 Hz  playing   30.0 us   1.1 %   silent tail   9.0 us   0.3 %\nWood      96000 Hz  playing   60.0 us   1.1 %\n"
        self.assertEqual(score.cpu_lines(text), {"wood": 1.1})
        with self.assertRaises(SystemExit):
            score.cpu_lines("nothing")

    def spectrum(self, a, b):
        return ("Spectrum of the chords in octave bands, dB relative to the whole signal\n"
                "Hz from 100 200 400\n"
                f"one       0.5   {a}\n"
                f"two       0.5   {b}\n\n")

    def test_spread_loss(self):
        ref = self.spectrum("-10.0 -10.0 -10.0", "-20.0 -20.0 -20.0")
        self.assertEqual(score.worst_spread_loss(ref, ref), 0.0)
        closer = self.spectrum("-10.0 -10.0 -10.0", "-18.5 -20.0 -22.0")
        self.assertAlmostEqual(score.worst_spread_loss(ref, closer), 1.5)
        wider = self.spectrum("-10.0 -10.0 -10.0", "-25.0 -25.0 -25.0")
        self.assertEqual(score.worst_spread_loss(ref, wider), 0.0)


if __name__ == "__main__":
    unittest.main()
