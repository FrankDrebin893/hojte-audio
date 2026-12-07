#!/usr/bin/env python3
"""Wipes the knob leftovers out of the amp head pictures in crates/suite_common/assets/art/amps/.

The generated pictures were made with their knobs taken off, but some kept a ghost of them: a smeared
half-circle, a shadow, a pointer, tick marks. The editor draws the real knobs over the layout of
`looks.rs` (`BakedLayout`), so a ghost that sits a little off pokes out beside the drawn knob like a
second dial underneath. This fills each ghost's band with the panel itself: per column, a blend of the
clean rows just above and just below the band, with a little horizontal grain so brushed metal and
wood do not turn to plastic.

Each head lists its bands as (first row, last row, first column, last column) in picture pixels
(the picture is 840 wide, twice the 420-unit layout). Run it on the original pictures only once: it
overwrites them. Check a result by rendering the heads (`temp_heads` style test) or `--preview`.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ART = Path(__file__).resolve().parent.parent / "crates/suite_common/assets/art/amps"

# head: [(y0, y1, x0, x1[, "above"]), ...]
BANDS = {
    "clear": [(326, 398, 176, 684)],
    "roar": [(330, 402, 160, 686)],
    "glow": [(338, 400, 150, 680, "above")],
    "song": [(344, 396, 166, 690, "above")],
    "rumble": [(318, 366, 158, 686, "above")],
    "sharp": [(308, 364, 158, 686)],
    "spark": [(298, 318, 160, 680), (350, 364, 160, 680)],
}
SEED = 7


def broad(row, x0, x1, window=61):
    """A row's broad lighting: the median over `window` columns (so a tick or the edge of a shadow in
    it does not stripe the fill), cut to x0..x1"""
    pad = window // 2
    r = np.pad(row, ((pad, pad), (0, 0)), mode="edge")
    out = np.empty_like(row)
    for x in range(row.shape[0]):
        out[x] = np.median(r[x : x + window], axis=0)
    return out[x0:x1]


def fill(img, rng, y0, y1, x0, x1, only=None):
    a = img[:, :, :3].astype(np.float32)
    above = broad(a[y0 - 3 : y0].mean(axis=0), x0, x1)
    below = broad(a[y1 + 1 : y1 + 4].mean(axis=0), x0, x1)
    if only == "above":  # the rows under the band are in the ghost's shadow still: keep the lighting of the top
        below = above
    h = y1 - y0 + 1
    t = (np.arange(h, dtype=np.float32) + 0.5) / h
    t = t * t * (3 - 2 * t)
    band = above[None] * (1 - t)[:, None, None] + below[None] * t[:, None, None]
    # grain like the panel's own: measured on the clean rows above the band
    ref = a[y0 - 12 : y0 - 3, x0:x1]
    soft = np.stack([np.convolve(ref[r, :, c], np.ones(9) / 9, mode="same") for r in range(ref.shape[0]) for c in range(3)])
    grain = float((ref.transpose(0, 2, 1).reshape(-1, ref.shape[1])[:, 8:-8] - soft[:, 8:-8]).std())
    noise = rng.normal(0, 1, (h, x1 - x0, 1)).astype(np.float32)
    kernel = np.ones(7, dtype=np.float32) / 7
    noise = np.apply_along_axis(lambda r: np.convolve(r, kernel, mode="same"), 1, noise[:, :, 0])[:, :, None]
    band = band + noise * grain * 0.8
    # feathered into the picture at all four edges, so no edge of the band shows
    h, w = band.shape[:2]
    ramp_x = np.minimum(np.arange(w) + 1, np.arange(w)[::-1] + 1).clip(max=14) / 14.0
    ramp_y = np.minimum(np.arange(h) + 1, np.arange(h)[::-1] + 1).clip(max=5) / 5.0
    weight = (ramp_y[:, None] * ramp_x[None, :])[:, :, None].astype(np.float32)
    old = a[y0 : y1 + 1, x0:x1]
    img[y0 : y1 + 1, x0:x1, :3] = np.clip(old * (1 - weight) + band * weight, 0, 255).astype(np.uint8)


def main():
    rng = np.random.default_rng(SEED)
    for name, bands in BANDS.items():
        path = ART / f"head_{name}.png"
        img = np.array(Image.open(path).convert("RGBA"))
        for band in bands:
            fill(img, rng, *band)
        Image.fromarray(img).save(path, optimize=True)
        print("cleaned", path.name)


if __name__ == "__main__":
    main()
