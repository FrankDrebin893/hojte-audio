#!/usr/bin/env python3
"""Renders the blank boxes of the amp's Distortion, Buzzsaw, Swell and Freeze in 3D (Blender's Cycles): paint, print and screws,
without knobs, switch or words, which the editor draws on them.

    python3 -m venv /tmp/blender && /tmp/blender/bin/pip install bpy pillow     (5.3.1, about 430 MB)
    /tmp/blender/bin/python scripts/pedal-art.py distortion [out.png] [percent] [samples]
    /tmp/blender/bin/python scripts/pedal-art.py buzzsaw    [out.png] [percent] [samples]
    /tmp/blender/bin/python scripts/pedal-art.py swell      [out.png] [percent] [samples]
    /tmp/blender/bin/python scripts/pedal-art.py freeze     [out.png] [percent] [samples]

Without `out.png` each writes its picture, `pedal_<name>.png` of `crates/suite_common/assets/art/pedals/`.
Each takes under a minute on four cores; `distortion /tmp/try.png 100 12` is a look at it in seconds. They are rendered
at twice their size (`percent` 200) and scaled down.

A new pedal is an entry of PEDALS and a function that draws its print. The boxes are lit as the other pedals' pictures
are, from the upper left, and have their shape: the edge, its bevel and the four screws are at the same places.

All places are in the picture's own pixels, rows from the top; 100 of them are one unit, the top of the box is the
plane y = 0 and the camera looks straight at it without perspective.
"""

import math, os, sys

import bpy
import numpy as np
from mathutils import Vector
from PIL import Image

ART = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates/suite_common/assets/art/pedals")
W, H = 360, 620
S = 100.0
CREAM = "#d9d2b4"

# The box: how far its edge is in from the picture's, the radius of its corners and the width of its bevel
EDGE, CORNER, BEVEL = 1, 30, 8
SCREWS = [(34, 31), (W - 34, 31), (34, H - 31), (W - 34, H - 31)]


def X(px):
    return (px - W / 2) / S


def Z(py):
    return (H / 2 - py) / S


def srgb(h):
    v = [int(h[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in v)


# ---- the prints ----------------------------------------------------------------------------------------------------
class Print:
    """Ink on the box: how much of the light one and of the dark one each place has"""

    FINE = 4

    def __init__(s, words_y):
        k = s.FINE
        s.y, s.x = np.mgrid[0 : H * k, 0 : W * k].astype(np.float32) / k + 0.5 / k
        # The words under the two upper knobs, whose middle is `words_y` down: no line runs behind them
        dx, dy = np.abs(np.abs(s.x - W / 2) - 90) - 32, np.abs(s.y - words_y) - 13
        s.words = np.hypot(np.maximum(dx, 0), np.maximum(dy, 0)) - 6
        s.ink = {"light": np.zeros_like(s.x), "dark": np.zeros_like(s.x)}

    def around(s, outline):
        """How far each place is from a closed outline, over 0 outside it"""
        d, inside = np.full_like(s.x, 1e9), np.zeros(s.x.shape, bool)
        for (x0, y0), (x1, y1) in zip(outline, outline[1:] + outline[:1]):
            dx, dy = x1 - x0, y1 - y0
            t = np.clip(((s.x - x0) * dx + (s.y - y0) * dy) / (dx * dx + dy * dy), 0, 1)
            d = np.minimum(d, np.hypot(s.x - x0 - t * dx, s.y - y0 - t * dy))
            if dy:
                inside ^= ((s.y < y0) != (s.y < y1)) & (s.x < x0 + (s.y - y0) * dx / dy)
        return np.where(inside, -d, d)

    def along(s, points, half):
        """How far each place is from a brush that was led over close `points` and was `half` as wide at each. Right
        up to 6 pixels off"""
        d = np.full_like(s.x, 1e9)
        for (x, y), r in zip(points, half):
            (left, right), (top, foot) = [[int((c - r - 6) * s.FINE), int((c + r + 6) * s.FINE)] for c in (x, y)]
            here = np.s_[max(top, 0) : foot, max(left, 0) : right]
            d[here] = np.minimum(d[here], np.hypot(s.x[here] - x, s.y[here] - y) - r)
        return d

    def line(s, away, ink, width, within=None):
        """A line where `away`, a distance in pixels, is 0, in the places where `within` is under 0"""
        a = np.clip((width / 2 - np.abs(away)) * 1.6 + 0.5, 0, 1) * np.clip(0.5 + s.words * 1.6, 0, 1)
        if within is not None:
            a *= np.clip(0.5 - within * 1.6, 0, 1)
        s.ink[ink] = np.maximum(s.ink[ink], a)


# The light ink stands in the clear paint between the controls alone, the dark one may run under them but not behind a
# word (`notes/look.md`, "Pedal art"). On a pedal with two knobs at the top and one or two below them, that is a circle
# of 55 pixels about here
LIGHT, DARK = ("light", 3.4), ("dark", 3.0)
MIDDLE = (W / 2, 228)


def lightning():
    """A bolt, and the air that shakes round it, line after line in a round field"""
    p, (cx, cy) = Print(228), MIDDLE
    bolt = [(13, -54), (-25, 7), (-5, 7), (-18, 52), (24, -9), (4, -9), (27, -54)]
    away = p.around([(cx + x, cy + y) for x, y in bolt])
    field = np.hypot(p.x - cx, p.y - cy - 40) - 128
    p.line(away, *LIGHT)
    for i in range(1, 15):
        p.line(away - 11 * i, *DARK, within=field)
    return p


def sawblade():
    """A saw blade with raked teeth, in the rings of the spruce it is felling"""
    p, (cx, cy), teeth = Print(218), MIDDLE, 14
    outline = []
    for i in range(teeth):
        for turn, r in ((0.0, 39), (0.10, 52), (0.62, 42)):
            a = 2 * math.pi * (i + turn) / teeth
            outline.append((cx + r * math.sin(a), cy - r * math.cos(a)))
    away = p.around(outline)
    p.line(away, *LIGHT)
    p.line(np.hypot(p.x - cx, p.y - cy) - 10, *LIGHT)
    # The wood grew thicker on one side, so the rings lean away from the blade the further out they are
    x, y = p.x - cx, p.y - cy
    for at in (64, 75, 86, 98, 109, 121, 133):
        lean = (at - 52) / 80
        u, v = x + 5 * lean, y - 30 * lean
        a = np.arctan2(v, u)
        wave = 0.030 * np.sin(2 * a + 0.6) + 0.022 * np.sin(3 * a + 0.03 * at) + 0.012 * np.sin(7 * a + 0.1 * at)
        p.line(np.hypot(u, v) - at * (1 + wave), *DARK)
    return p


def fiddlehead():
    """A young fern on its way out of its coil, as the head of a violin is cut: the outline of the stem, which thins
    towards the heart of the coil, and the small curled leaves on its back"""
    p, (cx, cy) = Print(228), MIDDLE
    # From the heart outwards: two turns, then the stem from the left side of the coil, leaning right at its foot
    t = np.linspace(0, 1, 800)
    turn, r = math.pi + 2 * math.pi * 1.75 * (1 - t), 4 + 32 * t**1.1
    coil = np.stack([cx + 6 + r * np.cos(turn), cy - 15 + r * np.sin(turn)], axis=1)
    f = np.linspace(0, 1, 300)[1:]
    stem = coil[-1] + np.stack([26 * f**2.2 - 2 * np.sin(math.pi * f), 60 * f], axis=1)
    line = np.concatenate([coil, stem])
    half = np.concatenate([1.2 + 3.8 * t**1.2, np.linspace(5, 6.5, len(stem))])
    p.line(p.along(line, half), *LIGHT)
    # The leaves: hooks that open away from the heart, longer the further from it
    gone = np.cumsum(np.hypot(*np.diff(line, axis=0, prepend=line[:1]).T))
    at = gone[-1] * 0.36
    while at < gone[-1] - 4:
        i = int(np.searchsorted(gone, at))
        ahead = line[min(i + 6, len(line) - 1)] - line[i - 6]
        ahead /= np.hypot(*ahead)
        out = np.array([-ahead[1], ahead[0]])
        size = 4 + 14 * max(0, (at / gone[-1] - 0.34) / 0.66) ** 1.1
        k = np.linspace(0, 2.5, 160)[:, None]
        hook = line[i] + out * (half[i] + 5 + 0.95 * size * np.sin(0.95 * k)) - ahead * 0.62 * size * (1 - np.cos(k))
        p.line(p.along(hook, np.zeros(len(hook))), *DARK)
        at += 0.4 * size + 4
    return p


def crystal():
    """A snow crystal, and the frost that has grown line after line from it over the pane"""
    p, (cx, cy) = Print(), MIDDLE
    # One arm, upwards: its stem, and pairs of twigs (how far out they leave it, how long they are)
    strokes = [((0, 0), (0, 73))]
    for at, reach in ((37, 27), (56, 13)):
        for side in (-1, 1):
            strokes.append(((0, at), (side * reach * math.sin(math.pi / 3), at + reach * math.cos(math.pi / 3))))
    away = np.full_like(p.x, 1e9)
    for i in range(6):
        c, s = math.cos(i * math.pi / 3), math.sin(i * math.pi / 3)
        for (x0, y0), (x1, y1) in strokes:
            x0, y0, x1, y1 = x0 * c - y0 * s, x0 * s + y0 * c, x1 * c - y1 * s, x1 * s + y1 * c
            dx, dy = x1 - x0, y1 - y0
            u, v = p.x - cx - x0, p.y - cy - y0
            t = np.clip((u * dx + v * dy) / (dx * dx + dy * dy), 0, 1)
            away = np.minimum(away, np.hypot(u - t * dx, v - t * dy))
    # The plate it grew from has six sides, each across an arm
    side = [(cx + 24 * math.cos(math.pi * (i / 3)), cy + 24 * math.sin(math.pi * (i / 3))) for i in range(6)]
    plate = p.around(side)
    outline = np.minimum(away - 5, plate)
    field = np.hypot(p.x - cx, p.y - cy) - 92
    for i in range(1, 9):
        p.line(outline - 8.5 * i, *DARK, within=field)
    p.line(outline, *LIGHT)
    p.line(p.around([(cx + 0.5 * (x - cx), cy + 0.5 * (y - cy)) for x, y in side]), *LIGHT)
    return p


PEDALS = {
    "distortion": dict(paint="#26272b", dark="#0b0c0e", light=CREAM, grain=0.55, rough=0.42, draw=lightning),
    "swell": dict(paint="#8a4450", dark="#3b141c", light=CREAM, grain=0.22, rough=0.36, draw=fiddlehead),
    "buzzsaw": dict(paint="#133f17", dark="#061a08", light=CREAM, grain=0.16, rough=0.36, draw=sawblade),
    "freeze": dict(paint="#37637d", dark="#153243", light="#e2dfcc", grain=0.20, rough=0.30, draw=crystal),
}


# ---- the studio ----------------------------------------------------------------------------------------------------
def add(name, data, m=None):
    o = bpy.data.objects.new(name, data)
    bpy.context.scene.collection.objects.link(o)
    if m:
        data.materials.append(m)
    return o


def light(loc, target, sx, sy, power, glossy=True):
    l = bpy.data.lights.new("light", "AREA")
    l.energy, l.shape, l.size, l.size_y = power, "RECTANGLE", sx, sy
    o = add("light", l)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    o.visible_camera = False
    o.visible_glossy = glossy


def studio():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.device = "CPU"
    s.cycles.use_denoising = False  # it takes the paint's grain for noise
    s.cycles.max_bounces = 5
    s.render.film_transparent = True
    s.view_settings.view_transform = "Standard"
    s.world = bpy.data.worlds.new("w")
    s.world.use_nodes = True
    sky = s.world.node_tree.nodes["Background"]
    sky.inputs[0].default_value = (1, 1, 1, 1)
    sky.inputs[1].default_value = 0.12
    c = bpy.data.cameras.new("c")
    c.type, c.ortho_scale = "ORTHO", H / S
    s.camera = add("camera", c)
    s.camera.location = (0, -20, 0)
    s.camera.rotation_euler = (math.pi / 2, 0, 0)
    # A window at the upper left, near enough that the lower right of the box is darker, and a strip along the top edge
    light((-3.6, -4.6, 4.6), (0.2, 0, 0.6), 2.4, 2.4, 300)
    light((-6, -3.4, 5.4), (-0.6, 0.1, 0.6), 7.0, 7.0, 800)
    light((5, -9, -3), (0, 0, 0), 5, 5, 70, glossy=False)


# ---- materials and shapes ------------------------------------------------------------------------------------------
def material(name, colour, rough, metal=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*srgb(colour), 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    return m


def image(name, a, data=False):
    """Rows from the top, 0 to 1: colours as they are on the screen, or plain numbers (`data`)"""
    h, w = a.shape[:2]
    im = bpy.data.images.new(name, w, h, float_buffer=data)
    if data:
        im.colorspace_settings.name = "Non-Color"
    px = np.ones((h, w, 4), np.float32)
    px[..., :3] = a[::-1] if a.ndim == 3 else a[::-1, :, None]
    im.pixels.foreach_set(px.ravel())
    im.update()
    im.pack()
    return im


def blurred(a, sigma):
    fy, fx = np.fft.fftfreq(a.shape[0])[:, None], np.fft.rfftfreq(a.shape[1])[None]
    return np.fft.irfft2(np.fft.rfft2(a) * np.exp(-2 * (math.pi * sigma) ** 2 * (fx**2 + fy**2)), a.shape)


def colour(h):
    return np.array([int(h[i : i + 2], 16) / 255 for i in (1, 3, 5)])


def coat(pedal):
    """The paint and the ink on it, and the grain of the powder it was sprayed with"""
    drawn, m = pedal["draw"](), material("coat", pedal["paint"], pedal["rough"])
    fine = Print.FINE
    grain = blurred(np.random.default_rng(7).standard_normal((H * fine, W * fine)), 0.75 * fine)
    grain /= np.abs(grain).max()
    col = np.broadcast_to(colour(pedal["paint"]), (*grain.shape, 3)) * (1 + 0.5 * pedal["grain"] * grain[..., None])
    for ink, much in (("dark", 0.95), ("light", 0.92)):
        a = drawn.ink[ink][..., None] * much
        col = col * (1 - a) + colour(pedal[ink]) * a * (1 + 0.25 * pedal["grain"] * grain[..., None])
    ink = np.maximum(drawn.ink["light"], drawn.ink["dark"])
    height = 0.5 + 0.5 * pedal["grain"] * grain * (1 - 0.5 * ink) - 0.10 * blurred(ink, 0.5 * fine)
    t, b = m.node_tree, m.node_tree.nodes["Principled BSDF"]
    place, at, uv = (t.nodes.new(f"ShaderNode{n}") for n in ("NewGeometry", "SeparateXYZ", "CombineXYZ"))
    t.links.new(place.outputs["Position"], at.inputs[0])
    for i, size in ((0, W), (2, H)):
        part = t.nodes.new("ShaderNodeMath")
        part.operation = "MULTIPLY_ADD"
        part.inputs[1].default_value, part.inputs[2].default_value = S / size, 0.5
        t.links.new(at.outputs[i], part.inputs[0])
        t.links.new(part.outputs[0], uv.inputs[0 if i == 0 else 1])
    pictures = []
    for a, data in ((np.clip(col, 0, 1).astype(np.float32), False), (height.astype(np.float32), True)):
        n = t.nodes.new("ShaderNodeTexImage")
        n.image, n.extension = image("coat", a, data), "EXTEND"
        t.links.new(uv.outputs[0], n.inputs[0])
        pictures.append(n)
    t.links.new(pictures[0].outputs[0], b.inputs["Base Color"])
    bump = t.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value, bump.inputs["Distance"].default_value = 0.6, 0.02
    t.links.new(pictures[1].outputs[0], bump.inputs["Height"])
    t.links.new(bump.outputs[0], b.inputs["Normal"])
    return m


def rounded(inset, r, seg=14):
    """The box's outline this far in"""
    x0, y0, x1, y1, out = inset, inset, W - inset, H - inset, []
    for cx, cy, turn in ((x1 - r, y0 + r, 0), (x0 + r, y0 + r, 90), (x0 + r, y1 - r, 180), (x1 - r, y1 - r, 270)):
        for i in range(seg + 1):
            a = math.radians(turn + 90 * i / seg)
            out.append((X(cx + r * math.cos(a)), Z(cy - r * math.sin(a))))
    return out


def mesh(v, f, m, smooth=True):
    me = bpy.data.meshes.new("mesh")
    me.from_pydata(v, [], f)
    for p in me.polygons:
        p.use_smooth = smooth
    me.update()
    return add("mesh", me, m)


def box(m, edge):
    """A wall, a bevel and a top with a soft step to it: rings from the outside in, (inset, depth). Everything but the
    top is painted in `edge`"""
    rings = [(EDGE, 60), (EDGE, 11), (EDGE + 1, 8.6), (EDGE + 2, 7.4), (EDGE + BEVEL - 1.5, 0.9), (EDGE + BEVEL, 0.3)]
    rings += [(EDGE + BEVEL + 1.5, 0.0)]
    v, f, n = [], [], 0
    for inset, depth in rings:
        ring = rounded(inset, max(CORNER - inset * 0.9, 4))
        n = len(ring)
        v += [(x, depth / S, z) for x, z in ring]
    for k in range(len(rings) - 1):
        f += [(k * n + i, k * n + (i + 1) % n, (k + 1) * n + (i + 1) % n, (k + 1) * n + i) for i in range(n)]
    f.append(tuple((len(rings) - 1) * n + i for i in range(n)))
    o = mesh(v, f, edge)
    o.data.materials.append(m)
    o.data.polygons[-1].use_smooth = False
    o.data.polygons[-1].material_index = 1


def turned(cx, cy, profile, m, seg=64):
    """Turned about the line of sight; the profile is (radius, depth) pairs in pixels, a depth under 0 stands out"""
    v, f, k = [], [], len(profile)
    for i in range(seg):
        a, j = 2 * math.pi * i / seg, (i + 1) % seg
        v += [(X(cx) + r / S * math.cos(a), d / S, Z(cy) + r / S * math.sin(a)) for r, d in profile]
        f += [(i * k + q, i * k + q + 1, j * k + q + 1, j * k + q) for q in range(k - 1)]
    mesh(v, f, m)


def screw(cx, cy, turn, steel, dark, rim):
    """A socket screw in its hole: the hole's edge, its shadow, the head and the six sides of the socket"""
    turned(cx, cy, [(18.5, 0.2), (17.8, -0.7), (16.6, -0.5), (16.2, 0.6)], rim)
    turned(cx, cy, [(16.6, -0.3), (0, -0.2)], dark)
    turned(cx, cy, [(14.4, -0.3), (14.2, -2.2), (13.0, -3.4), (8.6, -3.8), (8.2, -3.5)], steel)
    corners = [turn + math.pi / 3 * i for i in range(6)]
    v = [(X(cx) + 8.6 / S * math.cos(a), -3.6 / S, Z(cy) + 8.6 / S * math.sin(a)) for a in corners]
    v += [(X(cx) + 6.4 / S * math.cos(a), -0.9 / S, Z(cy) + 6.4 / S * math.sin(a)) for a in corners]
    mesh(v, [(i, (i + 1) % 6, 6 + (i + 1) % 6, 6 + i) for i in range(6)] + [tuple(range(6, 12))], steel, False)


def main():
    name = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(ART, f"pedal_{name}.png")
    percent = int(sys.argv[3]) if len(sys.argv) > 3 else 200
    samples = int(sys.argv[4]) if len(sys.argv) > 4 else 96
    pedal = PEDALS[name]
    studio()
    m = coat(pedal)
    # Where the paint goes round the edge it lies thinner, and catches the light
    thin = "#%02x%02x%02x" % tuple(round(255 * (c + 0.1 * (1 - c))) for c in colour(pedal["paint"]))
    edge = material("edge", thin, 0.3)
    box(m, edge)
    steel = material("steel", "#8d8a86", 0.30, 1.0)
    dark = material("dark", "#050505", 0.8)
    for i, (cx, cy) in enumerate(SCREWS):
        screw(cx, cy, 0.35 + 0.5 * i, steel, dark, m)
    r = bpy.context.scene.render
    r.resolution_x, r.resolution_y, r.resolution_percentage = W, H, percent
    bpy.context.scene.cycles.samples = samples
    r.image_settings.file_format, r.image_settings.color_mode = "PNG", "RGBA"
    r.filepath = out
    bpy.ops.render.render(write_still=True)
    if percent != 100:
        # Scaled down with its colours weighed by how much of a place they cover, or the corners get a dark rim
        im = Image.open(out).convert("RGBa").resize((W, H), Image.LANCZOS).convert("RGBA")
        im.save(out, optimize=True)


main()
