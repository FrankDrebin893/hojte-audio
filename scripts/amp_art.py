#!/usr/bin/env python3
"""What the scripts that render an amp's head and cabinet in 3D share (`folk-art.py`): the studio, the materials, the
shapes, the parts every amp has (box, handle, jack, lamp, screws) and the render. Blender's Cycles, as a Python module:

    python3 -m venv /tmp/blender && /tmp/blender/bin/pip install bpy     (5.3.1, about 430 MB)

An amp's own script says how large its picture is with `canvas(wide, high)`, puts its parts together and calls `main`.
All places are in the picture's own pixels, rows from the top; 100 of them are one unit, the front of the box is the
plane y = 0 and the camera looks straight at it without perspective.
"""

import math, os, re, sys, urllib.request

import bpy
import numpy as np
from mathutils import Quaternion, Vector
from mathutils.geometry import delaunay_2d_cdt

ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates/suite_common/assets")
ART = os.path.join(ASSETS, "art/amps")
CAPTION_FACE = os.path.join(ASSETS, "fonts/BebasNeue-Regular.ttf")
SIZES = {"head": (840, 472), "cab": (420, 420)}
W, H = SIZES["head"]
S = 100.0


def canvas(wide, high):
    """How large the picture is, before anything is placed on it"""
    global W, H
    W, H = wide, high


def X(px):
    return (px - W / 2) / S


def Z(py):
    return (H / 2 - py) / S


def units(points):
    return [(X(x), Z(y)) for x, y in points]


def srgb(h):
    v = [int(h[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in v)


# ---- the studio ----------------------------------------------------------------------------------------------------
def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.device = "CPU"
    s.cycles.use_denoising = True
    s.cycles.denoiser = "OPENIMAGEDENOISE"
    s.cycles.max_bounces = 6
    s.cycles.use_adaptive_sampling = True
    s.cycles.adaptive_threshold = 0.02
    s.render.film_transparent = True
    s.world = bpy.data.worlds.new("w")
    s.world.use_nodes = True
    sky = s.world.node_tree.nodes["Background"]
    sky.inputs[0].default_value = (*srgb("#e9e6f2"), 1)
    sky.inputs[1].default_value = 0.5
    c = bpy.data.cameras.new("c")
    c.type = "ORTHO"
    c.ortho_scale = max(W, H) / S
    o = add("camera", c)
    s.camera = o
    o.location = (0, -20, 0)
    o.rotation_euler = (math.pi / 2, 0, 0)


def add(name, data, m=None):
    o = bpy.data.objects.new(name, data)
    bpy.context.scene.collection.objects.link(o)
    if m:
        data.materials.append(m.m)
    return o


def towards(loc, target):
    return (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y")


def light(loc, target, sx, sy, power, col, glossy=False):
    l = bpy.data.lights.new("light", "AREA")
    l.energy = power
    l.color = srgb(col)
    l.shape = "RECTANGLE"
    l.size, l.size_y = sx, sy
    o = add("light", l)
    o.location = loc
    o.rotation_euler = towards(loc, target).to_euler()
    o.visible_camera = False
    o.visible_glossy = glossy


def softbox(loc, target, sx, sy, strength):
    """A light without an edge, which is what flat metal mirrors"""
    v, u = np.mgrid[-1:1:96j, -1:1:96j]
    f = np.clip((1 - np.abs(u)) / 0.95, 0, 1) * np.clip((1 - np.abs(v)) / 0.95, 0, 1)
    bpy.ops.mesh.primitive_plane_add(size=1, location=loc)
    o = bpy.context.object
    o.scale = (sx, sy, 1)
    o.rotation_mode = "QUATERNION"
    o.rotation_quaternion = towards(loc, target) @ Quaternion((0, 0, 1), 0)
    m = Material("softbox", "#000000", 1.0)
    t = m.n("ShaderNodeTexImage", image=image("soft", f * f * (3 - 2 * f), True))
    e = m.n("ShaderNodeEmission")
    m.l(m.math("MULTIPLY", t.outputs[0], strength), e.inputs[1])
    m.l(e.outputs[0], m.t.nodes["Material Output"].inputs[0])
    o.data.materials.append(m.m)
    o.visible_camera = False


def studio():
    """Soft light from the upper left, as on the pictures of the other amps"""
    light((-7, -10, 8), (0, 0, 0.5), 5, 5, 1500, "#fff6ec")
    light((9, -12, 2), (0, 0, 0), 8, 8, 500, "#ece9ff")
    light((0, -1.0, 9), (0, 0.5, 2), 12, 2.5, 420, "#ffffff", glossy=True)
    softbox((-1.4, -8.5, 1.3), (-0.7, 0, 0.1), 6.5, 4.0, 6.0)


# ---- materials -----------------------------------------------------------------------------------------------------
class Material:
    def __init__(s, name, col, rough, metal=0.0):
        s.m = bpy.data.materials.new(name)
        s.m.use_nodes = True
        s.t = s.m.node_tree
        s.b = s.t.nodes["Principled BSDF"]
        s.set("Base Color", (*srgb(col), 1))
        s.set("Roughness", rough)
        s.set("Metallic", metal)

    def set(s, a, v):
        s.b.inputs[a].default_value = v

    def n(s, ty, **k):
        n = s.t.nodes.new(ty)
        for a, v in k.items():
            setattr(n, a, v)
        return n

    def l(s, a, b):
        s.t.links.new(a, b)

    def place(s, scale=(1, 1, 1)):
        g, m = s.n("ShaderNodeNewGeometry"), s.n("ShaderNodeMapping")
        m.inputs["Scale"].default_value = scale
        s.l(g.outputs["Position"], m.inputs[0])
        return m.outputs[0]

    def noise(s, v, scale, detail, rough):
        n = s.n("ShaderNodeTexNoise")
        for a, x in (("Scale", scale), ("Detail", detail), ("Roughness", rough)):
            n.inputs[a].default_value = x
        s.l(v, n.inputs["Vector"])
        return n.outputs[0]

    def cells(s, v, scale):
        n = s.n("ShaderNodeTexVoronoi", feature="SMOOTH_F1")
        n.inputs["Scale"].default_value = scale
        n.inputs["Smoothness"].default_value = 0.35
        s.l(v, n.inputs["Vector"])
        return n.outputs["Distance"]

    def math(s, op, a, b):
        n = s.n("ShaderNodeMath", operation=op)
        for i, x in enumerate((a, b)):
            if isinstance(x, (int, float)):
                n.inputs[i].default_value = x
            else:
                s.l(x, n.inputs[i])
        return n.outputs[0]

    def spread(s, f, lo, hi):
        r = s.n("ShaderNodeMapRange")
        for i, x in enumerate((0.3, 0.7, lo, hi), 1):
            r.inputs[i].default_value = x
        s.l(f, r.inputs[0])
        return r.outputs[0]

    def bump(s, f, strength, dist):
        b = s.n("ShaderNodeBump")
        b.inputs["Strength"].default_value = strength
        b.inputs["Distance"].default_value = dist
        s.l(f, b.inputs["Height"])
        s.l(b.outputs[0], s.b.inputs["Normal"])

    def picture(s, im, x0, y0, x1, y1):
        """An image laid over a rect of the front"""
        g, at, uv = s.n("ShaderNodeNewGeometry"), s.n("ShaderNodeSeparateXYZ"), s.n("ShaderNodeCombineXYZ")
        s.l(g.outputs["Position"], at.inputs[0])
        s.l(s.math("DIVIDE", s.math("SUBTRACT", at.outputs[0], X(x0)), X(x1) - X(x0)), uv.inputs[0])
        s.l(s.math("DIVIDE", s.math("SUBTRACT", at.outputs[2], Z(y1)), Z(y0) - Z(y1)), uv.inputs[1])
        t = s.n("ShaderNodeTexImage", image=im, extension="EXTEND")
        s.l(uv.outputs[0], t.inputs[0])
        return t.outputs[0]


def image(name, a, data=False):
    """Rows from the top, 0 to 1: colours as they are on the screen, or plain numbers (`data`)"""
    if a.ndim == 2:
        a = np.repeat(a[..., None], 3, 2)
    h, w = a.shape[:2]
    im = bpy.data.images.new(name, w, h, float_buffer=data)
    if data:
        im.colorspace_settings.name = "Non-Color"
    px = np.ones((h, w, 4), np.float32)
    px[..., :3] = a[::-1]
    im.pixels.foreach_set(px.ravel())
    im.update()
    im.pack()
    return im


def levant(name, high, low, rough=0.42):
    """Coarse leather cloth: light on the grain, dark between"""
    m = Material(name, high, rough)
    v = m.place()
    grain = m.math("ADD", m.math("MULTIPLY", m.cells(v, 48), 0.5), m.math("MULTIPLY", m.noise(v, 60, 4, 0.6), 0.35))
    grain = m.math("ADD", m.cells(v, 21), grain)
    r = m.n("ShaderNodeValToRGB")
    for e, (at, c) in zip(r.color_ramp.elements, ((0.35, high), (1.0, low))):
        e.position = at
        e.color = (*srgb(c), 1)
    m.l(grain, r.inputs[0])
    m.l(r.outputs[0], m.b.inputs["Base Color"])
    m.bump(m.math("SUBTRACT", 1.5, grain), 0.32, 0.02)
    m.set("Coat Weight", 0.1)
    m.set("Coat Roughness", 0.3)
    return m


def brushed(name, col, rough):
    """Metal brushed from side to side"""
    m = Material(name, col, rough, 1.0)
    f = m.noise(m.place((0.6, 40, 60)), 2.2, 6, 0.75)
    m.l(m.spread(f, rough * 0.75, rough * 1.25), m.b.inputs["Roughness"])
    hs = m.n("ShaderNodeHueSaturation")
    hs.inputs["Color"].default_value = (*srgb(col), 1)
    m.l(m.spread(f, 0.86, 1.12), hs.inputs["Value"])
    m.l(hs.outputs[0], m.b.inputs["Base Color"])
    m.bump(f, 0.03, 0.004)
    return m


# ---- shapes --------------------------------------------------------------------------------------------------------
def rounded(x0, y0, x1, y1, r, seg=10):
    out = []
    for cx, cy, turn in ((x1 - r, y0 + r, 0), (x0 + r, y0 + r, 90), (x0 + r, y1 - r, 180), (x1 - r, y1 - r, 270)):
        for i in range(seg + 1):
            a = math.radians(turn + 90 * i / seg)
            out.append((cx + r * math.cos(a), cy - r * math.sin(a)))
    return units(out)


def signed(p):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(p, p[1:] + p[:1]))


def spilled(m, rect, lights, strength):
    """Light that falls on the metal: `lights` are (x, y, reach across, reach down, colour)"""
    x0, y0, x1, y1 = rect
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    col = np.zeros((y1 - y0, x1 - x0, 3), np.float32)
    for cx, cy, rx, ry, c in lights:
        f = np.exp(-(((xx - cx) / rx) ** 2 + ((yy - cy) / ry) ** 2))
        col += f[..., None] * np.array(srgb(c), np.float32)
    m.l(m.picture(image("spill", col, True), *rect), m.b.inputs["Emission Color"])
    m.set("Emission Strength", strength)


def sheet(loops, y, depth, bevel, m, res=3):
    """A flat piece, the first loop its outline and the rest holes, its front at `y`"""
    cu = bpy.data.curves.new("sheet", "CURVE")
    cu.dimensions = "2D"
    cu.fill_mode = "BOTH"
    cu.extrude = max(depth / 2 - bevel, 0)
    cu.bevel_depth = bevel
    cu.bevel_resolution = res
    cu.offset = -bevel
    for i, loop in enumerate(loops):
        if (signed(loop) > 0) != (i == 0):
            loop = loop[::-1]
        sp = cu.splines.new("POLY")
        sp.points.add(len(loop) - 1)
        for q, (px, pz) in zip(sp.points, loop):
            q.co = (px, pz, 0, 1)
        sp.use_cyclic_u = True
    o = add("sheet", cu, m)
    o.rotation_euler = (math.pi / 2, 0, 0)
    o.location = (0, y + depth / 2, 0)


def mesh(v, f, m, smooth=True):
    me = bpy.data.meshes.new("mesh")
    me.from_pydata(v, [], f)
    for p in me.polygons:
        p.use_smooth = smooth
    return add("mesh", me, m), me


def pierced(outline, petals, y, depth, m, rim):
    """A flat sheet with petals cut through it, each a loop at the face and one a little inside it, down the cut, which
    is of the material `rim`"""
    v, e = [], []
    for loop in [outline] + [a for a, _ in petals]:
        k = len(v)
        v += [Vector(p) for p in loop]
        e += [(k + i, k + (i + 1) % len(loop)) for i in range(len(loop))]
    at, _, faces, *_ = delaunay_2d_cdt(v, e, [], 1, 1e-7)
    # It fills the holes too: the triangles inside a petal go
    mid = np.array([np.mean([at[i][:] for i in q], 0) for q in faces])
    hole = np.zeros(len(faces), bool)
    for loop, _ in petals:
        q = np.array(loop if signed(loop) > 0 else loop[::-1])
        near = np.where(((mid >= q.min(0)) & (mid <= q.max(0))).all(1))[0]
        if len(near):
            edge = np.roll(q, -1, 0) - q
            d = mid[near][:, None] - q[None]
            hole[near] |= (edge[None, :, 0] * d[..., 1] - edge[None, :, 1] * d[..., 0] > -1e-9).all(1)
    f = [tuple(q) for q, h in zip(faces, hole) if not h]
    flat = len(f)
    v = [(p[0], y, p[1]) for p in at]
    for face, cut in petals:
        n, k = len(face), len(v)
        v += [(p[0], y, p[1]) for p in face]
        v += [(p[0], y + d, p[1]) for d in (0.011, depth) for p in cut]
        for i in range(n):
            j = (i + 1) % n
            f += [(k + i, k + j, k + n + j, k + n + i), (k + n + i, k + n + j, k + 2 * n + j, k + 2 * n + i)]
    _, me = mesh(v, f, m, False)
    me.update()
    for p in me.polygons[:flat]:
        if p.normal.y > 0:
            p.flip()
    me.materials.append(rim.m)
    for p in me.polygons[flat:]:
        p.material_index = 1


def cord(points, y, r, m, closed=True):
    cu = bpy.data.curves.new("cord", "CURVE")
    cu.dimensions = "3D"
    cu.bevel_depth = r
    cu.bevel_resolution = 5
    sp = cu.splines.new("POLY")
    sp.points.add(len(points) - 1)
    for q, p in zip(sp.points, points):
        q.co = (p[0], y, p[1], 1)
    sp.use_cyclic_u = closed
    return add("cord", cu, m)


def turned(cx, cy, y, profile, m, seg=96):
    """Turned about the line of sight; the profile is (radius, depth) pairs in pixels"""
    v, f, k = [], [], len(profile)
    for i in range(seg):
        a, j = 2 * math.pi * i / seg, (i + 1) % seg
        v += [(X(cx) + r / S * math.cos(a), y + d / S, Z(cy) + r / S * math.sin(a)) for r, d in profile]
        f += [(i * k + q, i * k + q + 1, j * k + q + 1, j * k + q) for q in range(k - 1)]
    o, _ = mesh(v, f, m)
    o.visible_glossy = False  # or it shows as a nick in the trim along the panel


def font(family, weight):
    path = f"/tmp/amp-fonts/{family}-{weight}.ttf".replace(" ", "")
    if not os.path.exists(path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        css = f"https://fonts.googleapis.com/css2?family={family.replace(' ', '+')}:wght@{weight}"
        ask = urllib.request.Request(css, headers={"User-Agent": "Mozilla/4.0"})  # an old browser is given a TTF
        url = re.search(r"https://[^)]*", urllib.request.urlopen(ask).read().decode())[0]
        with open(path, "wb") as f:
            f.write(urllib.request.urlopen(url).read())
    return bpy.data.fonts.get(os.path.basename(path)) or bpy.data.fonts.load(path)


def text(s, cx, cy, height, face, m, y, spacing):
    cu = bpy.data.curves.new("text", "FONT")
    cu.body = s
    cu.font = face
    cu.space_character = spacing
    cu.align_x = "CENTER"
    cu.resolution_u = 6
    o = add("text", cu, m)
    bpy.context.view_layer.update()
    xs, ys = ([v[i] for v in o.bound_box] for i in (0, 1))
    k = height / S / (max(ys) - min(ys))
    o.scale = (k, k, 1)
    o.rotation_euler = (math.pi / 2, 0, 0)
    o.location = (X(cx) - (max(xs) + min(xs)) / 2 * k, y, Z(cy) - (max(ys) + min(ys)) / 2 * k)


# ---- the parts every amp has -----------------------------------------------------------------------------------------
class Parts:
    """`cover` is the material of the box, `strap` of the handle and `plate` of the nameplate"""

    def __init__(s, cover, strap, plate):
        s.cover, s.strap, s.plate = cover, strap, plate
        s.bracket = brushed("bracket", "#8d8996", 0.4)
        s.chrome = Material("chrome", "#e6e6ea", 0.12, 1.0)
        s.ink = Material("ink", "#1b0c26", 0.6)
        s.print = Material("print", "#fff0d2", 0.6)
        s.dark = Material("dark", "#050307", 0.8)
        s.rubber = Material("rubber", "#070608", 0.7)

    def box(s, x0, y0, x1, y1, border, r, feet, foot, wide, inside=7):
        """`border` wide, its corners `r` round without and `inside` round within, on feet down to `foot`"""
        inner = (x0 + border, y0 + border, x1 - border, y1 - border)
        sheet([rounded(x0, y0, x1, y1, r), rounded(*inner, inside)], 0.0, 1.6, 0.065, s.cover, 5)
        sheet([rounded(x0 + 9, y0 + 9, x1 - 9, y1 - 9, max(r - 9, 3))], 1.3, 0.02, 0, s.dark)
        for x in feet:
            sheet([rounded(x - wide / 2, y1 - 8, x + wide / 2, foot, 9)], 0.25, 0.6, 0.08, s.rubber)

    def name(s, word, cx, cy, w, h, height, y, r):
        sheet([rounded(cx - w / 2, cy - h / 2, cx + w / 2, cy + h / 2, r)], y, 0.10, 0.022, s.plate)
        text(word, cx, cy, height, font("Josefin Sans", 600), s.ink, y - 0.004, 1.2)

    def screw(s, cx, cy, r, y, slot):
        turned(cx, cy, y, [(0, -2.4), (r * 0.6, -2.1), (r * 0.9, -1.1), (r, 0.5)], s.chrome, 32)
        dx, dy = r * 0.62 * math.cos(slot), r * 0.62 * math.sin(slot)
        cord(units([(cx - dx, cy - dy), (cx + dx, cy + dy)]), y - 0.021, 0.006, s.dark, False)

    def handle(s, x0, x1, foot, rise):
        arch = []
        for i in range(61):
            t = i / 60
            u = min(min(t, 1 - t) * 2 / 0.9, 1)
            arch.append((x0 + (x1 - x0) * t, foot - 7 - rise * (1 - (1 - u) ** 2.4)))
        o = cord(units(arch), 0.95, 0.065, s.strap, False)
        o.scale = (1, 2.2, 1)
        o.location = (0, -0.95 * 1.2, 0)
        for x in (x0, x1):
            sheet([rounded(x - 12, foot - 15, x + 12, foot + 3, 5)], 0.72, 0.5, 0.03, s.bracket)
            turned(x, foot - 7, 0.72, [(0, -3), (3, -2.6), (4.4, -0.5)], s.chrome, 24)

    def jack(s, cx, cy, y):
        turned(cx, cy, y, [(0, -2), (15.5, -2), (17, -1), (17, 2)], s.chrome)
        corners = [0.2 + math.pi / 3 * i for i in range(6)]
        nut = [(cx + 13.5 * math.cos(a), cy - 13.5 * math.sin(a)) for a in corners]
        sheet([units(nut)], y - 0.07, 0.08, 0.012, s.chrome)
        turned(cx, cy, y - 0.07, [(6, -2), (7, -3.4), (9, -3.4), (10.3, -2), (10.3, 2)], s.chrome)
        turned(cx, cy, y - 0.085, [(0, 0), (6.5, 0)], s.dark)

    def lamp(s, cx, cy, y, col, r=14):
        turned(cx, cy, y, [(r - 0.5, -3), (r + 1, -5), (r + 3.5, -5), (r + 5.5, -3), (r + 6, 1)], s.chrome)
        m = Material("lamp", col, 0.06)
        # Lit from inside, hot in the middle, and each facet by the way it turns: to the upper left the brightest
        g = m.n("ShaderNodeNewGeometry")

        def towards(way, power):
            dot = m.n("ShaderNodeVectorMath", operation="DOT_PRODUCT")
            m.l(g.outputs["Normal"], dot.inputs[0])
            dot.inputs[1].default_value = Vector(way).normalized()
            return m.math("POWER", m.math("MAXIMUM", dot.outputs["Value"], 0.0), power)

        lit = m.math("ADD", m.math("MULTIPLY", towards((-0.5, -0.65, 0.57), 2.5), 0.7),
                     m.math("MULTIPLY", towards((-0.12, -1, 0.12), 9), 2.6))
        m.set("Emission Color", (*srgb(col), 1))
        m.l(m.math("ADD", lit, 0.08), m.b.inputs["Emission Strength"])
        v, f, k, n = [], [], 10, 3
        for i in range(k):
            for j in range(n + 1):
                t, a = math.pi / 2 * j / n, 2 * math.pi * (i + 0.5 * (j % 2)) / k
                out = r / S * math.sin(t)
                v.append((X(cx) + out * math.cos(a), y - 0.02 - 0.09 * math.cos(t), Z(cy) + out * math.sin(a)))
            for j in range(n):
                p, q = i * (n + 1) + j, ((i + 1) % k) * (n + 1) + j
                f += [(p, p + 1, q + 1), (p, q + 1, q)]
        mesh(v, f, m, False)


# ---- the render ------------------------------------------------------------------------------------------------------
def only_the_light():
    """Leaves nothing but the lit sheet, where the holes show it"""
    for o in [o for o in bpy.context.scene.objects if o.type == "LIGHT"]:
        bpy.data.objects.remove(o)
    bpy.context.scene.world.node_tree.nodes["Background"].inputs[1].default_value = 0
    for m in bpy.data.materials:
        if not m.name.startswith("lit"):
            t = m.node_tree
            t.links.new(t.nodes.new("ShaderNodeHoldout").outputs[0], t.nodes["Material Output"].inputs[0])


def render(out, percent, samples):
    """Renders, and scales down to the picture's own size when it was rendered larger"""
    s = bpy.context.scene
    s.render.resolution_x, s.render.resolution_y = W, H
    s.render.resolution_percentage = percent
    s.cycles.samples = samples
    s.view_settings.view_transform = "Standard"
    s.view_settings.exposure = -0.35
    s.render.filepath = out
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGBA"
    bpy.ops.render.render(write_still=True)
    if percent > 100 and percent % 100 == 0:
        k = percent // 100
        im = bpy.data.images.load(out)
        px = np.empty(W * k * H * k * 4, np.float32)
        im.pixels.foreach_get(px)
        px = px.reshape(H, k, W, k, 4)
        # By how much of each pixel there is: the edge keeps its colour and does not go dark
        a = px[..., 3:]
        total = a.sum((1, 3))
        small = np.concatenate([(px[..., :3] * a).sum((1, 3)) / np.maximum(total, 1e-6), total / (k * k)], -1)
        done = bpy.data.images.new("small", W, H, alpha=True)
        done.alpha_mode = "STRAIGHT"
        done.pixels.foreach_set(small.astype(np.float32).ravel())
        done.filepath_raw = out
        done.file_format = "PNG"
        done.save()


def main(script, parts, name):
    """Runs `<script> head|cab|head-lit|cab-lit [out.png] [percent] [samples]`: `parts` puts the head and the cabinet
    together, `name` is the amp's in the pictures' file names"""
    part, _, lit_only = (sys.argv[1] if len(sys.argv) > 1 else "").partition("-")
    if part not in parts:
        sys.exit(script)
    canvas(*SIZES[part])
    reset()
    parts[part]()
    studio()
    if lit_only:
        only_the_light()
    own = f"{part}_{name}_lit.png" if lit_only else f"{part}_{name}.png"
    picture = os.path.abspath(sys.argv[2] if len(sys.argv) > 2 else os.path.join(ART, own))
    render(picture, int(sys.argv[3]) if len(sys.argv) > 3 else 200, int(sys.argv[4]) if len(sys.argv) > 4 else 16)
