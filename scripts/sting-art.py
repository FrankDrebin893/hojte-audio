#!/usr/bin/env python3
"""Sting's head and cabinet, rendered in 3D (`amp_art.py` has the studio and the parts every amp shares):

    /tmp/blender/bin/python scripts/sting-art.py head|cab [out.png] [percent] [samples]

A front of pale ash with a black cloth in it, a steel control plate with round ends and a red lamp. The name is set in
Jost (SIL OFL), fetched from Google Fonts once.

The editor draws the knobs, the cable's plug and the lamp's glow over the head: KNOBS, JACK, LAMP and NAME here and the
`BakedLayout` of Sting in `plugins/amp/src/looks.rs` (which counts in half of these pixels) are the same places. Under
loud sound the editor moves the cloth of the cabinet, in a box that `pictured_grille` of `suite_common::ui::amp` works
out: the opening in `cab` has to hold that box, or the wood is seen to jump.
"""

import math, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy
import numpy as np

from amp_art import CAPTION_FACE, Material, Parts, brushed, colour, cord, font, image, levant, light, main, rounded
from amp_art import sheet, softbox, srgb, text, weave

ROW = 351
KNOBS = {"GAIN": 205, "BASS": 292, "MID": 379, "TREBLE": 466, "PRESENCE": 553, "MASTER": 640}
JACK, LAMP = 122, 724
NAME = (420, 184)
CAPTIONS = 391
# Pale wood, the darker start of each of its years, and its open pores
ASH = ("#f8edd2", "#dfc798", "#8d7150")


def room():
    """The studio of `amp_art.py` with a wider light in front, so the long steel plate has no dark end"""
    light((-7, -10, 8), (0, 0, 0.5), 5, 5, 1500, "#fff6ec")
    light((9, -12, 2), (0, 0, 0), 8, 8, 500, "#ece9ff")
    light((0, -1.0, 9), (0, 0.5, 2), 12, 2.5, 420, "#ffffff", glossy=True)
    softbox((-0.9, -8.5, 0.5), (-0.4, 0, 0.1), 11.5, 7.5, 5.2)


# ---- wood ----------------------------------------------------------------------------------------------------------
def streaks(rng, shape, tall, wide):
    """Noise drawn out along the grain, its mean 0 and its spread 1, in blobs of `tall` by `wide` pixels"""
    fy, fx = np.fft.fftfreq(shape[0])[:, None], np.fft.rfftfreq(shape[1])[None]
    keep = np.exp(-2 * math.pi**2 * ((tall * fy) ** 2 + (wide * fx) ** 2))
    a = np.fft.irfft2(np.fft.rfft2(rng.standard_normal(shape)) * keep, shape)
    return (a - a.mean()) / a.std()


def ash(w, h, seed, res=3):
    """A board of w by h pixels, sawn so that its years run out in long tongues: its colours, and how little of it is
    hollowed by pores"""
    rng = np.random.default_rng(seed)

    def noise(wide, tall):
        return streaks(rng, (h * res, w * res), tall * res, wide * res)

    y, x = np.mgrid[0 : h * res, 0 : w * res] / res
    far = np.sqrt((y - h * 0.52) ** 2 + ((x - w * 0.40) * 0.085) ** 2 + 30)
    year = (far / (9.0 + 0.030 * far) + 0.42 * noise(120, 26) + 0.05 * noise(26, 3)) % 1.0
    # Each begins with a line of open wood and fades into dense wood
    early = np.where(year < 0.18, year / 0.18, np.clip(1 - (year - 0.18) / 0.45, 0, 1)) ** 1.4
    pores = np.clip((noise(5, 0.28) + 0.8 * noise(14, 0.34) - 0.55) * 0.9, 0, 1) * (0.10 + 0.90 * early)
    tone = np.clip(0.30 + 0.42 * early + 0.09 * noise(70, 18) + 0.045 * noise(30, 0.7), 0, 1)[..., None]
    hole = np.clip(pores * 0.80, 0, 0.85)[..., None]
    pale, dark, pore = (colour(c) for c in ASH)
    col = (pale * (1 - tone) + dark * tone) * (1 - hole) + pore * hole
    return np.clip(col, 0, 1).astype(np.float32), (1 - pores).astype(np.float32)


def spilled(metal, rect, x, y, reach, colour, strength):
    """The light of a lamp at x, y as it falls on the metal inside `rect`"""
    x0, y0, x1, y1 = rect
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    fades = np.exp(-(((xx - x) / reach) ** 2 + ((yy - y) / reach) ** 2))
    light = fades[..., None] * np.array(srgb(colour), np.float32)
    metal.l(metal.picture(image("spill", light, True), *rect), metal.b.inputs["Emission Color"])
    metal.set("Emission Strength", strength)


# ---- the amp -------------------------------------------------------------------------------------------------------
class Sting(Parts):
    def __init__(s):
        strap = levant("strap", "#2b2522", "#0e0b0a", 0.45)
        super().__init__(None, strap, brushed("plate", "#a9a7a2", 0.31))
        s.steel = brushed("steel", "#b3b2ae", 0.27)
        s.bracket = s.chrome = Material("chrome", "#e9eaee", 0.12, 1.0)
        s.ink = Material("ink", "#14110e", 0.7)

    def front(s, box, r, opening, inside, feet, foot, wide, seed):
        """A box whose front is one board of lacquered ash with a hole in it"""
        x0, y0, x1, y1 = box
        col, height = ash(x1 - x0, y1 - y0, seed)
        wood = Material("ash", "#ffffff", 0.36)
        wood.l(wood.picture(image("ash", col), *box), wood.b.inputs["Base Color"])
        wood.bump(wood.picture(image("pores", height, True), *box), 0.12, 0.01)
        wood.set("Coat Weight", 0.7)
        wood.set("Coat Roughness", 0.14)
        sheet([rounded(*box, r, 16), rounded(*opening, inside, 16)], 0.0, 1.6, 0.085, wood, 6)
        sheet([rounded(x0 + 10, y0 + 10, x1 - 10, y1 - 10, 3)], 1.3, 0.02, 0, s.dark)
        for x in feet:
            sheet([rounded(x - wide / 2, y1 - 8, x + wide / 2, foot, 9)], 0.25, 0.6, 0.08, s.rubber)

    def cloth(s, opening, inside, bead, seed, cones=()):
        """Black cloth with a fine steel thread behind the hole, and chrome round the hole"""
        x0, y0, x1, y1 = opening
        behind = [(cx - x0, cy - y0, radius) for cx, cy, radius in cones]
        threads = ("#473f38", "#2b2622", "#77736c")
        col, height = weave(x1 - x0, y1 - y0, 3.0, *threads, 9, seed, behind, (1.7, 1.7, 1.7))
        m = Material("cloth", "#ffffff", 0.75)
        m.l(m.picture(image("threads", col), *opening), m.b.inputs["Base Color"])
        m.bump(m.picture(image("height", height, True), *opening), 0.5, 0.02)
        sheet([rounded(x0 - 6, y0 - 6, x1 + 6, y1 + 6, 4)], 0.16, 0.05, 0.005, m)
        cord(rounded(x0 + 1, y0 + 1, x1 - 1, y1 - 1, inside - 1, 16), 0.01, bead, s.chrome)

    def name(s, word, cx, cy, w, h, height, y, r, screws, heavier=0.0):
        """A steel plate with a word on it, held by a screw `screws` to either side of the middle"""
        sheet([rounded(cx - w / 2, cy - h / 2, cx + w / 2, cy + h / 2, r)], y, 0.10, 0.022, s.plate)
        text(word, cx, cy, height, font("Jost", 500), s.ink, y - 0.004, 1.16, heavier)
        for side in (-1, 1):
            s.screw(cx + side * screws, cy, r * 0.7, y, 0.5 * side + 0.3)


def head():
    p = Sting()
    opening, panel, deep = (48, 88, 792, 276), (48, 300, 792, 412), -0.05
    p.front((6, 46, 834, 440), 24, opening, 30, (92, 748), 464, 54, 7)
    p.handle(292, 548, 46, 27)
    p.cloth(opening, 30, 0.028, 3)
    sheet([rounded(*panel, 55.5, 24)], deep, 0.06, 0.016, p.steel)
    spilled(p.steel, panel, LAMP, ROW, 26, "#ff3a20", 0.35)
    captions = bpy.data.fonts.load(CAPTION_FACE)
    for word, x in {"IN": JACK, **KNOBS}.items():
        text(word, x, CAPTIONS, 13.0, captions, p.ink, deep - 0.004, 1.14, 0.006)
    p.jack(JACK, ROW, deep)
    p.lamp(LAMP, ROW, deep, "#f2301c")
    for x, slot in ((78, 0.5), (766, 1.1)):
        p.screw(x, ROW + 5, 4.2, deep, slot)
    p.name("STING", *NAME, 212, 60, 30, 0.02, 5, 95)


def cab():
    p = Sting()
    opening = (27, 73, 393, 375)
    p.front((4, 50, 416, 398), 17, opening, 16, (50, 370), 416, 30, 9)
    p.cloth(opening, 16, 0.024, 4, [(210, 208, 124)])
    p.name("OWN", 210, 349, 80, 27, 13, 0.0, 3, 34, 0.014)


if __name__ == "__main__":
    main(__doc__, {"head": head, "cab": cab}, "sting", room)
