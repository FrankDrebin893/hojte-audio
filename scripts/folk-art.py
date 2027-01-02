#!/usr/bin/env python3
"""Folk's head and cabinet, rendered in 3D by `folk-art.py head|cab [out.png] [percent] [samples]` (`amp_art.py` has the studio and the parts every amp shares). The names on
the labels are IM Fell English SC (SIL OFL), fetched from Google Fonts"""

import os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import amp_art as art
from amp_art import *

K = 2  # pixels of a wood picture to one of the amp's

ROW = 351
KNOBS = {"GAIN": 205, "BASS": 292, "MID": 379, "TREBLE": 466, "PRESENCE": 553, "MASTER": 640}
JACK, LAMP = 122, 724
CAPTIONS = 389
IVORY, INK = "#f3e6c6", "#2a1508"


# ---- wood ----------------------------------------------------------------------------------------------------------
def smooth(rng, h, w, across, along):
    """Random numbers from -1 to 1 that change slowly: one every `across` rows and every `along` columns"""
    a = rng.uniform(-1, 1, (int(h / across) + 3, int(w / along) + 3))

    def stretch(a, n, step):
        at = np.arange(n) / step
        i, f = at.astype(int), at % 1
        f = (f * f * (3 - 2 * f))[:, None]
        return a[i] * (1 - f) + a[i + 1] * f

    return stretch(stretch(a, h, across).T, w, along).T


def mix(a, b, f):
    f = np.clip(f, 0, 1)[..., None]
    return np.array(a) * (1 - f) + np.array(b) * f


def rgb(h):
    return [int(h[i : i + 2], 16) / 255 for i in (1, 3, 5)]


def spruce(w, h, seam, light="#efc078", dark="#7c3f14"):
    """A top of two halves opened like a book: the rings lie along the rows, close at the seam and wider outwards"""
    rng = np.random.default_rng(7)
    v = np.abs(np.arange(h) - seam)[:, None] * 1.0
    v = v + smooth(rng, h, w, 60 * K, 190 * K) * 2.2 * K
    far = h
    at, rings = 0.0, [0.0]
    while at < far * 1.2:
        at += (2.6 + 3.6 * min(at / (190 * K), 1.3)) * K * rng.uniform(0.72, 1.28)
        rings.append(at)
    rings = np.array(rings)
    i = np.clip(np.searchsorted(rings, v) - 1, 0, len(rings) - 2)
    f = np.clip((v - rings[i]) / (rings[i + 1] - rings[i]), 0, 1)
    depth = rng.uniform(0.55, 1.0, len(rings))[i]
    late = (f**4.5) * depth * 0.60
    fibre = smooth(rng, h, w, 1.3, 46 * K) * 0.06 + smooth(rng, h, w, 5 * K, 120 * K) * 0.06
    silk = np.clip(smooth(rng, h, w, 9 * K, 3.2 * K) * smooth(rng, h, w, 46 * K, 30 * K), 0, 1) * 0.10
    tone = smooth(rng, h, w, 40 * K, 400 * K) * 0.05
    return mix(rgb(light), rgb(dark), late + fibre + tone + 0.05 - silk).astype(np.float32)


def rosewood(w, h, seed, light, dark):
    rng = np.random.default_rng(seed)
    wave = smooth(rng, h, w, 26 * K, 150 * K) * 9 * K
    row = np.clip((np.arange(h)[:, None] + wave).astype(int) + 24 * K, 0, h + 48 * K - 1)
    col = np.arange(w)[None]
    streak = sum(smooth(rng, h + 48 * K, w, s * K, 260 * K)[row, col] * g for s, g in ((9, 0.5), (3.4, 0.45), (1.2, 0.3)))
    pores = smooth(rng, h, w, 1.0, 7 * K)
    dark_f = 0.42 + streak * 0.55 + np.clip(pores - 0.55, 0, 1) * 1.3
    return mix(rgb(light), rgb(dark), dark_f).astype(np.float32)


def wood(name, im, rect, rough, coat):
    m = Material(name, "#808080", rough)
    m.l(m.picture(image(name, im), *rect), m.b.inputs["Base Color"])
    m.set("Coat Weight", coat)
    m.set("Coat Roughness", 0.16)
    return m


# ---- the sound hole's ring -----------------------------------------------------------------------------------------
def oval(cx, cy, rx, ry, n=160):
    return [(cx + rx * math.cos(2 * math.pi * i / n), cy - ry * math.sin(2 * math.pi * i / n)) for i in range(n)]


def rosette(im, rect, cx, cy, rx, ry, rings, tiles):
    """Inlays ring after ring around the hole: (from, to, colour), pixels out from its edge; a colour `mosaic` is laid in
    stars, `tiles` of them"""
    h, w = im.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    x, y = xx / K + rect[0] - cx, yy / K + rect[1] - cy
    r = np.sqrt((x / rx) ** 2 + (y / ry) ** 2) + 1e-6
    out = (r - 1) * r / np.maximum(np.sqrt((x / rx**2) ** 2 + (y / ry**2) ** 2), 1e-6)
    # How far round, by length along the oval
    t = np.linspace(0, 2 * np.pi, 4001)
    step = np.hypot(np.diff((rx + 12) * np.cos(t)), np.diff((ry + 12) * np.sin(t)))
    length = np.concatenate([[0], np.cumsum(step)])
    turn = np.interp(np.arctan2(y / ry, x / rx) % (2 * np.pi), t, length / length[-1]) * tiles
    for a, b, c in rings:
        cover = np.clip((out - a) * K + 0.5, 0, 1) * np.clip((b - out) * K + 0.5, 0, 1)
        if c == "mosaic":
            tile = length[-1] / tiles
            u, v = (turn % 1 - 0.5) * tile, out - (a + b) / 2
            p, q = np.abs(u), np.abs(v)
            s = (b - a) / 2
            # An eight-petalled star: a diamond to each side of every axis, as it is woven and carved
            big, small = np.maximum(p, q), np.minimum(p, q)
            star = (big < s * 0.94) & (small < s * 0.44 * (1 - np.abs(big / s - 0.52) / 0.5)) & (small > s * 0.045)
            between = (tile / 2 - p) + q * 0.9 < s * 0.5
            ink = mix(rgb("#4a1a10"), rgb(IVORY), star * 1.0)
            ink = np.where(between[..., None], np.array(rgb("#3f6b55")), ink)
            im[:] = im * (1 - cover[..., None]) + ink * cover[..., None]
        else:
            im[:] = im * (1 - cover[..., None]) + np.array(rgb(c)) * cover[..., None]
    return im


def edge_lines(im, rect, r, lines):
    """Thin inlaid lines that follow the edge: (from, to, colour), pixels in from it"""
    h, w = im.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    x0, y0, x1, y1 = rect
    x, y = np.abs(xx / K - (x1 - x0) / 2) - (x1 - x0) / 2 + r, np.abs(yy / K - (y1 - y0) / 2) - (y1 - y0) / 2 + r
    deep = r - np.hypot(np.maximum(x, 0), np.maximum(y, 0)) - np.minimum(np.maximum(x, y), 0)
    # The lacquer has darkened from the edge in
    im *= 1 - np.exp(-np.maximum(deep, 0) / 26)[..., None] * np.array([0.20, 0.33, 0.48])
    for a, b, c in lines:
        cover = (np.clip((deep - a) * K + 0.5, 0, 1) * np.clip((b - deep) * K + 0.5, 0, 1))[..., None]
        im[:] = im * (1 - cover) + np.array(rgb(c)) * cover
    return im


LINES = [(0, 1.6, "#1c0f08"), (1.6, 3.4, IVORY), (3.4, 5.0, "#1c0f08")]
RINGS = [(0, 2.2, "#2a140a"), (4.5, 6, "#1c0f08"), (6, 8, IVORY), (8, 9.5, "#1c0f08"), (9.5, 30, "mosaic"),
         (30, 31.5, "#1c0f08"), (31.5, 33.5, IVORY), (33.5, 35, "#1c0f08")]


# ---- the two -------------------------------------------------------------------------------------------------------
class Folk(Parts):
    def __init__(s):
        sides = s.rosewood(5, "#7a4026", "#260f08", 0.6)
        super().__init__(sides, levant("leather", "#7a4322", "#2f160a"), Material("ivory", IVORY, 0.35))
        s.ivory = s.plate
        s.ink = Material("ink", INK, 0.6)
        s.bracket = brushed("bracket", "#c79a4e", 0.3)
        s.chrome = Material("nickel", "#e9dcc2", 0.14, 1.0)
        s.steel = Material("steel", "#f4ead8", 0.18, 1.0)

    def rosewood(s, seed, light, dark, coat, upright=False, hole=None):
        """A board as large as the picture, or in the shade behind `hole` (x, y, and how wide and high from there)"""
        w, h = SIZES["head" if art.W > 420 else "cab"]
        im = rosewood(h * K, w * K, seed, light, dark).transpose(1, 0, 2) if upright else rosewood(w * K, h * K, seed, light, dark)
        im = np.ascontiguousarray(im)
        if hole:  # the light comes from the upper left, so the rim's shadow lies there
            cx, cy, rx, ry = hole
            yy, xx = np.mgrid[0 : h * K, 0 : w * K].astype(np.float32) / K
            deep = np.hypot((xx - cx - 0.16 * rx) / rx, (yy - cy - 0.26 * ry) / ry)
            lit = np.clip((1.12 - deep) / 0.75, 0, 1)
            im *= (0.22 + 0.78 * lit * lit * (3 - 2 * lit))[..., None]
        return wood("rosewood", im, (0, 0, w, h), 0.4, coat)

    def label(s, word, cx, cy, half, high, size, y, rule):
        """The maker's paper label with its double ruled edge"""
        edge = (cx - half, cy - high, cx + half, cy + high)
        sheet([rounded(*edge, 2)], y + 0.01, 0.02, 0.002, Material("paper", "#f4e6c6", 0.8))
        for q in (rule, rule * 1.7):
            cord(rounded(edge[0] + q, edge[1] + q, edge[2] - q, edge[3] - q, 2), y - 0.002, 0.0011 * rule, s.ink)
        text(word, cx, cy, size, font("IM Fell English SC", 400), s.ink, y - 0.005, 1.15)

    def body(s, x0, y0, x1, y1, side, r, feet, foot, wide):
        """Rosewood sides, an ivory binding and the top's rect inside it"""
        s.box(x0, y0, x1, y1, side, r, feet, foot, wide, r - side)
        a = side - 1
        b = a + 7
        sheet([rounded(x0 + a, y0 + a, x1 - a, y1 - a, r - a), rounded(x0 + b, y0 + b, x1 - b, y1 - b, r - b)],
              -0.01, 0.3, 0.02, s.ivory, 4)
        return (x0 + b, y0 + b, x1 - b, y1 - b), r - b

    def top(s, rect, r, im, holes):
        m = wood("top", im, rect, 0.5, 0.25)
        sheet([rounded(*rect, r)] + [units(h) for h in holes], 0.03, 0.09, 0.012, m)

    def strings(s, xs, y0, y1, y, thin=0.9, thick=2.0):
        for i, x in enumerate(xs):
            cord(units([(x, y0), (x, y1)]), y, (thick + (thin - thick) * i / (len(xs) - 1)) / S, s.steel, False)


def glow(x, z, size, power, col="#ffdcae"):
    light((X(x), 0.3, Z(z)), (X(x), 1.2, Z(z)), size, size * 0.5, power, col)


def head():
    p = Folk()
    p.handle(302, 538, 48, 27)
    rect, r = p.body(6, 46, 834, 440, 11, 34, (96, 744), 464, 54)
    x0, y0, x1, y1 = rect
    w, h = (x1 - x0) * K, (y1 - y0) * K
    cx, cy = 420, 187
    im = spruce(w, h, (cy - y0) * K)
    edge_lines(im, rect, r, LINES)
    rx, ry = 178, 76
    rosette(im, rect, cx, cy, rx, ry, [(a * 0.9, b * 0.9, c) for a, b, c in RINGS], 39)
    p.top(rect, r, im, [oval(cx, cy, rx, ry)])
    # The back of the body, seen through the hole
    back = p.rosewood(11, "#5a2f1b", "#200d07", 0.1, hole=(cx, cy, rx, ry))
    sheet([rounded(30, 70, 810, 300, 5)], 1.25, 0.02, 0, back)
    # The bridge
    strip = p.rosewood(3, "#6d3a22", "#1d0b07", 0.45)
    sheet([bridge(58, 782, 307, 411, 10, 20)], -0.055, 0.1, 0.03, strip, 5)
    sheet([rounded(176, 312.5, 669, 315.5, 1.5)], -0.075, 0.04, 0.008, p.ivory)
    captions = bpy.data.fonts.load(CAPTION_FACE)
    cream = Material("captions", "#fff0d2", 0.6)
    for word, x in {"IN": JACK, **KNOBS}.items():
        text(word, x, CAPTIONS, 13.0, captions, cream, -0.058, 1.1)
    p.jack(JACK, ROW - 4, -0.05)
    p.lamp(LAMP, ROW - 4, -0.05, "#f5951f")
    p.label("FOLK", cx, cy, 108, 43, 41, 1.19, 5)  # on the back of the body
    glow(cx, cy - 40, 2.4, 9)


def bridge(x0, x1, y0, y1, belly, r):
    """A guitar's bridge: straight above, its foot a shallow belly"""
    def foot(x):
        t = (x - x0) / (x1 - x0)
        return y1 - belly * (1 - math.sin(math.pi * t) ** 0.8)

    turn = np.linspace(0, math.pi / 2, 10)
    low = foot(x0 + r)
    loop = [(x1 - r + r * math.sin(a), y0 + r - r * math.cos(a)) for a in turn]
    loop += [(x1 - r + r * math.cos(a), low - r + r * math.sin(a)) for a in turn]
    loop += [(x, foot(x)) for x in np.linspace(x1 - r, x0 + r, 50)[1:-1]]
    loop += [(x0 + r - r * math.sin(a), low - r + r * math.cos(a)) for a in turn]
    loop += [(x0 + r - r * math.cos(a), y0 + r - r * math.sin(a)) for a in turn]
    return units(loop)


def cab():
    p = Folk()
    rect, r = p.body(6, 40, 414, 398, 8, 26, (66, 354), 416, 34)
    x0, y0, x1, y1 = rect
    w, h = (x1 - x0) * K, (y1 - y0) * K
    cx, cy, rr = 210, 174, 76
    im = np.ascontiguousarray(spruce(h, w, w / 2).transpose(1, 0, 2))
    edge_lines(im, rect, r, [(a * 0.8, b * 0.8, c) for a, b, c in LINES])
    rosette(im, rect, cx, cy, rr, rr, [(a * 0.72, b * 0.72, c) for a, b, c in RINGS], 32)
    p.top(rect, r, im, [oval(cx, cy, rr, rr)])
    back = p.rosewood(11, "#5a2f1b", "#200d07", 0.1, hole=(cx, cy, rr, rr))
    sheet([rounded(50, 60, 370, 380, 5)], 1.15, 0.02, 0, back)
    strip = p.rosewood(3, "#6d3a22", "#1d0b07", 0.45)
    sheet([bridge(100, 320, 302, 339, 12, 9)], -0.04, 0.08, 0.025, strip, 5)
    sheet([rounded(138, 308, 282, 311.5, 1.6)], -0.07, 0.05, 0.01, p.ivory)
    xs = [cx + (i - 2.5) * 21 for i in range(6)]
    # The end of the neck, from under the head to the hole
    neck = p.rosewood(21, "#4a271a", "#140806", 0.15, True)
    sheet([rounded(cx - 64, 40.5, cx + 64, cy - rr + 3, 2)], -0.05, 0.1, 0.012, neck)
    for y in (51, 69, 86):  # closer and closer, as frets are
        cord(units([(cx - 63, y), (cx + 63, y)]), -0.05, 0.016, p.steel, False)
    p.strings(xs, 41, 322, -0.085, 0.8, 1.7)
    for x in xs:
        turned(x, 323, -0.05, [(0, -5), (2.6, -4.4), (4, -2.6), (4.2, 0)], p.ivory, 24)
    p.label("OWN", cx, 362, 46, 15.5, 14.5, -0.022, 3)
    glow(cx, cy, 1.4, 4)


if __name__ == "__main__":
    main(__doc__, {"head": head, "cab": cab}, "folk")
