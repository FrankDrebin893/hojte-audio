#!/usr/bin/env python3
"""Tests of tracks/gate/score.py on made-up signals (no amp_bench): python3 -I tracks/gate/test-score.py"""
import os
import sys
import unittest

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import score  # noqa: E402

SR = 48000


def take(notes=4, spacing=1.2):
    return score.made_up_take("t", notes, spacing, SR)


class Dry(unittest.TestCase):
    def test_every_note_is_found_once(self):
        starts = score.onsets(take(), SR)
        self.assertEqual(len(starts), 4)
        for i, s in enumerate(starts):
            self.assertLess(abs(s - int(i * 1.2 * SR)), SR * 0.02)

    def test_gaps_start_after_the_note_has_died_away(self):
        gaps = score.gap_frames(take(), SR)
        first_note_end = int(0.25 * 100) + 0  # frame of 250 ms
        self.assertFalse(gaps[:first_note_end].any())
        self.assertTrue(gaps[-50:].all())

    def test_a_take_without_a_gap_stops_the_run(self):
        loud = np.random.default_rng(1).standard_normal(SR * 2).astype(np.float32) * 0.1
        with self.assertRaises(SystemExit):
            score.gap_frames(loud, SR)


class Measures(unittest.TestCase):
    def setUp(self):
        self.dry = take()
        self.gaps = score.gap_frames(self.dry, SR)
        self.starts = score.onsets(self.dry, SR)

    def test_a_gate_that_changes_nothing_scores_zero(self):
        self.assertAlmostEqual(score.hiss_out_db(self.dry, self.dry, self.gaps, SR), 0.0, places=6)
        self.assertEqual(score.attack_loss_db(self.dry, self.dry, self.starts, SR), 0.0)
        self.assertEqual(score.tail_lost_ms(self.dry, self.dry, self.dry, self.gaps, self.starts, SR), 0.0)

    def test_silencing_the_gaps_takes_the_hiss_out_and_is_capped(self):
        gated = self.dry.copy()
        n = int(SR * 0.01)
        for i in np.flatnonzero(self.gaps):
            gated[i * n:(i + 1) * n] *= 0.1
        self.assertAlmostEqual(score.hiss_out_db(self.dry, gated, self.gaps, SR), 20.0, delta=0.01)
        self.assertEqual(score.hiss_out_db(self.dry, gated * 0, self.gaps, SR), score.HISS_CAP_DB)

    def test_cutting_the_start_of_a_note_is_an_attack_loss_and_a_louder_one_is_not(self):
        gated = self.dry.copy()
        s = self.starts[1]
        gated[s:s + int(SR * 0.02)] *= 0.5
        loss = score.attack_loss_db(self.dry, gated, self.starts, SR)
        self.assertAlmostEqual(loss, 6.02 / len(self.starts), delta=0.05)
        self.assertEqual(score.attack_loss_db(gated, self.dry, self.starts, SR), 0.0)

    def test_a_note_cut_while_still_clear_of_the_hiss_is_a_lost_tail(self):
        gated = self.dry.copy()
        a = self.starts[0] + int(SR * 0.3)
        gated[a:a + int(SR * 0.1)] *= 0.1
        lost = score.tail_lost_ms(self.dry, gated, self.dry, self.gaps, self.starts, SR)
        self.assertAlmostEqual(lost * len(self.starts), 100.0, delta=20.0)

    def test_chatter_counts_reopenings_inside_a_note_not_the_note_itself(self):
        trace = np.zeros(len(self.dry))
        for s in self.starts:
            trace[s:s + int(SR * 0.3)] = 1.0
        self.assertEqual(score.chatter_per_note(trace, self.starts, SR), 0.0)
        s = self.starts[0]
        trace[s + int(SR * 0.4):s + int(SR * 0.45)] = 1.0
        self.assertEqual(score.chatter_per_note(trace, self.starts, SR), 0.25)


class Aggregate(unittest.TestCase):
    def rows(self, value):
        return [(t, g, p, {n: value for n in score.NAMES}) for t in "ab" for g in score.GAINS for p, _ in score.POSITIONS]

    def test_median_over_takes_then_mean_over_gains(self):
        rows = self.rows(1.0)
        rows[0][3]["hiss_out_db"] = 100.0  # one odd take at one Gain
        t = score.aggregate(rows)
        self.assertEqual(len(t), len(score.POSITIONS) * len(score.NAMES))
        self.assertEqual(t["default_hiss_out_db"], 0.5 * (50.5 + 1.0))

    def test_a_missing_gain_stops_the_run(self):
        with self.assertRaises(SystemExit):
            score.aggregate([r for r in self.rows(1.0) if r[1] != 1.0])


class Guards(unittest.TestCase):
    def test_cpu_line(self):
        self.assertEqual(score.cpu_ns("noise\ngate_cpu_ns_per_sample 4.250\n"), 4.25)
        with self.assertRaises(SystemExit):
            score.cpu_ns("nothing")


if __name__ == "__main__":
    unittest.main()
