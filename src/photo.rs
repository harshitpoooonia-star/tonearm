//! The user's own photo, framed on the wall above the lamp and lit by what falls on the wall there.
use crate::light::Rgb;
use crate::room::{Texture, invert, project, square_to_quad};
use crate::scene::*;

/// Straight RGB, any shape.
#[derive(Clone, PartialEq)]
pub struct Photo {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

/// The longer side a photo is kept at. Twice what the largest frame shows, for the closer views.
pub const KEPT: usize = 800;

/// How many seconds to wait before asking once more for something that didn't come, by how often it has failed.
pub const AGAIN: [u64; 3] = [2, 5, 15];

/// The size to keep a picture at: its own shape, no side longer than `KEPT`.
pub fn kept(w: f64, h: f64) -> (usize, usize) {
    let k = (KEPT as f64 / w.max(h)).min(1.0);
    (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1))
}

impl Photo {
    /// As it is written to disk. Nothing has to be decoded when the app starts.
    pub fn save(&self) -> Vec<u8> {
        [&(self.w as u32).to_le_bytes()[..], &(self.h as u32).to_le_bytes(), &self.rgb].concat()
    }

    pub fn load(b: &[u8]) -> Option<Photo> {
        let n = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
        let (w, h) = (n(0)?, n(4)?);
        let sides = 1..=2 * KEPT;
        (sides.contains(&w) && sides.contains(&h) && b.len() == 8 + w * h * 3).then(|| Photo { w, h, rgb: b[8..].to_vec() })
    }
}

/// A frame for a room: the moulding, how much light its wall gives back, and which way its shadow falls.
struct Frame {
    wood: Rgb,
    wall: f32,
    shadow: (f64, f64),
}

const FRAMES: [Frame; SCENES] = [
    Frame { wood: [0.30, 0.13, 0.055], wall: 0.34, shadow: (6.0, -9.0) },
    Frame { wood: [0.55, 0.36, 0.20], wall: 0.55, shadow: (12.0, 10.0) },
    Frame { wood: [0.50, 0.30, 0.10], wall: 0.075, shadow: (4.0, -10.0) },
    Frame { wood: [0.24, 0.11, 0.05], wall: 0.16, shadow: (6.0, -9.0) },
];

/// The middle of the frame in the room, and the space there is for it: under the window's toolbar and above the lamp.
const MIDDLE: (f64, f64) = (2566.0, 280.0);
const SPACE: (f64, f64) = (410.0, 248.0);
/// Widths of the moulding and the paper around the photo, in room pixels.
const WOOD: f64 = 11.0;
const PAPER: f64 = 24.0;

/// Half the outer width and height of the frame.
fn half(p: &Photo) -> (f64, f64) {
    let rim = 2.0 * (WOOD + PAPER);
    let k = ((SPACE.0 - rim) / p.w as f64).min((SPACE.1 - rim) / p.h as f64);
    ((p.w as f64 * k + rim) / 2.0, (p.h as f64 * k + rim) / 2.0)
}

/// Hangs the photo. `sum` is the light of the empty room.
pub(crate) fn hang(sum: &mut [u16], p: &Photo, scene: usize) {
    let f = &FRAMES[scene];
    // The wall leans a little in the picture. In here everything is upright, one unit to a pixel at the middle.
    let wall = square_to_quad(&MACHINES[0].lyric);
    let flat = invert(&wall);
    let mid = project(&flat, MIDDLE.0, MIDDLE.1);
    let step = |dx: f64, dy: f64| {
        let q = project(&flat, MIDDLE.0 + dx, MIDDLE.1 + dy);
        (q.0 - mid.0).hypot(q.1 - mid.1)
    };
    let (ux, uy) = (1.0 / step(1.0, 0.0), 1.0 / step(0.0, 1.0));
    let to = |x: f64, y: f64| {
        let q = project(&flat, x, y);
        ((q.0 - mid.0) * ux, (q.1 - mid.1) * uy)
    };
    let (hw, hh) = half(p);
    // The light around the frame, averaged over more than one slat of the listening bar.
    let light: [[Rgb; 2]; 2] = std::array::from_fn(|j| {
        std::array::from_fn(|i| {
            let (x, y) = (MIDDLE.0 + (i as f64 - 0.5) * SPACE.0, MIDDLE.1 + (j as f64 - 0.5) * SPACE.1);
            let mut c = [0f64; 3];
            for n in 0..240 * 8 {
                let at = ((y as usize + n / 240 * 8 - 32) * W + x as usize + n % 240 - 120) * 3;
                (0..3).for_each(|k| c[k] += sum[at + k] as f64 / 1920.0);
            }
            c.map(|v| v as f32 / f.wall)
        })
    });
    let lit = |x: f64, y: f64| -> Rgb {
        let (u, v) = ((x / SPACE.0 + 0.5).clamp(0.0, 1.0) as f32, (y / SPACE.1 + 0.5).clamp(0.0, 1.0) as f32);
        std::array::from_fn(|k| (light[0][0][k] * (1.0 - u) + light[0][1][k] * u) * (1.0 - v) + (light[1][0][k] * (1.0 - u) + light[1][1][k] * u) * v)
    };
    let photo = Texture::new(p.w, p.h, &p.rgb, (2.0 * (hw - WOOD - PAPER)) as usize);
    // Colour and light at a point of the frame, by how far it is from the outer edge.
    let point = |x: f64, y: f64| -> Rgb {
        let (ex, ey) = (hw - x.abs(), hh - y.abs());
        let e = ex.min(ey);
        let from_light = |x: f64, y: f64| (x * f.shadow.0.signum() + y * f.shadow.1.signum()) as f32;
        if e < WOOD {
            // rounded moulding: the sides that face the light are brighter
            let out = (0.5 - e / WOOD) as f32 * 2.0;
            let side = if ex < ey { from_light(x.signum(), 0.0) } else { from_light(0.0, y.signum()) };
            let shine = (-(out + side * 0.35).powi(2) * 14.0).exp() * 0.35;
            let grain = 0.93 + 0.07 * ((if ex < ey { y } else { x } * 0.19 + e * 1.7).sin() * (e * 2.9).cos()) as f32;
            return f.wood.map(|c| c * grain * (1.0 - 0.45 * side * out) * (1.0 - 0.35 * out.abs()) + shine * 0.5);
        }
        let shade = |deep: f64, soft: f64| {
            // the moulding throws a thin shadow on what lies inside it
            let side = |edge: f64, towards: f64| if towards > 0.0 { 1.0 } else { ((edge - deep) / soft).clamp(0.0, 1.0) };
            let (sx, sy) = (side(ex - WOOD, x * f.shadow.0), side(ey - WOOD, y * f.shadow.1));
            0.72 + 0.28 * (sx * sy) as f32
        };
        let s = shade(1.0, 7.0);
        let inner = e - WOOD - PAPER;
        if inner < 0.0 {
            // cut paper, with the white bevel around the photo
            let c = if inner > -2.5 { 0.92 } else { 0.78 };
            return [c * s, c * 0.985 * s, c * 0.95 * s];
        }
        let (u, v) = ((x + hw - WOOD - PAPER) / (2.0 * (hw - WOOD - PAPER)), (y + hh - WOOD - PAPER) / (2.0 * (hh - WOOD - PAPER)));
        photo.at(u, v).map(|c| (c * 0.92 + 0.004) * s)
    };
    // How much of the wall's light a point next to the frame loses.
    let gloom = |x: f64, y: f64| {
        let away = |dx: f64, dy: f64, soft: f64, r: f64| {
            let (ax, ay) = (((x - dx).abs() - hw + r).max(0.0), ((y - dy).abs() - hh + r).max(0.0));
            let t = (1.0 - (ax.hypot(ay) - r + soft) / (2.0 * soft)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let (sx, sy) = f.shadow;
        ((1.0 - 0.38 * away(sx, sy, 13.0, 10.0)) * (1.0 - 0.18 * away(sx * 2.4, sy * 2.4, 34.0, 26.0)) * (1.0 - 0.3 * away(0.0, 1.5, 4.0, 3.0))) as f32
    };
    let (x0, y0) = ((MIDDLE.0 - hw - 80.0) as usize, (MIDDLE.1 - hh - 80.0).max(0.0) as usize);
    let (x1, y1) = ((MIDDLE.0 + hw + 80.0).min(W as f64) as usize, (MIDDLE.1 + hh + 80.0) as usize);
    const SUB: [f64; 3] = [1.0 / 6.0, 0.5, 5.0 / 6.0];
    for y in y0..y1 {
        for x in x0..x1 {
            let (cx, cy) = to(x as f64 + 0.5, y as f64 + 0.5);
            let d = &mut sum[(y * W + x) * 3..][..3];
            let (mut c, mut cover) = ([0f32; 3], 0f32);
            if cx.abs() < hw + 2.0 && cy.abs() < hh + 2.0 {
                for (sx, sy) in SUB.iter().flat_map(|a| SUB.map(|b| (*a, b))) {
                    let (px, py) = to(x as f64 + sx, y as f64 + sy);
                    if px.abs() <= hw && py.abs() <= hh {
                        let v = point(px, py);
                        (0..3).for_each(|k| c[k] += v[k] / 9.0);
                        cover += 1.0 / 9.0;
                    }
                }
            }
            let (g, l) = (gloom(cx, cy), lit(cx, cy));
            for k in 0..3 {
                d[k] = (d[k] as f32 * g * (1.0 - cover) + c[k] * l[k]).min(65535.0) as u16;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::UNIT;

    #[test]
    fn keeps_a_photo_and_refuses_junk() {
        let p = Photo { w: 3, h: 2, rgb: (0..18).collect() };
        let b = p.save();
        assert!(Photo::load(&b) == Some(p));
        for bad in [&b[..20], &b[..5], &[][..], &[0; 8][..], &[255; 40][..]] {
            assert!(Photo::load(bad).is_none());
        }
    }

    #[test]
    fn every_shape_hangs_clear_of_the_lamp_and_the_lyrics() {
        for (w, h) in [(800, 600), (600, 800), (500, 500), (800, 100), (60, 800)] {
            let p = Photo { w, h, rgb: vec![0; w * h * 3] };
            let (hw, hh) = half(&p);
            assert!(MIDDLE.1 + hh < LAMP[0].1 as f64 - 20.0 && MIDDLE.0 - hw > MACHINES[0].lyric[1].0 as f64 + 80.0 && MIDDLE.0 + hw < W as f64 - 80.0, "{w}x{h}");
            let mut sum = vec![(0.3 * UNIT) as u16; W * H * 3];
            hang(&mut sum, &p, 0);
            let at = |x: usize, y: usize| sum[(y * W + x) * 3];
            assert!(at(MIDDLE.0 as usize, MIDDLE.1 as usize) < 300, "the photo is black, and there");
            assert_eq!(at(1000, 300), (0.3 * UNIT) as u16, "the rest of the room is left alone");
        }
    }
}
