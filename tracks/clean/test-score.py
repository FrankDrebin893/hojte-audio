#!/usr/bin/env python3
"""Tests score.py on made-up logs: python3 -I tracks/clean/test-score.py"""
import contextlib
import io
import json
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import score  # noqa: E402

OK_TEST = "running 1 test\ntest x ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out\n"


def write_work(directory, mutate=None):
    for plugin, names in score.EXPECTED.items():
        values = {name: -40.0 for name in names}
        line = f"CLEAN {plugin} {json.dumps(values)}\n"
        files = {f"{plugin}.log": "noise\n" + line, f"{plugin}.ids.log": OK_TEST, f"{plugin}.no_alloc.log": OK_TEST}
        if mutate:
            mutate(plugin, files)
        for name, text in files.items():
            with open(os.path.join(directory, name), "w", encoding="utf-8") as f:
                f.write(text)


def fails(mutate, fragment):
    with tempfile.TemporaryDirectory() as directory:
        write_work(directory, mutate)
        err = io.StringIO()
        try:
            with contextlib.redirect_stderr(err):
                score.card("train", directory)
        except SystemExit as e:
            assert fragment in str(e), f"{fragment!r} not in {e}"
            return
        raise AssertionError(f"nothing failed for {fragment!r}")


def main():
    with tempfile.TemporaryDirectory() as directory:
        write_work(directory)
        result = score.card("train", directory)
        assert result["set"] == "train"
        total = sum(len(n) for n in score.EXPECTED.values())
        assert len(result["target"]) == total, (len(result["target"]), total)
        assert result["target"]["amp_alias_db_lower"] == -40.0
        assert result["guards"]["ids_ok_bass"] == 1.0 and len(result["guards"]) == 12
        # Every target is lower-is-better and every guard is not: the comparison reads the names
        assert all(name.endswith("_lower") for name in result["target"])
        assert not any(name.endswith("_lower") for name in result["guards"])
        json.dumps(result, allow_nan=False)

    def replace(plugin_name, old, new):
        def mutate(plugin, files):
            if plugin == plugin_name:
                files[f"{plugin}.log"] = files[f"{plugin}.log"].replace(old, new)
        return mutate

    fails(replace("pad", "-40.0", "NaN"), "not a number")
    fails(replace("pad", '"cpu_us_lower": -40.0', '"cpu_us_lower": Infinity'), "not a number")
    fails(replace("pad", '"cpu_us_lower": -40.0', '"cpu_us_lower": null'), "not a finite number")
    fails(replace("bass", '"evenness_db_lower": -40.0, ', ""), "missing ['evenness_db_lower']")
    fails(replace("bass", '"cpu_us_lower"', '"cpu_ms_lower"'), "unexpected ['cpu_ms_lower']")
    fails(lambda plugin, files: files.update({f"{plugin}.log": "no line\n"}) if plugin == "amp" else None, "printed 0 CLEAN")
    fails(lambda plugin, files: files.update({f"{plugin}.log": files[f"{plugin}.log"] * 2}) if plugin == "amp" else None, "printed 2 CLEAN")

    # A test that did not run or did not pass is a 0, never a 1
    assert score.passed("test result: ok. 0 passed; 0 failed; 0 ignored") == 0.0
    assert score.passed("test result: FAILED. 1 passed; 1 failed; 0 ignored") == 0.0
    assert score.passed("") == 0.0
    assert score.passed(OK_TEST) == 1.0
    print("test-score.py: all passed")


if __name__ == "__main__":
    main()
