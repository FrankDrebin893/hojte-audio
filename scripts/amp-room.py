#!/usr/bin/env python3
"""Renders the room the Guitar Amp stands in, and the plate of its strip, in 3D (Blender's Cycles).

    python3 -m venv /tmp/blender && /tmp/blender/bin/pip install bpy     (5.3.1, about 430 MB)
    /tmp/blender/bin/python scripts/amp-room.py room  [out.png] [percent] [samples]
    /tmp/blender/bin/python scripts/amp-room.py strip [out.png]

Without `out.png` they write `amp_room.png` and `rack_strip.png` of `crates/suite_common/assets/art/ui/`.
The room takes about 8 minutes at full size on four cores; `room /tmp/try.png 40 16` is a look at it in 30 seconds.

The editor draws the amps, the controls and the pedals over the picture, so what they stand on has to be
where they are. All places are written in the editor's own points at its design size (2760 by 1064, `X` and `Z`),
on the front of the console, which is the plane y = 0; the camera looks straight at it, so nothing on that plane is
drawn in perspective. The amps stand at 462 (`STACK_TOP` + `LANE_HEIGHT`), on the top board between its back edge
(446) and its front edge (478); the control panel is 710 to 2050 by 501 to 645, round `MIX_BAR_WIDTH` by
`MIX_BAR_HEIGHT`; the console ends at 662, where the pedals' cables come out from under it. The picture is wider and
higher than the design size (`WIDE`, `HIGH`), for a longer line and a taller window.
"""

import math, os, random, sys

import bpy
from mathutils import Vector

ART = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates/suite_common/assets/art/ui")
W, H = 2760, 1064  # the design size
WIDE, HIGH = 3600, 1900  # the picture's
MARGIN = 380  # the outer ends a wider window repeats, `ROOM_MARGIN` in the editor
D = 26.0  # camera to the front plane (1 unit = 100 px on the front plane, y=0)
EYE = 250  # px row of the horizon


def X(px):
    return (px - W / 2) / 100


def Z(py):
    return -py / 100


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
    s.view_settings.view_transform = "AgX"
    w = bpy.data.worlds.new("w")
    s.world = w
    w.use_nodes = True
    c = bpy.data.cameras.new("c")
    o = bpy.data.objects.new("c", c)
    s.collection.objects.link(o)
    s.camera = o
    o.location = (0, -D, Z(EYE))
    o.rotation_euler = (math.pi / 2, 0, 0)
    c.sensor_width = 36
    c.sensor_fit = "HORIZONTAL"
    c.lens = D / (WIDE / 100) * 36
    c.shift_y = (Z(HIGH / 2) - Z(EYE)) / (WIDE / 100)
    return s


def world(col, st):
    b = bpy.context.scene.world.node_tree.nodes["Background"]
    b.inputs[0].default_value = (*col, 1)
    b.inputs[1].default_value = st


def srgb(h):
    h = h.lstrip("#")
    v = [int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    return tuple(x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in v)


def mat(name, col="#808080", rough=0.5, metal=0, **k):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*srgb(col), 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    for a, v in k.items():
        b.inputs[a.replace("_", " ")].default_value = v
    return m


class N:
    def __init__(s, m):
        s.t = m.node_tree
        s.b = s.t.nodes["Principled BSDF"]

    def n(s, ty, **k):
        n = s.t.nodes.new(ty)
        for a, v in k.items():
            setattr(n, a, v)
        return n

    def l(s, a, b):
        s.t.links.new(a, b)

    def coords(s, scale, loc=(0, 0, 0), rot=(0, 0, 0), kind="Object"):
        c = s.n("ShaderNodeTexCoord")
        mp = s.n("ShaderNodeMapping")
        mp.inputs["Scale"].default_value = scale
        mp.inputs["Location"].default_value = loc
        mp.inputs["Rotation"].default_value = rot
        if kind == "World":
            g = s.n("ShaderNodeNewGeometry")
            s.l(g.outputs["Position"], mp.inputs[0])
        else:
            s.l(c.outputs[kind], mp.inputs[0])
        return mp.outputs[0]

    def noise(s, v, scale, detail=6, rough=0.55, dist=0):
        n = s.n("ShaderNodeTexNoise")
        n.inputs["Scale"].default_value = scale
        n.inputs["Detail"].default_value = detail
        n.inputs["Roughness"].default_value = rough
        n.inputs["Distortion"].default_value = dist
        s.l(v, n.inputs["Vector"])
        return n.outputs[0]

    def ramp(s, f, stops):
        r = s.n("ShaderNodeValToRGB")
        e = r.color_ramp.elements
        while len(e) < len(stops):
            e.new(0.5)
        for i, (p, c) in enumerate(stops):
            e[i].position = p
            e[i].color = (*srgb(c), 1)
        s.l(f, r.inputs[0])
        return r.outputs[0]

    def bump(s, f, strength, dist=0.02):
        b = s.n("ShaderNodeBump")
        b.inputs["Strength"].default_value = strength
        b.inputs["Distance"].default_value = dist
        s.l(f, b.inputs["Height"])
        s.l(b.outputs[0], s.b.inputs["Normal"])
        return b

    def mul(s, a, b, fac=1):
        m = s.n("ShaderNodeMix", data_type="RGBA", blend_type="MULTIPLY")
        m.inputs[0].default_value = fac
        s.l(a, m.inputs[6])
        s.l(b, m.inputs[7])
        return m.outputs[2]


def wood(name, dark, mid, light, axis="X", rough=0.42, scale=1.0, coat=0.0, seed=0):
    """grain running along `axis` in world space, offset per object"""
    m = mat(name, mid, rough)
    n = N(m)
    b = n.b
    c = n.n("ShaderNodeNewGeometry")
    oi = n.n("ShaderNodeObjectInfo")
    add = n.n("ShaderNodeVectorMath", operation="ADD")
    sc = n.n("ShaderNodeVectorMath", operation="SCALE")
    sc.inputs[3].default_value = 57.0
    comb = n.n("ShaderNodeCombineXYZ")
    [n.l(oi.outputs["Random"], comb.inputs[i]) for i in range(3)]
    n.l(comb.outputs[0], sc.inputs[0])
    n.l(c.outputs["Position"], add.inputs[0])
    n.l(sc.outputs[0], add.inputs[1])
    mp = n.n("ShaderNodeMapping")
    a = {"X": (0.10, 1.1, 1.6), "Y": (1.6, 0.10, 1.6), "Z": (1.6, 1.1, 0.10)}[axis]
    mp.inputs["Scale"].default_value = tuple(v * scale for v in a)
    n.l(add.outputs[0], mp.inputs[0])
    v = mp.outputs[0]
    rings = n.noise(v, 2.2, 4, 0.5, 0.9)
    w = n.n("ShaderNodeMath", operation="MULTIPLY")
    w.inputs[1].default_value = 7.0
    n.l(rings, w.inputs[0])
    fr = n.n("ShaderNodeMath", operation="PINGPONG")
    fr.inputs[1].default_value = 1.0
    n.l(w.outputs[0], fr.inputs[0])
    base = n.ramp(fr.outputs[0], [(0, dark), (0.45, mid), (1, light)])
    big = n.noise(v, 0.9, 3, 0.5)
    shade = n.ramp(big, [(0.3, "#b39d8c"), (0.7, "#ffffff")])
    mp2 = n.n("ShaderNodeMapping")
    a2 = {"X": (0.35, 22, 22), "Y": (22, 0.35, 22), "Z": (22, 22, 0.35)}[axis]
    mp2.inputs["Scale"].default_value = a2
    n.l(add.outputs[0], mp2.inputs[0])
    pores = n.noise(mp2.outputs[0], 1.6, 5, 0.7)
    pr = n.ramp(pores, [(0.34, "#7a5746"), (0.52, "#ffffff")])
    col = n.mul(n.mul(base, shade, 1), pr, 0.75)
    ov = n.n("ShaderNodeMapRange")
    ov.inputs[3].default_value = 0.78
    ov.inputs[4].default_value = 1.12
    n.l(oi.outputs["Random"], ov.inputs[0])
    hs = n.n("ShaderNodeHueSaturation")
    n.l(ov.outputs[0], hs.inputs["Value"])
    n.l(col, hs.inputs["Color"])
    n.l(hs.outputs[0], b.inputs["Base Color"])
    n.bump(pores, 0.10, 0.004)
    b.inputs["Coat Weight"].default_value = coat
    b.inputs["Coat Roughness"].default_value = 0.22
    return m


def box(name, x0, x1, y0, y1, z0, z1, m, bevel=0.02, seg=3):
    """x and z in units, y depth away from the camera"""
    bpy.ops.mesh.primitive_cube_add(size=1, location=((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2))
    o = bpy.context.object
    o.name = name
    o.scale = (abs(x1 - x0), abs(y1 - y0), abs(z1 - z0))
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    if bevel:
        b = o.modifiers.new("b", "BEVEL")
        b.width = bevel
        b.segments = seg
        b.limit_method = "ANGLE"
        for p in o.data.polygons:
            p.use_smooth = True
        o.modifiers.new("w", "WEIGHTED_NORMAL")
    o.data.materials.append(m)
    return o


def pbox(name, l, r, t, b, y0, y1, m, bevel=0.02, seg=3):  # px rows/columns on the front plane
    return box(name, X(l), X(r), y0, y1, Z(b), Z(t), m, bevel, seg)


def cyl(name, x, y, z, r, h, m, axis="Z", v=48, r2=None):
    bpy.ops.mesh.primitive_cone_add(
        vertices=v, radius1=r, radius2=r if r2 is None else r2, depth=h, location=(x, y, z)
    )
    o = bpy.context.object
    o.name = name
    if axis == "Y":
        o.rotation_euler = (math.pi / 2, 0, 0)
    if axis == "X":
        o.rotation_euler = (0, math.pi / 2, 0)
    for p in o.data.polygons:
        p.use_smooth = len(p.vertices) < 5
    o.data.materials.append(m)
    return o


def area(name, loc, target, size, power, col="#ffffff", sy=None, spread=None):
    l = bpy.data.lights.new(name, "AREA")
    l.energy = power
    l.color = srgb(col)
    l.size = size
    if sy:
        l.shape = "RECTANGLE"
        l.size_y = sy
    if spread:
        l.spread = spread
    o = bpy.data.objects.new(name, l)
    bpy.context.scene.collection.objects.link(o)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    o.visible_camera = False
    return o


def spot(name, loc, target, power, angle, blend=0.6, col="#ffffff", r=0.3):
    l = bpy.data.lights.new(name, "SPOT")
    l.energy = power
    l.color = srgb(col)
    l.spot_size = math.radians(angle)
    l.spot_blend = blend
    l.shadow_soft_size = r
    o = bpy.data.objects.new(name, l)
    bpy.context.scene.collection.objects.link(o)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    return o


def render(out, pct, samples, exposure=0, look="None"):
    s = bpy.context.scene
    s.render.resolution_x = WIDE
    s.render.resolution_y = HIGH
    s.render.resolution_percentage = pct
    s.cycles.samples = samples
    s.view_settings.exposure = exposure
    s.view_settings.look = look
    s.render.filepath = out
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_depth = "8"
    bpy.ops.render.render(write_still=True)


def room(out, pct, sm):
    s = reset()
    world(srgb("#dfe9f5"), 0.2)
    walnut = wood("walnut", "#5b371f", "#80552f", "#9f7044", "X", 0.38, coat=0.25)
    walnutZ = wood("walnutz", "#63402a", "#80573a", "#946a48", "Z", 0.42, coat=0.15)
    brass = mat("brass", "#b08a4e", 0.28, 1)
    black = mat("black", "#15120f", 0.45)
    steel = mat("steel", "#201b18", 0.5, 0.4)
    # Wood seen from above and close, where a clear coat would only mirror the green wall
    board = wood("board", "#744526", "#976139", "#b27c4e", "X", 0.55, coat=0.0)
    board.node_tree.nodes["Principled BSDF"].inputs["Specular IOR Level"].default_value = 0.2
    # wall: limewashed plaster, sage green
    wall = mat("wall", "#668c77", 0.92)
    n = N(wall)
    v = n.coords((1, 1, 1), kind="World")
    a = n.noise(v, 0.55, 8, 0.62, 0.6)
    b = n.noise(v, 3.5, 8, 0.7)
    # The outer ends are seen again in reverse in a wide window: the blotches fade out before them
    side = n.n("ShaderNodeSeparateXYZ")
    n.l(v, side.inputs[0])
    away = n.n("ShaderNodeMath", operation="ABSOLUTE")
    n.l(side.outputs[0], away.inputs[0])
    calm = n.n("ShaderNodeMapRange")
    calm.inputs[1].default_value = 12.0
    calm.inputs[2].default_value = 16.5
    n.l(away.outputs[0], calm.inputs[0])
    even = n.n("ShaderNodeMix", data_type="FLOAT")
    n.l(calm.outputs[0], even.inputs[0])
    n.l(a, even.inputs[2])
    even.inputs[3].default_value = 0.45
    a = even.outputs[0]
    n.l(
        n.mul(
            n.ramp(a, [(0.28, "#547a66"), (0.5, "#668c77"), (0.74, "#7c9f89")]),
            n.ramp(b, [(0.3, "#e2e4de"), (0.65, "#ffffff")]),
        ),
        n.b.inputs["Base Color"],
    )
    n.bump(n.noise(v, 2.2, 10, 0.72), 0.35, 0.05)
    WY = 4.7
    box("wall", -40, 40, WY, WY + 0.3, Z(1100), 6, wall, 0)
    FZ = Z(700)
    # skirting
    box("skirt", -40, 40, WY - 0.12, WY, FZ, FZ + 0.55, mat("sk", "#5f8570", 0.5), 0.03)
    # floor: calm oak planks running to the wall
    oak = wood("oak", "#6c4a2f", "#876241", "#9f7752", "X", 0.6, coat=0.05)
    # A board's end is seen only below the pedals and away from the picture's outer ends: behind the pedals it would
    # run into what is printed there, and in the outer ends it would be mirrored
    y = WY
    random.seed(3)
    d = 1.05
    while y > -21:
        near = D / (D + y - d)
        ends = [-40]
        if EYE + (700 - EYE) * near > 1100:
            ends.append((random.random() * 2 - 1) * 11 / near)
        ends.append(40)
        for x, to in zip(ends, ends[1:]):
            box("p", x, to - 0.005, y - d + 0.03, y, FZ - 0.2, FZ, oak, 0)
        y -= d
    # the console
    L, R = 255, 2505
    top = pbox("top", L - 12, R + 12, 478, 497, -0.10, 4.2, board, 0.045, 4)
    pbox("carc_l", L, L + 16, 497, 662, 0, 4.0, walnutZ, 0.02)
    pbox("carc_r", R - 16, R, 497, 662, 0, 4.0, walnutZ, 0.02)
    pbox("base", L + 16, R - 16, 648, 662, 0, 4.0, walnut, 0.02)
    pbox("back", L, R, 497, 662, 1.2, 4.0, black, 0)
    # reeded tambour doors either side of the control panel
    P0, P1 = 710, 2050
    for l, r in ((L + 16, P0 - 14), (P1 + 14, R - 16)):
        k = int((r - l) / 13)
        w = (r - l) / k
        pbox("dback", l, r, 497, 648, 0.40, 0.6, walnutZ, 0)
        for j in range(k):
            o = cyl(
                "reed", X(l + w * (j + 0.5)), 0.36, (Z(497) + Z(648)) / 2, w / 200 * 0.98, 1.51, walnutZ, v=20
            )
    for q in (P0 - 14, P1):
        pbox("post", q, q + 14, 497, 648, 0, 1, walnutZ, 0.02)
    # control panel, set back a little, one plate with a brass lip
    pbox("panel", P0, P1, 501, 645, 0.16, 0.3, steel, 0.02)
    pbox("lipT", P0, P1, 497, 500, 0.02, 0.3, brass, 0.005)
    pbox("lipB", P0, P1, 645, 648, 0.02, 0.3, brass, 0.005)
    # legs
    for q in (L + 70, L + 720, R - 720, R - 70):
        for yy in (0.5, 3.4):
            cyl("leg", X(q), yy, (Z(662) + FZ) / 2, 0.085, abs(FZ - Z(662)), walnutZ, r2=0.13)
            cyl("tip", X(q), yy, FZ + 0.05, 0.09, 0.1, brass)
    # two opal globes that hang in front of the wall, lit: darker towards their rims, each with a pool of its light on
    # the plaster and no shadow
    glow = bpy.data.materials.new("glow")
    glow.use_nodes = True
    g = glow.node_tree.nodes["Principled BSDF"]
    g.inputs["Emission Color"].default_value = (*srgb("#ffbd58"), 1)
    g.inputs["Base Color"].default_value = (*srgb("#b89058"), 1)
    g.inputs["Roughness"].default_value = 0.35
    rim = glow.node_tree.nodes.new("ShaderNodeLayerWeight")
    rim.inputs[0].default_value = 0.45
    dim = glow.node_tree.nodes.new("ShaderNodeMapRange")
    dim.inputs[3].default_value = 3.2
    dim.inputs[4].default_value = 0.3
    glow.node_tree.links.new(rim.outputs["Facing"], dim.inputs[0])
    glow.node_tree.links.new(dim.outputs[0], g.inputs["Emission Strength"])

    def globe(px, py, r, yy):
        k = (D + yy) / D
        x = X(px) * k
        z = Z(EYE) + (Z(py) - Z(EYE)) * k
        bpy.ops.mesh.primitive_uv_sphere_add(segments=64, ring_count=32, radius=r, location=(x, yy, z))
        o = bpy.context.object
        o.name = "globe"
        o.scale.x = 0.91  # the picture draws it out sideways this far from its middle
        bpy.ops.object.shade_smooth()
        o.data.materials.append(glow)
        o.visible_shadow = False
        pool = bpy.data.lights.new("pool", "POINT")
        pool.energy = 420
        pool.color = srgb("#ffb56a")
        pool.shadow_soft_size = 0.2
        po = bpy.data.objects.new("pool", pool)
        s.collection.objects.link(po)
        k = (D + WY) / (D + yy)  # straight before the spot of the wall that the globe is seen against
        po.location = (x * k, WY - 0.9, Z(EYE) + (z - Z(EYE)) * k)
        po.visible_camera = False
        po.visible_glossy = False
        for part in (
            cyl("rod", x, yy, z + r + 4, 0.022, 8, brass),
            cyl("cap", x, yy, z + r + 0.03, 0.16, 0.14, brass),
        ):
            part.visible_shadow = False
        return x, z

    globe(182, 300, 0.62, 3.2)
    globe(2578, 214, 0.62, 3.2)
    # morning sun through a window, across the wall
    sun = bpy.data.lights.new("sun", "SUN")
    sun.energy = 20
    sun.color = srgb("#ffd9a0")
    sun.angle = math.radians(0.28)
    so = bpy.data.objects.new("sun", sun)
    s.collection.objects.link(so)
    dirv = Vector((0.62, 0.60, -0.36)).normalized()
    so.rotation_euler = dirv.to_track_quat("-Z", "Y").to_euler()
    # The globes shine by themselves: the sun's edge across one makes it a disc of plaster
    shaded = bpy.data.collections.new("not in the sun")
    for o in s.collection.objects:
        if o.name.startswith("globe"):
            shaded.objects.link(o)
    so.light_linking.receiver_collection = shaded
    for link in shaded.collection_objects:
        link.light_linking.link_state = "EXCLUDE"
    # gobo: a plane near the camera side with a window cut out, panes given on the wall
    goY = -30.0

    def on_gobo(x, z):  # wall point back along the sun to the gobo plane
        t = (WY - goY) / dirv.y
        return x - dirv.x * t, z - dirv.z * t

    gm = mat("gobo", "#000000", 1)
    SH = 0.42

    def bar(x0, x1, z0, z1):
        pts = []
        for x, z in ((x0, z0), (x1, z0), (x1, z1), (x0, z1)):
            a = on_gobo(x + SH * (z + 2.5), z)
            pts.append((a[0], goY, a[1]))
        me = bpy.data.meshes.new("g")
        me.from_pydata(pts, [], [(0, 1, 2, 3)])
        o = bpy.data.objects.new("g", me)
        s.collection.objects.link(o)
        me.materials.append(gm)
        o.visible_camera = False
        o.visible_diffuse = False
        o.visible_glossy = False

    wx0, wx1, wz0, wz1 = -11.5, 11.0, -5.6, 1.5
    bar(-90, wx0, -60, 60)
    bar(wx1, 90, -60, 60)
    bar(wx0, wx1, wz1, 60)
    bar(wx0, wx1, -60, wz0)
    for i in range(1, 5):
        c = wx0 + (wx1 - wx0) * i / 5
        bar(c - 0.13, c + 0.13, wz0, wz1)
    bar(wx0, wx1, -2.6, -2.36)
    # Branches of a tree outside: their leaves throw a shadow in the sun at the right
    rnd = random.Random(4)

    def leaf(cx, cz, long, wide, turn):
        pts = []
        for i in range(24):
            t = i / 24 * 2 * math.pi
            u, w = math.cos(t) * long / 2, math.sin(t) * wide / 2 * (1 - 0.45 * math.cos(t))
            x = cx + u * math.cos(turn) - w * math.sin(turn)
            z = cz + u * math.sin(turn) + w * math.cos(turn)
            p = on_gobo(x, z)
            pts.append((p[0], goY + 0.05, p[1]))
        me = bpy.data.meshes.new("leaf")
        me.from_pydata(pts, [], [tuple(range(24))])
        o = bpy.data.objects.new("leaf", me)
        s.collection.objects.link(o)
        me.materials.append(gm)
        o.visible_camera = o.visible_diffuse = o.visible_glossy = False

    for bx, bz, turn, count in ((9.9, 0.9, -2.62, 12), (10.9, -1.0, -2.85, 10), (8.0, 2.0, -2.3, 8)):
        x, z = bx, bz
        for i in range(count):
            x0, z0 = x, z
            x += math.cos(turn) * 0.46
            z += math.sin(turn) * 0.46
            leaf((x + x0) / 2, (z + z0) / 2, 0.56, 0.07, turn)
            turn += rnd.uniform(-0.05, 0.12)
            a = turn + (-1 if i % 2 else 1) * rnd.uniform(0.55, 0.95)
            long = rnd.uniform(1.0, 1.35) * (1 - 0.35 * i / count)
            leaf(x + math.cos(a) * long / 2, z + math.sin(a) * long / 2, long, long * 0.34, a)
        leaf(x + math.cos(turn) * 0.45, z + math.sin(turn) * 0.45, 0.9, 0.3, turn)
    area("key", (-7, -13, 8), (0, 0, -6), 7, 3700, "#fff2e2")
    area("fill", (9, -15, 4), (2, 0, -6), 12, 1700, "#f0eee6")
    # Under the console, down on the floor, so what is behind its legs is a floor in shadow and not a hole
    area("under", (0, 1.9, Z(665)), (0, 1.9, FZ), 21, 14, "#ffcf9c", 3.0)
    # The morning on the boards too, from above and before the pedals
    area("boards", (0, -9, FZ + 11), (0, -7, FZ), 26, 1300, "#ffe8c8")
    # Low and from the front, on the doors and the legs, which the top board shades from the key light
    area("front", (0, -9, FZ + 1.6), (0, 0.5, Z(620)), 24, 480, "#ffe0bc", 1.2)
    area("washT", (0, 2.6, 2.0), (0, WY, -3.5), 24, 560, "#ffedd0", 1.2)
    render(out, pct, sm, 0.2, "AgX - High Contrast")
    even_ends(out)


def even_ends(path):
    """Evens the light along each row of the picture's outer ends, which a wide window shows again in reverse: what
    grows darker towards the edge would come back as bands. The editor darkens the ends itself (`paint_room`)
    """
    import numpy as np

    image = bpy.data.images.load(path)
    wide, high = image.size
    px = np.empty(wide * high * 4, dtype=np.float32)
    image.pixels.foreach_get(px)
    px = px.reshape(high, wide, 4)
    end = round(MARGIN * wide / WIDE)
    reach = round(60 * wide / WIDE)
    kernel = np.hanning(2 * reach + 3)[1:-1].astype(np.float32)
    kernel /= kernel.sum()
    for flip in (False, True):
        side = px[:, ::-1] if flip else px
        part = side[:, : end + 2 * reach, :3]
        padded = np.pad(part, ((0, 0), (reach, 0), (0, 0)), "reflect")
        level = np.stack(
            [np.apply_along_axis(np.convolve, 1, padded[..., c], kernel, "valid") for c in range(3)], axis=-1
        )
        # The gain is whole in the margin and gone where the picture is no longer repeated
        gain = level[:, end : end + 1] / np.maximum(level[:, :end], 1e-3)
        side[:, :end, :3] = np.clip(side[:, :end, :3] * gain, 0, 1)
    image.pixels.foreach_set(px.reshape(-1))
    image.file_format = "PNG"
    image.filepath_raw = path
    image.save()


def strip(out):
    """2760 by 100: the plate is the upper 92 rows, with a brass line along its foot"""
    s = reset()
    paint, ro, me, line = "#75191e", 0.36, 0.35, "#b08a4e"
    world(srgb("#8a8a90"), 0.25)
    c = s.camera.data
    c.type = "ORTHO"
    c.ortho_scale = 27.6
    c.shift_y = 0
    s.camera.location = (0, -20, -0.5)
    s.render.film_transparent = True
    m = mat("p", paint, ro, me)
    n = N(m)
    v = n.coords((0.04, 1, 45), kind="World")
    f = n.noise(v, 1.6, 6, 0.7)
    n.bump(f, 0.10, 0.01)
    # flakes in the lacquer
    fl = n.noise(n.coords((1, 1, 1), kind="World"), 34, 2, 0.8)
    n.l(n.ramp(fl, [(0.42, "#651317"), (0.62, "#75191e"), (0.76, "#a03c40")]), n.b.inputs["Base Color"])
    n.b.inputs["Coat Weight"].default_value = 0.5
    n.b.inputs["Coat Roughness"].default_value = 0.2
    box("p", -14.2, 14.2, 0, 0.5, -0.885, 0.01, m, 0.09, 6)
    box("l", -14.2, 14.2, -0.02, 0.4, -0.925, -0.885, mat("l", line, 0.3, 1), 0.008)
    area("a", (0, -7, 7), (0, 0, -0.4), 34, 2600, "#fff0e0", 3)
    area("b", (0, -12, -4), (0, 0, -0.5), 34, 350, "#dfe6ff", 3)
    s.render.resolution_x = 2760
    s.render.resolution_y = 100
    s.render.resolution_percentage = 100
    s.cycles.samples = 48
    s.view_settings.look = "AgX - Medium High Contrast"
    s.render.filepath = out
    s.render.image_settings.color_mode = "RGBA"
    bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what == "room":
        room(
            sys.argv[2] if len(sys.argv) > 2 else os.path.join(ART, "amp_room.png"),
            int(sys.argv[3]) if len(sys.argv) > 3 else 100,
            int(sys.argv[4]) if len(sys.argv) > 4 else 48,
        )
    elif what == "strip":
        strip(sys.argv[2] if len(sys.argv) > 2 else os.path.join(ART, "rack_strip.png"))
    else:
        sys.exit(__doc__)
