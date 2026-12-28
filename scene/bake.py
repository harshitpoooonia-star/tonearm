"""Denoises the renders and packs them for the app: python bake.py ASSETS scene.rs NAME=RENDERS [NAME=RENDERS ...]
or only the user's things of one room, next to what is there: python bake.py things ASSETS/NAME scene.rs NUMBER RENDERS"""
import sys, json, os, re, numpy as np, OpenEXR
from concurrent.futures import ProcessPoolExecutor
from PIL import Image, ImageFilter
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
    """One room. Returns the brightest value of each light, which its 8-bit codes are scaled to."""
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
            save(np.asarray(strip(a, cov, peak)), f"{k}{i:02d}", 86)

    # red: objects, green: the soft shadow they drop on the user's own wallpaper
    W, H = geo["size"]
    cov = Image.fromarray((alpha(f"{src}/mask.exr") * 255).round().astype(np.uint8))
    sh = Image.new("L", (W, H)); sh.paste(cov, (0, W // 160))
    sh = sh.filter(ImageFilter.GaussianBlur(W / 130)).point(lambda v: int(v * .5))
    save(np.stack([np.asarray(cov), np.asarray(sh), np.zeros((H, W), np.uint8)], -1), "mask", 90)
    x0, y0, x1, y1 = spindle(geo)
    (alpha(f"{src}/spindle.exr")[y0:y1, x0:x1] * 255).round().astype(np.uint8).tofile(f"{dst}/../spindle.a8")
    return [round(peak[g], 5) for g in GROUPS]


def things(dst, rs, scene, src):
    """The last renders in `src` are the places with nothing on them."""
    peak = dict(zip(GROUPS, json.loads(re.search(r"PEAK.*?= (.*);", open(rs).read())[1])[scene]))
    crops = json.loads(re.search(r"PLACE_CROPS.*?= (.*);", open(rs).read())[1])
    light = lambda g, m: (np.asarray(Image.open(f"{dst}/{g}.jpg"), np.float32) / 255) ** GAMMA * m
    room = {g: light(g, peak[g]) for g in GROUPS}
    room = {g: v if g in FULL else v.repeat(2, 0).repeat(2, 1) for g, v in room.items()}
    for place, (x0, y0, x1, y1) in enumerate(crops):
        first = clean(f"{src}/thing{12 + place:02d}.exr")
        for i in range(place, 12, len(crops)):
            if not os.path.exists(f"{src}/thingmask{i:02d}.exr"): continue
            a = clean(f"{src}/thing{i:02d}.exr")
            solid = alpha(f"{src}/thingmask{i:02d}.exr")
            seen = lambda v, g: (np.maximum(v, 0) / peak[g]) ** (1 / GAMMA)     # as the eye does: a dark thing on a dark desk counts too
            change = sum(np.abs(seen(a[g], g) - seen(first[g], g)).max(-1) for g in GROUPS)
            w = np.clip((blur(blur(change, 3), 3) - .02) / .04, 0, 1)[..., None]
            y, x = np.mgrid[y0:y1, x0:x1]          # a long shadow fades out before the patch ends; where the picture ends, it needn't
            W, H = room["lamp"].shape[1], room["lamp"].shape[0]
            edge = np.minimum(np.minimum(x - x0 if x0 else W, x1 - 1 - x if x1 < W else W), y1 - 1 - y if y1 < H else W)
            t = np.clip(edge / 144, 0, 1)[..., None]
            w = np.maximum(w * t * t * (3 - 2 * t), np.clip(blur(solid, 2) * 4, 0, 1)[..., None])
            a = {g: room[g][y0:y1, x0:x1] * (1 - w) + a[g] * w for g in GROUPS}
            cov = np.repeat((solid * 255).round().astype(np.uint8)[..., None], 3, -1)
            strip(a, cov, peak).save(f"{dst}/thing{i:02d}.jpg", quality=86, subsampling=0, optimize=True)


def strip(a, cov, peak):
    """The full-size lights and the coverage, then the coloured ones at half size, two to a row."""
    small = [encode(half(a[g]), peak[g]) for g in GROUPS if g not in FULL]
    pairs = [np.concatenate(small[n:n + 2], 1) for n in range(0, len(small), 2)]
    return Image.fromarray(np.concatenate([encode(a[g], peak[g]) for g in FULL] + [cov] + pairs))


def spindle(geo):
    (a, b), (c, d) = geo["spindle"]
    W, H = geo["size"]
    return int(a * W), int(b * H), int(c * W) + 1, int(d * H) + 1


def write(rs, geo, names, peaks):
    W, H = geo["size"]
    q = lambda ps: "[" + ", ".join(f"({p[0] * W:.3f}, {p[1] * H:.3f})" for p in ps) + "]"
    files = lambda fs: "[" + ", ".join(f'include_bytes!("../assets/{f}.jpg")' for f in fs) + "]"
    each = lambda f: "[\n    " + ",\n    ".join(f(n) for n in names) + ",\n]"
    piles = len(geo["pile"])
    open(rs, "w").write(f"""// Generated by scene/bake.py. Pixel coordinates in the {W}x{H} room.
pub const W: usize = {W};
pub const H: usize = {H};
pub const GAMMA: f32 = {GAMMA};
/// The rooms share one camera and one set of positions. {", ".join(names)}.
pub const SCENES: usize = {len(names)};
pub const PEAK: [[f32; {len(GROUPS)}]; SCENES] = {peaks};
pub const CROP: [usize; 4] = {geo["crop"]};
pub const PILE_CROP: [usize; 4] = {geo["pile_crop"]};
pub const LEAD_IN: usize = {geo["lead_in"]};
pub const POSES: usize = {geo["poses"]};
pub const SLEEVE: [(f32, f32); 4] = {q(geo["sleeve"])};
/// Played covers, bottom first, and where each one's lower edge is.
pub const PILE: [[(f32, f32); 4]; {piles}] = [{", ".join(map(q, geo["pile"]))}];
pub const PILE_FOOT: [[(f32, f32); 4]; {piles}] = [{", ".join(map(q, geo["pile_foot"]))}];
/// Clear wall for the lyrics, and the size they are drawn at before they are laid on it.
pub const LYRIC: [(f32, f32); 4] = {q(geo["lyric"])};
pub const LYRIC_SIZE: (usize, usize) = (1040, 460);
pub const LABEL: [(f32, f32); 4] = {q(geo["label"])};
pub const RECORD: [(f32, f32); 4] = {q(geo["hit_record"])};
pub const LAMP: [(f32, f32); 2] = {q(geo["hit_lamp"])};
pub const SPINDLE: [usize; 4] = {list(spindle(geo))};
pub static LIGHTS: [[&[u8]; {len(GROUPS)}]; SCENES] = {each(lambda n: files(f"{n}/{g}" for g in GROUPS))};
pub static ARMS: [[&[u8]; POSES]; SCENES] = {each(lambda n: files(f"{n}/arm{i:02d}" for i in range(geo["poses"])))};
pub static PILES: [[&[u8]; {piles}]; SCENES] = {each(lambda n: files(f"{n}/pile{i:02d}" for i in range(piles)))};
/// Where the user's things can stand, and what they are: a plant, a mug, books, a camera, each at every place.
pub const PLACE_CROPS: [[usize; 4]; {len(geo["spots"])}] = {geo["spots"]};
pub static THINGS: [[&[u8]; {4 * len(geo["spots"])}]; SCENES] = {each(lambda n: files(f"{n}/thing{i:02d}" for i in range(4 * len(geo["spots"]))))};
pub static MASKS: [&[u8]; SCENES] = {files(f"{n}/mask" for n in names)};
pub static SPINDLE_A: &[u8] = include_bytes!("../assets/spindle.a8");
""")


if __name__ == "__main__" and sys.argv[1] == "things":
    things(sys.argv[2], sys.argv[3], int(sys.argv[4]), sys.argv[5])
elif __name__ == "__main__":
    out, rs = sys.argv[1:3]
    rooms = dict(a.split("=", 1) for a in sys.argv[3:])
    with ProcessPoolExecutor(2) as pool:
        peaks = list(pool.map(bake, rooms.values(), [f"{out}/{n}" for n in rooms]))
    write(rs, json.load(open(f"{next(iter(rooms.values()))}/geometry.json")), list(rooms), peaks)
    print(peaks, "MB", sum(os.path.getsize(os.path.join(d, f)) for d, _, fs in os.walk(out) for f in fs) / 1e6)
