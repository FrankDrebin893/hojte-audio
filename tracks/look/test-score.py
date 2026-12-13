#!/usr/bin/env python3
"""Tests tracks/look/score.py on made-up audit logs. Run by hand:

  python3 -I tracks/look/test-score.py
"""
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import score  # noqa: E402


def line(plugin, state, o=0, c=0, f=0, s=0, size="660x600"):
    return f"AUDIT {plugin} {state} {size} overlaps={o} clipped={c} faint={f} small={s}"


def log(set_name, **per_state):
    """A full log of a set, every state with the counts in per_state[plugin_state] or zero."""
    out = ["running 1 test"]
    for plugin, state in sorted(score.wanted(set_name)):
        o, c, f, s = per_state.get(f"{plugin}_{state}", (0, 0, 0, 0))
        out.append(line(plugin, state, o, c, f, s))
    out.append("test result: ok")
    return "\n".join(out)


class Card(unittest.TestCase):
    def test_the_counts_of_every_state_of_the_set_are_summed(self):
        text = log("train", bass_default=(1, 2, 3, 4), amp_more=(10, 20, 30, 40), amp_smallest=(0, 3, 0, 0))
        card = score.card("train", [text], 1, 1)
        self.assertEqual(card["target"], {"overlaps_lower": 11.0, "clipped_lower": 25.0, "faint_lower": 33.0, "small_lower": 44.0})
        self.assertEqual(card["guards"], {"ids_ok": 1.0, "snapshots_ok": 1.0})
        self.assertEqual(card["set"], "train")

    def test_the_sets_do_not_share_a_state_and_all_is_both(self):
        self.assertFalse(score.wanted("train") & score.wanted("heldout"))
        self.assertEqual(score.wanted("all"), score.wanted("train") | score.wanted("heldout"))
        both = log("all", amp_wah=(0, 0, 5, 0), bass_update=(0, 0, 1, 0))
        self.assertEqual(score.card("all", [both], 1, 1)["target"]["faint_lower"], 6.0)
        self.assertEqual(score.card("train", [both], 1, 1)["target"]["faint_lower"], 1.0)

    def test_logs_from_several_tests_are_read_together(self):
        text = log("train")
        lines = text.splitlines()
        first = "\n".join(l for l in lines if " amp " not in l)
        second = "\n".join(l for l in lines if " amp " in l)
        self.assertEqual(score.card("train", [first, second], 0, 1)["guards"]["ids_ok"], 0.0)

    def test_a_state_that_was_not_drawn_stops_the_run(self):
        text = "\n".join(l for l in log("train").splitlines() if "amp more" not in l)
        with self.assertRaises(SystemExit) as stop:
            score.card("train", [text], 1, 1)
        self.assertIn("amp more", str(stop.exception))

    def test_a_state_that_is_not_in_the_table_stops_the_run(self):
        with self.assertRaises(SystemExit) as stop:
            score.card("train", [log("train") + "\n" + line("amp", "new_plate")], 1, 1)
        self.assertIn("amp new_plate", str(stop.exception))

    def test_a_state_drawn_twice_stops_the_run(self):
        with self.assertRaises(SystemExit):
            score.card("train", [log("train") + "\n" + line("amp", "more")], 1, 1)

    def test_a_count_that_is_nan_or_negative_or_missing_stops_the_run(self):
        for bad in ("overlaps=nan", "overlaps=-1", "overlaps=1.5", "overlaps="):
            text = log("train").replace(line("bass", "default"), line("bass", "default").replace("overlaps=0", bad))
            with self.assertRaises(SystemExit, msg=bad):
                score.card("train", [text], 1, 1)
        with self.assertRaises(SystemExit):
            score.card("train", [log("train").replace(" small=0", "", 1)], 1, 1)

    def test_a_window_with_no_size_stops_the_run(self):
        text = log("train").replace(line("bass", "default"), line("bass", "default", size="0x0"))
        with self.assertRaises(SystemExit):
            score.card("train", [text], 1, 1)

    def test_no_audit_lines_at_all_stops_the_run(self):
        with self.assertRaises(SystemExit):
            score.card("train", ["test result: ok"], 1, 1)


if __name__ == "__main__":
    unittest.main()
