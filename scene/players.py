"""The other record players. Each one stands where the first deck stands and brings its own arm, record and frames.

A player is built by a function that gets room.py's helpers as `k` and returns a Player. Frame 0 is at rest, frame
`lead_in` has the needle in the first groove, the last frame has it in the last one. Anything may move in between.
"""
import bpy, math
from dataclasses import dataclass
from mathutils import Vector, Matrix

LABEL_R = .0498
NAMES = ["horn", "glass", "upright"]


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
    beat: int = 60               # milliseconds a frame lasts while the arm comes and goes
    turn: float = 1.8            # seconds for one turn: 33 1/3, or 78 for shellac


def group(k, matrix):
    e = bpy.data.objects.new("group", None); k.sc.collection.objects.link(e); e.matrix_world = matrix
    return e


def under(parent, *objs):
    for o in objs: o.parent = parent
    return objs[0]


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
def glass(k):
    lathe, box, tube, mat = k.lathe, k.box, k.tube, k.mat
    clear = mat("acrylic", pick(k, (.97, .985, .99), (.97, .985, .98), (.93, .95, .97)), .02, Transmission_Weight=1., IOR=1.49)
    t, n, b, link = k.nodes(clear)               # light goes through instead of leaving a black shadow
    out = next(x for x in t.nodes if x.type == "OUTPUT_MATERIAL")
    lp, tr, mx = n("ShaderNodeLightPath"), n("ShaderNodeBsdfTransparent"), n("ShaderNodeMixShader")
    tr.inputs[0].default_value = (.86, .89, .90, 1)
    link(lp.outputs["Is Shadow Ray"], mx.inputs[0]); link(b.outputs[0], mx.inputs[1]); link(tr.outputs[0], mx.inputs[2]); link(mx.outputs[0], out.inputs[0])
    # sawn edges are sanded, so they gather whatever colour is in the room
    edge = mat("edge", pick(k, (.80, .90, .92), (.80, .90, .88), (.62, .74, .78)), .38, coat=.35, Transmission_Weight=.35, IOR=1.2, Subsurface_Weight=.4, Subsurface_Scale=.03)
    sanded = mat("sanded", (.93, .97, .98), .16, coat=.5, Transmission_Weight=.82, IOR=1.12)
    metal = pick(k, k.brass, k.alu, k.brass); steel = mat("steel", (.70, .70, .71), .20, 1.)
    carbon = mat("carbon", (.014, .014, .015), .28, coat=.6)

    def slab(corners, r, z, h, m):               # a plate with round corners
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
        be = o.modifiers.new("b", "BEVEL"); be.width = .0014; be.segments = 3; be.harden_normals = True; be.limit_method = "ANGLE"
        k.obj(o, m); me.materials.append(edge)
        for f in me.polygons: f.material_index = int(abs(f.normal.z) < .5)
        return o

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
    lit = k.emitter("dial", (1., .33, .05), 7.); beam = k.emitter("beam", (1., .46, .12), 90.)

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
    # it faces the viewer, so it needs a light of its own to draw the fan of the grooves; nothing else gets it
    li = bpy.data.lights.new("fan", "AREA"); li.shape = "RECTANGLE"; li.size, li.size_y = .7, .12; li.energy = pick(k, 14, 22, 12); li.color = (.95, .96, 1.)
    fan = bpy.data.objects.new("fan", li); k.sc.collection.objects.link(fan); fan.lightgroup = "room"
    fan.location = (-.80, -2.10, .95); fan.rotation_euler = (Vector((0, 0, .2)) - fan.location).to_track_quat("-Z", "X").to_euler()
    only = bpy.data.collections.new("fan"); fan.light_linking.receiver_collection = only
    for o in root.children_recursive:
        if o.type in {"MESH", "CURVE"}: only.objects.link(o)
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
                  [corner(x, z) for x in (.162, .190) for z in (.262, .342)], ((-.240, .437), (.190, .247)),
                  grip=lambda i: root.matrix_world @ Vector((C.x + FIRST + (LAST - FIRST) * (i - LEAD) / (FRAMES - 1 - LEAD), F - .0165, RAIL)))


BUILD = {"horn": horn, "glass": glass, "upright": upright}
