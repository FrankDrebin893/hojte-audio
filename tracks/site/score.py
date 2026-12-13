#!/usr/bin/env python3
"""The site track's measures (tracks/site/README.md): reads the reports Lighthouse wrote and makes the scorecard.

  python3 -I score.py card --set train|heldout|all --links 0|1 <page-width-run.json>...
  python3 -I score.py table <report.json>...        a markdown table, one row a page and width, medians of the runs (SITE_REPORTS_DIR keeps the reports)

A report that is missing, is not a finished Lighthouse run, has a category without a score or a measure that is not a
finite number stops the run with a message; nothing is skipped or turned into a number."""
import argparse
import json
import math
import statistics
import sys

CATEGORIES = {"performance": "performance", "accessibility": "accessibility", "best-practices": "best_practices", "seo": "seo"}
WIDTHS = (390, 1440)


def fail(msg):
    print(f"site score: {msg}", file=sys.stderr)
    sys.exit(1)


def finite(v, what):
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v):
        fail(f"{what} is {v!r}, not a finite number")
    return float(v)


def measure(path):
    """One Lighthouse report: its four scores (0 to 100), the largest contentful paint (ms), the bytes, and the failed accessibility audits."""
    try:
        r = json.load(open(path))
    except (OSError, ValueError) as e:
        fail(f"{path} is not a report: {e}")
    if r.get("runtimeError"):
        fail(f"{path}: Lighthouse stopped: {r['runtimeError']}")
    cats, audits = r.get("categories"), r.get("audits")
    if not isinstance(cats, dict) or not isinstance(audits, dict):
        fail(f"{path} has no categories or audits")
    out = {}
    for lh, name in CATEGORIES.items():
        if lh not in cats:
            fail(f"{path} has no {lh} category")
        out[name] = 100 * finite(cats[lh].get("score"), f"{path}: the {lh} score")
    for key in ("largest-contentful-paint", "total-byte-weight"):
        if key not in audits:
            fail(f"{path} has no {key} audit")
    out["lcp_ms_lower"] = finite(audits["largest-contentful-paint"].get("numericValue"), f"{path}: the largest contentful paint")
    out["total_bytes_lower"] = finite(audits["total-byte-weight"].get("numericValue"), f"{path}: the total bytes")
    # An accessibility failure is an audit of the accessibility category that scored under 1; audits with no score
    # (not applicable, manual, informative) are not failures and not passes.
    failures = 0
    refs = cats["accessibility"].get("auditRefs")
    if not refs:
        fail(f"{path} has no accessibility audits")
    for ref in refs:
        a = audits.get(ref["id"])
        if a is None:
            fail(f"{path}: audit {ref['id']} is missing")
        if a.get("scoreDisplayMode") in ("binary", "numeric"):
            s = finite(a.get("score"), f"{path}: the score of {ref['id']}")
            if s < 1:
                failures += 1
    out["a11y_failures_lower"] = float(failures)
    return out


def medians(paths):
    """The median of each number over the runs of one page at one width. Reports are named <page>-<width>-<run>.json; the largest
    contentful paint of a page can be a line of text in one run and a picture in the next, so one run says little."""
    groups = {}
    for p in paths:
        stem = p.rsplit("/", 1)[-1]
        if not stem.endswith(".json") or stem[: -len(".json")].count("-") < 2:
            fail(f"{p} is not named <page>-<width>-<run>.json")
        groups.setdefault(stem[: -len(".json")].rsplit("-", 1)[0], []).append(measure(p))
    sizes = {len(g) for g in groups.values()}
    if len(sizes) != 1:
        fail(f"the pages were not run the same number of times: {sorted(sizes)}")
    return {k: {n: statistics.median(r[n] for r in g) for n in g[0]} for k, g in sorted(groups.items())}


def card(args):
    if args.links not in ("0", "1"):
        fail(f"--links is 0 or 1, not {args.links}")
    if not args.reports:
        fail("no reports")
    rows = list(medians(args.reports).values())
    target = {}
    for k in rows[0]:
        vals = [row[k] for row in rows]
        # Scores and times are the mean over every page and width; the failures are the sum, so one new failure on one page counts whole.
        target[k] = sum(vals) if k == "a11y_failures_lower" else sum(vals) / len(vals)
    for k, v in target.items():
        finite(v, k)
    target = {k: round(v, 2) for k, v in target.items()}
    print(json.dumps({"target": target, "guards": {"links_ok": float(args.links)}, "set": args.set}, indent=1))


def table(args):
    """A markdown table of every report, for the README's baseline: page and width, then each number."""
    rows = medians(args.reports)
    names = list(next(iter(rows.values())))
    print("| Page | Width | " + " | ".join(names) + " |")
    print("|" + "---|" * (len(names) + 2))
    for key, m in rows.items():
        page, width = key.rsplit("-", 1)
        print(f"| {page.replace('_', '/')} | {width} | " + " | ".join(f"{m[n]:.0f}" if m[n] >= 1000 else f"{m[n]:g}" for n in names) + " |")


def main():
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("card")
    c.add_argument("--set", required=True)
    c.add_argument("--links", required=True)
    c.add_argument("reports", nargs="*")
    t = sub.add_parser("table")
    t.add_argument("reports", nargs="+")
    a = p.parse_args()
    card(a) if a.cmd == "card" else table(a)


if __name__ == "__main__":
    main()
