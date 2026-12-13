#!/usr/bin/env python3
"""Tests of tracks/natural/score.py on made-up signals: python3 -I tracks/natural/test-score.py"""
import os
import sys
import unittest

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import score  # noqa: E402

SR = 48000


def tone(f, n=SR // 10):
    t = np.arange(n) / SR
    return np.sin(2 * np.pi * f * t) * np.exp(-t * 20)


class Measures(unittest.TestCase):
    def test_identical_hits_are_at_distance_zero_and_a_changed_one_is_not(self):
        a = tone(200)
        self.assertAlmostEqual(score.distance(a, a, SR, 60, 6000, "same"), 0.0, places=6)
        self.assertGreater(score.distance(a, tone(400), SR, 60, 6000, "other"), 5.0)

    def test_a_nan_stops_the_run(self):
        with self.assertRaises(SystemExit):
            score.distance(np.full(100, np.nan), tone(200, 100), SR, 60, 6000, "nan")

    def test_no_pairs_stops_the_run_instead_of_scoring_one(self):
        with self.assertRaises(SystemExit):
            score.share_in([], (2, 6), "x")

    def test_share_in_counts_the_band_edges(self):
        self.assertEqual(score.share_in([1.0, 2.0, 4.0, 6.0, 9.0], (2, 6), "x"), 0.6)

    def test_repeated_pairs_need_the_same_pitch_and_velocity(self):
        notes = [(0, 1, 40, 100), (1, 1, 40, 100), (2, 1, 40, 90), (3, 1, 41, 90)]
        self.assertEqual(score.repeated_pairs(notes), [(0, 1)])

    def test_the_low_share_is_high_for_a_low_addition_and_zero_change_fails(self):
        t = np.arange(SR * 2) / SR
        clean = np.sin(2 * np.pi * 440 * t)
        self.assertGreater(score.low_share(clean + 0.3 * np.sin(2 * np.pi * 60 * t), clean, SR), 0.99)
        self.assertLess(score.low_share(clean + 0.3 * np.sin(2 * np.pi * 900 * t), clean, SR), 0.01)
        with self.assertRaises(SystemExit):
            score.low_share(clean, clean, SR)

    def test_a_dip_before_a_pluck_is_found_and_a_steady_string_has_none(self):
        t = np.arange(SR) / SR
        steady = np.sin(2 * np.pi * 110 * t)
        at = SR // 2
        self.assertLess(score.repluck(steady, SR, at)[0], 1.0)
        dipped = steady.copy()
        dipped[at - 240:at] *= 0.1
        self.assertGreater(score.repluck(dipped, SR, at)[0], 10.0)

    def test_a_click_at_the_pluck_is_louder_than_a_smooth_start(self):
        t = np.arange(SR) / SR
        smooth = np.sin(2 * np.pi * 110 * t)
        clicked = smooth.copy()
        clicked[SR // 2] += 3.0
        at = SR // 2
        self.assertGreater(score.repluck(clicked, SR, at)[1], score.repluck(smooth, SR, at)[1] + 10)


if __name__ == "__main__":
    unittest.main()
