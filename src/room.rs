//! Mixes the baked light layers into finished pictures. Runs once per track, then the app sleeps.
use crate::deck::along;
use crate::light::{Art, Glow, Rgb, srgb_to_linear};
use crate::photo::{self, Photo};
use crate::pics::{Pic, unpack};
use crate::scene::*;
use crate::settings::{HANDWRITTEN, NEON};
use crate::side::DARK;
use crate::wear;
use std::sync::OnceLock;
use zune_jpeg::{JpegDecoder, zune_core::bytestream::ZCursor};

/// Premultiplied BGRA, the format both window systems take without converting.
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub bgra: Vec<u8>,
}

/// A record player: its rooms, its moving arm, and where to click. All of it is baked.
pub struct Machine {
    /// The rooms with it standing there: it shades and colours all of them.
    pub lights: [[Pic; LIGHTS_N]; SCENES],
    pub masks: [Pic; SCENES],
    /// Its arm patches are cut out along the arm. The first deck's are whole pictures of the room around it.
    pub cut: bool,
    /// What the brightest code of each light stands for.
    pub peak: [[f32; LIGHTS_N]; SCENES],
    pub crop: [usize; 4],
    /// The frame with the needle in the first groove.
    pub lead_in: usize,
    pub poses: usize,
    pub arms: [&'static [Pic]; SCENES],
    /// The shape of the arm alone in each frame, for what lies under it on the record.
    pub only: &'static [Pic],
    pub label: Quad,
    pub record: Quad,
    /// Where the needle travels, and where else the arm can be held, in the record's own square.
    pub paths: &'static [&'static [(f32, f32)]],
    /// Milliseconds a frame lasts while the arm comes and goes.
    pub beat: u64,
    /// Seconds the record takes to go round.
    pub turn: f32,
    /// What starts and stops it, besides the record.
    pub switch: [(f32, f32); 2],
    /// Clear wall for the lyrics, or their place in the glass.
    pub lyric: Quad,
    /// It has no record and always shows the words, in its glass. `record` is the glass, and the needle runs along a rail.
    pub glass: bool,
    pub spindle: [usize; 4],
    pub spindle_a: &'static [u8],
}

pub type Quad = [(f32, f32); 4];

impl Machine {
    /// Which pose the arm takes `done` (0..1) of the way through a track.
    pub fn pose_at(&self, done: f32) -> usize {
        self.lead_in + (done.clamp(0.0, 1.0) * (self.poses - 1 - self.lead_in) as f32) as usize
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub player: usize,
    pub scene: usize,
    pub lamp: bool,
    /// Light from the cover: off, soft, natural, vivid.
    pub glow: u8,
    pub playing: bool,
    /// Keep only the objects, for people who like their own wallpaper.
    pub cutout: bool,
    /// The half hour of the day whose light is in the room, counted from 1. 0 for the room's own light.
    pub day: u8,
    /// Steps towards the dark, `0..=DARK`.
    pub dim: u8,
    /// Everything but the record is in the dark.
    pub deep: bool,
    /// What stands at each place on the desk, an option of `settings::PLACES`.
    pub things: [u8; 3],
}

/// What the user has added to the room.
#[derive(Clone, Copy, Default)]
pub struct Own<'a> {
    pub photo: Option<&'a Photo>,
    /// Chalk lines around the record, by how far they are from its middle. The record is 1 across.
    pub chalk: &'a [f32],
}

pub struct Room {
    pub player: usize,
    pub back: Picture,
    pub label: Picture,
    pub spindle: Picture,
    pub mix: Mix,
    pub chalk: Chalk,
    pub ink: Ink,
}

/// Colours for lettering on the wall.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Ink {
    /// Reads on this wall in this light.
    pub plain: [u8; 3],
    /// A tube filled to go with the cover.
    pub neon: [u8; 3],
}

/// How bright the baked lights run in each room.
struct Levels {
    /// Lamp on its own, stepping back for a playing cover, and for a paused one.
    lamp: [f32; 3],
    /// Everything that isn't the lamp or the cover: plain, with cover light, with the lamp off.
    room: [f32; 3],
    cover: f32,
}

const LEVELS: [Levels; SCENES] = [
    Levels { lamp: [1.0, 0.42, 0.7], room: [0.9, 0.9, 1.15], cover: 1.0 },
    Levels { lamp: [0.8, 0.45, 0.6], room: [0.85, 0.55, 0.85], cover: 1.25 },
    Levels { lamp: [1.0, 0.6, 0.8], room: [1.0, 1.0, 1.4], cover: 1.0 },
    Levels { lamp: [1.0, 0.5, 0.75], room: [1.0, 1.0, 1.3], cover: 1.1 },
];

const LIGHTS_N: usize = 8;
pub type Mix = [Rgb; LIGHTS_N];
pub const LABEL_SIZE: usize = 384;

/// Fixed point for summed light: 1.0 is this many steps, which leaves headroom to 5.3.
pub(crate) const UNIT: f32 = 12288.0;

/// What is left of the light on the way to the dark. Even steps to the eye, and never quite black.
fn left(dim: u8) -> f32 {
    (1.0 - 0.7 * dim.min(DARK) as f32 / DARK as f32).powf(2.2)
}

/// The colour and strength of the light outside, by the hour. The same every day of the year.
// shortcut: one sunrise for all seasons and places, ask for a place when someone misses the long evenings
const SKY: [(f32, Rgb); 10] = [
    (0.0, [0.42, 0.55, 0.95]),
    (5.0, [0.42, 0.55, 0.95]),
    (6.5, [1.10, 0.80, 0.85]),
    (8.0, [1.35, 1.15, 0.95]),
    (11.0, [1.50, 1.48, 1.45]),
    (15.0, [1.50, 1.42, 1.30]),
    (17.5, [1.45, 1.05, 0.65]),
    (19.0, [1.05, 0.58, 0.42]),
    (20.5, [0.55, 0.50, 0.78]),
    (24.0, [0.42, 0.55, 0.95]),
];

fn sky(day: u8) -> Rgb {
    let hour = (day as f32 - 0.5) / 2.0;
    let i = SKY.iter().rposition(|k| k.0 <= hour).unwrap_or(0).min(SKY.len() - 2);
    let ((a, from), (b, to)) = (SKY[i], SKY[i + 1]);
    let t = ((hour - a) / (b - a)).clamp(0.0, 1.0);
    std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t)
}

pub fn mix(glow: Option<&Glow>, look: Look) -> Mix {
    let glow = glow.filter(|_| look.glow > 0);
    let l = &LEVELS[look.scene];
    let grey = |v: f32| [v; 3];
    // With a record on, the lamp steps back and lets the cover light the room.
    let lamp = match (look.lamp, glow.is_some(), look.playing) {
        (false, ..) => 0.0,
        (_, true, true) => l.lamp[1],
        (_, true, false) => l.lamp[2],
        _ => l.lamp[0],
    };
    let level = if look.playing { 1.0 } else { 0.4 } * l.cover * [0.0, 0.5, 1.0, 1.6][look.glow as usize];
    let mut m = [grey(0.0); LIGHTS_N];
    m[0] = grey(lamp);
    m[1] = grey(l.room[if !look.lamp { 2 } else { glow.is_some() as usize }]);
    if let Some(g) = glow {
        for i in 0..4 {
            m[2 + i] = g.sleeve[i].map(|v| v * 1.5 * level);
        }
        for i in 0..2 {
            m[6 + i] = g.wall[i].map(|v| v * 0.7 * level);
        }
    }
    if look.day > 0 {
        let sky = sky(look.day);
        (0..3).for_each(|k| m[1][k] *= sky[k]);
    }
    m.map(|c| c.map(|v| v * left(look.dim)))
}

struct Layer {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
}

fn decode(jpeg: &[u8]) -> Layer {
    let mut d = JpegDecoder::new(ZCursor::new(jpeg));
    let rgb = d.decode().expect("baked asset");
    let (w, h) = d.dimensions().expect("baked asset");
    Layer { w, h, rgb }
}

/// A square picture that comes with the app.
pub fn decode_art(jpeg: &[u8]) -> Art {
    let l = decode(jpeg);
    Art { size: l.w, rgb: l.rgb }
}

/// Any picture that comes with the app, solid.
pub fn decode_picture(jpeg: &[u8]) -> Picture {
    let l = decode(jpeg);
    Picture { w: l.w, h: l.h, bgra: l.rgb.as_chunks::<3>().0.iter().flat_map(|p| [p[2], p[1], p[0], 255]).collect() }
}

/// One table per channel: 8-bit code to weighted, fixed-point linear light.
fn tables(peak: f32, weight: Rgb) -> [[u16; 256]; 3] {
    weight.map(|w| std::array::from_fn(|i| ((i as f32 / 255.0).powf(GAMMA) * peak * w * UNIT).min(65535.0) as u16))
}

fn add_full(sum: &mut [u16], src: &[u8], t: &[[u16; 256]; 3]) {
    for (d, s) in sum.as_chunks_mut::<3>().0.iter_mut().zip(src.as_chunks::<3>().0) {
        for k in 0..3 {
            d[k] = d[k].saturating_add(t[k][s[k] as usize]);
        }
    }
}

/// Doubles a half-size layer while adding it. Interpolates light, not codes, so edges don't darken.
fn add_half(sum: &mut [u16], l: &Layer, t: &[[u16; 256]; 3]) {
    let row = |y: usize, out: &mut [u16]| {
        let src = &l.rgb[y * l.w * 3..][..l.w * 3];
        for (o, s) in out.as_chunks_mut::<3>().0.iter_mut().zip(src.as_chunks::<3>().0) {
            *o = std::array::from_fn(|k| t[k][s[k] as usize]);
        }
    };
    let n = l.w * 3;
    let (mut a, mut b, mut v) = (vec![0u16; n], vec![0u16; n], vec![0u32; n + 6]);
    let mut have = (usize::MAX, usize::MAX);
    for (y, line) in sum.chunks_exact_mut(n * 2).enumerate() {
        // pixel centres: each output row leans 3:1 towards its nearest source row
        let near = y / 2;
        let far = if y % 2 == 0 { near.saturating_sub(1) } else { (near + 1).min(l.h - 1) };
        if have != (near, far) {
            row(near, &mut a);
            row(far, &mut b);
            have = (near, far);
        }
        for ((v, a), b) in v[3..].iter_mut().zip(&a).zip(&b) {
            *v = *a as u32 * 3 + *b as u32;
        }
        for k in 0..3 {
            v[k] = v[k + 3];
            v[n + 3 + k] = v[n + k];
        }
        let (d, _) = line.as_chunks_mut::<6>();
        for (x, d) in d.iter_mut().enumerate() {
            let c = &v[x * 3..x * 3 + 9];
            for k in 0..3 {
                d[k] = d[k].saturating_add(((c[k + 3] * 3 + c[k] + 8) >> 4) as u16);
                d[k + 3] = d[k + 3].saturating_add(((c[k + 3] * 3 + c[k + 6] + 8) >> 4) as u16);
            }
        }
    }
}

/// Filmic curve and sRGB in one lookup, 8.8 fixed point so the dither has something to work with.
fn film() -> &'static [u16; 65536] {
    static T: OnceLock<Box<[u16; 65536]>> = OnceLock::new();
    T.get_or_init(|| {
        let v: Vec<u16> = (0..65536)
            .map(|i| {
                let x = i as f32 / UNIT * 1.12;
                let y = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
                let s = if y <= 0.0031308 { y * 12.92 } else { 1.055 * y.powf(1.0 / 2.4) - 0.055 };
                (s * 255.0 * 256.0) as u16
            })
            .collect();
        v.into_boxed_slice().try_into().unwrap()
    })
}

/// Interleaved gradient noise: hides 8-bit steps on the wall without visible grain.
fn dither(x: usize, y: usize) -> u16 {
    let v = 0.06711056 * x as f32 + 0.00583715 * y as f32;
    ((52.982_918 * v.fract()).fract() * 255.0) as u16
}

fn develop(sum: &[u16], w: usize, at: (usize, usize), alpha: impl Fn(usize) -> (u32, u32)) -> Picture {
    let t = film();
    let h = sum.len() / 3 / w;
    let mut bgra = vec![0u8; w * h * 4];
    let noise: Vec<u16> = (0..64 * 64).map(|i| dither(i % 64, i / 64)).collect();
    for (i, (d, s)) in bgra.as_chunks_mut::<4>().0.iter_mut().zip(sum.as_chunks::<3>().0).enumerate() {
        let n = noise[((i / w + at.1) % 64) * 64 + (i % w + at.0) % 64];
        let (solid, a) = alpha(i);
        let c = |v: u16| ((((t[v as usize] + n) >> 8) as u32 * solid + 127) / 255) as u8;
        *d = [c(s[2]), c(s[1]), c(s[0]), a as u8];
    }
    Picture { w, h, bgra }
}

/// Projective map that takes the unit square to `q` (top-left, top-right, bottom-right, bottom-left).
pub fn square_to_quad(q: &[(f32, f32); 4]) -> [f64; 9] {
    let p = q.map(|(x, y)| (x as f64, y as f64));
    let (dx1, dy1) = (p[1].0 - p[2].0, p[1].1 - p[2].1);
    let (dx2, dy2) = (p[3].0 - p[2].0, p[3].1 - p[2].1);
    let (sx, sy) = (p[0].0 - p[1].0 + p[2].0 - p[3].0, p[0].1 - p[1].1 + p[2].1 - p[3].1);
    let det = dx1 * dy2 - dx2 * dy1;
    let g = (sx * dy2 - dx2 * sy) / det;
    let h = (dx1 * sy - sx * dy1) / det;
    [
        p[1].0 - p[0].0 + g * p[1].0, p[3].0 - p[0].0 + h * p[3].0, p[0].0,
        p[1].1 - p[0].1 + g * p[1].1, p[3].1 - p[0].1 + h * p[3].1, p[0].1,
        g, h, 1.0,
    ]
}

pub fn invert(m: &[f64; 9]) -> [f64; 9] {
    let c = |a: usize, b: usize, c: usize, d: usize| m[a] * m[b] - m[c] * m[d];
    [c(4, 8, 5, 7), c(2, 7, 1, 8), c(1, 5, 2, 4), c(5, 6, 3, 8), c(0, 8, 2, 6), c(2, 3, 0, 5), c(3, 7, 4, 6), c(1, 6, 0, 7), c(0, 4, 1, 3)]
}

pub fn project(m: &[f64; 9], x: f64, y: f64) -> (f64, f64) {
    let w = m[6] * x + m[7] * y + m[8];
    ((m[0] * x + m[1] * y + m[2]) / w, (m[3] * x + m[4] * y + m[5]) / w)
}

/// Is a point of the room inside this quad?
pub fn inside(q: &[(f32, f32); 4], x: f64, y: f64) -> bool {
    let (u, v) = project(&invert(&square_to_quad(q)), x, y);
    (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)
}

/// The cover in linear light, box-filtered down until one texel is about one screen pixel.
pub(crate) struct Texture {
    w: usize,
    h: usize,
    px: Vec<Rgb>,
}

impl Texture {
    pub(crate) fn new(w: usize, h: usize, rgb: &[u8], target: usize) -> Self {
        let lut: [f32; 256] = std::array::from_fn(|i| srgb_to_linear(i as u8));
        let f = (w / target).max(1);
        let (nw, nh) = (w / f, h / f);
        let mut px = vec![[0f32; 3]; nw * nh];
        for y in 0..nh * f {
            for x in 0..nw * f {
                let s = &rgb[(y * w + x) * 3..][..3];
                let d = &mut px[y / f * nw + x / f];
                (0..3).for_each(|k| d[k] += lut[s[k] as usize] / (f * f) as f32);
            }
        }
        Texture { w: nw, h: nh, px }
    }

    fn cover(art: &Art, target: usize) -> Self {
        Self::new(art.size, art.size, &art.rgb, target)
    }

    pub(crate) fn at(&self, u: f64, v: f64) -> Rgb {
        let (x, y) = ((u * self.w as f64 - 0.5).clamp(0.0, (self.w - 1) as f64), (v * self.h as f64 - 0.5).clamp(0.0, (self.h - 1) as f64));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
        let p = |x: usize, y: usize| self.px[y * self.w + x];
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
        std::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
    }
}

const SLEEVE_ALBEDO: f32 = 0.4;
const LABEL_ALBEDO: f32 = 0.5;

/// Prints a cover on a blank sleeve, keeping the light that already falls on it.
fn dress(sum: &mut [u16], quad: &[(f32, f32); 4], art: &Art, glow: f32, hidden: impl Fn(f64, f64) -> bool) {
    let back = invert(&square_to_quad(quad));
    let xs = quad.map(|p| p.0);
    let ys = quad.map(|p| p.1);
    let lo = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min).max(0.0) as usize;
    let hi = |v: [f32; 4], m: usize| (v.into_iter().fold(0.0, f32::max) as usize + 2).min(m);
    let tex = Texture::cover(art, hi(xs, W) - lo(xs));
    const SUB: [f64; 2] = [0.25, 0.75];
    for y in lo(ys)..hi(ys, H) {
        for x in lo(xs)..hi(xs, W) {
            if hidden(x as f64 + 0.5, y as f64 + 0.5) {
                continue;
            }
            let (mut c, mut cover) = ([0f32; 3], 0f32);
            for sy in SUB {
                for sx in SUB {
                    let (u, v) = project(&back, x as f64 + sx, y as f64 + sy);
                    if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                        let t = tex.at(u, v);
                        (0..3).for_each(|k| c[k] += t[k] * 0.25);
                        cover += 0.25;
                    }
                }
            }
            if cover > 0.0 {
                let d = &mut sum[(y * W + x) * 3..][..3];
                for k in 0..3 {
                    let lit = d[k] as f32 / SLEEVE_ALBEDO * 0.9 + glow * UNIT;
                    d[k] = (d[k] as f32 * (1.0 - cover) + c[k] * lit).min(65535.0) as u16;
                }
            }
        }
    }
}

fn crop(p: &Picture, r: [usize; 4]) -> Vec<u8> {
    (r[1]..r[3]).flat_map(|y| &p.bgra[(y * p.w + r[0]) * 4..(y * p.w + r[2]) * 4]).copied().collect()
}

/// The paper label: cover art, lit like the platter around it, round, with a hole for the spindle.
fn label(art: Option<&Art>, lit: Rgb) -> Picture {
    let n = LABEL_SIZE;
    let tex = art.map(|a| Texture::cover(a, n));
    let t = film();
    let mut bgra = vec![0u8; n * n * 4];
    for (i, d) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % n) as f64 + 0.5, (i / n) as f64 + 0.5);
        let r = (x - n as f64 / 2.0).hypot(y - n as f64 / 2.0) as f32;
        let edge = n as f32 / 2.0 - 1.0;
        let a = (edge - r + 0.5).clamp(0.0, 1.0) * (r - n as f32 * 0.036 + 0.5).clamp(0.0, 1.0);
        let mut c = match &tex {
            Some(t) => t.at(x / n as f64, y / n as f64),
            // blank pressing: cream paper with one printed bar, so you can still see it turn
            None if (r / edge - 0.72).abs() < 0.03 && x > n as f64 / 2.0 => [0.45, 0.10, 0.05],
            None => [0.62, 0.55, 0.43],
        };
        // pressed ring in the paper
        let ring = (r / edge - 0.60).abs() * n as f32 / 2.0;
        let dent = if ring < 1.5 { 0.82 } else { 1.0 };
        c = std::array::from_fn(|k| c[k] * dent * lit[k]);
        let o = |v: f32| ((t[(v * UNIT).min(65535.0) as usize] >> 8) as f32 * a) as u8;
        *d = [o(c[2]), o(c[1]), o(c[0]), (a * 255.0) as u8];
    }
    Picture { w: n, h: n, bgra }
}

/// A baked patch: summed light, then two channels: coverage, and for a cut-out arm what the
/// patch really changes. Strip layout, top to bottom: lamp, room, channels, then the six coloured lights at half size in
/// pairs.
fn patch(pic: &Pic, peak: &[f32; LIGHTS_N], mix: &Mix, crop: [usize; 4]) -> (Vec<u16>, Vec<[u8; 2]>) {
    let l = decode(&pic.jpeg());
    let (w, h) = (l.w, crop[3] - crop[1]);
    let part = |i: usize| &l.rgb[i * w * h * 3..][..w * h * 3];
    let mut sum = vec![0u16; w * h * 3];
    for (i, m) in mix.iter().enumerate().filter(|(_, m)| m.iter().any(|v| *v > 0.0)) {
        let t = tables(peak[i], *m);
        if i < 2 {
            add_full(&mut sum, part(i), &t);
            continue;
        }
        let (row, left) = ((i - 2) / 2 * h / 2 + 3 * h, (i - 2) % 2 * w / 2);
        let rgb = (row..row + h / 2).flat_map(|y| &l.rgb[(y * w + left) * 3..][..w / 2 * 3]).copied().collect();
        add_half(&mut sum, &Layer { w: w / 2, h: h / 2, rgb }, &t);
    }
    (sum, part(2).as_chunks::<3>().0.iter().map(|c| [c[0], c[1]]).collect())
}

/// 0 at the border of a patch, 255 a few pixels in, so no patch shows a seam.
fn feather(x: usize, y: usize, w: usize, h: usize) -> u32 {
    let soft = (W / 160).max(4);
    (x.min(y).min(w - 1 - x).min(h - 1 - y).min(soft) * 255 / soft) as u32
}

fn cut(sum: &[u16], r: [usize; 4]) -> Vec<u16> {
    (r[1]..r[3]).flat_map(|y| &sum[(y * W + r[0]) * 3..(y * W + r[2]) * 3]).copied().collect()
}

/// The light around each place that has something on it, before anything stood there.
fn before(sum: &[u16], look: Look) -> Vec<Vec<u16>> {
    PLACE_CROPS.iter().zip(look.things).filter(|t| t.1 > 0).map(|(c, _)| cut(sum, *c)).collect()
}

/// Puts the user's things on the desk. `bare` is from `before`, of the room with the first deck, and `deck` is what stood
/// there, for a room with another player. Returns their coverage. Around a thing only the change it makes counts, since
/// its shadow may fall on the next one or on the pile.
fn lay_things(sum: &mut [u16], look: Look, mix: &Mix, bare: &[Vec<u16>], deck: Option<&Layer>) -> Vec<([usize; 4], Vec<u8>)> {
    // In the first deck's deep shadow a share of next to nothing is noise, which a desk that is lit there would show.
    let least = if deck.is_some() { 64 } else { 0 };
    let put = |((place, thing), bare): ((usize, u8), &Vec<u16>)| {
        let crop = PLACE_CROPS[place];
        let [x0, y0, x1, _] = crop;
        let w = x1 - x0;
        let (light, cover) = patch(&THINGS[look.scene][(thing as usize - 1) * PLACE_CROPS.len() + place], &MACHINES[0].peak[look.scene], mix, crop);
        let cover: Vec<u8> = cover.iter().map(|c| c[0]).collect();
        for (i, ((s, b), c)) in light.as_chunks::<3>().0.iter().zip(bare.as_chunks::<3>().0).zip(&cover).enumerate() {
            let at = ((y0 + i / w) * W + x0 + i % w) * 3;
            let d = &mut sum[at..][..3];
            let desk = deck.map_or(255, |deck| bare_desk(deck, at));
            for k in 0..3 {
                let (new, old, c) = (s[k] as u32, b[k].max(1) as u32, *c as u32);
                let around = (d[k] as u64 * (new + least) as u64 / (old + least) as u64).min(65535) as u32;
                let around = (around * desk + d[k] as u32 * (255 - desk)) / 255;
                d[k] = ((around * (255 - c) + new * c) / 255) as u16;
            }
        }
        (crop, cover)
    };
    look.things.into_iter().enumerate().filter(|t| t.1 > 0).zip(bare).map(put).collect()
}

/// Leaves only the record in the light. `at` is where this part of the room begins.
fn darken(sum: &mut [u16], w: usize, at: (usize, usize), record: &Quad) {
    const LEFT: f32 = 0.04;
    let m = square_to_quad(record);
    let (cx, cy) = project(&m, 0.5, 0.5);
    let (rx, ry) = ((record[2].0 - record[3].0) / 2.0, (record[3].1 - record[0].1) / 2.0);
    for (i, d) in sum.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let (x, y) = ((i % w + at.0) as f32 - cx as f32, (i / w + at.1) as f32 - cy as f32);
        let t = (((x / rx).hypot(y / ry) - 1.05) / 0.85).clamp(0.0, 1.0);
        if t > 0.0 {
            let k = LEFT + (1.0 - LEFT) * (1.0 - t * t * (3.0 - 2.0 * t));
            *d = d.map(|v| (v as f32 * k) as u16);
        }
    }
}

/// The light on the record's label: the average of the blank one, away from the spindle.
fn on_label(sum: &[u16], label: &Quad) -> Rgb {
    let to = square_to_quad(label);
    let mut lit = [0f32; 3];
    for i in 0..16 {
        let (s, c) = (i as f64 * std::f64::consts::TAU / 16.0).sin_cos();
        let (x, y) = project(&to, 0.5 + 0.35 * c, 0.5 + 0.35 * s);
        let p = (y as usize * W + x as usize) * 3;
        (0..3).for_each(|k| lit[k] += sum[p + k] as f32 / UNIT / 16.0 / LABEL_ALBEDO);
    }
    lit
}

/// The chalk lines on a record, ready to be drawn into the room and around the arm at any place.
#[derive(Clone, Default)]
pub struct Chalk {
    lit: Rgb,
    /// Which pixel of the room, how much chalk, and how bright the record is there without the arm.
    specks: Vec<([usize; 2], f32, f32)>,
}

fn light_of(sum: &[u16], i: usize) -> f32 {
    sum[i..i + 3].iter().map(|v| *v as f32).sum()
}

/// `sum` is the room without the arm.
fn chalk(sum: &[u16], p: &Machine, lit: Rgb, rings: &[f32]) -> Chalk {
    const HALF: f32 = 0.0032;
    let mut specks = vec![];
    let to = square_to_quad(&p.record);
    let back = invert(&to);
    // the record, or the rail below the glass
    let (top, bottom) = if p.glass { (p.paths[0][0].1 - 0.022, p.paths[0][0].1 + 0.022) } else { (0.0, 1.0) };
    let place = [(0.0, top), (1.0, top), (1.0, bottom), (0.0, bottom)].map(|(u, v)| project(&to, u as f64, v as f64));
    let across = |f: fn(f64, f64) -> f64| (place.iter().map(|p| p.0).reduce(f).unwrap() as usize, place.iter().map(|p| p.1).reduce(f).unwrap() as usize);
    let ((x0, y0), (x1, y1)) = (across(f64::min), across(f64::max));
    for y in y0..y1 {
        for x in x0..x1 {
            let mut a = 0.0;
            // the record lies flat, so a line is thinnest from top to bottom
            for (sx, sy) in (0..8).map(|n| (0.25 + 0.5 * (n % 2) as f64, 0.125 + 0.25 * (n / 2) as f64)) {
                let (u, v) = project(&back, x as f64 + sx, y as f64 + sy);
                let (dx, dy) = ((u - 0.5) as f32, (v - 0.5) as f32);
                let r = along(p, u, v);
                if p.glass && !(top..bottom).contains(&(v as f32)) {
                    continue;
                }
                let Some(off) = rings.iter().map(|m| (m - r).abs()).min_by(f32::total_cmp).filter(|d| *d < HALF * 1.3) else { continue };
                // a hand on a turning record: the line is a little uneven, and the grooves show through it
                let around = dy.atan2(dx);
                let wide = HALF * (0.75 + 0.5 * wear::noise(3, around * 9.0, r * 40.0, 1.0));
                let grain = (0.35 + 0.9 * wear::noise(5, around * 32.0, r * 500.0, 1.0)).min(1.0);
                a += ((wide - off) / HALF * 2.5 + 0.5).clamp(0.0, 1.0) * grain * 0.9 / 8.0;
            }
            if a > 0.0 {
                specks.push(([x, y], a, light_of(sum, (y * W + x) * 3)));
            }
        }
    }
    Chalk { lit, specks }
}

impl Chalk {
    /// Into this part of the room, under the arm if that has this shape there.
    fn draw(&self, sum: &mut [u16], [x0, y0, x1, y1]: [usize; 4], arm: Option<&Layer>) {
        for &([x, y], a, then) in self.specks.iter().filter(|s| (x0..x1).contains(&s.0[0]) && (y0..y1).contains(&s.0[1])) {
            let i = ((y - y0) * (x1 - x0) + x - x0) * 3;
            let free = arm.map_or(1.0, |l| 1.0 - l.rgb[i] as f32 / 255.0);
            // the arm's shadow falls on the chalk too
            let shade = ((light_of(sum, i) + 0.004 * UNIT) / (then + 0.004 * UNIT) / 0.8).clamp(0.35, 1.0);
            let a = a * free;
            (0..3).for_each(|k| sum[i + k] = (sum[i + k] as f32 * (1.0 - a) + 0.62 * self.lit[k] * shade * UNIT * a).min(65535.0) as u16);
        }
    }
}

/// How far (0..255) the desk is clear at this value of the room, where `deck` stood when a patch was baked. The baked
/// shade says nothing where the first deck stood, and its mask's soft shadow fades the shade out there.
fn bare_desk(deck: &Layer, at: usize) -> u32 {
    255 - deck.rgb[at].max(deck.rgb[at + 1].saturating_mul(2)) as u32
}

/// Lays the played records on the desk, bottom first. Returns their coverage. `bare` is the room the pile was baked in
/// and what stood there, for a room with another player.
fn lay_pile(sum: &mut [u16], pile: &[&Art], scene: usize, mix: &Mix, bare: Option<(&[u16], &Layer)>) -> Vec<[u8; 2]> {
    let [x0, y0, x1, y1] = PILE_CROP;
    let (w, h) = (x1 - x0, y1 - y0);
    let (light, mut cover) = patch(&PILES[scene][pile.len() - 1], &MACHINES[0].peak[scene], mix, PILE_CROP);
    for (i, s) in light.as_chunks::<3>().0.iter().enumerate() {
        let a = feather(i % w, i / w, w, h) as i64;
        let d = &mut sum[((y0 + i / w) * W + x0 + i % w) * 3..][..3];
        let mut desk = 0;
        if let Some((_, deck)) = bare {
            let at = ((y0 + i / w) * W + x0 + i % w) * 3;
            cover[i][0] = cover[i][0].saturating_sub(deck.rgb[at]);
            desk = bare_desk(deck, at) as i64;
        }
        let solid = cover[i][0] as i64;
        for k in 0..3 {
            let (now, s) = (d[k] as i64, s[k] as i64);
            // Round the sleeves the desk loses the same share of its light, whatever stands there. A difference would
            // carry the compression's noise in the lamp's bright reflection onto the dark cover on top of it.
            let s = bare.map_or(s, |(b, _)| {
                let shaded = now * (s + 64) / (b[i * 3 + k] as i64 + 64);
                (s * solid + (now + (shaded - now) * desk / 255) * (255 - solid)) / 255
            });
            d[k] = (now + (s - now) * a / 255).clamp(0, 65535) as u16;
        }
    }
    // A record is hidden by the ones above it, including the thin edge below their covers.
    let above: Vec<[f64; 9]> = PILE.iter().zip(PILE_FOOT.iter()).take(pile.len()).flat_map(|(a, b)| [a, b]).map(|q| invert(&square_to_quad(q))).collect();
    for (i, art) in pile.iter().enumerate() {
        dress(sum, &PILE[i], art, 0.0, |x, y| {
            above[(i + 1) * 2..].iter().any(|m| {
                let (u, v) = project(m, x, y);
                (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)
            })
        });
    }
    cover
}

/// Light lettering on a dark wall, dark on a bright one, tinted by the light that is on it.
fn ink(sum: &[u16], wall: &Quad, cutout: bool) -> [u8; 3] {
    let m = square_to_quad(wall);
    let mut c = [0f32; 3];
    for i in 0..64 {
        let (x, y) = project(&m, (i % 8) as f64 / 8.0 + 0.06, (i / 8) as f64 / 8.0 + 0.06);
        let p = (y as usize * W + x as usize) * 3;
        (0..3).for_each(|k| c[k] += sum[p + k] as f32 / UNIT / 64.0);
    }
    let shown = |c: [f32; 3]| c.map(|v| (film()[(v * UNIT).min(65535.0) as usize] >> 8) as u8);
    let l = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(1e-4);
    let (light, dark) = (shown(c.map(|v| 0.75 + 0.45 * v / l)), shown(c.map(|v| v / l * 0.008)));
    let wall = shown(c);
    if cutout || contrast(light, wall) >= contrast(dark, wall) { light } else { dark }
}

/// The strongest colour the cover throws on the wall, made pure, or the red every sign painter starts with.
fn neon(glow: Option<&Glow>, dim: u8) -> [u8; 3] {
    let pure = |c: Rgb| {
        let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        (hi - lo, c.map(|v| (v - lo * 0.8) / (hi - lo * 0.8).max(1e-4)))
    };
    let best = glow.into_iter().flat_map(|g| g.wall).map(pure).filter(|c| c.0 > 0.08).max_by(|a, b| a.0.total_cmp(&b.0));
    best.map_or([1.0, 0.16, 0.08], |c| c.1).map(|v| ((v.max(0.03) * left(dim)).powf(1.0 / 2.4) * 255.0) as u8)
}

/// How well two colours read on each other, from 1 to 21, as WCAG defines it.
fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let l = |c: [u8; 3]| {
        let c = c.map(|v| (v as f32 / 255.0).powf(2.2));
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] + 0.05
    };
    l(a).max(l(b)) / l(a).min(l(b))
}

/// `pile` holds the played covers, bottom first, at most as many as there are baked stages.
/// `sharp` is a finer picture of the same cover for the sleeve; everything else uses `art`.
pub fn render_room(art: Option<&Art>, sharp: Option<&Art>, glow: Option<&Glow>, look: Look, pile: &[&Art], own: &Own) -> Room {
    let mix = mix(glow, look);
    let p = &MACHINES[look.player];
    let things = look.things.iter().enumerate().filter(|t| *t.1 > 0).map(|(place, t)| &THINGS[look.scene][(*t as usize - 1) * PLACE_CROPS.len() + place]);
    unpack(things.chain((!pile.is_empty()).then(|| &PILES[look.scene][pile.len() - 1])).chain(look.cutout.then(|| &p.masks[look.scene])));
    let lit = |p: &Machine| {
        let mut sum = vec![0u16; W * H * 3];
        unpack(p.lights[look.scene].iter().zip(&mix).filter(|(_, w)| w.iter().any(|v| *v > 0.0)).map(|l| l.0));
        for (i, w) in mix.iter().enumerate().filter(|(_, w)| w.iter().any(|v| *v > 0.0)) {
            let l = decode(&p.lights[look.scene][i].jpeg());
            let t = tables(p.peak[look.scene][i], *w);
            if l.w == W { add_full(&mut sum, &l.rgb, &t) } else { add_half(&mut sum, &l, &t) }
        }
        sum
    };
    // the pile and the user's things were baked with the first deck there
    let first = (look.player > 0 && (!pile.is_empty() || look.things != [0; 3])).then(|| {
        let sum = lit(&MACHINES[0]);
        (cut(&sum, PILE_CROP), before(&sum, look), decode(&MACHINES[0].masks[look.scene].jpeg()))
    });
    let mut sum = lit(p);
    let bare = if first.is_some() { vec![] } else { before(&sum, look) };
    if let Some(p) = own.photo.filter(|_| !look.cutout) {
        photo::hang(&mut sum, p, look.scene);
    }
    if let Some(a) = sharp.or(art) {
        let self_lit = match (look.glow > 0, look.playing) {
            (true, true) => 0.27,
            (true, false) => 0.2,
            _ => 0.12,
        } * left(look.dim);
        dress(&mut sum, &SLEEVE, a, self_lit, |_, _| false);
    }
    let pile_cover = (!pile.is_empty()).then(|| lay_pile(&mut sum, pile, look.scene, &mix, first.as_ref().map(|(b, _, deck)| (&b[..], deck))));
    let things = lay_things(&mut sum, look, &mix, first.as_ref().map_or(&bare, |f| &f.1), first.as_ref().map(|f| &f.2));
    drop((bare, first));
    if look.deep {
        darken(&mut sum, W, (0, 0), &p.record);
    }
    let lit = on_label(&sum, &p.label);
    let chalk = if own.chalk.is_empty() { Chalk::default() } else { chalk(&sum, p, lit, own.chalk) };
    chalk.draw(&mut sum, [0, 0, W, H], None);
    let mask = look.cutout.then(|| {
        let mut m = decode(&p.masks[look.scene].jpeg());
        for ([x0, y0, x1, y1], cover) in &things {
            // the soft shadow that scene/bake.py gives everything else
            let (w, h, r) = (x1 - x0, y1 - y0, W / 100);
            let soft = blur(&blur(cover, (w, h), r), (w, h), r);
            for i in 0..w * (h - W / 160) {
                let shade = &mut m.rgb[((y0 + W / 160 + i / w) * W + x0 + i % w) * 3 + 1];
                *shade = (*shade).max(soft[i] / 2);
            }
        }
        for ([x0, y0, x1, _], cover) in pile_cover.map(|c| (PILE_CROP, c.iter().map(|c| c[0]).collect())).into_iter().chain(things) {
            for (i, c) in cover.iter().enumerate() {
                let solid = &mut m.rgb[((y0 + i / (x1 - x0)) * W + x0 + i % (x1 - x0)) * 3];
                *solid = (*solid).max(*c);
            }
        }
        m
    });
    let back = match &mask {
        None => develop(&sum, W, (0, 0), |_| (255, 255)),
        Some(m) => develop(&sum, W, (0, 0), |i| {
            let (solid, shadow) = (m.rgb[i * 3] as u32, m.rgb[i * 3 + 1] as u32);
            (solid, solid + shadow * (255 - solid) / 255)
        }),
    };
    let mut tip = crop(&back, p.spindle);
    for (c, a) in tip.as_chunks_mut::<4>().0.iter_mut().zip(p.spindle_a) {
        *c = c.map(|v| (v as u32 * *a as u32 / 255) as u8);
        c[3] = *a;
    }
    let spindle = Picture { w: p.spindle[2] - p.spindle[0], h: p.spindle[3] - p.spindle[1], bgra: tip };
    Room { player: look.player, back, label: label(art, lit), spindle, mix, chalk, ink: Ink { plain: ink(&sum, &p.lyric, look.cutout), neon: neon(glow, look.dim) } }
}

/// Box blur, `r` pixels each way.
fn blur(cover: &[u8], (w, h): (usize, usize), r: usize) -> Vec<u8> {
    let (mut wide, mut soft) = (cover.to_vec(), vec![0u8; w * h]);
    for (step, len, lines) in [(1, w, h), (w, h, w)] {
        let across = if step == 1 { w } else { 1 };
        for l in 0..lines {
            let at = |i: usize| l * across + i * step;
            let mut run: u32 = (0..r).map(|i| wide[at(i)] as u32).sum();
            for i in 0..len {
                run += if i + r < len { wide[at(i + r)] as u32 } else { 0 };
                soft[at(i)] = (run / (2 * r as u32 + 1)) as u8;
                run -= if i >= r { wide[at(i - r)] as u32 } else { 0 };
            }
        }
        wide.copy_from_slice(&soft);
    }
    soft
}

/// Colours drawn lettering. Over the user's own wallpaper it gets a soft dark halo, so it reads on anything.
pub fn letter(cover: &[u8], ink: &Ink, style: u8, halo: bool) -> Picture {
    let (w, h) = LYRIC_SIZE;
    let mut bgra = vec![0u8; w * h * 4];
    let soft = if halo { blur(cover, LYRIC_SIZE, 7) } else { vec![0; w * h] };
    if style == NEON {
        // Glass tubes: nearly white inside, and light with no body around them, which the window system adds to the wall.
        let (near, far) = (blur(&blur(cover, LYRIC_SIZE, 3), LYRIC_SIZE, 5), blur(&blur(cover, LYRIC_SIZE, 18), LYRIC_SIZE, 26));
        let tube = ink.neon.map(|v| 255.0 - (255.0 - v as f32) * 0.28);
        for (i, d) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let edge = (x.min(w - 1 - x).min(y).min(h - 1 - y) as f32 / 40.0).min(1.0);
            let a = cover[i] as f32 / 255.0;
            let light = (near[i] as f32 / 255.0 * 0.75 + far[i] as f32 / 255.0 * 1.1) * edge * (1.0 - a);
            let c = |k: usize| (tube[k] * a + ink.neon[k] as f32 * light).min(255.0) as u8;
            let under = (soft[i] as f32 * 2.0).min(150.0) * (1.0 - a);
            *d = [c(2), c(1), c(0), (a * 255.0 + under) as u8];
        }
        return Picture { w, h, bgra };
    }
    for (i, d) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if cover[i] | soft[i] > 0 {
            // chalk leaves out the deeper pores of the wall
            let pores = if style == HANDWRITTEN { (0.45 + 1.1 * wear::noise(7, (i % w) as f32, (i / w) as f32, 0.45)).min(1.0) } else { 1.0 };
            let a = (cover[i] as f32 * pores) as u32 * 235 / 255;
            let under = (soft[i] as u32 * 2).min(150) * (255 - a) / 255;
            *d = [ink.plain[2], ink.plain[1], ink.plain[0], 255].map(|v| (v as u32 * a / 255) as u8);
            d[3] = (a + under) as u8;
        }
    }
    Picture { w, h, bgra }
}

/// The tonearm over its patch of the room. It lies above the label, so it leaves that out.
pub fn render_arm(pose: usize, mix: &Mix, look: Look, chalk: &Chalk) -> Picture {
    let p = &MACHINES[look.player];
    let (mut sum, cover) = patch(&p.arms[look.scene][pose.min(p.poses - 1)], &p.peak[look.scene], mix, p.crop);
    let (w, h) = (p.crop[2] - p.crop[0], p.crop[3] - p.crop[1]);
    if !chalk.specks.is_empty() {
        chalk.draw(&mut sum, p.crop, Some(&decode(&p.only[pose.min(p.poses - 1)].jpeg())));
    }
    if look.deep {
        darken(&mut sum, w, (p.crop[0], p.crop[1]), &p.record);
    }
    let label = invert(&square_to_quad(&p.label));
    let (top, bottom) = (p.label[0].1 as usize - 8, p.label[2].1 as usize + 8);
    develop(&sum, w, (p.crop[0], p.crop[1]), |i| {
        let mut a = feather(i % w, i / w, w, h);
        let y = p.crop[1] + i / w;
        if p.cut {
            a = a * cover[i][1] as u32 / 255;
        } else if (top..bottom).contains(&y) {
            // the first deck's patches hold everything around the arm, the blank label too
            let (u, v) = project(&label, (p.crop[0] + i % w) as f64 + 0.5, y as f64 + 0.5);
            a = if (u - 0.5).hypot(v - 0.5) < 0.51 { 0 } else { a };
        }
        let a = if look.cutout { a * cover[i][0] as u32 / 255 } else { a };
        (a, a)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Look = Look { player: 0, scene: 0, lamp: true, glow: 2, playing: true, cutout: false, day: 0, dim: 0, deep: false, things: [0; 3] };

    fn flat(rgb: [u8; 3]) -> Art {
        Art { size: 64, rgb: rgb.repeat(64 * 64) }
    }

    fn mean(p: &Picture, r: [usize; 4]) -> [f32; 3] {
        let c = crop(p, r);
        let n = (c.len() / 4) as f32;
        std::array::from_fn(|k| c.iter().skip(2 - k).step_by(4).map(|v| *v as f32).sum::<f32>() / n)
    }

    fn room(rgb: [u8; 3], look: Look) -> Room {
        let a = flat(rgb);
        render_room(Some(&a), None, Some(&crate::light::glow(&a)), look, &[], &Own::default())
    }

    /// A patch of bare desk in front of the sleeve, and a patch of wall between sleeve and deck.
    fn desk() -> [usize; 4] {
        [W / 10, H * 72 / 100, W / 4, H * 80 / 100]
    }

    #[test]
    fn the_cover_colours_the_desk_and_the_switch_turns_it_off() {
        let red = mean(&room([230, 20, 20], ON).back, desk());
        let blue = mean(&room([20, 40, 230], ON).back, desk());
        assert!(red[0] > red[2] * 1.5, "red cover: {red:?}");
        assert!(blue[2] > red[2] * 1.5, "blue cover: {blue:?}");
        let off = Look { glow: 0, ..ON };
        assert_eq!(mean(&room([230, 20, 20], off).back, desk()), mean(&room([20, 40, 230], off).back, desk()));
    }

    #[test]
    fn the_day_and_the_evening_change_the_light() {
        let light = |day, dim| mean(&room([120, 120, 120], Look { day, dim, ..ON }).back, desk());
        let (plain, noon, sunset, night) = (light(0, 0), light(25, 0), light(37, 0), light(3, 0));
        let sum = |c: [f32; 3]| c.iter().sum::<f32>();
        assert!(sum(noon) > sum(plain) && sum(plain) > sum(night), "{noon:?} {plain:?} {night:?}");
        assert!(sunset[0] / sunset[2] > noon[0] / noon[2] && noon[0] / noon[2] > night[0] / night[2]);
        let evening: Vec<f32> = (0..=DARK).map(|d| sum(light(0, d))).collect();
        assert!(evening.windows(2).all(|w| w[0] > w[1] + 1.0) && evening[DARK as usize] > 3.0, "{evening:?}");
        // no jump from one half hour to the next, midnight included
        for d in 1..=48 {
            let (a, b) = (sky(d), sky(d % 48 + 1));
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 0.26), "{d}: {a:?} {b:?}");
        }
    }

    #[test]
    fn cutout_leaves_the_wallpaper_alone() {
        let r = room([230, 20, 20], Look { cutout: true, ..ON });
        assert_eq!(&r.back.bgra[..4], &[0, 0, 0, 0]);
        let (x, y) = project(&square_to_quad(&SLEEVE), 0.5, 0.5);
        assert_eq!(r.back.bgra[(y as usize * W + x as usize) * 4 + 3], 255);
        assert!(r.back.bgra.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
    }

    #[test]
    fn cutout_leaves_no_ghost_of_the_parked_arm() {
        // the counterweight reaches above the plinth, over the user's wallpaper, near the patch's top right
        let r = room([20, 40, 230], Look { cutout: true, ..ON });
        let solid = |p: &Picture, y0: usize, x0: usize| {
            (0..H / 40).flat_map(|y| (0..MACHINES[0].crop[2] - MACHINES[0].crop[0]).map(move |x| (x, y))).filter(|(x, y)| p.bgra[((y0 + y) * p.w + x0 + x) * 4 + 3] > 250).count()
        };
        assert_eq!(solid(&r.back, MACHINES[0].crop[1], MACHINES[0].crop[0]), 0);
        assert!(solid(&render_arm(MACHINES[0].lead_in, &r.mix, Look { cutout: true, ..ON }, &Chalk::default()), 0, 0) > 0);
    }

    #[test]
    fn arm_patch_has_no_seam() {
        for scene in 0..SCENES {
            let r = room([200, 120, 40], Look { scene, ..ON });
            let arm = render_arm(0, &r.mix, Look { scene, ..ON }, &Chalk::default());
            let under = crop(&r.back, MACHINES[0].crop);
            // just inside the feathered border the arm patch must match the room behind it
            let y = arm.h - W / 160 - 2;
            let (mut d, n) = (0i32, arm.w - W / 40);
            for x in W / 80..W / 80 + n {
                let p = (y * arm.w + x) * 4;
                d += (0..3).map(|k| arm.bgra[p + k] as i32 - under[p + k] as i32).sum::<i32>();
            }
            // signed on purpose: a seam is a shift in brightness, resolution differences average out
            assert!((d as f32 / n as f32 / 3.0).abs() < 1.5, "scene {scene}: {}", d as f32 / n as f32 / 3.0);
        }
    }

    #[test]
    fn the_pile_shows_newest_on_top_and_older_edges() {
        let (red, green) = (flat([230, 10, 10]), flat([10, 230, 10]));
        let r = render_room(None, None, None, Look { glow: 0, ..ON }, &[&red, &green], &Own::default());
        let rgb = |x: f32, y: f32| {
            let p = (y as usize * W + x as usize) * 4;
            [r.back.bgra[p + 2] as i32, r.back.bgra[p + 1] as i32]
        };
        let (x, y) = project(&square_to_quad(&PILE[1]), 0.5, 0.5);
        let c = rgb(x as f32, y as f32);
        assert!(c[1] > c[0] * 2, "green is on top: {c:?}");
        let seen = (0..W * H).step_by(7).any(|i| r.back.bgra[i * 4 + 2] as i32 > 60 + 3 * r.back.bgra[i * 4 + 1] as i32);
        assert!(seen, "a corner of the red one sticks out");
        assert_eq!(render_room(None, None, None, ON, &[], &Own::default()).back.bgra[..400], render_room(None, None, None, ON, &[&red], &Own::default()).back.bgra[..400]);
    }

    #[test]
    fn a_thing_leaves_its_neighbours_and_the_pile_standing() {
        let red = flat([230, 10, 10]);
        for scene in 0..SCENES {
            let look = |things| Look { scene, cutout: true, things, ..ON };
            let shown = |things| render_room(None, None, None, look(things), &[&red], &Own::default()).back;
            let all = shown([1, 2, 3]);
            for place in 0..3 {
                let mut one = [0; 3];
                one[place] = [1, 2, 3][place];
                let (alone, bare) = (shown(one), shown([0; 3]));
                let [x0, y0, x1, y1] = PLACE_CROPS[place];
                let solid: Vec<usize> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (y * W + x) * 4)).filter(|i| alone.bgra[i + 3] == 255 && bare.bgra[i + 3] < 128).collect();
                assert!(solid.len() > 5000, "{scene} {place}: {}", solid.len());
                let light = |p: &Picture| solid.iter().map(|i| p.bgra[i + 1] as f32).sum::<f32>() / solid.len() as f32;
                let (a, b) = (light(&alone), light(&all));
                assert!((b / a - 1.0).abs() < 0.25, "{scene} {place}: {a} alone, {b} among the others");
                assert!(solid.iter().all(|i| all.bgra[i + 3] == 255));
            }
            let (x, y) = project(&square_to_quad(&PILE[0]), 0.7, 0.5);
            let top = |p: &Picture| p.bgra[(y as usize * W + x as usize) * 4 + 2] as i32;
            assert!((top(&all) - top(&shown([0; 3]))).abs() < 40, "the pile keeps its colour");
        }
    }

    #[test]
    fn lyrics_read_on_every_wall() {
        for (scene, player) in (0..SCENES).flat_map(|s| (0..MACHINES.len()).map(move |p| (s, p))) {
            let m = square_to_quad(&MACHINES[player].lyric);
            for (rgb, lamp) in [([230, 230, 230], true), ([230, 200, 20], false), ([20, 40, 230], true)] {
                let r = room(rgb, Look { player, scene, lamp, ..ON });
                for (u, v) in [(0.2, 0.3), (0.5, 0.5), (0.8, 0.7)] {
                    let (x, y) = project(&m, u, v);
                    let p = (y as usize * W + x as usize) * 4;
                    let wall = [r.back.bgra[p + 2], r.back.bgra[p + 1], r.back.bgra[p]];
                    let c = contrast(r.ink.plain, wall);
                    assert!(c > 3.0, "player {player} scene {scene} cover {rgb:?}: {:?} on {wall:?} is {c}", r.ink.plain);
                }
            }
        }
    }

    #[test]
    fn lettering_is_premultiplied_and_halo_spreads() {
        let mut c = vec![0u8; LYRIC_SIZE.0 * LYRIC_SIZE.1];
        let mid = LYRIC_SIZE.0 * 100 + 200;
        c[mid - 20..mid + 20].fill(255);
        for (halo, style) in [(false, 0), (true, 0), (false, HANDWRITTEN), (true, HANDWRITTEN)] {
            let p = letter(&c, &Ink { plain: [255, 200, 100], neon: [255, 0, 0] }, style, halo);
            assert!(p.bgra.as_chunks::<4>().0.iter().all(|c| c[..3].iter().all(|v| *v <= c[3])));
            assert_eq!(p.bgra[(mid - LYRIC_SIZE.0 * 3) * 4 + 3] > 0, halo);
        }
        (0..8).for_each(|i| c[mid + LYRIC_SIZE.0 * i - 20..][..40].fill(255));
        let tube = letter(&c, &Ink { plain: [0; 3], neon: [255, 0, 0] }, NEON, false).bgra;
        let beside = &tube[(mid - LYRIC_SIZE.0 * 6) * 4..][..4];
        assert!(beside[2] > 20 && beside[3] == 0, "light without a body, to be added to the wall: {beside:?}");
        assert!(tube[..LYRIC_SIZE.0 * 4].iter().all(|v| *v == 0), "no edge to be seen");
    }

    #[test]
    fn homography_hits_its_corners_and_inverts() {
        let m = square_to_quad(&SLEEVE);
        for ((u, v), want) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].into_iter().zip(SLEEVE) {
            let p = project(&m, u, v);
            assert!((p.0 - want.0 as f64).abs() < 1e-3 && (p.1 - want.1 as f64).abs() < 1e-3);
        }
        assert!(!inside(&SLEEVE, 0.0, 0.0));
    }

    #[test]
    fn arm_moves_from_lead_in_to_the_last_groove() {
        for p in MACHINES {
            assert_eq!((p.pose_at(-1.0), p.pose_at(1.0)), (p.lead_in, p.poses - 1));
            assert!(p.pose_at(f32::NAN) < p.poses && p.arms.iter().all(|a| a.len() == p.poses));
        }
    }
}
