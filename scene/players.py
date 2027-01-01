"""The other record players. Each one stands where the first deck stands and brings its own arm, record and frames.

A player is built by a function that gets room.py's helpers as `k` and returns a Player. Frame 0 is at rest, frame
`lead_in` has the needle in the first groove, the last frame has it in the last one. Anything may move in between.
"""
import bpy, math
from dataclasses import dataclass
from mathutils import Vector, Matrix

LABEL_R = .0498


@dataclass
class Player:
    frames: int
    lead_in: int
    pose: object                 # pose(i) puts the moving parts where frame i has them
    needle: object               # needle(i) is the tip, in the room
    face: Matrix                 # the record's own plane: x right, y towards its top, origin on the label
    radius: float                # of the record
    label: float                 # of the label
    moving: list
    tip: list                    # what stands in front of the turning label
    switch: list                 # points around the part that starts and stops it
    lyric: tuple = ((-.285, .425), (.235, .195))   # clear wall: left, top, right, bottom
    grip: object = None          # grip(i): a second place to take hold of the arm, away from the record
    above: float = 0             # how far above the moving parts their own light reaches, in heights of the room
    beat: int = 60               # milliseconds a frame lasts while the arm comes and goes
    turn: float = 1.8            # seconds for one turn: 33 1/3, or 78 for shellac
    glass: tuple = None          # no record but words: the pane that is clicked, and where the words stand in it


def group(k, matrix):
    e = bpy.data.objects.new("group", None); k.sc.collection.objects.link(e); e.matrix_world = matrix
    return e


def under(parent, *objs):
    for o in objs: o.parent = parent
    return objs[0]


def plate(k, corners, r, z, h, m, edge=None, bevel=.0014):      # a slab with round corners
    pts = []
    for i, c in enumerate(corners):
        a, b_, c_ = Vector(corners[i - 1]), Vector(c), Vector(corners[(i + 1) % len(corners)])
        u, v = (a - b_).normalized(), (c_ - b_).normalized()
        half = math.acos(max(-1, min(1, u.dot(v)))) / 2; mid = b_ + (u + v).normalized() * (r / math.sin(half))
        s, e = b_ + u * (r / math.tan(half)) - mid, b_ + v * (r / math.tan(half)) - mid
        a0, a1 = math.atan2(s.y, s.x), math.atan2(e.y, e.x); d = (a1 - a0 + math.pi) % (2 * math.pi) - math.pi
        pts += [(mid.x + r * math.cos(a0 + d * q / 24), mid.y + r * math.sin(a0 + d * q / 24)) for q in range(25)]
    me = bpy.data.meshes.new("slab"); N = len(pts)
    me.from_pydata([(x, y, zz) for zz in (0, h) for x, y in pts], [], [tuple(range(N))[::-1], tuple(range(N, 2 * N))] + [(i, (i + 1) % N, N + (i + 1) % N, N + i) for i in range(N)])
    o = bpy.data.objects.new("slab", me); k.sc.collection.objects.link(o); o.location = (0, 0, z)
    be = o.modifiers.new("b", "BEVEL"); be.width = bevel; be.segments = 3; be.harden_normals = True; be.limit_method = "ANGLE"
    k.obj(o, m); me.materials.append(edge or m)
    for f in me.polygons: f.material_index = int(abs(f.normal.z) < .5)
    o["outline"] = [v for p in pts for v in p]
    return o


def piping(k, slab, z, r, m):    # a cord along the outline of a plate
    q = slab["outline"]; cu = bpy.data.curves.new("piping", "CURVE"); cu.dimensions = "3D"; cu.bevel_depth = r; cu.bevel_resolution = 6
    sp = cu.splines.new("POLY"); sp.points.add(len(q) // 2 - 1); sp.use_cyclic_u = True
    for i, p in enumerate(sp.points): p.co = (q[2 * i], q[2 * i + 1], z, 1)
    o = bpy.data.objects.new("piping", cu); k.sc.collection.objects.link(o); cu.materials.append(m)
    return o


def grain(k, m, scale, strength, kind="ShaderNodeTexVoronoi"):  # leather, paint, cloth: small bumps
    t, n, b, link = k.nodes(m)
    tc, tx, bu = n("ShaderNodeTexCoord"), n(kind, Scale=scale), n("ShaderNodeBump", Strength=strength, Distance=.0004)
    link(tc.outputs["Object"], tx.inputs["Vector"]); link(tx.outputs[0], bu.inputs["Height"]); link(bu.outputs[0], b.inputs["Normal"])
    return m


def lying(o, axis="x"):          # a lathe points up; lay it along x or towards the viewer
    o.rotation_euler = (0, math.pi / 2, 0) if axis == "x" else (math.pi / 2, 0, 0)
    return o


def rod(k, r, a, b, m, at=(0, 0), bevel=.0008):
    return lying(k.lathe([(0, 0), (r - bevel, 0), (r, bevel), (r, b - a - bevel), (r - bevel, b - a), (0, b - a)], (a, *at), m, 96))


def ease(t): t = min(1, max(0, t)); return t * t * (3 - 2 * t)


def spline(points, n):           # Catmull-Rom, evenly in the parameter
    q = [points[0], *points, points[-1]]; out = []
    for i in range(n):
        s = i / (n - 1) * (len(points) - 1); j = min(int(s), len(points) - 2); t = s - j
        a, b, c, d = (Vector(p) for p in q[j:j + 4])
        out.append(.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    return out


def pick(k, night, morning, bar): return morning if k.MORNING else bar if k.BAR else night


def record(k, m, radius, parent=None, turn=(0, 0, 0)):
    """The disc and its blank label. The groove pattern is drawn for a 12 inch record and scaled."""
    s = radius / .1505
    disc = k.lathe([(0, 0), (.1495, 0), (.1505, .0008), (.1502, .0019), (.1485, .0023), (.146, .002), (0, .002)], m, k.vinyl(), 384)
    disc.scale = (s, s, 1); disc.rotation_euler = turn
    if parent: disc.parent = parent
    return disc


def fan(k, root):
    """A standing record faces the viewer, so it needs a light of its own to draw the fan of the grooves; nothing else gets it."""
    li = bpy.data.lights.new("fan", "AREA"); li.shape = "RECTANGLE"; li.size, li.size_y = .7, .12; li.energy = pick(k, 14, 22, 12); li.color = (.95, .96, 1.)
    o = bpy.data.objects.new("fan", li); k.sc.collection.objects.link(o); o.lightgroup = "room"
    o.location = (-.80, -2.10, .95); o.rotation_euler = (Vector((0, 0, .2)) - o.location).to_track_quat("-Z", "X").to_euler()
    only = bpy.data.collections.new("fan"); o.light_linking.receiver_collection = only
    for x in root.children_recursive:
        if x.type in {"MESH", "CURVE"}: only.objects.link(x)


def swing(pivot, centre, length, radius):    # how far the arm is turned away from the spindle, needle at this radius
    d = (Vector(pivot[:2]) - Vector(centre[:2])).length
    return math.acos((d * d + length * length - radius * radius) / (2 * d * length))


# ---------- a wind-up gramophone ----------
def horn(k):
    lathe, box, tube, mat = k.lathe, k.box, k.tube, k.mat
    dark, light = pick(k, ((.045, .010, .005), (.21, .058, .024)), ((.25, .125, .055), (.52, .32, .17)), ((.006, .005, .005), (.032, .022, .018)))
    case = k.wood("case", dark, light, 3.4, rough=.28, coat=.6)
    brass, nickel = k.brass, mat("nickel", (.78, .75, .70), .16, 1.)
    inside = pick(k, mat("bell", (.86, .55, .22), .27, 1.), mat("bell", (.42, .60, .55), .34, coat=.5), mat("bell", (.90, .60, .24), .24, 1.))
    outside = pick(k, mat("back", (.55, .31, .11), .34, 1.), mat("back", (.16, .30, .28), .32, coat=.6), mat("back", (.010, .010, .011), .25, coat=.8))
    felt = mat("baize", pick(k, (.035, .085, .045), (.09, .16, .15), (.10, .012, .014)), .95, spec=.1)

    # the case: foot, body, waist, lid, each a little proud of the last
    for sx, sy, z0, z1, b in ((.392, .352, 0, .016, .005), (.372, .332, .016, .024, .003), (.352, .312, .024, .118, .003), (.366, .326, .118, .126, .003), (.386, .346, .126, .142, .006)):
        box((sx, sy, z1 - z0), (0, 0, (z0 + z1) / 2), case, b)
    for x in (-.171, .171):                      # turned columns at the front corners
        lathe([(0, 0), (.012, 0), (.012, .006), (.0085, .010), (.0075, .047), (.0085, .084), (.012, .088), (.012, .094), (0, .094)], (x, -.151, .024), case, 64)
    box((.262, .003, .058), (0, -.1565, .071), case, .0012)
    box((.232, .003, .034), (0, -.158, .071), mat("plate", (.012, .010, .009), .4, coat=.4), .001)
    lathe_front = lambda r, x, z, d, m: lying(lathe([(0, 0), (r, 0), (r, d - .001), (r - .001, d), (0, d)], (x, -.1575, z), m, 64), "y")
    for i in range(-9, 10):                      # a brass fret, the machine's only ornament
        box((.0016, .003, .034 * (.35 + .65 * math.cos(i / 9 * 1.35))), (i * .0115, -.160, .071), brass, .0004, seg=2)
    TOP = .142
    C = Vector((-.040, -.022, 0)); radius = .1265
    lathe([(0, 0), (.128, 0), (.1295, .0015), (.1295, .0105), (.128, .012), (0, .012)], (C.x, C.y, TOP + .003), nickel)
    lathe([(0, 0), (.1262, 0), (.1262, .0022), (0, .0022)], (C.x, C.y, TOP + .015), felt)
    RZ = TOP + .0172
    record(k, (C.x, C.y, RZ), radius)
    LZ = RZ + .0023; LR = .043
    lathe([(0, 0), (LR, 0), (LR, -.0004)], (C.x, C.y, LZ), mat("label", (.5, .5, .5), .65, spec=.25))
    tip = lathe([(.0038, 0), (.0038, .010), (.0030, .012), (0, .0128)], (C.x, C.y, LZ), nickel, 64)

    # the bracket that carries both the arm and the horn
    P = Vector((.128, .118, 0)); AZ = LZ + .050
    lathe([(.034, 0), (.034, .005), (.030, .008), (.022, .012), (.0185, .022), (.0185, AZ - TOP - .014), (.021, AZ - TOP - .010), (.021, AZ - TOP + .012), (.0175, AZ - TOP + .016), (.0165, AZ - TOP + .030), (0, AZ - TOP + .030)], (P.x, P.y, TOP), nickel, 128)
    lathe([(.0185, 0), (.0195, .003), (.0185, .006)], (P.x, P.y, AZ + .022), brass, 96)

    # the bell: a sweep whose section goes from a pipe to ten petals
    N, SEG, PETALS = 110, 400, 10
    line = spline([(P.x, P.y, AZ + .020), (P.x + .002, P.y + .018, AZ + .070), (P.x - .004, P.y + .022, AZ + .125), (P.x - .022, P.y - .018, AZ + .172), (P.x - .044, P.y - .082, AZ + .186), (P.x - .062, P.y - .142, AZ + .184)], N)
    up = Vector((1, 0, 0)); verts, faces, rim = [], [], []
    for i, c in enumerate(line):
        t = (line[min(i + 1, N - 1)] - line[max(i - 1, 0)]).normalized()
        up = (up - t * up.dot(t)).normalized(); side = t.cross(up)
        s = i / (N - 1)
        r = .0145 + .010 * s + .036 * s ** 3 + .085 * s ** 11
        for j in range(SEG):
            a = 2 * math.pi * j / SEG
            leaf = abs(math.sin(a * PETALS / 2)) ** .55
            fold = ease((s - .30) / .6)
            q = r * (1 - .085 * fold * (1 - leaf) + .055 * ease((s - .9) / .1) * leaf)
            v = c + (up * math.cos(a) + side * math.sin(a)) * q + t * (.012 * ease((s - .85) / .15) * (leaf - 1))
            verts.append(v)
            if i == N - 1: rim.append(v)
    faces = [(i * SEG + j, i * SEG + (j + 1) % SEG, (i + 1) * SEG + (j + 1) % SEG, (i + 1) * SEG + j) for i in range(N - 1) for j in range(SEG)]
    me = bpy.data.meshes.new("bell"); me.from_pydata(verts, [], faces)
    bell = bpy.data.objects.new("bell", me); k.sc.collection.objects.link(bell); k.obj(bell, outside); me.materials.append(inside)
    solid = bell.modifiers.new("s", "SOLIDIFY"); solid.thickness = .0014; solid.offset = 1; solid.material_offset = 1
    cu = bpy.data.curves.new("rim", "CURVE"); cu.dimensions = "3D"; cu.bevel_depth = .0016; cu.bevel_resolution = 4
    sp = cu.splines.new("POLY"); sp.points.add(len(rim) - 1); sp.use_cyclic_u = True
    for p, v in zip(sp.points, rim): p.co = (*v, 1)
    o = bpy.data.objects.new("rim", cu); k.sc.collection.objects.link(o); cu.materials.append(brass)

    # the arm ends in a sound box that stands on its needle
    L = .200
    towards = math.atan2(C.y - P.y, C.x - P.x)
    arm = group(k, Matrix.Translation((P.x, P.y, AZ)))
    under(arm, tube([(.012, 0, 0), (.080, 0, .004), (.140, 0, .001), (.165, 0, -.006)], .0088, nickel),
          rod(k, .0112, .020, .030, brass), rod(k, .0108, .150, .160, nickel, (0, -.003)))
    dish = [(0, 0), (.0225, 0), (.0245, .0015), (.0245, .0085), (.0225, .010), (.0205, .010), (.0195, .0085), (.0085, .0075), (.006, .0095), (0, .0098)]
    face = lathe(dish, (.178, .0045, -.0145), nickel, 128); lying(face, "y")
    lens = lathe([(0, 0), (.0192, 0), (.0192, .0012), (0, .0012)], (.178, -.0036, -.0145), mat("mica", (.55, .42, .28), .12, .4, coat=1.), 128); lying(lens, "y")
    under(arm, face, lens, tube([(.178, -.0065, -.0145), (.186, -.0068, -.029), (.192, -.0050, -.0395)], .0013, brass),
          tube([(.1905, -.0045, -.037), (.1975, -.001, -.0475), (L, 0, AZ * 0 - .0500)], .0008, k.alu))

    # crank on the right-hand side
    K = Vector((.176, -.050, .074))
    lying(lathe([(0, 0), (.016, 0), (.016, .003), (.011, .006), (.0085, .010), (0, .010)], K, brass, 96))
    crank = group(k, Matrix.Translation(K))
    under(crank, rod(k, .0048, 0, .030, nickel), tube([(.029, 0, 0), (.033, 0, .010), (.034, 0, .034), (.034, 0, .058)], .0038, nickel),
          rod(k, .0062, .030, .037, nickel, (0, .058)), lying(lathe([(0, 0), (.0062, 0), (.0085, .006), (.0095, .016), (.0080, .026), (.0045, .030), (0, .0305)], (.036, 0, .058), case, 64)))
    out, first, last = math.degrees(swing(P, C, L, .143)) + 6, *(math.degrees(swing(P, C, L, r)) for r in (.119, .054))
    LEAD, FRAMES = 14, 35

    def pose(i):      # wound once, then the box is lifted over and let down
        crank.rotation_euler = (math.radians(-35 - 360 * ease(i / 9)), 0, 0)
        turn = out + (first - out) * ease((i - 7) / 5) if i <= LEAD else first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD)
        lift = 5.5 * min(1, ease((i - 5) / 3), 1 - ease((i - 11) / 3)) if i < LEAD else 0
        arm.rotation_euler = (0, -math.radians(lift + (0 if i >= 5 else 0)), towards + math.radians(turn))

    def needle(i):
        a = towards + math.radians(first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD))
        return Vector((P.x + L * math.cos(a), P.y + L * math.sin(a), RZ + .002))
    return Player(FRAMES, LEAD, pose, needle, Matrix.Translation((C.x, C.y, LZ)), radius, LR, [arm, crank], [tip],
                  [K + Vector((x, y, z)) for x in (.0, .070) for y in (-.03, .03) for z in (-.07, .07)], ((-.765, .455), (-.315, .256)), turn=60 / 78)


# ---------- clear acrylic, a belt and a motor of its own ----------
def acrylic(k):
    """Clear, and for edges: sawn and sanded, in two grades."""
    mat = k.mat
    clear = mat("acrylic", pick(k, (.97, .985, .99), (.97, .985, .98), (.93, .95, .97)), .02, Transmission_Weight=1., IOR=1.49)
    t, n, b, link = k.nodes(clear)               # light goes through instead of leaving a black shadow
    out = next(x for x in t.nodes if x.type == "OUTPUT_MATERIAL")
    lp, tr, mx = n("ShaderNodeLightPath"), n("ShaderNodeBsdfTransparent"), n("ShaderNodeMixShader")
    tr.inputs[0].default_value = (.86, .89, .90, 1)
    link(lp.outputs["Is Shadow Ray"], mx.inputs[0]); link(b.outputs[0], mx.inputs[1]); link(tr.outputs[0], mx.inputs[2]); link(mx.outputs[0], out.inputs[0])
    # sawn edges are sanded, so they gather whatever colour is in the room
    edge = mat("edge", pick(k, (.80, .90, .92), (.80, .90, .88), (.62, .74, .78)), .38, coat=.35, Transmission_Weight=.35, IOR=1.2, Subsurface_Weight=.4, Subsurface_Scale=.03)
    sanded = mat("sanded", (.93, .97, .98), .16, coat=.5, Transmission_Weight=.82, IOR=1.12)
    return clear, edge, sanded


def glass(k):
    lathe, box, tube, mat = k.lathe, k.box, k.tube, k.mat
    clear, edge, sanded = acrylic(k)
    metal = pick(k, k.brass, k.alu, k.brass); steel = mat("steel", (.70, .70, .71), .20, 1.)
    carbon = mat("carbon", (.014, .014, .015), .28, coat=.6)

    slab = lambda corners, r, z, h, m: plate(k, corners, r, z, h, m, edge)

    C = Vector((-.040, -.012, 0))
    feet = [(-.150, -.120), (.150, -.120), (.030, .135)]
    tri = [(-.205, -.165), (.205, -.165), (.205, .110), (.120, .180), (-.110, .180), (-.205, .040)]
    slab(tri, .035, .024, .015, clear); slab([(x * .97, y * .97) for x, y in tri], .034, .060, .015, clear)
    for x, y in feet:
        lathe([(0, 0), (.004, 0), (.017, .012), (.019, .016), (.019, .0238), (0, .0238)], (x, y, 0), metal, 96)
        lathe([(.0125, 0), (.0125, .0205), (0, .0205)], (x, y, .0392), metal, 96)
        lathe([(.0135, 0), (.0135, .0035), (.012, .005), (0, .005)], (x, y, .0752), metal, 96)
    lathe([(.030, 0), (.030, .006), (.020, .009), (.020, .0145), (0, .0145)], (C.x, C.y, .0752), steel, 128)
    PZ, PH = .0905, .036
    lathe([(0, 0), (.1465, 0), (.148, .0015), (.148, PH - .0015), (.1465, PH), (0, PH)], (C.x, C.y, PZ), clear, 256)
    lathe([(.1482, .0018), (.1482, PH - .0018)], (C.x, C.y, PZ), sanded, 256)
    RZ = PZ + PH + .0002; LZ = RZ + .0023; radius = .1505
    record(k, (C.x, C.y, RZ), radius)
    lathe([(0, 0), (LABEL_R, 0), (LABEL_R, -.0004)], (C.x, C.y, LZ), mat("label", (.5, .5, .5), .65, spec=.25))
    # a weight holds the record flat
    tip = lathe([(.0165, 0), (.0170, .001), (.0170, .013), (.0155, .0148), (.0070, .0152), (.0060, .0144), (0, .0144)], (C.x, C.y, LZ), metal, 128)

    # the motor stands by itself; only the belt touches the platter
    M = Vector((-.247, -.118, 0)); BZ = PZ + PH * .5
    lathe([(0, 0), (.031, 0), (.033, .002), (.033, .078), (.031, .0805), (.0305, .0805), (.0295, .0795), (.012, .0795), (.012, .084), (.0045, .0845), (.0045, .098), (0, .098)], M, steel, 160)
    lathe([(.0336, 0), (.0336, .0035)], (M.x, M.y, .012), metal, 160)
    lathe([(.0115, 0), (.0115, .003), (.0100, .004), (.0100, .024), (.0115, .025), (.0115, .028), (0, .028)], (M.x, M.y, BZ - .014), metal, 96)
    d = Vector((M.x - C.x, M.y - C.y)); a0, off = math.atan2(d.y, d.x), math.acos((.1484 - .0102) / d.length)
    path = [(C.x + .1484 * math.cos(a), C.y + .1484 * math.sin(a)) for a in [a0 + off + (2 * math.pi - 2 * off) * q / 120 for q in range(121)]]
    path += [(M.x + .0102 * math.cos(a), M.y + .0102 * math.sin(a)) for a in [a0 - off + 2 * off * q / 24 for q in range(25)]]
    me = bpy.data.meshes.new("belt"); N = len(path); w = .0022
    me.from_pydata([(x, y, BZ + s * w) for s in (-1, 1) for x, y in path], [], [(i, (i + 1) % N, N + (i + 1) % N, N + i) for i in range(N)])
    belt = bpy.data.objects.new("belt", me); k.sc.collection.objects.link(belt); k.obj(belt, k.rubber)
    belt.modifiers.new("s", "SOLIDIFY").thickness = .0008

    # arm tower, a straight arm with its pivot low and a stack of weights
    P = Vector((.158, .098, 0)); L = .235; AZ = LZ + .017
    lathe([(.027, 0), (.027, .005), (.025, .007), (.017, .007), (.017, .030), (.0185, .031), (.0185, .036), (.0145, .038), (.0145, AZ - .0752 - .013), (.0125, AZ - .0752 - .011), (0, AZ - .0752 - .011)], (P.x, P.y, .0752), steel, 128)
    lathe([(.0188, 0), (.0188, .0028)], (P.x, P.y, .1075), metal, 128)
    arm = group(k, Matrix.Translation((P.x, P.y, AZ)))
    cone = lathe([(0, 0), (.0058, 0), (.0058, .02), (.0036, .212), (0, .212)], (0, 0, 0), carbon, 96); lying(cone)
    under(arm, cone, rod(k, .0050, -.075, .004, steel), rod(k, .0190, -.052, -.034, metal), rod(k, .0190, -.056, -.0535, steel), rod(k, .0125, -.069, -.060, metal),
          rod(k, .0100, -.012, .012, steel, bevel=.0015), rod(k, .0068, .050, .054, metal), k.box((.004, .034, .012), (0, 0, 0), steel, .0012),
          k.box((.030, .0150, .0030), (.222, 0, -.0022), carbon, .0010), k.box((.020, .0120, .0090), (.227, 0, -.0085), pick(k, *[mat("body", c, .3, coat=.4) for c in ((.42, .05, .03), (.05, .22, .23), (.42, .05, .03))]), .0010),
          tube([(.231, -.006, -.0025), (.236, -.017, -.001), (.243, -.023, .003)], .0009, steel), tube([(.233, 0, -.012), (L, 0, -.0150)], .0006, steel))
    # the weight that keeps the needle from sliding inwards hangs from a thread
    tube([(P.x + .012, P.y, .112), (P.x + .036, P.y - .004, .121), (P.x + .044, P.y - .006, .118)], .0011, steel)
    tube([(P.x + .044, P.y - .006, .118), (P.x + .044, P.y - .006, .100), (P.x + .044, P.y - .006, .088)], .00035, k.black)
    lathe([(0, 0), (.0042, 0), (.0045, .0005), (.0045, .0085), (.004, .009), (0, .009)], (P.x + .044, P.y - .006, .080), metal, 48)
    towards = math.atan2(C.y - P.y, C.x - P.x)
    out, first, last = (math.degrees(swing(P, C, L, r)) for r in (.196, .1455, .0585))
    LEAD, FRAMES = 13, 35
    a = towards + math.radians(out); at = Vector((P.x + .145 * math.cos(a), P.y + .145 * math.sin(a)))     # where the arm rests
    lathe([(.0095, 0), (.0095, .003), (.0040, .0045), (.0040, AZ - .0752 - .0105), (.0052, AZ - .0752 - .0095), (0, AZ - .0752 - .0095)], (at.x, at.y, .0752), steel, 64)
    for q in (-1, 1): box((.0022, .0030, .013), (at.x - q * .0072 * math.sin(a), at.y + q * .0072 * math.cos(a), AZ - .0045), steel, .0008, (0, 0, a))
    box((.0040, .0165, .0026), (at.x, at.y, AZ - .0098), steel, .0008, (0, 0, a))

    def pose(i):      # up, across and down, no hurry
        turn = out + (first - out) * ease((i - 2) / 8) if i <= LEAD else first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD)
        lift = 1.0 + 3.4 * min(ease(i / 3), 1 - ease((i - 9) / 4)) - (1.0 * ease((i - 9) / 4)) if i < LEAD else 0
        arm.rotation_euler = (0, -math.radians(lift), towards + math.radians(turn))

    def needle(i):
        a = towards + math.radians(first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD))
        return Vector((P.x + L * math.cos(a), P.y + L * math.sin(a), RZ + .002))
    return Player(FRAMES, LEAD, pose, needle, Matrix.Translation((C.x, C.y, LZ)), radius, LABEL_R, [arm], [tip],
                  [M + Vector((x, y, z)) for x in (-.034, .034) for y in (-.034, .034) for z in (0, .125)], beat=85)


# ---------- a record standing up, with an arm that slides ----------
def upright(k):
    lathe, box, tube, mat = k.lathe, k.box, k.tube, k.mat
    front = mat("front", pick(k, (.80, .72, .60), (.34, .46, .45), (.055, .055, .060)), .42, pick(k, .25, 0., .6), coat=.25)
    t, n, b, link = k.nodes(front)               # brushed, sideways
    tc, mp, no, bu = n("ShaderNodeTexCoord"), n("ShaderNodeMapping"), n("ShaderNodeTexNoise", Scale=60., Detail=4), n("ShaderNodeBump", Strength=.10, Distance=.0004)
    mp.inputs["Scale"].default_value = (.35, 40, 40)
    link(tc.outputs["Object"], mp.inputs[0]); link(mp.outputs[0], no.inputs["Vector"]); link(no.outputs[0], bu.inputs["Height"]); link(bu.outputs[0], b.inputs["Normal"])
    shell = pick(k, k.wood("shell", (.05, .02, .009), (.26, .12, .05), 4., rough=.4, coat=.2), k.wood("shell", (.36, .215, .11), (.66, .47, .29), 4., rough=.5, coat=.1), mat("shell", (.012, .012, .013), .3, coat=.5))
    satin = mat("satin", (.62, .60, .57), .45, .5); smoke = mat("smoke", (.010, .010, .012), .10, coat=1.); steel = mat("steel", (.72, .71, .70), .18, 1.)
    lit = k.emitter("dial", (1., .33, .05), 2.); beam = k.emitter("beam", (1., .46, .12), 14.)

    WIDE, TALL, DEEP = .400, .372, .046
    root = group(k, Matrix.Translation((0, .030, .020)) @ Matrix.Rotation(math.radians(-11), 4, "X"))
    add = lambda *o: under(root, *o)
    F = -DEEP / 2                                 # the front surface, viewer's side
    add(box((WIDE, DEEP, TALL), (0, 0, TALL / 2), shell, .012, seg=8), box((WIDE - .016, .006, TALL - .016), (0, F - .001, TALL / 2), front, .0028, seg=4))
    # a foot heavy enough for the job
    box((.300, .150, .014), (0, .022, .007), shell, .005, seg=6)
    box((.170, .060, .022), (0, .030, .020), k.black, .006)
    C = Vector((-.022, F - .004, .2045)); radius = .1505
    face = lambda prof, x, z, y, m, s=192: lying(lathe(prof, (x, y, z), m, s), "y")
    add(face([(.1560, 0), (.1560, .0012), (.1540, .0016), (.1530, .0004)], C.x, C.z, F - .0035, steel, 256),
        face([(0, 0), (.146, 0), (.148, .001), (.148, .008), (.146, .009), (0, .009)], C.x, C.z, F - .003, k.rubber, 256))
    RY = F - .0122
    add(record(k, (C.x, RY, C.z), radius, turn=(math.pi / 2, 0, 0)))
    LY = RY - .0023
    add(face([(0, 0), (LABEL_R, 0), (LABEL_R, -.0004)], C.x, C.z, LY, mat("label", (.5, .5, .5), .65, spec=.25)))
    tip = add(face([(.0150, 0), (.0155, .001), (.0150, .010), (.0135, .0118), (.0050, .0118), (.0042, .0108), (0, .0108)], C.x, C.z, LY, steel, 128))
    # the rail below the record, and the window over it
    RAIL = .030
    add(box((.350, .004, .034), (0, F - .005, RAIL), smoke, .0015), rod(k, .0021, -.112, .185, steel, (F - .0135, RAIL + .007)), rod(k, .0021, -.112, .185, steel, (F - .0135, RAIL - .007)))
    for x in (-.114, .186): add(box((.008, .014, .026), (x, F - .011, RAIL), steel, .002))
    # seven-segment 33, small enough to be found
    def digit(x, on):
        s = .0074
        for q, (dx, dz, w, h) in enumerate(((0, 2, 1, .22), (1, 1, .22, 1), (1, -1, .22, 1), (0, -2, 1, .22), (-1, -1, .22, 1), (-1, 1, .22, 1), (0, 0, 1, .22))):
            if q in on: add(box((s * w * 1.05, .0006, s * h * .92), (x + dx * s * .62, F - .0073, RAIL + dz * s * .52), lit, 0))
    digit(-.146, (0, 1, 2, 3, 6)); digit(-.131, (0, 1, 2, 3, 6))
    # keys on the right edge
    for q in range(4):
        add(face([(0, 0), (.0062, 0), (.0062, .003), (.0056, .0038), (0, .0038)], .176, .330 - q * .019, F - .004, k.brass if q == 0 else satin, 64))

    arm = under(root, group(k, Matrix.Identity(4))); arm.matrix_parent_inverse = Matrix.Identity(4)
    A = F - .0165                                 # how far the arm stands off the rail
    TY = RY - .0215
    H = C.z - RAIL
    under(arm, box((.034, .013, .026), (0, A, 0), steel, .003, seg=6), box((.020, .003, .012), (0, A - .0075, 0), smoke, .001),
          tube([(0, A - .002, .008), (0, TY, .030), (0, TY, H * .6), (0, TY, H - .026)], .0036, steel),
          box((.0135, .0055, .036), (0, TY + .001, H - .012), k.black, .0014), box((.0115, .0080, .022), (0, TY + .0075, H - .005), k.brass, .0010),
          tube([(0, TY + .011, H), (0, RY - .0022, H)], .0006, steel))
    lamp = under(arm, box((.0090, .0016, .0024), (0, TY + .0062, H + .0085), beam, 0))   # shines on the groove it reads
    dot = under(arm, box((.0120, .0008, .0026), (0, A - .0092, 0), lit, 0))
    eye = under(arm, box((.0095, .0008, .0022), (0, TY - .0021, H - .020), lit, 0))
    fan(k, root)
    for o in root.children_recursive:             # its own small lights belong to the room, not to the lamp or the cover
        if o.type == "MESH" and o.data.materials[0] in (lit, beam): o.lightgroup = "room"
    LEAD, FRAMES = 9, 31
    PARK, FIRST, LAST = .1690, .1455, .0585

    def pose(i):      # one straight line, and a light that comes on
        x = PARK + (FIRST - PARK) * ease((i - 1) / 7) if i <= LEAD else FIRST + (LAST - FIRST) * (i - LEAD) / (FRAMES - 1 - LEAD)
        out = .004 * (1 - ease((i - 5) / 4))      # held off the record until it is there
        arm.location = (C.x + x, -out, RAIL)
        lamp.hide_render = dot.hide_render = eye.hide_render = i == 0

    def needle(i):
        return root.matrix_world @ Vector((C.x + FIRST + (LAST - FIRST) * (i - LEAD) / (FRAMES - 1 - LEAD), RY, C.z))
    k.vl.update()
    plane = root.matrix_world @ Matrix.Translation((C.x, LY, C.z)) @ Matrix.Rotation(math.pi / 2, 4, "X")
    corner = lambda x, z: root.matrix_world @ Vector((x, F, z))
    return Player(FRAMES, LEAD, pose, needle, plane, radius, LABEL_R, [arm], [tip],
                  [corner(x, z) for x in (.162, .190) for z in (.262, .342)], ((-.240, .437), (.190, .247)), above=.045,
                  grip=lambda i: root.matrix_world @ Vector((C.x + FIRST + (LAST - FIRST) * (i - LEAD) / (FRAMES - 1 - LEAD), F - .0165, RAIL)))


# ---------- made for the hand: direct drive, a fader, a row of lights that counts the song ----------
def club(k):
    lathe, box, tube, mat = k.lathe, k.box, k.tube, k.mat
    body = grain(k, mat("body", pick(k, (.066, .068, .074), (.60, .585, .55), (.026, .023, .023)), .42, pick(k, .55, .1, .4), coat=.12), 1400., .10, "ShaderNodeTexNoise")
    dark = mat("dark", (.012, .012, .013), .55); steel = mat("steel", (.72, .71, .70), .17, 1.); satin = mat("satin", (.62, .61, .59), .33, 1.)
    accent = mat("accent", pick(k, (.80, .26, .03), (.82, .23, .05), (.50, .030, .022)), .35, coat=.4)
    lit = k.emitter("count", pick(k, (1., .36, .05), (1., .30, .04), (1., .10, .035)), pick(k, 2., 4., 2.)); red = k.emitter("strobe", (1., .13, .035), 45.); white = k.emitter("spot", (1., .80, .55), 30.)
    W2, D2 = .232, .183
    cut = lambda w, d, c: [(-w + c, -d), (w - c, -d), (w, -d + c), (w, d - c), (w - c, d), (-w + c, d), (-w, d - c), (-w, -d + c)]
    plate(k, cut(W2 - .006, D2 - .006, .026), .006, .014, .024, mat("base", (.018, .018, .019), .7), bevel=.004)
    TOP = .068
    slab = plate(k, cut(W2, D2, .030), .008, .036, TOP - .036, body, bevel=.0045)
    piping(k, slab, .0395, .0017, satin)          # a bright line, or the front is one dark block
    for x in (-.175, .175):
        for y in (-.130, .130): lathe([(0, 0), (.024, 0), (.026, .003), (.026, .010), (.021, .015), (0, .015)], (x, y, 0), k.rubber, 96)
    for x in (-W2 + .020, W2 - .020):            # screws, because it is meant to be opened
        for y in (-D2 + .045, D2 - .045):
            lathe([(.0036, 0), (.0036, .0008), (.0030, .0013), (0, .0013)], (x, y, TOP), steel, 48); box((.0052, .0008, .0004), (x, y, TOP + .0013), dark, 0, (0, 0, .6 + 9 * x))

    C = Vector((-.052, .004, 0)); radius = .1505
    lathe([(.1665, 0), (.1665, .0008)], (C.x, C.y, TOP + .0004), dark, 256)
    lathe([(0, 0), (.1630, 0), (.1645, .0015), (.1645, .0165), (.1600, .0195), (.1545, .0195), (.1535, .0180), (0, .0180)], (C.x, C.y, TOP + .003), satin, 384)
    lathe([(.1649, .0022), (.1649, .0160)], (C.x, C.y, TOP + .003), dark, 256)
    verts, faces = [], []                        # rows of studs around the edge, for a flashing light to hold still
    for row, count in enumerate((132, 144, 156)):
        z = TOP + .003 + .0040 + row * .0044
        for q in range(count):
            a0, da = 2 * math.pi * q / count, .36 * 2 * math.pi / count; n0 = len(verts)
            for r in (.1640, .1657):
                w = da if r < .1645 else da * .7; h = .0017 if r < .1645 else .0013
                verts += [(C.x + r * math.cos(a0 + sa * w), C.y + r * math.sin(a0 + sa * w), z + sz * h) for sa, sz in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            faces += [(n0 + 4, n0 + 5, n0 + 6, n0 + 7)] + [(n0 + i, n0 + (i + 1) % 4, n0 + 4 + (i + 1) % 4, n0 + 4 + i) for i in range(4)]
    me = bpy.data.meshes.new("studs"); me.from_pydata(verts, [], faces); o = bpy.data.objects.new("studs", me); k.sc.collection.objects.link(o); k.obj(o, steel, smooth=False)
    felt = mat("felt", pick(k, (.035, .035, .038), (.26, .25, .24), (.030, .012, .012)), .95, spec=.1)
    lathe([(0, 0), (.1525, 0), (.1525, .0016), (0, .0016)], (C.x, C.y, TOP + .0212), felt, 256)
    RZ = TOP + .0230; LZ = RZ + .0023
    record(k, (C.x, C.y, RZ), radius)
    lathe([(0, 0), (LABEL_R, 0), (LABEL_R, -.0004)], (C.x, C.y, LZ), mat("label", (.5, .5, .5), .65, spec=.25))
    tip = lathe([(.0036, 0), (.0036, .0085), (.0028, .0102), (0, .0112)], (C.x, C.y, LZ), steel, 64)

    # start and stop, big enough to hit without looking, and the tower whose light falls on the studs
    S = Vector((-.196, -.147, TOP))
    box((.042, .042, .002), S + Vector((0, 0, .0006)), dark, .0009, (0, 0, 0)); box((.036, .036, .0085), S + Vector((0, 0, .0045)), satin, .0022, seg=6)
    box((.0125, .0014, .0004), S + Vector((0, 0, .0089)), accent, 0)
    T = Vector((-.206, -.092, TOP))
    lathe([(.0135, 0), (.0135, .0190), (.0120, .0210), (0, .0210)], T, body, 96); lathe([(.0137, 0), (.0137, .0016)], T + Vector((0, 0, .003)), steel, 96)
    to = Vector((C.x - T.x, C.y - T.y)).normalized()
    glow = box((.0012, .0100, .0070), (T.x + to.x * .0136, T.y + to.y * .0136, TOP + .0125), red, .0003, (0, 0, math.atan2(to.y, to.x)))

    # the fader, and the lights that count
    FX, F0, F1 = .204, -.146, .010
    box((.0190, F1 - F0 + .020, .0012), (FX, (F0 + F1) / 2, TOP + .0002), dark, .0005); box((.0030, F1 - F0 + .004, .0010), (FX, (F0 + F1) / 2, TOP + .0009), k.black, 0)
    for q in range(13): box((.0045 if q % 3 else .0075, .0007, .0003), (FX + .0065 - (.0 if q % 3 else .0015), F0 + (F1 - F0) * q / 12, TOP + .0010), satin, 0)
    y = F0 + (F1 - F0) * .56
    box((.0170, .0105, .0085), (FX, y, TOP + .0062), satin, .0018, seg=5); box((.0172, .0012, .0006), (FX, y, TOP + .0105), accent, 0)
    LX, COUNT = .1765, 16
    box((.0125, F1 - F0 + .014, .0012), (LX, (F0 + F1) / 2, TOP + .0002), dark, .0005)
    spot = lambda q: (LX, F0 + (F1 - F0) * q / (COUNT - 1), TOP + .0012)
    for q in range(COUNT): box((.0085, .0060, .0012), spot(q), mat("off", (.10, .045, .020), .4, coat=.4), .0004)
    # a little lamp to find the groove by
    N = Vector((.115, -.146, TOP))
    lathe([(.0075, 0), (.0075, .0012), (.0058, .0022), (.0058, .0300), (.0048, .0315), (0, .0315)], N, steel, 64)
    at = Vector((C.x - N.x, C.y - N.y)).normalized()
    pin = box((.0008, .0042, .0036), (N.x + at.x * .0060, N.y + at.y * .0060, TOP + .0262), white, .0002, (0, 0, math.atan2(at.y, at.x)))

    # the arm: a ring, a scale, a tube bent like an S
    P = Vector((.142, .112, 0)); L = .232; AZ = LZ + .0185
    lathe([(.040, 0), (.040, .0035), (.0385, .005), (.031, .005), (.031, .012), (.0300, .0132), (.0235, .0132), (.0235, AZ - TOP - .012), (.0222, AZ - TOP - .0105), (0, AZ - TOP - .0105)], (P.x, P.y, TOP), satin, 160)
    lathe([(.0312, 0), (.0312, .0028)], (P.x, P.y, TOP + .0072), dark, 160)
    for q in range(40):
        a = 2 * math.pi * q / 40; box((.0008, .0014 if q % 5 else .0030, .0003), (P.x + .0360 * math.cos(a), P.y + .0360 * math.sin(a), TOP + .0051), dark, 0, (0, 0, a - math.pi / 2))
    lathe([(.0080, 0), (.0080, .0075), (.0070, .0088), (0, .0088)], (P.x + .043, P.y - .030, TOP), satin, 64)
    arm = group(k, Matrix.Translation((P.x, P.y, AZ)))
    ring = lathe([(.0165, -.0050), (.0205, -.0050), (.0215, -.0040), (.0215, .0040), (.0205, .0050), (.0165, .0050), (.0155, .0040), (.0155, -.0040), (.0165, -.0050)], (0, 0, 0), steel, 128)
    bend = [(.004, 0, 0), (.030, 0, 0), (.062, .0035, 0), (.092, .0190, 0), (.124, .0270, -.0005), (.154, .0200, -.0015), (.178, .0060, -.0028), (.196, -.0010, -.0035)]
    under(arm, ring, lathe([(0, 0), (.0085, 0), (.0095, .001), (.0095, .012), (.0085, .013), (0, .013)], (0, 0, -.0065), dark, 64), rod(k, .0036, -.040, .008, steel), tube(bend, .0039, steel),
          rod(k, .0195, -.066, -.036, satin), rod(k, .0197, -.0415, -.0385, accent), rod(k, .0170, -.072, -.0655, dark))
    for q in range(36):
        a = 2 * math.pi * q / 36; under(arm, box((.020, .0009, .0009), (-.053, .0196 * math.cos(a), .0196 * math.sin(a)), satin, 0, (0, 0, 0)))
    tilt = math.radians(-20)                      # the head looks along the groove, not along the arm
    head = group(k, Matrix.Translation((.196, -.0010, -.0035)) @ Matrix.Rotation(tilt, 4, "Z")); head.parent = arm
    under(head, rod(k, .0062, -.004, .008, steel), box((.040, .0175, .0026), (.027, 0, -.0010), satin, .0010, seg=4), box((.026, .0125, .0100), (.030, 0, -.0075), accent, .0012),
          tube([(.036, -.008, -.001), (.043, -.018, .0005), (.052, -.024, .0050)], .0011, steel), box((.0018, .0050, .0006), (.0435, 0, -.0122), dark, 0))
    for q in range(3): under(head, lathe([(.0026, 0), (0, 0)], (.017 + q * .0085, 0, .00035), dark, 32))
    tipx = .196 + .0400 * math.cos(tilt); tipy = -.0010 + .0400 * math.sin(tilt)
    under(head, tube([(.0385, 0, -.0125), (.0400, 0, -.0165)], .0006, steel))
    L = math.hypot(tipx, tipy); skew = math.atan2(tipy, tipx)
    towards = math.atan2(C.y - P.y, C.x - P.x)
    out, first, last = (math.degrees(swing(P, C, L, r)) for r in (.202, .1455, .0585))
    a = towards + math.radians(out) - skew        # a clip holds the tube when it is at rest
    R = Vector((P.x + .066 * math.cos(a), P.y + .066 * math.sin(a)))
    lathe([(.0070, 0), (.0070, .003), (.0036, .0042), (.0036, AZ - TOP - .0110), (.0056, AZ - TOP - .0100), (0, AZ - TOP - .0100)], (R.x, R.y, TOP), satin, 64)
    for q in (-1, 1): box((.0070, .0020, .0135), (R.x - q * .0060 * math.sin(a), R.y + q * .0060 * math.cos(a), AZ - .0040), dark, .0007, (0, 0, a))
    lights = group(k, Matrix.Identity(4))
    lamps = [under(lights, box((.0085, .0060, .0012), Vector(spot(q)) + Vector((0, 0, .0002)), lit, .0004)) for q in range(COUNT)]
    for o in (glow, pin, *lamps): o.lightgroup = "room"
    LEAD, FRAMES = 10, 35

    def pose(i):      # quick: up, over, down
        turn = out + (first - out) * ease((i - 1.5) / 6) if i <= LEAD else first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD)
        lift = .5 + 3.6 * min(ease(i / 2.5), 1 - ease((i - 7) / 3)) - .5 * ease((i - 7) / 3) if i < LEAD else 0
        arm.rotation_euler = (0, -math.radians(lift), towards + math.radians(turn) - skew)
        on = 0 if i < 2 else 1 if i <= LEAD else 1 + round((COUNT - 1) * (i - LEAD) / (FRAMES - 1 - LEAD))
        for q, o in enumerate(lamps): o.hide_render = q >= on

    def needle(i):
        a = towards + math.radians(first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD))
        return Vector((P.x + L * math.cos(a), P.y + L * math.sin(a), RZ + .002))
    return Player(FRAMES, LEAD, pose, needle, Matrix.Translation((C.x, C.y, LZ)), radius, LABEL_R, [arm, lights], [tip],
                  [S + Vector((x, y, z)) for x in (-.021, .021) for y in (-.021, .021) for z in (0, .009)], beat=45)


# ---------- a portable, for bedrooms and summer ----------
def suitcase(k):
    lathe, box, tube, mat = k.lathe, k.box, k.tube, k.mat
    hide = grain(k, mat("hide", pick(k, (.115, .014, .016), (.17, .37, .36), (.34, .155, .050)), .50, spec=.4, coat=.12), 620., .55)
    cream = grain(k, mat("cream", pick(k, (.72, .60, .43), (.82, .76, .64), (.60, .47, .32)), .52, spec=.35), 620., .4)
    paint = mat("paint", pick(k, (.70, .58, .42), (.84, .79, .68), (.055, .040, .032)), .30, coat=.5)
    ivory = mat("ivory", (.80, .70, .54), .24, coat=.6, Subsurface_Weight=.25, Subsurface_Scale=.006)
    brass, steel = k.brass, mat("steel", (.74, .73, .71), .18, 1.)
    satinet = mat("lining", pick(k, (.62, .40, .30), (.80, .62, .52), (.30, .075, .050)), .42, spec=.5, Sheen_Weight=.6)
    lit = k.emitter("jewel", (1., .40, .07), pick(k, 2.2, 4., 2.2))
    W2, D2, H = .214, .176, .104
    corners = lambda w, d, y=0: [(-w, y - d), (w, y - d), (w, y + d), (-w, y + d)]
    for x in (-.165, .165):
        for y in (-.125, .125): lathe([(.012, 0), (.013, .001), (.013, .006), (0, .006)], (x, y, 0), k.rubber, 64)
    low = plate(k, corners(W2, D2), .034, .006, .062, hide, bevel=.004); plate(k, corners(W2 - .0006, D2 - .0006), .034, .068, H - .068, cream, bevel=.003)
    piping(k, low, .068, .0021, brass); piping(k, low, .010, .0021, brass); piping(k, low, H, .0036, hide)
    # the loudspeaker behind gold-threaded cloth
    cloth = mat("cloth", pick(k, (.30, .20, .10), (.62, .52, .36), (.10, .065, .035)), .75, spec=.3)
    t, n, b, link = k.nodes(cloth)
    tc, wx, wz, mx, bu = n("ShaderNodeTexCoord"), n("ShaderNodeTexWave", Scale=230.), n("ShaderNodeTexWave", Scale=230.), n("ShaderNodeMath"), n("ShaderNodeBump", Strength=.9, Distance=.0008)
    wx.bands_direction, wz.bands_direction = "X", "Y"; mx.operation = "MULTIPLY"
    for w in (wx, wz): link(tc.outputs["Object"], w.inputs["Vector"])
    link(wx.outputs["Fac"], mx.inputs[0]); link(wz.outputs["Fac"], mx.inputs[1]); link(mx.outputs[0], bu.inputs["Height"]); link(bu.outputs[0], b.inputs["Normal"])
    front = group(k, Matrix.Translation((0, -D2, .037)) @ Matrix.Rotation(math.pi / 2, 4, "X"))
    window = plate(k, corners(.150, .0205), .0200, -.001, .0022, cloth, bevel=.0006); under(front, window, piping(k, window, .0008, .0016, brass))
    for q in range(-4, 5): under(front, box((.0016, .0405, .0016), (q * .030, 0, .0016), brass, .0005, seg=2))
    # latches and the handle it is carried by
    for x in (-.128, .128):
        box((.026, .004, .022), (x, -D2 - .0014, .087), brass, .0014, seg=4); box((.0165, .0040, .0095), (x, -D2 - .0036, .0905), steel, .0014, seg=4)
        lying(lathe([(.0024, 0), (.0024, .0012), (0, .0012)], (x, -D2 - .0034, .0800), k.black, 32), "y")
    for x in (-.052, .052): lying(lathe([(.0085, 0), (.0085, .003), (.0060, .0055), (0, .0055)], (x, -D2, .086), brass, 64), "y")
    tube([(-.052, -D2 - .004, .086), (-.050, -D2 - .017, .084), (-.034, -D2 - .024, .0815), (0, -D2 - .0255, .0805), (.034, -D2 - .024, .0815), (.050, -D2 - .017, .084), (.052, -D2 - .004, .086)], .0058, hide)

    # the lid, padded, leaning back on its stay
    TALL, DEEP = .305, .052
    lid = group(k, Matrix.Translation((0, D2 - .010, H + .003)) @ Matrix.Rotation(math.radians(-13), 4, "X") @ Matrix.Rotation(math.pi / 2, 4, "X"))
    shell = plate(k, corners(W2, TALL / 2, TALL / 2), .034, -DEEP, DEEP, hide, cream, bevel=.003)
    under(lid, shell, piping(k, shell, 0, .0036, hide), piping(k, shell, -DEEP + .003, .0021, brass))
    inner = plate(k, corners(W2 - .013, TALL / 2 - .013, TALL / 2), .024, -.001, .0016, cream, bevel=.0006); under(lid, inner, piping(k, inner, .0016, .0018, brass))
    U, V, GX, GY = 330, 230, W2 - .017, TALL / 2 - .017
    CELL = 2 * GX / 8
    def quilt(x, y):
        a, b_ = (x + y - TALL / 2) / CELL * math.pi, (x - y + TALL / 2) / CELL * math.pi
        e = min(1, max(0, 1 - max(abs(x) / GX, abs(y - TALL / 2) / GY)) * 18)
        rc = .022; dx, dy = max(0, abs(x) - GX + rc), max(0, abs(y - TALL / 2) - GY + rc)
        return .0014 + .0085 * (abs(math.sin(a)) * abs(math.sin(b_))) ** .42 * e ** .5 if math.hypot(dx, dy) <= rc else None
    grid = [[(GX * (2 * i / U - 1), TALL / 2 + GY * (2 * j / V - 1)) for i in range(U + 1)] for j in range(V + 1)]
    ids, verts = {}, []
    for j, row in enumerate(grid):
        for i, (x, y) in enumerate(row):
            z = quilt(x, y)
            if z is not None: ids[i, j] = len(verts); verts.append((x, y, z))
    faces = [tuple(ids[p] for p in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))) for j in range(V) for i in range(U) if all(p in ids for p in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)))]
    me = bpy.data.meshes.new("quilt"); me.from_pydata(verts, [], faces); o = bpy.data.objects.new("quilt", me); k.sc.collection.objects.link(o); under(lid, k.obj(o, satinet) or o)
    for i in range(-8, 9):                        # a button where the seams cross
        for j in range(-8, 9):
            x, y = (i + j) * CELL / 2, (i - j) * CELL / 2 + TALL / 2
            if abs(x) < GX - .012 and abs(y - TALL / 2) < GY - .012: under(lid, lathe([(.0036, 0), (.0034, .0014), (.0020, .0024), (0, .0027)], (x, y, .0014), brass, 32))
    stay = lid.matrix_world @ Vector((W2 - .006, .115, .002))
    tube([(W2 - .006, .030, H + .003), tuple(stay)], .0022, brass)
    for p in ((W2 - .006, .030, H + .003), tuple(stay)): lying(lathe([(.0048, 0), (.0048, .004), (0, .004)], (p[0] - .002, p[1], p[2]), brass, 48))

    # the deck
    plate(k, corners(W2 - .010, D2 - .010), .026, H, .0040, paint, bevel=.0012)
    TOP = H + .004
    C = Vector((-.048, -.006, 0)); radius = .1505
    lathe([(0, 0), (.108, 0), (.110, .002), (.110, .0125), (.1085, .014), (0, .014)], (C.x, C.y, TOP + .003), steel, 192)
    lathe([(.1105, 0), (.1105, .0022)], (C.x, C.y, TOP + .0060), brass, 192)
    lathe([(0, 0), (.1060, 0), (.1060, .0024), (0, .0024)], (C.x, C.y, TOP + .0168), k.rubber, 192)
    RZ = TOP + .0194; LZ = RZ + .0023
    record(k, (C.x, C.y, RZ), radius)
    lathe([(0, 0), (LABEL_R, 0), (LABEL_R, -.0004)], (C.x, C.y, LZ), mat("label", (.5, .5, .5), .65, spec=.25))
    tip = lathe([(.0038, 0), (.0038, .010), (.0030, .012), (0, .0128)], (C.x, C.y, LZ), steel, 64)

    # knobs: the big one switches it on, as they did
    def knob(r, h, at):
        flutes = [(0, h), (0, 0)]
        g = group(k, Matrix.Translation(at))
        under(g, lathe([(r * 1.16, 0), (r * 1.16, .0022), (r * 1.02, .0036), (r, .0040), (r * .93, h - .0016), (r * .84, h), (0, h)], (0, 0, 0), ivory, 96), lathe([(r * .66, 0), (r * .64, .0009), (0, .0009)], (0, 0, h), brass, 64), box((.0016, r * .50, .0007), (0, r * .58, h + .0008), k.black, 0))
        for q in range(28):
            a = 2 * math.pi * q / 28; under(g, box((.0014, .0016, h - .0065), (r * .965 * math.cos(a), r * .965 * math.sin(a), h / 2 + .0012), ivory, .0004, (0, 0, a), seg=2))
        return g
    K = Vector((.158, -.118, TOP))
    volume = knob(.0195, .0165, K); knob(.0120, .0125, (.158, -.066, TOP)).rotation_euler = (0, 0, .7)
    for q in range(11):
        a = math.radians(-130 + 26 * q); lathe([(.0009 + .00006 * q, 0), (0, .0002)], (K.x + .0275 * math.sin(a), K.y + .0275 * math.cos(a), TOP + .0002), brass if not k.BAR else ivory, 24)
    J = Vector((.112, -.143, TOP))
    lathe([(.0072, 0), (.0072, .0016), (.0058, .0028), (.0052, .0028)], J, brass, 64)
    dome = [(.0050, 0), (.0047, .0020), (.0034, .0038), (0, .0046)]
    lathe(dome, J + Vector((0, 0, .0020)), mat("jewel_off", (.22, .070, .012), .12, coat=1.), 48)

    # a moulded arm: one piece, wide at both ends
    P = Vector((.146, .098, 0)); L = .222; AZ = LZ + .0150
    lathe([(.0330, 0), (.0330, .0025), (.0310, .0045), (.0255, .0055), (.0235, .0100), (.0235, AZ - TOP - .0105), (.0220, AZ - TOP - .0090), (0, AZ - TOP - .0090)], (P.x, P.y, TOP), ivory, 128)
    lathe([(.0332, 0), (.0332, .0016)], (P.x, P.y, TOP + .0006), brass, 128)
    arm = group(k, Matrix.Translation((P.x, P.y, AZ)))
    spans = [(-.032, .010, .007, 0), (-.030, .0165, .0098, 0), (-.018, .0205, .0112, 0), (.004, .0205, .0110, 0), (.030, .0150, .0088, 0), (.080, .0100, .0068, .0010), (.130, .0090, .0062, .0010), (.165, .0105, .0068, -.0004), (.188, .0140, .0082, -.0026), (.210, .0150, .0086, -.0042), (.230, .0135, .0078, -.0056), (.2365, .0100, .0055, -.0062), (.2380, .0040, .0022, -.0064)]
    rows = spline([(x, w, h) for x, w, h, _ in spans], 90); drop = spline([(x, z, 0) for x, _, _, z in spans], 90); M2 = 48
    verts = []
    for (x, w, h), d in zip(rows, drop):
        for q in range(M2):
            a = 2 * math.pi * q / M2; c, s_ = math.cos(a), math.sin(a); e = .62
            verts.append((x, math.copysign(abs(c) ** e, c) * w, math.copysign(abs(s_) ** e, s_) * h * (.62 if s_ < 0 else 1) + d.y))
    faces = [(i * M2 + j, i * M2 + (j + 1) % M2, (i + 1) * M2 + (j + 1) % M2, (i + 1) * M2 + j) for i in range(89) for j in range(M2)] + [tuple(range(M2))[::-1], tuple(range(89 * M2, 90 * M2))]
    me = bpy.data.meshes.new("arm"); me.from_pydata(verts, [], faces); o = bpy.data.objects.new("moulding", me); k.sc.collection.objects.link(o); k.obj(o, ivory); under(arm, o)
    under(arm, lathe([(.0085, 0), (.0085, .0018), (.0070, .0030), (0, .0030)], (-.004, 0, .0106), brass, 64), box((.028, .0022, .0012), (.206, 0, .0044), hide, .0005, (0, .07, 0)),
          tube([(.224, -.012, -.004), (.229, -.021, -.0025), (.236, -.026, .0015)], .0016, brass), box((.0150, .0090, .0052), (.2200, 0, -.0112), k.black, .0010), tube([(.2215, 0, -.0125), (L, 0, -.0148)], .0007, steel))
    towards = math.atan2(C.y - P.y, C.x - P.x)
    out, first, last = (math.degrees(swing(P, C, L, r)) for r in (.186, .1455, .0585))
    a = towards + math.radians(out); R = Vector((P.x + .110 * math.cos(a), P.y + .110 * math.sin(a)))
    lathe([(.0088, 0), (.0088, .0025), (.0050, .0040), (.0050, AZ - TOP - .0085), (.0078, AZ - TOP - .0062), (0, AZ - TOP - .0062)], (R.x, R.y, TOP), ivory, 64)
    for q in (-1, 1): box((.0100, .0026, .0135), (R.x - q * .0128 * math.sin(a), R.y + q * .0128 * math.cos(a), AZ - .0025), ivory, .0011, (0, 0, a))
    box((.0100, .0280, .0030), (R.x, R.y, AZ - .0078), ivory, .0011, (0, 0, a))
    glow = group(k, Matrix.Identity(4)); jewel = under(glow, lathe(dome, J + Vector((0, 0, .0022)), lit, 48)); jewel.lightgroup = "room"
    LEAD, FRAMES = 13, 35

    def pose(i):      # the knob clicks round, the jewel lights, then the arm goes
        volume.rotation_euler = (0, 0, math.radians(130 - 150 * ease(i / 4)))
        jewel.hide_render = i < 2
        turn = out + (first - out) * ease((i - 4) / 6) if i <= LEAD else first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD)
        lift = .6 + 4.0 * min(ease((i - 2) / 3), 1 - ease((i - 10) / 3)) - .6 * ease((i - 10) / 3) if i < LEAD else 0
        arm.rotation_euler = (0, -math.radians(lift), towards + math.radians(turn))

    def needle(i):
        a = towards + math.radians(first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD))
        return Vector((P.x + L * math.cos(a), P.y + L * math.sin(a), RZ + .002))
    return Player(FRAMES, LEAD, pose, needle, Matrix.Translation((C.x, C.y, LZ)), radius, LABEL_R, [arm, volume, glow], [tip],
                  [K + Vector((x, y, z)) for x in (-.023, .023) for y in (-.023, .023) for z in (0, .017)], ((-.765, .455), (-.315, .256)), beat=70)


# ---------- no record at all: two panes of glass, two cones, and the words between them ----------
def speaker(k):
    lathe, box, tube, mat = k.lathe, k.box, k.tube, k.mat
    clear, edge, _ = acrylic(k)
    shell = pick(k, k.wood("shell", (.05, .02, .009), (.26, .12, .05), 3., rough=.42, coat=.2), k.wood("shell", (.36, .215, .11), (.66, .47, .29), 3., rough=.5, coat=.1), mat("shell", (.012, .012, .013), .3, coat=.5))
    metal = pick(k, k.brass, k.alu, k.brass); steel = mat("steel", (.70, .70, .71), .20, 1.)
    cone = grain(k, mat("cone", pick(k, (.030, .028, .027), (.62, .57, .48), (.030, .028, .027)), .72, spec=.3), 900, .25, "ShaderNodeTexNoise")
    smoke = mat("smoke", (.010, .010, .012), .12, coat=1.)
    lit = k.emitter("trail", (1., .50, .16), 5.); spark = k.emitter("spark", (1., .62, .30), 16.)

    X = .016; LEFT, RIGHT = X - .282, X + .282
    FY, FZ, BY, TOPZ = -.056, .011, .008, .049           # the front lip, clear of the pile of records, and the edge where the slope ends
    prof = [(FY, 0), (FY, FZ), (BY, TOPZ), (.122, TOPZ), (.122, 0)]; N = len(prof)
    me = bpy.data.meshes.new("base"); me.from_pydata([(x, y, z) for x in (LEFT, RIGHT) for y, z in prof], [], [tuple(range(N)), tuple(range(N, 2 * N))[::-1]] + [(i, N + i, N + (i + 1) % N, (i + 1) % N) for i in range(N)])
    o = bpy.data.objects.new("base", me); k.sc.collection.objects.link(o)
    o.modifiers.new("b", "BEVEL").width = .0045; o.modifiers["b"].segments = 6; o.modifiers["b"].harden_normals = True
    import bmesh; bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bm.to_mesh(me); bm.free()
    k.obj(o, shell)

    # the two panes, let into the base
    HIGH, DEEP, GAP = .384, .0070, .062
    Y0 = .028                                     # the front of the front pane
    for y in (Y0, Y0 + GAP):
        p = plate(k, [(LEFT + .010, .008), (RIGHT - .010, .008), (RIGHT - .010, HIGH), (LEFT + .010, HIGH)], .036, 0, DEEP, clear, edge, .0012)
        p.matrix_world = Matrix.Translation((0, y + DEEP, 0)) @ Matrix.Rotation(math.pi / 2, 4, "X")
    MID = Y0 + (GAP + DEEP) / 2
    for x in (LEFT + .034, RIGHT - .034):         # held apart at the top corners
        lying(lathe([(0, 0), (.0062, 0), (.0066, .0005), (.0066, .0022), (0, .0022)], (x, Y0, HIGH - .024), metal, 64), "y")
        lying(lathe([(0, 0), (.0036, 0), (.0036, GAP - DEEP), (0, GAP - DEEP)], (x, Y0 + GAP, HIGH - .024), metal, 64), "y")
    # light in the gap takes the colours of the cover, left and right
    for a, b, g in ((LEFT + .024, X, "c2"), (X, RIGHT - .024, "c3")):
        bpy.ops.mesh.primitive_plane_add(size=1, location=((a + b) / 2, MID + .006, TOPZ + .0012)); o = bpy.context.object
        o.scale = (b - a, .0030, 1); k.obj(o, k.emitter("led" + g, (1, 1, 1), 9., True), g)
    box((RIGHT - LEFT - .040, .009, .0010), (X, MID + .006, TOPZ + .0004), smoke, .0003)

    # the cones float between the panes, each on two wires, low enough that the words have only the wall behind them
    R, CZ = .054, .121
    face = lambda prof, x, z, y, m, s=160: lying(lathe([(r, -d) for r, d in prof], (x, y, z), m, s), "y")     # d: how far behind the front
    D = Y0 + DEEP + .0006
    for s in (-1, 1):
        x = X + s * (.282 - .010 - .022 - R)
        face([(R - .0085, 0), (R - .0078, -.0000), (R - .0010, 0), (R, .0010), (R, .0055), (R - .0015, .0068), (R - .0085, .0068), (R - .0085, 0)], x, CZ, D, metal, 256)
        torus = [(R - .0130 + .0052 * math.cos(a), .0046 - .0040 * math.sin(a)) for a in [math.pi * q / 16 for q in range(17)]]
        face(torus, x, CZ, D, k.rubber, 256)
        face([(R - .0182, .0046)] + [(R - .0182 - (R - .0330) * t, .0046 + .0165 * t ** .8) for t in [q / 14 for q in range(1, 15)]], x, CZ, D, cone, 256)
        face([(.0150 * math.cos(a), .0205 - .0075 * math.sin(a)) for a in [math.pi / 2 * q / 14 for q in range(15)]], x, CZ, D, metal, 128)
        # behind: the basket, the magnet and its plate
        face([(R - .002, .0066), (.030, .026), (.0290, .0268), (.0295, .0275), (.0305, .0272), (R - .001, .0070)], x, CZ, D, steel, 128)
        face([(0, .026), (.0300, .026), (.0300, .042), (.0285, .0435), (0, .0435)], x, CZ, D, smoke, 128)
        for q in range(6):
            a = math.pi / 6 + q * math.pi / 3
            face([(0, -.0008), (.0017, -.0007), (.0020, 0)], x + (R - .0045) * math.cos(a), CZ + (R - .0045) * math.sin(a), D, steel, 32)
        for dx, m in ((-.008, k.brass), (.008, mat("copper", (.86, .42, .25), .25, 1.))):
            tube([(x + dx, D + .038, CZ - .026), (x + dx * 1.2, D + .040, CZ - .046), (x + dx * 1.5, D + .038, TOPZ - .002)], .0011, m)

    # on the slope: the rail with its light, and a disc the size of a coin that turns with the music
    slope = math.atan2(TOPZ - FZ, BY - FY)
    S = Matrix.Translation((X, (FY + BY) / 2, (FZ + TOPZ) / 2)) @ Matrix.Rotation(slope, 4, "X")
    root = group(k, S); add = lambda *o: under(root, *o)
    START, END, PX = -.246, .160, .222
    add(box((END - START + .022, .0130, .0016), ((START + END) / 2, 0, .0004), smoke, .0006))
    add(box((END - START + .004, .0016, .0004), ((START + END) / 2, 0, .0013), mat("groove", (.10, .095, .09), .5), 0))
    add(lathe([(.0315, 0), (.0315, .0026), (.0303, .0036), (.0290, .0036), (.0286, .0028), (.0286, .0006), (0, .0006)], (PX, 0, 0), metal, 192))
    small = .0278
    disc = add(record(k, (PX, 0, .0008), small))
    LZ = .0008 + .0023; paper = .0196
    add(lathe([(0, 0), (paper, 0), (paper, -.0003)], (PX, 0, LZ), mat("label", (.5, .5, .5), .65, spec=.25)))
    tip = add(lathe([(.0026, 0), (.0026, .0022), (.0019, .0030), (0, .0032)], (PX, 0, LZ), metal, 64))

    bead = under(root, group(k, Matrix.Identity(4))); bead.matrix_parent_inverse = Matrix.Identity(4)
    under(bead, lathe([(.0066, 0), (.0070, .0005), (.0070, .0032), (.0062, .0042), (.0050, .0042), (.0048, .0036)], (0, 0, .0012), metal, 96))
    glow = under(bead, lathe([(.0049 * math.cos(a), .0034 + .0026 * math.sin(a)) for a in [math.pi / 2 * q / 12 for q in range(13)]], (0, 0, .0012), spark, 64))
    cold = under(bead, lathe([(.0049 * math.cos(a), .0034 + .0026 * math.sin(a)) for a in [math.pi / 2 * q / 12 for q in range(13)]], (0, 0, .0012), mat("opal", (.60, .55, .47), .25, coat=.5), 64))
    run = under(bead, box((1, .0019, .0005), (-.5, 0, .0015), lit, 0))    # the part that has been played
    run.data.transform(Matrix.Translation((-.5, 0, 0))); run.location = (0, 0, .0015)
    glow.lightgroup = run.lightgroup = "room"
    LEAD, FRAMES = 3, 64
    along = lambda i: START + (END - START) * max(0, i - LEAD) / (FRAMES - 1 - LEAD)

    def pose(i):
        bead.location = (along(i), 0, 0)
        glow.hide_render, cold.hide_render = i == 0, i > 0
        run.hide_render = i <= LEAD; run.scale = (max(along(i) - START, 1e-4), 1, 1)
    k.vl.update()
    pane = [Vector((x, Y0, z)) for x, z in ((LEFT + .010, HIGH), (RIGHT - .010, HIGH), (RIGHT - .010, TOPZ), (LEFT + .010, TOPZ))]
    wide, mid = .425, .276; high = wide * 460 / 1040
    words = [Vector((X + x * wide / 2, MID, mid + z * high / 2)) for x, z in ((-1, 1), (1, 1), (1, -1), (-1, -1))]
    at = lambda x, y, z=0: root.matrix_world @ Vector((x, y, z))
    return Player(FRAMES, LEAD, pose, lambda i: at(along(i), 0, .0015), root.matrix_world @ Matrix.Translation((PX, 0, LZ)), small, paper, [bead], [tip],
                  [at(PX + x, y) for x in (-.034, .034) for y in (-.034, .034)], beat=26, glass=(pane, words))


# ---------- a small jukebox: a record standing in an arch of light ----------
def jukebox(k):
    lathe, box, tube, mat = k.lathe, k.box, k.tube, k.mat
    shell = pick(k, k.wood("shell", (.045, .012, .006), (.20, .065, .026), 3., axis=(14, 14, 1), rough=.28, coat=.9), mat("shell", (.60, .17, .10), .26, coat=1.), mat("shell", (.012, .012, .013), .22, coat=1.))
    metal = pick(k, k.brass, k.alu, k.brass); steel = mat("steel", (.74, .73, .72), .16, 1.)
    dark = mat("well", (.016, .014, .014), .6); cream = mat("cream", (.78, .70, .56), .34, coat=.3); paper = mat("card", (.72, .67, .56), .7)
    red, ink = mat("stripe", (.45, .05, .03), .6), mat("print", (.05, .045, .045), .7)
    cloth = grain(k, mat("cloth", pick(k, (.30, .17, .07), (.55, .47, .34), (.20, .11, .05)), .9, spec=.1), 1500, .5)
    lit = k.emitter("dial", (1., .55, .18), 3.)

    X, ZC, F, BACK = -.012, .236, -.082, .098        # F: the front of the cabinet
    root = group(k, Matrix.Translation((X, -.012, .009)) @ Matrix.Scale(.86, 4)); add = lambda *o: under(root, *o)

    def line(r, foot, n=72):                     # up one side, over the arch, down the other
        return [(-r, foot)] + [(r * math.cos(a), ZC + r * math.sin(a)) for a in [math.pi - math.pi * q / n for q in range(n + 1)]] + [(r, foot)]

    def arch(ro, ri, y, depth, m, foot=0., inner=None, bevel=.0015):     # a ring of that shape, or all of it
        a = line(ro, foot); N = len(a); me = bpy.data.meshes.new("arch")
        if ri:
            b = line(ri, foot if inner is None else inner); loop = a + b[::-1]
            quads = [(i, i + 1, 2 * N - 2 - i, 2 * N - 1 - i) for i in range(N - 1)]
        else:
            loop, quads = a, [tuple(range(N))]
        M = len(loop)
        me.from_pydata([(x, yy, z) for yy in (y, y + depth) for x, z in loop], [], quads + [tuple(M + i for i in q[::-1]) for q in quads] + [(i, M + i, M + (i + 1) % M, (i + 1) % M) for i in range(M)])
        import bmesh; bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bm.to_mesh(me); bm.free()
        o = bpy.data.objects.new("arch", me); k.sc.collection.objects.link(o); k.obj(o, m)
        be = o.modifiers.new("b", "BEVEL"); be.width = bevel; be.segments = 4; be.harden_normals = True; be.limit_method = "ANGLE"
        return o

    RO, RW = .194, .146                           # the outside, and the window
    SILL = .102
    add(arch(RO, RW, F, BACK - F, shell, bevel=.007), arch(RW + .004, None, BACK - .012, .010, dark))
    add(arch(RW + .0035, RW - .0005, F - .004, .016, metal, SILL - .004, bevel=.0012), arch(RO - .010, RO - .0135, F - .0022, .006, metal, .004, bevel=.0008))
    for s in (-1, 1): add(box((.060, .150, .012), (s * .135, .010, -.004), k.black, .004))
    add(box((2 * RO + .012, .012, .012), (0, F - .003, .006), metal, .003))

    # the tubes: glass with a light in the colour of its corner of the cover, and bubbles in it
    def glowing(name):
        m = k.emitter(name, (1, 1, 1), 1.); t = m.node_tree; em = next(n for n in t.nodes if n.type == "EMISSION"); new, link = t.nodes.new, t.links.new
        tc, vo, ramp, glass, both = new("ShaderNodeTexCoord"), new("ShaderNodeTexVoronoi"), new("ShaderNodeMapRange"), new("ShaderNodeBsdfPrincipled"), new("ShaderNodeAddShader")
        vo.inputs["Scale"].default_value = 210.; vo.inputs["Randomness"].default_value = .9
        for q, v in zip((1, 2, 3, 4), (.18, .42, 1.9, .42)): ramp.inputs[q].default_value = v
        link(tc.outputs["Object"], vo.inputs["Vector"]); link(vo.outputs["Distance"], ramp.inputs[0]); link(ramp.outputs[0], em.inputs[1])
        glass.inputs["Base Color"].default_value = (.60, .57, .52, 1); glass.inputs["Roughness"].default_value = .10; glass.inputs["Coat Weight"].default_value = 1.
        link(em.outputs[0], both.inputs[0]); link(glass.outputs[0], both.inputs[1]); link(both.outputs[0], next(n for n in t.nodes if n.type == "OUTPUT_MATERIAL").inputs[0])
        return m
    RT = (RO - .0135 + RW + .0035) / 2; TY = F - .0045; FOOT = .022
    add(arch(RT + .0135, RT - .0135, F - .0012, .004, steel, FOOT - .006, bevel=.0006))
    def bow(a, b, n=40): return [(RT * math.cos(t), TY, ZC + RT * math.sin(t)) for t in [math.radians(a + (b - a) * q / n) for q in range(n + 1)]]
    for g, pts in (("c2", [(-RT, TY, FOOT), (-RT, TY, (FOOT + ZC) / 2), (-RT, TY, ZC - .006)]), ("c0", bow(177, 93)), ("c1", bow(87, 3)), ("c3", [(RT, TY, FOOT), (RT, TY, (FOOT + ZC) / 2), (RT, TY, ZC - .006)])):
        o = add(tube(pts, .0098, glowing(g + "tube"))); o.lightgroup = g
    for a in (0, 90, 180):                        # the clips that hold them
        q = math.radians(a); add(box((.0290, .0240, .0165), (RT * math.cos(q), TY, ZC + RT * math.sin(q)), metal, .0030, (0, math.pi / 2 - q, 0)))
    for s in (-1, 1): add(lathe([(0, 0), (.0125, 0), (.0132, .001), (.0132, .010), (.0120, .012), (0, .012)], (s * RT, TY, FOOT - .008), metal, 96))

    # the record stands in the middle of the arch; the rest of the evening waits behind it
    C = Vector((0, F + .034, ZC)); radius = .1215; LR = .0420
    face = lambda prof, x, z, y, m, s=192: lying(lathe(prof, (x, y, z), m, s), "y")
    add(face([(0, 0), (.118, 0), (.120, .001), (.120, .006), (.118, .007), (0, .007)], C.x, C.z, C.y + .0070, k.rubber, 256))
    add(face([(0, 0), (.030, 0), (.030, .055), (0, .055)], C.x, C.z, C.y + .062, steel, 128))
    import random; rnd = random.Random(7)
    sleeves = [mat(f"edge{i}", c, .6) for i, c in enumerate(((.50, .42, .28), (.30, .07, .04), (.06, .16, .20), (.42, .28, .10), (.55, .52, .46)))]
    for q in range(-17, 18):                      # edge on, each in its sleeve
        top = ZC - .004 + math.sqrt(max(0, 1 - (q * .0080 / .150) ** 2)) * .118 + rnd.uniform(-.003, .002)
        add(box((.0026 + rnd.random() * .0012, .070, top - SILL), (q * .0080 + rnd.uniform(-.0009, .0009), C.y + .078, (top + SILL) / 2), rnd.choice(sleeves), .0006, (0, rnd.uniform(-.018, .018), 0), 2))
    RY = C.y
    add(record(k, (C.x, RY, C.z), radius, turn=(math.pi / 2, 0, 0)))
    LY = RY - .0023
    add(face([(0, 0), (LR, 0), (LR, -.0004)], C.x, C.z, LY, mat("label", (.5, .5, .5), .65, spec=.25)))
    tip = add(face([(.0110, 0), (.0115, .001), (.0110, .0065), (.0095, .0078), (.0040, .0078), (.0032, .0070), (0, .0070)], C.x, C.z, LY, metal, 128))
    # a strip over it, hidden by the arch, lights the well
    o = box((.170, .010, .003), (0, F + .018, ZC + RW - .010), lit, 0); add(o); o.lightgroup = "room"; o.visible_camera = False
    for y, z, w in ((C.y + .026, SILL + .004, .230), (C.y + .032, ZC + RW - .016, .120)):     # and two behind the record, for the ones that wait
        o = add(box((w, .014, .003), (0, y, z), k.emitter("rack", (1., .58, .24), 9.), 0)); o.lightgroup = "room"; o.visible_camera = o.visible_glossy = False
    add(box((2 * RW, BACK - F - .030, .004), (0, (BACK + F) / 2, SILL - .003), dark, 0))

    # what is on: two rows of titles, and the keys to choose them by
    add(box((2 * RW - .004, .020, SILL - .010), (0, F + .006, (SILL + .006) / 2), shell, .003))
    tilt = math.radians(-24); panel = group(k, Matrix.Translation((0, F - .0125, .066)) @ Matrix.Rotation(tilt, 4, "X")); panel.parent = root; panel.matrix_parent_inverse = Matrix.Identity(4)
    on = lambda *o: under(panel, *o)
    on(box((.284, .0100, .066), (0, .004, 0), metal, .0028), box((.276, .0030, .058), (0, -.0015, 0), dark, .0010))
    for q in range(5):
        for r in range(2):
            x, z = (q - 2) * .0545, .0185 - r * .0190
            on(box((.0505, .0008, .0160), (x, -.0034, z), paper, .0003), box((.0505, .0004, .0016), (x, -.0039, z), red, 0))
            for dz in (.0045, -.0045): on(box((rnd.uniform(.020, .036), .0004, .0015), (x, -.0039, z + dz), ink, 0))
    for q in range(10):
        x = (q - 4.5) * .0236
        on(box((.0190, .0075, .0125), (x, -.0045, -.0195), cream if q != 9 else k.brass, .0026, seg=6))
    add(box((.270, .004, .026), (0, F - .0050, .0235), cloth, .0010), box((.276, .003, .032), (0, F - .0025, .0235), metal, .0010))
    for q in range(23): add(box((.0022, .0060, .026), ((q - 11) * .0119, F - .0080, .0235), metal, .0009, seg=3))

    # the arm hangs from the upper right
    P = Vector((.1235, 0, .0620)) + C; L = .1180; AY = RY - .0165
    add(face([(0, 0), (.0135, 0), (.0135, .010), (.0120, .0115), (0, .0115)], P.x, P.z, RY + .0060, steel, 96), face([(0, 0), (.0042, 0), (.0042, .024), (0, .024)], P.x, P.z, RY + .002, steel, 64))
    arm = under(root, group(k, Matrix.Identity(4))); arm.matrix_parent_inverse = Matrix.Identity(4)
    under(arm, rod(k, .0036, -.020, L - .014, steel), rod(k, .0088, -.0300, -.0180, metal, bevel=.0015), lying(lathe([(0, -.006), (.0078, -.006), (.0084, -.005), (.0084, .0060), (.0074, .0070), (0, .0070)], (0, 0, 0), metal, 96), "y"),
          box((.0300, .0100, .0125), (L - .008, .0010, 0), cream, .0030, seg=6), box((.0110, .0070, .0070), (L - .002, .0070, 0), k.black, .0010), tube([(L, .0090, 0), (L, .0140, 0)], .0006, steel))
    towards = math.atan2(C.z - P.z, C.x - P.x)
    out, first, last = (swing((P.x, P.z), (C.x, C.z), L, r) for r in (.1330, .1165, .0530))
    LEAD, FRAMES = 9, 32

    def pose(i):
        turn = out + (first - out) * ease((i - 1) / 6) if i <= LEAD else first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD)
        arm.location = (P.x, AY - .006 * (1 - ease((i - 6) / 3)), P.z)
        arm.rotation_euler = (0, -(towards + turn), 0)

    def needle(i):
        a = towards + first + (last - first) * (i - LEAD) / (FRAMES - 1 - LEAD)
        return root.matrix_world @ Vector((P.x + L * math.cos(a), RY, P.z + L * math.sin(a)))
    k.vl.update(); fan(k, root)
    plane = root.matrix_world @ Matrix.Translation((C.x, LY, C.z)) @ Matrix.Rotation(math.pi / 2, 4, "X")
    key = panel.matrix_world
    return Player(FRAMES, LEAD, pose, needle, plane, radius, LR, [arm], [tip],
                  [key @ Vector((4.5 * .0236 + x, -.009, -.0195 + z)) for x in (-.0118, .0118) for z in (-.008, .008)], ((-.240, .440), (.185, .252)), beat=60, turn=60 / 78)


BUILD = {"horn": horn, "glass": glass, "upright": upright, "club": club, "suitcase": suitcase, "speaker": speaker, "jukebox": jukebox}
