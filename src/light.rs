//! Turns an album cover into light: four colours for the sleeve itself, two for the wall behind it.

/// A square cover, straight RGB, 8 bits per channel.
#[derive(Clone)]
pub struct Art {
    pub size: usize,
    pub rgb: Vec<u8>,
}

impl Art {
    /// A copy about this many pixels wide, or the same picture if it is already that small.
    pub fn small(&self, width: usize) -> Art {
        let f = ((self.size + width / 2) / width).max(1);
        let n = self.size / f;
        let mean = |i: usize| {
            let (x, y, k) = (i / 3 % n * f, i / 3 / n * f, i % 3);
            let sum: usize = (0..f * f).map(|j| self.rgb[((y + j / f) * self.size + x + j % f) * 3 + k] as usize).sum();
            (sum / (f * f)) as u8
        };
        Art { size: n, rgb: (0..n * n * 3).map(mean).collect() }
    }
}

pub type Rgb = [f32; 3];

pub struct Glow {
    /// Top-left, top-right, bottom-left, bottom-right of the cover.
    pub sleeve: [Rgb; 4],
    /// Wall wash, left and right.
    pub wall: [Rgb; 2],
}

pub fn srgb_to_linear(v: u8) -> f32 {
    let x = v as f32 / 255.0;
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

fn luma(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn max(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2])
}

/// Hue in 0..24 and chroma of a linear colour.
fn hue(c: Rgb) -> (f32, f32) {
    let (hi, lo) = (max(c), c[0].min(c[1]).min(c[2]));
    let d = hi - lo;
    if d < 1e-5 {
        return (0.0, 0.0);
    }
    let h = if hi == c[0] {
        (c[1] - c[2]) / d
    } else if hi == c[1] {
        2.0 + (c[2] - c[0]) / d
    } else {
        4.0 + (c[0] - c[1]) / d
    };
    (h.rem_euclid(6.0) * 4.0, d)
}

const BINS: usize = 24;

/// Colour-weighted hue histogram; each bin keeps the light that fell in it.
#[derive(Clone, Copy, Default)]
struct Bin {
    weight: f32,
    sum: Rgb,
}

/// A hue and its neighbours, so one colour split over a bin edge still counts once.
fn cluster(h: &[Bin; BINS], i: usize) -> Bin {
    let mut out = Bin::default();
    for j in [i + BINS - 1, i, i + 1] {
        let b = h[j % BINS];
        out.weight += b.weight;
        (0..3).for_each(|k| out.sum[k] += b.sum[k]);
    }
    out
}

fn strongest(h: &[Bin; BINS], allowed: impl Fn(usize) -> bool) -> Option<(usize, Bin)> {
    (0..BINS)
        .filter(|&i| allowed(i))
        .map(|i| (i, cluster(h, i)))
        .max_by(|a, b| a.1.weight.total_cmp(&b.1.weight))
        .filter(|(_, b)| b.weight > 0.0)
}

/// Same hue, pushed to a colour a lamp could have, then evened out so blue lights as strongly as yellow.
fn as_lamp(c: Rgb, saturate: f32) -> Rgb {
    let l = luma(c);
    let mut o = c.map(|v| (l + (v - l) * saturate).max(0.0));
    let m = max(o).max(1e-5);
    o = o.map(|v| v / m);
    let gain = (0.42 / luma(o).max(0.05)).powf(0.45);
    o.map(|v| v * gain)
}

const PAPER: Rgb = [1.0, 0.84, 0.68];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

pub fn glow(art: &Art) -> Glow {
    let n = art.size;
    let step = (n / 96).max(1);
    let mut quad = [([0f32; 3], 0f32); 4];
    let mut half = [[Bin::default(); BINS]; 2];
    let (mut chroma, mut bright, mut count) = (0.0, 0.0, 0.0);
    for y in (0..n).step_by(step) {
        for x in (0..n).step_by(step) {
            let p = (y * n + x) * 3;
            let c: Rgb = std::array::from_fn(|k| srgb_to_linear(art.rgb[p + k]));
            let q = &mut quad[(y * 2 / n) * 2 + x * 2 / n];
            (0..3).for_each(|k| q.0[k] += c[k]);
            q.1 += 1.0;
            let (h, d) = hue(c);
            let purity = d / max(c).max(1e-5);
            let w = purity * purity * max(c).sqrt();
            let b = &mut half[x * 2 / n][h as usize % BINS];
            b.weight += w;
            (0..3).for_each(|k| b.sum[k] += c[k] * w);
            chroma += w;
            bright += luma(c);
            count += 1.0;
        }
    }
    // Black-and-white covers light the room like paper, not like whatever hue the scan noise had.
    let colour = ((chroma / count - 0.015) / 0.05).clamp(0.0, 1.0);
    let level = 0.35 + 0.65 * (bright / count / 0.25).clamp(0.0, 1.0).sqrt();

    let sleeve = quad.map(|(s, c)| {
        let m = s.map(|v| v / c.max(1.0));
        let strength = max(m).sqrt();
        mix(PAPER.map(|v| v * 0.8), as_lamp(m, 1.7), colour).map(|v| v * strength)
    });

    let mut all = half[0];
    for (a, b) in all.iter_mut().zip(half[1]) {
        a.weight += b.weight;
        (0..3).for_each(|k| a.sum[k] += b.sum[k]);
    }
    let paper = [PAPER.map(|v| v * 0.55 * level); 2];
    let wall = match strongest(&all, |_| true) {
        None => paper,
        Some((i, first)) => {
            let apart = |j: usize| {
                let d = i.abs_diff(j);
                d.min(BINS - d) >= 4
            };
            let second = strongest(&all, apart).filter(|(_, b)| b.weight > first.weight * 0.12);
            let (j, second) = second.unwrap_or((i, first));
            // Put each colour on the side of the wall where the cover shows more of it.
            let lean = |i| cluster(&half[0], i).weight / cluster(&all, i).weight.max(1e-6);
            let pair = if lean(i) >= lean(j) { [first, second] } else { [second, first] };
            let lamp = |b: Bin| as_lamp(b.sum.map(|v| v / b.weight), 1.2).map(|v| v * (0.55 + 0.45 * level));
            [mix(paper[0], lamp(pair[0]), colour), mix(paper[1], lamp(pair[1]), colour)]
        }
    };
    Glow { sleeve, wall }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(f: impl Fn(usize, usize) -> [u8; 3]) -> Art {
        let size = 64;
        Art { size, rgb: (0..size * size).flat_map(|i| f(i % size, i / size)).collect() }
    }

    #[test]
    fn each_side_of_the_wall_takes_the_colour_on_its_side() {
        let g = glow(&art(|x, _| if x < 32 { [220, 30, 40] } else { [30, 60, 220] }));
        assert!(g.wall[0][0] > g.wall[0][2] * 3.0, "left is red: {:?}", g.wall);
        assert!(g.wall[1][2] > g.wall[1][0] * 3.0, "right is blue: {:?}", g.wall);
        let m = glow(&art(|x, _| if x >= 32 { [220, 30, 40] } else { [30, 60, 220] }));
        assert!(m.wall[0][2] > m.wall[0][0] * 3.0, "mirrored: {:?}", m.wall);
    }

    #[test]
    fn sleeve_quadrants_keep_their_place() {
        let g = glow(&art(|x, y| if x >= 32 && y >= 32 { [20, 220, 60] } else { [200, 40, 160] }));
        assert!(g.sleeve[3][1] > g.sleeve[3][0]);
        assert!(g.sleeve[0][0] > g.sleeve[0][1]);
    }

    #[test]
    fn grey_and_black_covers_stay_neutral_and_finite() {
        for v in [0u8, 3, 128, 255] {
            // a one-level red cast, like JPEG noise
            let g = glow(&art(|x, _| [v.saturating_add((x % 2) as u8), v, v]));
            for c in g.wall.iter().chain(&g.sleeve) {
                assert!(c.iter().all(|x| x.is_finite() && *x >= 0.0));
            }
            assert!(g.wall[0][2] > g.wall[0][0] * 0.5, "{v}: {:?}", g.wall[0]);
        }
    }

    #[test]
    fn a_small_vivid_accent_wins_over_a_grey_field() {
        let g = glow(&art(|x, y| if x < 20 && y < 20 { [250, 120, 0] } else { [90, 90, 90] }));
        assert!(g.wall[0][0] > g.wall[0][2] * 4.0, "{:?}", g.wall);
    }
}
