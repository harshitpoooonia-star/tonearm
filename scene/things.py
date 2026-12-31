"""The user's own things for the desk. Each stands at its origin on the desk; `room.py` puts it where it goes."""
import math, random
from mathutils import Vector, Matrix, Euler

NAMES = ["plant", "mug", "books", "camera"]
# where a thing can stand: left, in front of the sleeve, in front of the player
SPOTS = [(-.575, -.215), (-.335, -.265), (.0, -.375)]
# the part of the picture that a thing there changes, at 2880 across: the sleeve throws its shadow far to the front
AROUND = [(0, 1072, 528, 1696), (192, 1120, 1088, 1760), (1056, 1216, 2016, 1776)]


def build(g, name):
    """All the objects of one thing. `g` has the materials and helpers of the room."""
    import bpy
    before = set(g.sc.objects)
    {"plant": plant, "mug": mug, "books": books, "camera": camera}[name](g)
    return [o for o in g.sc.objects if o not in before]


def speckle(g, m, dark, scale, sharp=.02, base=(1, 1, 1)):
    """Small dark grains in a glaze or in clay."""
    t, n, b, link = g.nodes(m)
    tc = n("ShaderNodeTexCoord"); no = n("ShaderNodeTexNoise", Scale=scale, Detail=2)
    link(tc.outputs["Object"], no.inputs["Vector"])
    r = n("ShaderNodeValToRGB"); e = r.color_ramp.elements
    e[0].position, e[1].position = .34, .34 + sharp
    e[0].color, e[1].color = (*dark, 1), b.inputs["Base Color"].default_value
    link(no.outputs[0], r.inputs[0]); link(r.outputs[0], b.inputs["Base Color"])
    return m


def grain(g, m, scale, strength, distance=.0005):
    t, n, b, link = g.nodes(m)
    tc = n("ShaderNodeTexCoord"); no = n("ShaderNodeTexNoise", Scale=scale, Detail=4)
    link(tc.outputs["Object"], no.inputs["Vector"])
    bump = n("ShaderNodeBump", Strength=strength, Distance=distance)
    link(no.outputs[0], bump.inputs["Height"]); link(bump.outputs[0], b.inputs["Normal"])
    return m


def surface(g, f, nu, nv, m):
    """A closed strip of mesh from f(u, v), v running around."""
    import bpy
    verts = [f(i / nu, 2 * math.pi * j / nv) for i in range(nu + 1) for j in range(nv)]
    faces = [(i * nv + j, i * nv + (j + 1) % nv, (i + 1) * nv + (j + 1) % nv, (i + 1) * nv + j) for i in range(nu) for j in range(nv)]
    me = bpy.data.meshes.new("s"); me.from_pydata(verts, [], faces); me.validate()
    o = bpy.data.objects.new("s", me); g.sc.collection.objects.link(o)
    return g.obj(o, m)


def plant(g):
    """A rosette of thick leaves in a clay pot."""
    clay = grain(g, g.mat("clay", (.46, .19, .10), .85, spec=.25), 260, .25)
    g.lathe([(0, 0), (.031, 0), (.033, .0015), (.042, .050), (.0465, .050), (.0475, .052), (.049, .066), (.048, .068), (.0445, .068), (.0435, .066), (.042, .056)], (0, 0, 0), clay)
    soil = grain(g, g.mat("soil", (.035, .022, .014), .95), 700, 1., .003)
    g.lathe([(.0425, .057), (.02, .0605), (0, .061)], (0, 0, 0), soil)
    leaf = g.mat("succulent", (.16, .30, .20), .42, spec=.4, Subsurface_Weight=.25, Subsurface_Scale=.004)
    leaf.node_tree.nodes["Principled BSDF"].inputs["Subsurface Radius"].default_value = (.6, 1., .4)
    t, n, b, link = g.nodes(leaf)
    tc = n("ShaderNodeTexCoord"); sep = n("ShaderNodeSeparateXYZ"); r = n("ShaderNodeValToRGB")
    e = r.color_ramp.elements                       # paler at the heart, a red tip
    e[0].position, e[0].color = 0, (.24, .36, .22, 1); e[1].position, e[1].color = 1, (.42, .10, .10, 1)
    x = e.new(.45); x.color = (.13, .27, .19, 1)
    x = e.new(.90); x.color = (.17, .28, .21, 1)
    link(tc.outputs["Generated"], sep.inputs[0]); link(sep.outputs[0], r.inputs[0]); link(r.outputs[0], b.inputs["Base Color"])
    random.seed(7)
    count = 46
    for k in range(count):
        f = k / (count - 1)                         # 0 at the heart, 1 outside
        long = .010 + .036 * f ** .7
        wide, thick = long * (.36 - .06 * f), long * (.17 - .05 * f)
        up = math.radians(86 - 74 * f ** .85 + random.uniform(-4, 4))
        def shape(u, v, long=long, wide=wide, thick=thick):
            w = (math.sin(math.pi * min(u * .97 + .06, 1.) ** 1.55)) ** .75 if u < 1 else 0
            tip = 1 - max(0, u - .93) / .07 * .75
            x = long * u
            return (x, wide * w * tip * math.cos(v), thick * w * tip * math.sin(v) + long * (.20 * u * u) + .25 * wide * (math.cos(v) * w) ** 2)
        o = surface(g, shape, 28, 20, leaf)
        turn = k * math.radians(137.508) + random.uniform(-.05, .05)
        out = .003 + .010 * f
        o.matrix_world = Matrix.Translation((math.cos(turn) * out, math.sin(turn) * out, .0755 - .012 * f)) @ Euler((0, -up, turn), "XYZ").to_matrix().to_4x4()


def mug(g):
    """Stoneware with a bare foot, and coffee in it."""
    glaze = speckle(g, g.mat("glaze", (.56, .53, .47), .28, coat=.4), (.10, .07, .05), 420)
    foot = grain(g, g.mat("foot", (.30, .20, .13), .85), 300, .3)
    g.lathe([(0, .002), (.026, .002), (.027, 0), (.031, 0), (.0325, .0015), (.0365, .010), (.0375, .014)], (0, 0, 0), foot)
    g.lathe([(.0375, .014), (.0383, .016), (.0397, .026), (.0402, .045), (.0398, .072), (.0396, .083), (.0392, .0848), (.0383, .0854), (.0374, .0848), (.0368, .083), (.0368, .06)], (0, 0, 0), glaze)
    coffee = g.mat("coffee", (.018, .008, .004), .34, spec=.3)   # a mirror here shows the sleeve as one flat colour
    g.lathe([(.0369, .0705), (.0358, .0697), (0, .0696)], (0, 0, 0), coffee)
    g.lathe([(.0369, .0709), (.0352, .0700), (.0349, .0697)], (0, 0, 0), g.mat("crema", (.20, .10, .045), .5))
    a = math.radians(-28)                           # the handle, to the right and a little to the front
    at = lambda r, z: (math.cos(a) * r, math.sin(a) * r, z)
    h = g.tube([at(.037, .070), at(.052, .0735), at(.0645, .062), at(.0655, .044), at(.056, .028), at(.0385, .0225)], .0050, glaze)
    h.data.bevel_resolution = 10


def books(g):
    """Three cloth books and a pair of glasses."""
    paper = g.mat("pages", (.66, .60, .49), .9, spec=.15)
    t, n, b, link = g.nodes(paper)
    tc = n("ShaderNodeTexCoord"); mp = n("ShaderNodeMapping"); mp.inputs["Scale"].default_value = (2, 2, 900)
    no = n("ShaderNodeTexNoise", Scale=1.5, Detail=2); link(tc.outputs["Object"], mp.inputs[0]); link(mp.outputs[0], no.inputs["Vector"])
    mx = n("ShaderNodeMix"); mx.data_type = "RGBA"; mx.inputs[6].default_value, mx.inputs[7].default_value = (.36, .31, .23, 1), (.76, .70, .58, 1)
    link(no.outputs[0], mx.inputs[0]); link(mx.outputs[2], b.inputs["Base Color"])
    z = 0
    for (w, d, h), color, turn, dx in (((.150, .106, .021), (.055, .085, .12), 4, 0), ((.140, .100, .015), (.40, .13, .07), -7, .002), ((.126, .090, .018), (.50, .42, .27), 9, -.003)):
        cloth = grain(g, g.mat("cloth", color, .85, spec=.2), 1500, .5, .0003)
        root = Matrix.Translation((dx, 0, z)) @ Matrix.Rotation(math.radians(turn), 4, "Z")
        def put(o, at):
            o.matrix_world = root @ Matrix.Translation(at)
        board = .0022                               # the spine faces the viewer, the pages the right
        put(g.box((w, d, board), (0, 0, 0), cloth, .0007, seg=3), (0, 0, board / 2))
        put(g.box((w, d, board), (0, 0, 0), cloth, .0007, seg=3), (0, 0, h - board / 2))
        put(g.box((w - .008, d - .006, h - 2 * board + .0004), (0, 0, 0), paper), (0, .001, h / 2))
        spine = surface(g, lambda u, v, w=w, d=d, h=h: ((u - .5) * w, -d / 2 + .0015 - .0042 * max(math.cos(v), -.25), h / 2 + (h / 2 - .0002) * math.sin(v)), 1, 48, cloth)
        spine.matrix_world = root
        for s in (-1, 1):                           # what ends the spine
            cap = g.box((.0006, .003, h - .0028), (0, 0, 0), cloth, .0002, seg=2); put(cap, (s * (w / 2 - .0004), -d / 2 - .0006, h / 2))
        gold = g.mat("gilt", (.80, .58, .27), .5, 1.)
        for x in (-w * .33, w * .33):
            line = g.box((.0019, .0006, h * .74), (0, 0, 0), gold); put(line, (x, -d / 2 - .00265, h / 2))
        z += h
    wire = g.mat("wire", (.70, .47, .20), .25, 1.); horn = g.mat("horn", (.030, .014, .008), .22, coat=.6)
    root = Matrix.Translation((.004, -.026, z + .0012)) @ Matrix.Rotation(math.radians(-16), 4, "Z")
    r, gap = .0205, .0255
    lens = g.mat("lens", (1, 1, 1), .02, spec=.5, Alpha=.10)
    def keep(o): o.matrix_world = root @ o.matrix_world; return o
    upright = lambda x, a, rr=r: (x + rr * math.cos(a), 0, r + rr * math.sin(a))
    for s in (-1, 1):
        ring = g.tube([upright(s * gap, 2 * math.pi * k / 16) for k in range(16)], .0014, horn); ring.data.splines[0].use_cyclic_u = True; keep(ring)
        glass = g.lathe([(0, 0), (r, 0)], (0, 0, 0), lens, 64); glass.matrix_world = Matrix.Translation((s * gap, 0, r)) @ Matrix.Rotation(math.pi / 2, 4, "X"); keep(glass)
        x = s * (gap + r)
        keep(g.tube([(x, 0, r + .004), (x + s * .004, .002, r + .004), (x + s * .004, .024, r + .001), (x + s * .002, .046, r - .009), (x - s * .002, .062, .0004)], .0012, horn))
    keep(g.tube([(-gap + r * .96, 0, r + .006), (0, -.001, r + .0105), (gap - r * .96, 0, r + .006)], .0012, wire))


def camera(g):
    """A small camera from the days of film. It carries no name."""
    skin = g.mat("skin", (.018, .017, .016), .62, spec=.4)
    t, n, b, link = g.nodes(skin)
    tc = n("ShaderNodeTexCoord"); vo = n("ShaderNodeTexVoronoi", Scale=900.)
    link(tc.outputs["Object"], vo.inputs["Vector"]); bump = n("ShaderNodeBump", Strength=.6, Distance=.0004)
    link(vo.outputs[0], bump.inputs["Height"]); link(bump.outputs[0], b.inputs["Normal"])
    chrome = grain(g, g.mat("satin", (.72, .70, .66), .30, 1.), 2500, .05)
    root = Matrix.Rotation(math.radians(-20), 4, "Z")
    def put(o, at=(0, 0, 0), rot=None):
        o.matrix_world = root @ Matrix.Translation(at) @ (rot or Matrix()); return o
    front = Matrix.Rotation(math.pi / 2, 4, "X")    # a turned part that points at the viewer
    W, D, H = .126, .030, .072
    put(g.box((W, D, .044), (0, 0, 0), skin, .0125, seg=10), (0, 0, .012 + .022))
    put(g.box((W + .0006, D + .0006, .013), (0, 0, 0), chrome, .0060, seg=6), (0, 0, .0065))
    put(g.box((W + .0006, D + .0006, .020), (0, 0, 0), chrome, .0060, seg=6), (0, 0, H - .010 - .008))
    put(g.box((.074, D - .004, .010), (0, 0, 0), chrome, .0025, seg=5), (.012, 0, H - .0045))
    glass = g.mat("coated", (.010, .012, .030), .04, coat=1., spec=.8)
    for x, w in ((-.013, .017), (.018, .009), (.040, .012)):    # the finder and its windows
        put(g.box((w, .002, .0075), (0, 0, 0), g.black, .0008, seg=3), (x, -D / 2 + .0008, H - .0075))
        put(g.box((w - .003, .002, .005), (0, 0, 0), glass, .0005, seg=2), (x, -D / 2 + .0002, H - .0075))
    knurl = [(.0085, 0), (.0085, .0055), (.0078, .0062), (0, .0062)]
    put(g.lathe(knurl, (0, 0, 0), chrome, 48), (-.046, 0, H - .008))
    put(g.lathe([(.0060, 0), (.0060, .004), (.0055, .0046), (0, .0046)], (0, 0, 0), g.black, 48), (.036, .002, H + .0004))
    put(g.lathe([(.0042, 0), (.0042, .005), (.0036, .0058), (0, .0052)], (0, 0, 0), chrome, 48), (-.030, -.002, H - .008))
    at = (.004, -D / 2, .036)
    put(g.lathe([(.0265, -.002), (.0265, .003), (.0255, .004), (.0235, .004)], (0, 0, 0), chrome, 128), at, front)
    put(g.lathe([(.0235, .003), (.0235, .010), (.0228, .0108), (.0215, .0108), (.0215, .0165), (.0222, .017), (.0222, .0235), (.0215, .0242), (.0190, .0242)], (0, 0, 0), g.black, 128), at, front)
    put(g.lathe([(.0192, .0240), (.0192, .0262), (.0182, .0268), (.0172, .0262), (.0150, .0215), (.0125, .0205)], (0, 0, 0), chrome, 128), at, front)
    put(g.lathe([(.0150, .0205), (.0110, .0228), (.0055, .0241), (0, .0245)], (0, 0, 0), glass, 96), at, front)
    for k in range(40):                             # the grip of the focus ring
        a = 2 * math.pi * k / 40
        rib = g.box((.0016, .0012, .0056), (0, 0, 0), g.black, .0003, seg=2)
        put(rib, at, front @ Matrix.Rotation(a, 4, "Z") @ Matrix.Translation((0, .0224, .0203)))
    for s in (-1, 1):                               # the rings for a strap
        put(g.tube([(.0032 * math.cos(q * math.pi / 4), 0, .0032 * math.sin(q * math.pi / 4)) for q in range(8)], .0006, chrome), (s * (W / 2 + .0022), 0, .050)).data.splines[0].use_cyclic_u = True
