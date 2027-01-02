"""Path-traces a room once per light. The app only ever adds these layers together.

python room.py SCENE OUT WIDTH SPP           -> base.exr (no tonearm) + geometry.json + masks
python room.py SCENE OUT WIDTH SPP arm A B   -> armNN.exr for poses A..B-1 (cropped)
python room.py SCENE OUT WIDTH SPP again X0 Y0 X1 Y1   -> again-X0-Y0-X1-Y1.exr, a place that came out grainy, with more samples
python room.py SCENE OUT WIDTH SPP pile A B  -> pileNN.exr with NN+1 sleeves on the desk (cropped)
python room.py SCENE OUT WIDTH SPP thing A B -> thingNN.exr, a thing of the user's at a spot: 3 * its number + the spot (cropped)
python room.py SCENE OUT WIDTH SPP only A B  -> onlyNN.exr, the shape of the arm in poses A..B-1, the same in every room (cropped)
SCENE is night, morning, bar or cafe. With another player, as in night+horn, arm and base are of the room with that one.
"""
import bpy, sys, json, math, os, numpy as np
from types import SimpleNamespace
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import things
from mathutils import Vector, Matrix, Euler
from bpy_extras.object_utils import world_to_camera_view
from types import SimpleNamespace
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import players

(SCENE, _, PLAYER), OUT, W, SPP = sys.argv[1].partition("+"), sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
PART, SPAN = (sys.argv[5], range(int(sys.argv[6]), int(sys.argv[7]))) if len(sys.argv) > 5 else ("base", None)
MORNING, BAR, CAFE = (SCENE == n for n in ("morning", "bar", "cafe"))
H = W * 10 // 16
os.makedirs(OUT, exist_ok=True)

GROUPS = ["lamp", "room", "c0", "c1", "c2", "c3", "wl", "wr"]
POSES, PHI_REST, PHI_END = 32, 44.7, 13.7

bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
vl = bpy.context.view_layer
for g in GROUPS:
    vl.lightgroups.add(name=g)


# ---------- materials ----------
def mat(name, color=(.8, .8, .8), rough=.5, metal=0., coat=0., spec=.5, **kw):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    b.inputs["Coat Weight"].default_value = coat
    b.inputs["Coat Roughness"].default_value = .12
    b.inputs["Specular IOR Level"].default_value = spec
    for k, v in kw.items():
        b.inputs[k.replace("_", " ")].default_value = v
    return m


def nodes(m):
    t = m.node_tree
    def n(kind, **inp):
        x = t.nodes.new(kind)
        for k, v in inp.items():
            x.inputs[k.replace("_", " ")].default_value = v
        return x
    return t, n, t.nodes["Principled BSDF"], t.links.new


def wood(name, dark, light, scale, axis=(1, 14, 14), rough=.38, coat=.15):
    m = mat(name, rough=rough, coat=coat)
    t, n, b, link = nodes(m)
    tc = n("ShaderNodeTexCoord")
    mp = n("ShaderNodeMapping"); mp.inputs["Scale"].default_value = [a * scale for a in axis]
    link(tc.outputs["Object"], mp.inputs["Vector"])
    big = n("ShaderNodeTexNoise", Scale=1.6, Detail=5, Roughness=.55, Distortion=1.1)
    fine = n("ShaderNodeTexNoise", Scale=11., Detail=8, Roughness=.7, Distortion=.2)
    link(mp.outputs[0], big.inputs["Vector"]); link(mp.outputs[0], fine.inputs["Vector"])
    mix = n("ShaderNodeMix"); mix.data_type = "FLOAT"; mix.inputs[0].default_value = .38
    link(big.outputs[0], mix.inputs[2]); link(fine.outputs[0], mix.inputs[3])
    r = n("ShaderNodeValToRGB")
    r.color_ramp.elements[0].position, r.color_ramp.elements[1].position = .33, .68
    r.color_ramp.elements[0].color, r.color_ramp.elements[1].color = (*dark, 1), (*light, 1)
    link(mix.outputs[0], r.inputs[0]); link(r.outputs[0], b.inputs["Base Color"])
    bump = n("ShaderNodeBump", Strength=.12, Distance=.001)
    link(fine.outputs[0], bump.inputs["Height"]); link(bump.outputs[0], b.inputs["Normal"])
    return m


def plaster(color):
    m = mat("plaster", color, .9, spec=.2)
    t, n, b, link = nodes(m)
    tc = n("ShaderNodeTexCoord")
    no = n("ShaderNodeTexNoise", Scale=9., Detail=9, Roughness=.62, Distortion=.6)
    link(tc.outputs["Object"], no.inputs["Vector"])
    bump = n("ShaderNodeBump", Strength=.22, Distance=.006)
    link(no.outputs[0], bump.inputs["Height"]); link(bump.outputs[0], b.inputs["Normal"])
    return m


def marble():
    """Pale, with veins where two warped layers of noise cross their middle."""
    m = mat("marble", rough=.16, coat=.5)
    t, n, b, link = nodes(m)
    tc = n("ShaderNodeTexCoord"); mp = n("ShaderNodeMapping"); mp.inputs["Scale"].default_value = (1., 1.5, 1.); mp.inputs["Rotation"].default_value = (0, 0, .62)
    link(tc.outputs["Object"], mp.inputs["Vector"])
    shade = []
    for scale, warp, wide, deep in ((1.5, 1.6, .030, .62), (3.9, 2.2, .014, .30), (.9, .5, .30, .16)):
        no = n("ShaderNodeTexNoise", Scale=scale, Detail=9, Roughness=.56, Distortion=warp); link(mp.outputs[0], no.inputs["Vector"])
        off = n("ShaderNodeMath"); off.operation = "SUBTRACT"; off.inputs[1].default_value = .5; link(no.outputs[0], off.inputs[0])
        ab = n("ShaderNodeMath"); ab.operation = "ABSOLUTE"; link(off.outputs[0], ab.inputs[0])
        ra = n("ShaderNodeMapRange"); ra.interpolation_type = "SMOOTHSTEP"
        for k, v in zip((1, 2, 3, 4), (0, wide, 1 - deep, 1)): ra.inputs[k].default_value = v
        link(ab.outputs[0], ra.inputs[0]); shade.append(ra)
    # a vein comes and goes
    gate = n("ShaderNodeTexNoise", Scale=1.1, Detail=2); link(mp.outputs[0], gate.inputs["Vector"])
    fade = n("ShaderNodeMapRange"); link(gate.outputs[0], fade.inputs[0]); fade.inputs[1].default_value, fade.inputs[2].default_value = .40, .60
    both = n("ShaderNodeMath"); both.operation = "MULTIPLY"; link(shade[0].outputs[0], both.inputs[0]); link(shade[1].outputs[0], both.inputs[1])
    come = n("ShaderNodeMix"); come.data_type = "FLOAT"; link(fade.outputs[0], come.inputs[0]); come.inputs[2].default_value = 1; link(both.outputs[0], come.inputs[3])
    last = n("ShaderNodeMath"); last.operation = "MULTIPLY"; link(come.outputs[0], last.inputs[0]); link(shade[2].outputs[0], last.inputs[1])
    r = n("ShaderNodeValToRGB"); e = r.color_ramp.elements
    e[0].position, e[0].color = .30, (.17, .165, .16, 1); e[1].position, e[1].color = 1, (.66, .63, .58, 1)
    x = e.new(.72); x.color = (.47, .44, .40, 1)
    link(last.outputs[0], r.inputs[0]); link(r.outputs[0], b.inputs["Base Color"])
    return m


def vinyl():
    """Grooves: strong tangential anisotropy, broken up by the silent bands between tracks."""
    m = mat("vinyl", (.006, .006, .007), .26, spec=.75)
    t, n, b, link = nodes(m)
    tc = n("ShaderNodeTexCoord"); ln = n("ShaderNodeVectorMath"); ln.operation = "LENGTH"
    link(tc.outputs["Object"], ln.inputs[0])
    b.inputs["Anisotropic"].default_value = .86
    tan = n("ShaderNodeTangent"); tan.direction_type = "RADIAL"; tan.axis = "Z"
    link(tan.outputs[0], b.inputs["Tangent"])
    r = n("ShaderNodeValToRGB"); r.color_ramp.interpolation = "LINEAR"
    e = r.color_ramp.elements
    e[0].position, e[0].color = 0, (.12,) * 3 + (1,)
    e[1].position, e[1].color = 1, (.12,) * 3 + (1,)
    def band(p, w=.004):
        for q, v in ((p - w, .3), (p, .1), (p + w, .3)):
            x = e.new(q); x.color = (v,) * 3 + (1,)
    x = e.new(.375); x.color = (.12,) * 3 + (1,)
    x = e.new(.385); x.color = (.3,) * 3 + (1,)
    for p in (.50, .61, .70, .82): band(p)
    x = e.new(.965); x.color = (.3,) * 3 + (1,)
    x = e.new(.972); x.color = (.1,) * 3 + (1,)
    dv = n("ShaderNodeMath"); dv.operation = "DIVIDE"; dv.inputs[1].default_value = .15
    link(ln.outputs["Value"], dv.inputs[0]); link(dv.outputs[0], r.inputs[0])
    # loud and quiet passages: fine radial roughness variation
    no = n("ShaderNodeTexNoise", Scale=420., Detail=3); no.noise_dimensions = "1D"
    link(ln.outputs["Value"], no.inputs["W"])
    ma = n("ShaderNodeMath"); ma.operation = "MULTIPLY_ADD"; ma.inputs[1].default_value = .14; ma.inputs[2].default_value = -.07
    link(no.outputs[0], ma.inputs[0])
    ad = n("ShaderNodeMath"); ad.operation = "ADD"
    link(r.outputs[0], ad.inputs[0]); link(ma.outputs[0], ad.inputs[1])
    link(ad.outputs[0], b.inputs["Roughness"])
    return m


def emitter(name, color, strength, one_sided=False):
    m = bpy.data.materials.new(name); m.use_nodes = True
    t = m.node_tree; t.nodes.clear(); link = t.links.new
    out = t.nodes.new("ShaderNodeOutputMaterial"); em = t.nodes.new("ShaderNodeEmission")
    em.inputs[0].default_value = (*color, 1); em.inputs[1].default_value = strength
    if one_sided:  # lights the room from the front, invisible to everything else
        geo = t.nodes.new("ShaderNodeNewGeometry"); inv = t.nodes.new("ShaderNodeMath")
        inv.operation = "SUBTRACT"; inv.inputs[0].default_value = 1
        link(geo.outputs["Backfacing"], inv.inputs[1])
        mul = t.nodes.new("ShaderNodeMath"); mul.operation = "MULTIPLY"; mul.inputs[1].default_value = strength
        link(inv.outputs[0], mul.inputs[0]); link(mul.outputs[0], em.inputs[1])
        tr = t.nodes.new("ShaderNodeBsdfTransparent"); add = t.nodes.new("ShaderNodeAddShader")
        link(em.outputs[0], add.inputs[0]); link(tr.outputs[0], add.inputs[1]); link(add.outputs[0], out.inputs[0])
    else:
        link(em.outputs[0], out.inputs[0])
    return m


# ---------- geometry helpers ----------
def obj(o, m, group=None, smooth=True):
    if m: o.data.materials.append(m)
    if smooth:
        for p in o.data.polygons: p.use_smooth = True
    if group: o.lightgroup = group
    return o


def box(size, loc, m, bevel=.0, rot=(0, 0, 0), seg=5):
    bpy.ops.mesh.primitive_cube_add(size=1, location=loc, rotation=rot)
    o = bpy.context.object; o.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    if bevel:
        b = o.modifiers.new("b", "BEVEL"); b.width = bevel; b.segments = seg; b.harden_normals = True
    return obj(o, m, smooth=bool(bevel))


def lathe(profile, loc, m, steps=192, group=None):
    """profile: [(r, z)] revolved about Z; corners stay as crisp as the points given."""
    verts, faces = [], []
    n = len(profile)
    for i in range(steps):
        a = 2 * math.pi * i / steps
        verts += [(r * math.cos(a), r * math.sin(a), z) for r, z in profile]
    for i in range(steps):
        j = (i + 1) % steps
        faces += [(i * n + k, j * n + k, j * n + k + 1, i * n + k + 1) for k in range(n - 1)]
    me = bpy.data.meshes.new("lathe"); me.from_pydata(verts, [], faces); me.validate()
    o = bpy.data.objects.new("lathe", me); sc.collection.objects.link(o); o.location = loc
    obj(o, m, group)
    e = o.modifiers.new("e", "EDGE_SPLIT"); e.split_angle = math.radians(35)
    return o


def tube(points, radius, m):
    cu = bpy.data.curves.new("tube", "CURVE"); cu.dimensions = "3D"
    cu.bevel_depth = radius; cu.bevel_resolution = 8; cu.use_fill_caps = True; cu.resolution_u = 24
    s = cu.splines.new("BEZIER"); s.bezier_points.add(len(points) - 1)
    for p, c in zip(s.bezier_points, points):
        p.co = c; p.handle_left_type = p.handle_right_type = "AUTO"
    o = bpy.data.objects.new("tube", cu); sc.collection.objects.link(o)
    cu.materials.append(m)
    return o


# ---------- room ----------
if MORNING:
    walnut = wood("oak", (.36, .215, .11), (.66, .47, .29), 2.6, rough=.55, coat=.05)
elif BAR:
    walnut = wood("ash", (.007, .006, .006), (.045, .034, .028), 2.6, rough=.36, coat=.3)
elif CAFE:
    walnut = marble()
else:
    walnut = wood("walnut", (.06, .024, .010), (.33, .155, .066), 2.6, rough=.5, coat=.08)
ledge_m = wood("ledge", *(((.30, .17, .08), (.56, .37, .21)) if MORNING else ((.05, .02, .009), (.26, .12, .05))), 4.)
bone = mat("bone", (.33, .42, .36) if MORNING else (.014, .013, .013) if BAR else (.80, .71, .58), .32, coat=.35)
alu = mat("alu", (.82, .81, .79), .2, 1.)
brass = mat("brass", (.83, .56, .25), .22, 1.)
black = mat("black", (.012, .012, .013), .35, coat=.2)
rubber = mat("rubber", (.02, .02, .02), .75)
ceramic = mat("ceramic", (.78, .74, .68) if MORNING else (.30, .34, .33), .42, coat=.25)

WALL_Y = .46
desk = box((3.6, 1.55, .04), (0, WALL_Y - .055 - .775, -.02), walnut, .004)
if BAR:       # slatted walnut, the acoustic panels of a listening bar
    slat = wood("slat", (.05, .021, .010), (.24, .115, .052), 2.2, axis=(14, 14, 1), rough=.45)
    walls = [box((6, .02, 4), (0, WALL_Y + .045, .8), mat("felt", (.012, .011, .011), .95))]
    walls += [box((.034, .032, 4), (k * .05, WALL_Y + .016, .8), slat, .002, seg=2) for k in range(-26, 27)]
elif CAFE:    # glazed by hand: no two tiles have the same green or lie quite flat, so each throws the lights elsewhere
    import random
    rnd, glaze = random.Random(11), []
    for i, c in enumerate(((.016, .105, .068), (.022, .130, .084), (.012, .082, .058), (.034, .150, .092), (.018, .112, .090), (.028, .120, .066))):
        m = mat(f"glaze{i}", c, .30, coat=.8); t, n, b, link = nodes(m); b.inputs["Coat Roughness"].default_value = .07
        tc, no, bu = n("ShaderNodeTexCoord"), n("ShaderNodeTexNoise", Scale=26., Detail=3, Roughness=.5), n("ShaderNodeBump", Strength=.22, Distance=.0024)
        link(tc.outputs["Object"], no.inputs["Vector"]); link(no.outputs[0], bu.inputs["Height"]); link(bu.outputs[0], b.inputs["Normal"]); link(bu.outputs[0], b.inputs["Coat Normal"])
        glaze.append(m)
    TILE = .104
    walls = [box((6, .1, 4), (0, WALL_Y + .054, .8), mat("grout", (.115, .120, .105), .95))]
    for a in range(-13, 14):
        for c in range(-1, 11):
            walls.append(box((TILE - .0026, .010, TILE - .0026), (a * TILE, WALL_Y + .005, (c + .5) * TILE + .012), rnd.choice(glaze), .0012, (rnd.gauss(0, .013), 0, rnd.gauss(0, .013)), 2))
else:
    walls = [box((6, .1, 4), (0, WALL_Y + .05, .8), plaster((.80, .77, .72) if MORNING else (.62, .58, .53)))]

# ---------- turntable ----------
RC = Vector((-.045, -.005, 0))
TOP = .068
RZ = TOP + .0225
LZ = RZ + .0023
PIV = Vector((.165, .105, 0)); L = .25; AZ = LZ + .021
def classic():
    box((.47, .37, .052), (0, 0, .042), bone, .012, seg=8)
    for sx in (-.19, .19):
        for sy in (-.14, .14):
            lathe([(0, 0), (.02, 0), (.022, .003), (.022, .018), (0, .018)], (sx, sy, 0), alu)
    lathe([(0, 0), (.148, 0), (.152, .0015), (.153, .004), (.153, .013), (.1515, .0155), (.149, .0165), (0, .0165)],
          (RC.x, RC.y, TOP + .003), alu)
    lathe([(0, 0), (.146, 0), (.146, .003), (0, .003)], (RC.x, RC.y, TOP + .0195), rubber)
    lathe([(0, 0), (.1495, 0), (.1505, .0008), (.1502, .0019), (.1485, .0023), (.146, .002), (0, .002)],
          (RC.x, RC.y, RZ), vinyl(), 384)
    label = lathe([(0, 0), (.0498, 0), (.0498, -.0004)], (RC.x, RC.y, LZ), mat("label", (.5, .5, .5), .65, spec=.25))
    spindle = lathe([(.0036, 0), (.0036, .0075), (.0029, .0092), (.0014, .0101), (0, .0104)], (RC.x, RC.y, LZ), alu, 64)
    # start button and speed dial
    lathe([(.0135, 0), (.0135, .009), (.0125, .0105), (0, .0105)], (.2, -.142, TOP), brass, 96)
    lathe([(.005, 0), (.005, .002), (.0042, .003), (0, .003)], (.168, -.142, TOP), black, 48)

    # ---------- tonearm ----------
    base_dir = math.atan2(RC.y - PIV.y, RC.x - PIV.x)
    lathe([(.031, 0), (.031, .006), (.029, .008), (.021, .008), (.021, .026), (.0195, .028), (0, .028)], (*PIV.xy, TOP), black, 128)
    lathe([(.012, 0), (.012, AZ - TOP - .028 + .009), (.0105, AZ - TOP - .028 + .0105), (0, AZ - TOP - .028 + .0105)], (*PIV.xy, TOP + .028), alu, 96)
    arm = bpy.data.objects.new("arm", None); sc.collection.objects.link(arm); arm.location = (*PIV.xy, AZ)
    def on_arm(o):
        o.parent = arm; return o
    def rod(r0, x0, x1, m, z=0, bevel=.0008):
        o = lathe([(0, 0), (r0 - bevel, 0), (r0, bevel), (r0, x1 - x0 - bevel), (r0 - bevel, x1 - x0), (0, x1 - x0)], (x0, 0, z), m, 96)
        o.rotation_euler = (0, math.pi / 2, 0)
        return on_arm(o)
    on_arm(tube([(-.02, 0, 0), (.09, 0, .001), (.17, .0, -.001), (.222, 0, -.0095)], .0042, alu))
    rod(.0155, -.072, -.040, brass); rod(.0128, -.039, -.034, black); rod(.0045, -.036, -.01, alu)
    rod(.0105, -.013, .013, black)
    head = on_arm(box((.036, .0165, .0045), (.236, 0, -.0112), black, .0015, (0, .06, 0)))
    on_arm(box((.021, .0145, .0085), (.241, 0, -.0162), brass, .0012, (0, .04, 0)))
    on_arm(tube([(.243, -.008, -.011), (.246, -.017, -.010), (.251, -.022, -.006)], .0010, alu))

    def pose(i):
        phi = PHI_REST + (PHI_END - PHI_REST) * i / (POSES - 1)
        arm.rotation_euler = (0, 0, base_dir + math.radians(phi))

    def needle(i):
        a = base_dir + math.radians(PHI_REST + (PHI_END - PHI_REST) * i / (POSES - 1))
        return Vector((PIV.x + .243 * math.cos(a), PIV.y + .243 * math.sin(a), RZ))
    return players.Player(POSES, 10, pose, needle, Matrix.Translation((RC.x, RC.y, LZ)), .15, .0498, [arm], [spindle], [])

before = set(sc.objects)
if PLAYER:
    machine = players.BUILD[PLAYER](SimpleNamespace(**globals()))
else:
    machine = classic()
machine_objs = set(sc.objects) - before

# ---------- sleeve on a ledge ----------
SZ = .33
yaw, lean = math.radians(13), math.radians(-13)
R = Matrix.Rotation(yaw, 4, "Z")
sleeve_root = Matrix.Translation((-.485, .13, 0)) @ R
def place(o, m): o.matrix_world = sleeve_root @ m; return o
place(box((.39, .085, .020), (0, 0, 0), ledge_m, .003), Matrix.Translation((0, 0, .010)))
place(box((.39, .008, .003), (0, 0, 0), brass, .0008), Matrix.Translation((0, -.0375, .0205)))
face = Matrix.Translation((0, -.026, .0205)) @ Matrix.Rotation(lean, 4, "X")
place(box((SZ, .004, SZ), (0, 0, 0), mat("sleeve", (.4, .4, .4), .6, spec=.3), .0006), face @ Matrix.Translation((0, .002, SZ / 2)))
for i in range(4):  # the cover as four light sources: c0 top-left, c1 top-right, c2, c3
    bpy.ops.mesh.primitive_plane_add(size=1); o = bpy.context.object
    o.scale = (SZ / 2, SZ / 2, 1); bpy.ops.object.transform_apply(location=False, rotation=False)
    x = (-.25 if i % 2 == 0 else .25) * SZ; z = (.75 if i < 2 else .25) * SZ
    place(o, face @ Matrix.Translation((x, -.0012, z)) @ Matrix.Rotation(math.pi / 2, 4, "X"))
    obj(o, emitter(f"tile{i}", (1, 1, 1), 5., True), f"c{i}")
    o.visible_camera = False; o.visible_shadow = False

# ---------- played records, one more per stage ----------
PILE, THICK = 5, .0022
SLOTS = [(7, 0, 0), (-6, .010, .006), (13, -.006, .010), (-12, .004, -.008), (3, -.008, .002)]   # degrees, x, y
def slot(i):
    a, x, y = SLOTS[i]
    return Matrix.Translation((.437 + x, -.215 + y, THICK * i)) @ Matrix.Rotation(math.radians(a), 4, "Z")
pile = []
for i in range(PILE):
    o = box((.315, .315, THICK - .0002), (0, 0, 0), bpy.data.materials["sleeve"], .0003, seg=2)
    o.matrix_world = slot(i) @ Matrix.Translation((0, 0, THICK / 2)); o.hide_render = True
    pile.append(o)

# ---------- the user's own things ----------
own = []
if PART == "thing":
    for name in things.NAMES:
        objs = things.build(SimpleNamespace(**globals()), name)
        root = bpy.data.objects.new(name, None); sc.collection.objects.link(root); bpy.context.view_layer.update()
        for o in objs: o.parent = root; o.hide_render = True
        own.append((root, objs))

# ---------- lamp ----------
LX, LY = .53, .12
lathe([(0, 0), (.062, 0), (.066, .003), (.066, .010), (.062, .0135), (.020, .017), (.0095, .026), (.0085, .04), (.0085, .15), (0, .15)], (LX, LY, 0), brass)
lathe([(.016, 0), (.030, .004), (.034, .012), (.030, .018), (0, .018)], (LX, LY, .143), brass)
globe = [(.092 * math.sin(a), -.092 * math.cos(a)) for a in [math.radians(18 + 162 * k / 48) for k in range(49)]]
globe[-1] = (0, .092)
opal = emitter("globe", (1., .60, .28), 9.)
t = opal.node_tree; em = next(n for n in t.nodes if n.type == "EMISSION")
# lights the room at full strength, but the camera sees glass with a falloff instead of a clipped disc
lw, lp, ramp, mx = (t.nodes.new(k) for k in ("ShaderNodeLayerWeight", "ShaderNodeLightPath", "ShaderNodeMapRange", "ShaderNodeMix"))
lw.inputs[0].default_value = .5; ramp.inputs[3].default_value = 4.0; ramp.inputs[4].default_value = .8
t.links.new(lw.outputs["Facing"], ramp.inputs[0]); t.links.new(lp.outputs["Is Camera Ray"], mx.inputs[0])
mx.inputs[2].default_value = 9.; t.links.new(ramp.outputs[0], mx.inputs[3]); t.links.new(mx.outputs[0], em.inputs[1])
# and when it is off, it is still white glass in a lit room
glass = t.nodes.new("ShaderNodeBsdfPrincipled"); both = t.nodes.new("ShaderNodeAddShader")
glass.inputs["Base Color"].default_value = (.72, .70, .66, 1); glass.inputs["Roughness"].default_value = .22
t.links.new(em.outputs[0], both.inputs[0]); t.links.new(glass.outputs[0], both.inputs[1])
t.links.new(both.outputs[0], next(n for n in t.nodes if n.type == "OUTPUT_MATERIAL").inputs[0])
if BAR:       # a brass dome that keeps the light on the desk
    dome = [(.104 * math.sin(a), .104 * math.cos(a)) for a in [math.radians(92 * k / 40) for k in range(41)]]
    lathe([(0, .1045), *[(x * 1.012, z * 1.012) for x, z in dome[1:]], *reversed(dome[1:]), (0, .1035)], (LX, LY, .215), brass)
    lathe([(.0085, 0), (.0085, .07), (0, .07)], (LX, LY, .15), brass)
    bulb = [(.034 * math.sin(math.radians(7.5 * k)), -.034 * math.cos(math.radians(7.5 * k))) for k in range(25)]
    lathe(bulb, (LX, LY, .246), emitter("bulb", (1., .58, .25), 110.), group="lamp")
else:
    lathe(globe, (LX, LY, .247), opal, group="lamp")

# ---------- small still life ----------
import random; random.seed(4)
if BAR:
    amber = mat("amber", (.09, .030, .006), .08, coat=1.); green = mat("green", (.010, .035, .020), .08, coat=1.)
    for x, y, k, m in ((.36, .27, 1., green), (.43, .31, 1.18, amber)):
        lathe([(0, 0), (.036 * k, 0), (.038 * k, .003), (.038 * k, .118 * k), (.034 * k, .135 * k), (.016 * k, .158 * k), (.0135 * k, .17 * k), (.0135 * k, .212 * k), (0, .212 * k)], (x, y, 0), m)
        lathe([(.0145 * k, 0), (.0145 * k, .02), (.013 * k, .022), (0, .022)], (x, y, .205 * k), brass, 96)
        lathe([(.0384 * k, 0), (.0384 * k, .055 * k)], (x, y, .035 * k), mat("paper", (.62, .54, .40), .7))
elif CAFE:    # cups for the next guests, and the sugar
    china = mat("china", (.80, .77, .70), .16, coat=.8); band = mat("band", (.02, .11, .07), .2, coat=.8)
    saucer = [(0, .0020), (.018, .0015), (.020, 0), (.023, 0), (.025, .0025), (.045, .0095), (.0505, .0125), (.0510, .0135), (.0500, .0138), (.040, .0100), (.026, .0060), (0, .0055)]
    cup = [(0, .002), (.0165, .0015), (.0175, 0), (.0190, 0), (.0200, .0030), (.0285, .0120), (.0340, .0260), (.0362, .0440), (.0360, .0452), (.0350, .0445), (.0325, .0270), (.0265, .0135), (0, .0070)]
    at = (.372, .275); z = 0
    for q in range(3): lathe(saucer, (*at, z), china); z += .0062
    z -= .0010
    for q in range(3):
        d = (at[0] + random.uniform(-.0015, .0015), at[1] + random.uniform(-.0015, .0015)); lathe(cup, (*d, z), china); lathe([(.0362, .0375), (.0365, .0400), (.0364, .0418)], (*d, z), band)
        a = (-.55, 2.5, .9)[q]; w = lambda r, h: (d[0] + r * math.cos(a), d[1] + r * math.sin(a), z + h)
        tube([w(.0345, .0385), w(.0480, .0395), w(.0510, .0280), w(.0420, .0170), w(.0310, .0185)], .0029, china); z += .0290
    jar = (.452, .315)
    lathe([(0, 0), (.030, 0), (.033, .003), (.033, .088), (.027, .100), (0, .100)], (*jar, 0), china)
    for z, h in ((.066, .004), (.074, .0012)): lathe([(.0331, 0), (.0332, h / 2), (.0331, h)], (*jar, z), band)
    lathe([(.0285, 0), (.0290, .001), (.0290, .012), (.0270, .016), (.012, .028), (.0052, .034), (.0050, .050), (.0040, .051), (.0040, .034), (0, .034)], (*jar, .0965), alu)
else:
    def smooth(p, n=12):   # Catmull-Rom through the profile points
        q = [p[0], *p, p[-1]]
        return [tuple(.5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * t * t + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * t ** 3) for k in (0, 1))
                for a, b, c, d in zip(q, q[1:], q[2:], q[3:]) for t in [i / n for i in range(n)]] + [p[-1]]
    lathe([(0, 0)] + smooth([(.030, 0), (.043, .012), (.049, .035), (.044, .062), (.026, .084), (.0165, .098), (.0175, .110), (.020, .114), (.0165, .113), (.0135, .098), (.02, .08)]), (.375, .27, 0), ceramic)
    if MORNING:   # olive branches
        leaf, twig = mat("leaf", (.10, .17, .07), .5, spec=.4), mat("twig", (.16, .10, .055), .8)
        for k in range(6):
            dx, dy, h = random.uniform(-.13, .10), random.uniform(-.04, .05), random.uniform(.18, .32)
            at = lambda t: Vector((.375 + dx * t ** 1.6, .27 + dy * t, .06 + h * t))
            tube([at(0), at(.5), at(1)], .0012, twig)
            for q in range(17):
                t = .38 + .62 * q / 16
                bpy.ops.mesh.primitive_uv_sphere_add(radius=1, segments=16, ring_count=8, location=(0, 0, 0))
                o = bpy.context.object; o.scale = (.0165, .0048, .0009)
                side = math.pi * (q % 2) + random.uniform(-.5, .5)
                o.rotation_euler = (random.uniform(-.9, .9), random.uniform(-.9, -.1), side)
                o.location = at(t) + Vector((math.cos(side) * .013, math.sin(side) * .006, .006))
                obj(o, leaf)
    else:
        stem = mat("stem", (.30, .20, .10), .8); bud = mat("bud", (.62, .50, .34), .9)
        for k in range(7):
            dx, dy, h = random.uniform(-.10, .07), random.uniform(-.03, .05), random.uniform(.20, .33)
            tube([(.375, .27, .06), (.375 + dx * .3, .27 + dy * .3, .06 + h * .5), (.375 + dx, .27 + dy, .06 + h)], .0009, stem)
            for q in range(9):
                t = .62 + .38 * q / 8
                bpy.ops.mesh.primitive_uv_sphere_add(radius=random.uniform(.0035, .0058), segments=16, ring_count=10,
                    location=(.375 + dx * t ** 1.6 + random.uniform(-.006, .006), .27 + dy * t + random.uniform(-.005, .005), .06 + h * t))
                obj(bpy.context.object, bud)

# ---------- wall wash and night ambience ----------
for name, x in (("wl", -.62), ("wr", .62)):
    bpy.ops.mesh.primitive_plane_add(size=1, location=(x, WALL_Y - .028, -.05)); o = bpy.context.object
    o.scale = (1.15, .02, 1); obj(o, emitter(name, (1, 1, 1), 80. if BAR else 55. if CAFE else 26.), name); o.visible_camera = False
bpy.ops.mesh.primitive_plane_add(size=1, location=(-1.5, -1.9, 1.9)); o = bpy.context.object
o.scale = (1.3, .9, 1); o.rotation_euler = Vector((1.5, 1.9, -1.8)).to_track_quat("-Z", "Y").to_euler()
obj(o, emitter("window", (.86, .90, 1.), 7. if MORNING else 3.2 if BAR else 2.8), "room"); o.visible_camera = False
if MORNING:   # low sun through a paned window behind the viewer's left shoulder
    toward = Vector((-1.25, -1.5, 1.0)).normalized()
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN")); sc.collection.objects.link(sun)
    sun.data.energy, sun.data.angle, sun.data.color = 7.5, math.radians(.9), (1., .80, .56)
    sun.rotation_euler = toward.to_track_quat("Z", "Y").to_euler(); sun.lightgroup = "room"
    frame = Matrix.Translation(Vector((-.02, WALL_Y, .34)) + toward * 2.6) @ toward.to_track_quat("Z", "Y").to_matrix().to_4x4()
    dark = mat("frame", (0, 0, 0), 1.)
    bars = [(-2.41, 0, 4, 9), (2.41, 0, 4, 9), (0, 2.39, 9, 4), (0, -2.39, 9, 4), (0, 0, .035, 1), (0, .13, 1, .025), (0, -.13, 1, .025)]
    for x, y, w, h in bars:
        o = box((w, h, .01), (0, 0, 0), dark); o.matrix_world = frame @ Matrix.Translation((x, y, 0))
        o.visible_camera = o.visible_diffuse = o.visible_glossy = False
bpy.ops.mesh.primitive_plane_add(size=1, location=(-.18, WALL_Y - .03, .95)); o = bpy.context.object
o.scale = (.5, .16, 1); o.rotation_euler = (Vector((RC.x, RC.y, RZ)) - o.location).to_track_quat("-Z", "Y").to_euler()
obj(o, emitter("sheen", (.95, .95, 1.), 14. if BAR else 22.), "room"); o.visible_camera = False   # rakes across the grooves
sc.world = bpy.data.worlds.new("w"); sc.world.use_nodes = True
sc.world.node_tree.nodes["Background"].inputs[0].default_value = (.5, .62, 1, 1)
sc.world.node_tree.nodes["Background"].inputs[1].default_value = .35 if MORNING else .06 if BAR else .05 if not CAFE else .09
sc.world.lightgroup = "room"

# ---------- camera ----------
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); sc.collection.objects.link(cam); sc.camera = cam
cam.location = (0, -2.35, 1.22)
cam.rotation_euler = (Vector((.0, .0, .150)) - cam.location).to_track_quat("-Z", "Y").to_euler()
cam.data.angle = math.radians(30.5)
sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = W, H, 100
bpy.context.view_layer.update()

def px(v):
    c = world_to_camera_view(sc, cam, Vector(v)); return [c.x, 1 - c.y]   # 0..1, y down

m = sleeve_root @ face
snap = lambda v, n: round(v * n / 16) * 16   # even crop so half-size layers line up
corners = ((-1, 1), (1, 1), (1, -1), (-1, -1))
flat = lambda i, z: [px(slot(i) @ Vector((sx * .1575, sy * .1575, z))) for sx, sy in corners]
around = [px(slot(i) @ Vector((sx * .20, sy * .20, z))) for i in range(PILE) for sx, sy in corners for z in (0, .02)]
span = lambda ps, d=0: [max(snap(min(p[0] for p in ps) - d, W), 0), max(snap(min(p[1] for p in ps) - d, H), 0), min(snap(max(p[0] for p in ps) + d, W), W), min(snap(max(p[1] for p in ps) + d, H), H)]
disc = lambda r, z=0: [px(machine.face @ Vector((sx * r, sy * r, z))) for sx, sy in corners]
def seen(objs):          # the pixels an object can reach
    bpy.context.view_layer.update(); deps = bpy.context.evaluated_depsgraph_get()
    return [px(o.matrix_world @ v.co) for o in objs if o.type in {"MESH", "CURVE"} and not o.hide_render for v in o.evaluated_get(deps).to_mesh().vertices]
OLD = [px((PIV.x + dx, PIV.y + dy, z)) for dx in (-.28, .055) for dy in (-.335, .085) for z in (TOP - .004, AZ + .02)]
if PLAYER:
    parts = [o for g in machine.moving for o in g.children_recursive]
    per_frame = []
    for i in range(machine.frames):
        machine.pose(i); per_frame.append(span(seen(parts), .022))     # room for its shadow
        per_frame[-1][1] -= snap(machine.above, H)
    crop = [f(r[k] for r in per_frame) for k, f in enumerate((min, min, max, max))]
    tip_box = seen(machine.tip)
    tip = [[min(p[0] for p in tip_box) - 2 / W, min(p[1] for p in tip_box) - 2 / H], [max(p[0] for p in tip_box) + 2 / W, max(p[1] for p in tip_box) + 2 / H]]
    switch = [px(p) for p in machine.switch]; switch = [[min(p[0] for p in switch), min(p[1] for p in switch)], [max(p[0] for p in switch), max(p[1] for p in switch)]]
else:
    crop, per_frame, switch = span(OLD), None, [[0, 0], [0, 0]]
    tip = [px((RC.x + sx * .0065, RC.y, LZ + z)) for sx, z in ((-1, .0125), (1, -.004))]
(lx0, lz1), (lx1, lz0) = machine.lyric
if machine.glass: pane, words = ([px(v) for v in q] for q in machine.glass)
on_record = machine.face.inverted()
def groove(p):           # a point in the record's own square, as clicks are measured
    if machine.glass:    # or in the pane's
        x, y = px(p); A = [[*((u, v, 1, 0, 0, 0) if k == 0 else (0, 0, 0, u, v, 1)), -u * q[k], -v * q[k]] for (u, v), q in zip(((0, 0), (1, 0), (1, 1), (0, 1)), pane) for k in (0, 1)]
        u, v, w = np.linalg.inv(np.append(np.linalg.solve(A, [c for q in pane for c in q]), 1).reshape(3, 3)) @ (x, y, 1); return [u / w, v / w]
    # where the eye sees it on the record, for what stands off it
    a, b = on_record @ cam.location, on_record @ p; v = a + (b - a) * (a.z / (a.z - b.z)); return [.5 + v.x / machine.radius / 2, .5 - v.y / machine.radius / 2]
geo = {
    "pile_crop": span(around), "pile": [flat(i, THICK) for i in range(PILE)], "pile_foot": [flat(i, 0) for i in range(PILE)],
    "lyric": words if machine.glass else [px((x, WALL_Y, z)) for x, z in ((lx0, lz1), (lx1, lz1), (lx1, lz0), (lx0, lz0))],
    "spots": [[v * W // 2880 for v in r] for r in things.AROUND],
    "size": [W, H], "groups": GROUPS, "poses": machine.frames, "lead_in": machine.lead_in, "crop": crop, "per_frame": per_frame,
    "sleeve": [px(m @ Vector((sx * SZ / 2, -.0001, z * SZ))) for sx, z in ((-1, 1), (1, 1), (1, 0), (-1, 0))],
    "label": disc(machine.label), "spindle": tip, "switch": switch,
    "hit_record": pane if machine.glass else disc(machine.radius, -.0023), "beat": machine.beat, "turn": machine.turn, "glass": bool(machine.glass),
    "paths": [[groove(at(i)) for i in range(machine.lead_in, machine.frames)] for at in (machine.needle, machine.grip) if at],
    "hit_lamp": [px((LX - .1, LY, .345)), px((LX + .1, LY, .0))],
}

# ---------- render ----------
sc.render.engine = "CYCLES"
c = sc.cycles
c.samples = SPP; c.use_adaptive_sampling = False; c.use_denoising = False
c.max_bounces, c.diffuse_bounces, c.glossy_bounces, c.transparent_max_bounces = 7, 4, 4, 8
c.sample_clamp_indirect = 4.; c.caustics_reflective = c.caustics_refractive = False
c.blur_glossy = .6
sc.render.threads_mode = "AUTO"
sc.render.use_persistent_data = True
vl.cycles.denoising_store_passes = True
im = sc.render.image_settings
if hasattr(im, "media_type"): im.media_type = "MULTI_LAYER_IMAGE"
im.file_format = "OPEN_EXR_MULTILAYER"; im.color_depth = "16"

def shoot(name):
    sc.render.filepath = os.path.join(OUT, name + ".exr"); bpy.ops.render.render(write_still=True)

def only_objects():       # coverage against nothing, for people who keep their own wallpaper
    for o in [desk, *walls, *(o for o in sc.objects if not o.visible_camera)]: o.hide_render = True    # the glass would show the lamps behind the desk
    sc.render.film_transparent = True; c.samples = 16; c.max_bounces = 0
    if machine.glass: c.film_transparent_glass = True; c.samples = 64; c.max_bounces = c.transmission_bounces = 12    # the wallpaper shows through

def crop_to(r):          # a quarter pixel in, because Blender rounds these down and would drop a row and a column
    sc.render.use_border = sc.render.use_crop_to_border = True
    sc.render.border_min_x, sc.render.border_max_x = (r[0] + .25) / W, (r[2] + .25) / W
    sc.render.border_min_y, sc.render.border_max_y = 1 - (r[3] - .25) / H, 1 - (r[1] - .25) / H

def stage(i):
    if PART in ("arm", "only"): machine.pose(i)
    elif PART == "thing":
        for k, (root, objs) in enumerate(own):
            root.location = (*things.SPOTS[i % 3], 0)
            for o in objs: o.hide_render = k != i // 3
    else:
        for k, o in enumerate(pile): o.hide_render = k > i

arm_objs = [o for g in machine.moving for o in g.children_recursive]
if PART not in ("arm", "only"):
    for o in arm_objs: o.hide_render = True
def alone(keep):
    for o in sc.objects:
        if o.type in {"MESH", "CURVE"} and o not in keep: o.hide_render = True
if PART == "base":
    json.dump(geo, open(os.path.join(OUT, "geometry.json"), "w"), indent=1)
    if not SPP: sys.exit()                 # only the geometry
    shoot("base")
    only_objects(); shoot("mask")          # without the arm: its patches bring their own coverage
    sc.render.use_border = False
    alone(machine.tip); shoot("spindle")
elif PART == "only":
    only_objects(); alone(arm_objs); crop_to(crop)
    for i in SPAN: stage(i); shoot(f"only{i:02d}")
elif PART == "again":
    crop_to([int(v) for v in sys.argv[6:10]]); shoot("-".join(sys.argv[5:10]))
else:
    where = lambda i: crop_to(per_frame[i] if PLAYER and PART == "arm" else crop if PART == "arm" else geo["pile_crop"] if PART == "pile" else geo["spots"][i % 3])
    for i in SPAN: stage(i); where(i); shoot(f"{PART}{i:02d}")
    only_objects()
    if PART == "thing": alone([])          # a thing's coverage has to do for every player
    for i in SPAN: stage(i); where(i); shoot(f"{PART}mask{i:02d}")
    if PLAYER:                             # and the moving parts by themselves
        alone(arm_objs)
        for i in SPAN: stage(i); where(i); shoot(f"{PART}only{i:02d}")
print("DONE", geo["crop"], geo["pile_crop"])
