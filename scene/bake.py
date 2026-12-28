"""Denoises the renders and packs them for the app.

python bake.py room ASSETS NAME RENDERS      a room with the first deck, into ASSETS/NAME
python bake.py player ASSETS ROOM NAME RENDERS   another player for that room, into ASSETS/ROOM/NAME
python bake.py write ASSETS scene.rs         the table the app is built with
Next to the pictures each step leaves a baked.json, which is all that `write` reads.
"""
import sys, json, os, numpy as np, OpenEXR
from PIL import Image, ImageDraw, ImageFilter
from pyoidn import denoise

GAMMA = 2.4                       # 8-bit codes stay dense in the shadows; the app decodes with a table
FULL = ("lamp", "room")           # carry the fine texture; the coloured layers are half size
GROUPS = ["lamp", "room", "c0", "c1", "c2", "c3", "wl", "wr"]


def passes(path):
    out = {}
    for p in OpenEXR.File(path).parts:
        k = p.name().split(".")[-1]
        ch = [np.asarray(c.pixels, np.float32) for c in p.channels.values()]
        out[k] = ch[0] if len(ch) == 1 else np.stack(ch, -1)
    return out


def clean(path):
    p = passes(path)
    c = lambda a: np.ascontiguousarray(a[..., :3])
    alb, nor = c(p["Denoising Albedo"]).clip(0, 1), c(p["Denoising Normal"])
    return {g: denoise(c(p["Combined_" + g]), albedo=alb, normal=nor, hdr=True) for g in GROUPS}


def alpha(path):
    return passes(path)["Combined"][..., 3].clip(0, 1)


rng = np.random.default_rng(1)
def encode(x, m):
    v = (x.clip(0, m) / m) ** (1 / GAMMA) * 255
    return (v + rng.uniform(-.5, .5, v.shape[:2] + (1,))).round().clip(0, 255).astype(np.uint8)


def half(x):
    h, w = x.shape[:2]
    return x.reshape(h // 2, 2, w // 2, 2, 3).mean((1, 3))


def blur(a, r):
    for axis in (0, 1):
        a = np.stack([np.roll(np.pad(a, r, "edge"), k, axis) for k in range(-r, r + 1)]).mean(0)[r:-r, r:-r]
    return a


def bake(src, dst):
    """One room with the first deck."""
    os.makedirs(dst, exist_ok=True)
    geo = json.load(open(f"{src}/geometry.json"))
    base = clean(f"{src}/base.exr")
    parts = {k: [clean(f"{src}/{k}{i:02d}.exr") for i in range(n)] for k, n in (("arm", geo["poses"]), ("pile", len(geo["pile"])))}
    peak = {g: float(min(4., max(np.percentile(l[g], 99.97) for l in [base] + parts["arm"]))) for g in GROUPS}

    def save(a, name, q):
        Image.fromarray(a).save(f"{dst}/{name}.jpg", quality=q, subsampling=0, optimize=True)

    for g in GROUPS:
        save(encode(base[g] if g in FULL else half(base[g]), peak[g]), g, 90)

    # Where a patch changes nothing it repeats the room exactly, so it has no outline.
    # armbase.exr: the armless room the patches were rendered with, if base.exr has been redone since.
    first = clean(f"{src}/armbase.exr") if os.path.exists(f"{src}/armbase.exr") else base
    for k, patches in parts.items():
        x0, y0, x1, y1 = geo["crop" if k == "arm" else "pile_crop"]
        for i, a in enumerate(patches):
            change = sum(np.abs(a[g] - first[g][y0:y1, x0:x1]).max(-1) / peak[g] for g in GROUPS)
            w = np.clip((blur(blur(change, 3), 3) - .012) / .03, 0, 1)[..., None]
            a = {g: base[g][y0:y1, x0:x1] * (1 - w) + a[g] * w for g in GROUPS}
            cov = np.repeat((alpha(f"{src}/{k}mask{i:02d}.exr") * 255).round().astype(np.uint8)[..., None], 3, -1)
            save(strip(a, cov, peak), f"{k}{i:02d}", 86)

    W, H = geo["size"]
    cov = Image.fromarray((alpha(f"{src}/mask.exr") * 255).round().astype(np.uint8))
    save(objects(cov), "mask", 90)
    tip(src, geo, f"{dst}/../spindle.a8")
    note(dst, geo, peak)


def objects(cov):
    """red: objects, green: the soft shadow they drop on the user's own wallpaper"""
    W, H = cov.size
    sh = Image.new("L", (W, H)); sh.paste(cov, (0, W // 160))
    sh = sh.filter(ImageFilter.GaussianBlur(W / 130)).point(lambda v: int(v * .5))
    return np.stack([np.asarray(cov), np.asarray(sh), np.zeros((H, W), np.uint8)], -1)


def tip(src, geo, to):
    x0, y0, x1, y1 = spindle(geo)
    (alpha(f"{src}/spindle.exr")[y0:y1, x0:x1] * 255).round().astype(np.uint8).tofile(to)


def note(dst, geo, peak):
    json.dump({"geo": geo, "peak": [round(peak[g], 5) for g in GROUPS]}, open(f"{dst}/baked.json", "w"))


def strip(light, extra, peak):
    """A patch: the full-size lights and a channel picture, then the coloured lights at half size, two to a row."""
    small = [encode(half(light[g]), peak[g]) for g in GROUPS if g not in FULL]
    return np.concatenate([encode(light[g], peak[g]) for g in FULL] + [extra] + [np.concatenate(small[n:n + 2], 1) for n in range(0, len(small), 2)])


def bake_player(room, src, dst):
    """The part of a room that another player changes, and its moving parts on top of that."""
    os.makedirs(dst, exist_ok=True)
    geo, was = json.load(open(f"{src}/geometry.json")), json.load(open(f"{room}/baked.json"))["peak"]
    x0, y0, x1, y1 = geo["body"]
    W, H = geo["size"]

    def shipped(g):          # the room as the app has it, so that the patch fades into exactly that
        im = Image.open(f"{room}/{g}.jpg")
        f = W // im.width
        im = im.crop((x0 // f, y0 // f, x1 // f, y1 // f)).resize((x1 - x0, y1 - y0), Image.BILINEAR)
        return (np.asarray(im, np.float32) / 255) ** GAMMA * was[GROUPS.index(g)]

    def changed(a, b, low, high):
        d = sum(np.abs(a[g] - b[g]).max(-1) / peak[g] for g in GROUPS)
        return np.clip((blur(blur(d, 3), 3) - low) / (high - low), 0, 1)

    body = clean(f"{src}/base.exr")
    frames = [clean(f"{src}/arm{i:02d}.exr") for i in range(geo["poses"])]
    # what the brightest pixels are worth, so nothing clips but a lamp seen directly
    peak = {g: float(min(4., max(np.percentile(l[g], 99.97) for l in [body] + frames))) for g in GROUPS}
    old = {g: shipped(g) for g in GROUPS}
    w = changed(body, old, .04, .12)[..., None]
    flat = {g: old[g] * (1 - w) + body[g] * w for g in GROUPS}
    whole = np.asarray(Image.open(f"{room}/mask.jpg"))[..., 0].copy()
    whole[y0:y1, x0:x1] = (alpha(f"{src}/mask.exr") * 255).round()
    Image.fromarray(strip(flat, objects(Image.fromarray(whole))[y0:y1, x0:x1], peak)).save(f"{dst}/body.jpg", quality=90, subsampling=0, optimize=True)

    # The label turns above the body, so there an arm patch may only hold the arm itself, not the blank label under it.
    X0, Y0, X1, Y1 = geo["crop"]
    paper = Image.new("L", ((X1 - X0) * 2, (Y1 - Y0) * 2))
    q = [((x * W - X0) * 2, (y * H - Y0) * 2) for x, y in geo["label"]]
    m = square_to_quad(q)
    ImageDraw.Draw(paper).polygon([project(m, .5 + .515 * np.cos(a), .5 + .515 * np.sin(a)) for a in np.linspace(0, 2 * np.pi, 180)], fill=255)
    paper = np.asarray(paper.resize((X1 - X0, Y1 - Y0), Image.BOX), np.float32) / 255
    tx0, ty0, tx1, ty1 = spindle(geo)
    tx0, ty0, tx1, ty1 = max(tx0 - X0, 0), max(ty0 - Y0, 0), max(tx1 - X0, 0), max(ty1 - Y0, 0)
    paper[ty0:ty1, tx0:tx1] = 1
    under = {g: body[g][Y0 - y0:Y1 - y0, X0 - x0:X1 - x0] for g in GROUPS}
    for i, a in enumerate(frames):
        fx0, fy0, fx1, fy1 = geo["per_frame"][i]
        cx0, cy0, cx1, cy1 = max(fx0, X0), max(fy0, Y0), min(fx1, X1), min(fy1, Y1)
        at, cut = np.s_[cy0 - Y0:cy1 - Y0, cx0 - X0:cx1 - X0], np.s_[cy0 - fy0:cy1 - fy0, cx0 - fx0:cx1 - fx0]
        light, solid, only = {g: under[g].copy() for g in GROUPS}, np.zeros((Y1 - Y0, X1 - X0)), np.zeros((Y1 - Y0, X1 - X0))
        for g in GROUPS: light[g][at] = a[g][cut]
        solid[at], only[at] = alpha(f"{src}/armmask{i:02d}.exr")[cut], alpha(f"{src}/armonly{i:02d}.exr")[cut]
        keep = np.maximum(changed(light, under, .025, .07), only) * (1 - paper) + only * paper
        near = np.asarray(Image.fromarray((keep > 0).astype(np.uint8) * 255).filter(ImageFilter.MaxFilter(25)))[..., None] > 0
        light = {g: np.where(near, light[g], light[g][near[..., 0]].mean(0)) for g in GROUPS}   # nobody sees the rest, so it may cost nothing
        extra = (np.stack([np.where(near[..., 0], solid, 0), keep, np.zeros_like(keep)], -1) * 255).round().astype(np.uint8)
        Image.fromarray(strip(light, extra, peak)).save(f"{dst}/arm{i:02d}.jpg", quality=88, subsampling=0, optimize=True)
    tip(src, geo, f"{dst}/spindle.a8")
    note(dst, geo, peak)


def square_to_quad(p):
    A = np.array([[u, v, 1, 0, 0, 0, -u * x, -v * x] for (u, v), (x, y) in zip(((0, 0), (1, 0), (1, 1), (0, 1)), p)]
                 + [[0, 0, 0, u, v, 1, -u * y, -v * y] for (u, v), (x, y) in zip(((0, 0), (1, 0), (1, 1), (0, 1)), p)], float)
    return np.append(np.linalg.solve(A, [x for x, _ in p] + [y for _, y in p]), 1).reshape(3, 3)


def project(m, u, v):
    x, y, w = m @ (u, v, 1); return x / w, y / w


def spindle(geo):
    (a, b), (c, d) = geo["spindle"]
    W, H = geo["size"]
    return int(a * W), int(b * H), int(c * W) + 1, int(d * H) + 1


ROOMS = ["night", "morning", "bar"]
PLAYERS = ["classic", "horn", "glass", "upright"]


def write(assets, rs):
    """scene.rs from what the baked.json files say."""
    baked = lambda room, player: json.load(open(f"{assets}/{room}/{'' if player == 'classic' else player + '/'}baked.json"))
    geo = baked("night", "classic")["geo"]
    W, H = geo["size"]
    q = lambda ps: "[" + ", ".join(f"({p[0] * W:.3f}, {p[1] * H:.3f})" for p in ps) + "]"
    files = lambda fs: "&[" + ", ".join(f'include_bytes!("../assets/{f}.jpg")' for f in fs) + "]"
    ready = [p for p in PLAYERS if p == "classic" or all(os.path.exists(f"{assets}/{n}/{p}/baked.json") for n in ROOMS)]
    each = lambda f: "[\n    " + ",\n    ".join(f(n) for n in ROOMS) + ",\n]"
    arr = lambda fs: files(fs)[1:]
    piles = len(geo["pile"])

    def player(name):
        g = baked("night", name)["geo"]
        first = name == "classic"
        at = lambda n: n if first else f"{n}/{name}"
        return f"""    // {name}
    Machine {{
        body: {"None" if first else f"Some(({g['body']}, [" + ", ".join(f'include_bytes!("../assets/{n}/{name}/body.jpg")' for n in ROOMS) + "]))"},
        peak: {[baked(n, name)["peak"] for n in ROOMS]},
        crop: {g["crop"]},
        lead_in: {g["lead_in"]},
        poses: {g["poses"]},
        arms: [
            {(","+chr(10)+"            ").join(files(f"{at(n)}/arm{i:02d}" for i in range(g["poses"])) for n in ROOMS)},
        ],
        label: {q(g["label"])},
        record: {q(g["hit_record"])},
        paths: &[{", ".join("&[" + ", ".join(f"({x:.4f}, {y:.4f})" for x, y in p) + "]" for p in g["paths"])}],
        beat: {g["beat"]},
        turn: {g["turn"]:.4f},
        switch: {q(g["switch"])},
        lyric: {q(g["lyric"])},
        spindle: {list(spindle(g))},
        spindle_a: include_bytes!("../assets/{'' if first else f'night/{name}/'}spindle.a8"),
    }},
"""
    open(rs, "w").write(f"""// Generated by scene/bake.py. Pixel coordinates in the {W}x{H} room.
use crate::room::Machine;
pub const W: usize = {W};
pub const H: usize = {H};
pub const GAMMA: f32 = {GAMMA};
/// The rooms share one camera and one set of positions. {", ".join(ROOMS)}.
pub const SCENES: usize = {len(ROOMS)};
pub const PILE_CROP: [usize; 4] = {geo["pile_crop"]};
pub const SLEEVE: [(f32, f32); 4] = {q(geo["sleeve"])};
/// Played covers, bottom first, and where each one's lower edge is.
pub const PILE: [[(f32, f32); 4]; {piles}] = [{", ".join(map(q, geo["pile"]))}];
pub const PILE_FOOT: [[(f32, f32); 4]; {piles}] = [{", ".join(map(q, geo["pile_foot"]))}];
/// The size lyrics are drawn at before they are laid on the wall.
pub const LYRIC_SIZE: (usize, usize) = (1040, 460);
pub const LAMP: [(f32, f32); 2] = {q(geo["hit_lamp"])};
pub static LIGHTS: [[&[u8]; {len(GROUPS)}]; SCENES] = {each(lambda n: arr(f"{n}/{g}" for g in GROUPS))};
pub static PILES: [[&[u8]; {piles}]; SCENES] = {each(lambda n: arr(f"{n}/pile{i:02d}" for i in range(piles)))};
pub static MASKS: [&[u8]; SCENES] = {arr(f"{n}/mask" for n in ROOMS)};
pub static MACHINES: [Machine; {len(ready)}] = [
{"".join(map(player, ready))}];
""")


if __name__ == "__main__":
    what, assets, *rest = sys.argv[1:]
    if what == "room": bake(rest[1], f"{assets}/{rest[0]}")
    if what == "player": bake_player(f"{assets}/{rest[0]}", rest[2], f"{assets}/{rest[0]}/{rest[1]}")
    if what == "write": write(assets, rest[0])
