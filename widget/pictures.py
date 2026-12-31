"""Bakes the widget's pictures with Tonearm's own drawing: pictures.py OUT (first: cargo build --release --example still)

Every room, record player, lamp and album light, as the iPhone's two shapes, with the arm at rest.
The arm on the record is a patch, so its three places cost little. Names: SHAPE-ROOM-PLAYER-LAMP-LIGHT[-PLACE].jpg
"""
import colorsys, os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from PIL import Image, ImageOps

HERE = Path(__file__).resolve().parent
STILL = HERE.parent / "target/release/examples/still"
ROOMS = ["night", "morning", "bar"]
PLAYERS = ["classic", "horn", "glass", "upright", "club", "suitcase"]
# where each arm moves, `crop` in src/scene.rs
ARMS = [(1184, 784, 1936, 1280), (1392, 640, 2016, 1248), (1312, 720, 1920, 1088), (1408, 592, 1840, 1136), (1280, 752, 1888, 1232), (1280, 752, 1888, 1152)]
# light: hue of the cover, or none for grey
LIGHTS = {"red": 0.0, "gold": 0.11, "green": 0.38, "blue": 0.6, "violet": 0.82, "grey": None, "sun": "sun"}
PLACES = {"0": 0.0, "1": 0.5, "2": 1.0}
# the part of the room, and the picture's size in pixels: 3 for each point of the widget
SHAPES = {"tall": ((896, 0, 2008, 1800), (1026, 1661)), "wide": ((80, 0, 1960, 1968), (1026, 1074))}


def cover(hue):
    if hue == "sun":
        return Image.open(HERE.parent / "preview/site/sun.png").convert("RGB")
    tone = lambda x: colorsys.hsv_to_rgb((hue - 0.04 + 0.09 * x) % 1, 0.74, 0.86) if hue is not None else (0.62 + 0.2 * x,) * 3
    strip = Image.new("RGB", (64, 1))
    strip.putdata([tuple(int(c * 255) for c in tone(x / 63)) for x in range(64)])
    return strip.resize((640, 640), Image.BICUBIC)


def part_of(shape, player):
    (x0, y0, x1, y1), size = SHAPES[shape]
    left = 46 if shape == "tall" and PLAYERS[player] == "glass" else 0  # its motor stands beside it
    return (x0 - left, y0, x1 - left, y1), size


def shaped(room, shape, player):
    part, size = part_of(shape, player)
    if part[3] > room.height:  # the desk goes on below the room's edge, as its own mirror image
        more = part[3] - room.height
        tall = Image.new("RGB", (room.width, part[3]))
        tall.paste(room)
        tall.paste(ImageOps.flip(room.crop((0, room.height - more, room.width, room.height))), (0, room.height))
        room = tall
    return room.crop(part).resize(size, Image.LANCZOS)


def patch(shape, player):
    """The arm's part of a shape, on whole points."""
    (x0, y0, x1, _), (w, _) = part_of(shape, player)
    k = w / (x1 - x0) / 3
    a = ARMS[player]
    x, y = int((a[0] - x0) * k) - 1, int((a[1] - y0) * k) - 1
    return x, y, min(int((a[2] - x0) * k) + 2, w // 3) - x, int((a[3] - y0) * k) + 2 - y


def bake(out, scratch, room, player, lamp, light):
    name = f"{ROOMS[room]}-{PLAYERS[player]}-{'on' if lamp else 'off'}-{light}"

    def still(*how):
        to = scratch / f"{name}.png"
        subprocess.run([STILL, scratch / f"{light}-cover.png", to, ROOMS[room], PLAYERS[player], *([] if lamp else ["nolamp"]), *how], check=True, stderr=subprocess.DEVNULL)
        with Image.open(to) as im:
            return im.convert("RGB")

    save = lambda im, to, q: im.save(out / to, quality=q, optimize=True, progressive=True)
    rest = still("rest")
    for shape in SHAPES:
        save(shaped(rest, shape, player), f"{shape}-{name}.jpg", 82)
    for place, at in PLACES.items():
        room_with = still(f"at={at}")
        for shape in SHAPES:
            x, y, w, h = (3 * v for v in patch(shape, player))
            save(shaped(room_with, shape, player).crop((x, y, x + w, y + h)), f"{shape}-{name}-{place}.jpg", 82)
    (scratch / f"{name}.png").unlink()


def main():
    out = Path(sys.argv[1])
    only = sys.argv[2] if len(sys.argv) > 2 else ""
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as s:
        scratch = Path(s)
        for light, hue in LIGHTS.items():
            cover(hue).save(scratch / f"{light}-cover.png")
        jobs = [(r, p, lamp, light) for r in range(3) for p in range(6) for lamp in (True, False) for light in LIGHTS]
        jobs = [j for j in jobs if only in f"{ROOMS[j[0]]}-{PLAYERS[j[1]]}-{'on' if j[2] else 'off'}-{j[3]}"]
        with ThreadPoolExecutor(os.cpu_count()) as pool:
            list(pool.map(lambda j: bake(out, scratch, *j), jobs))
    print("arm patches in points, for widget.js:")
    for shape in SHAPES:
        print(shape, [patch(shape, p) for p in range(6)])


if __name__ == "__main__":
    main()
