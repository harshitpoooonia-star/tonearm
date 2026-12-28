//! Liquid Glass for the systems that don't have it: Windows, and macOS before 26. Nothing moves under the controls
//! except when the light changes, so a pane is worked out once per track, and the compositor does the rest.
use crate::pages::*;
use crate::room::Picture;

/// Room for the shadow around a pane, in points.
pub const MARGIN: i32 = 28;

type Color = [f32; 3];

struct Grid {
    w: usize,
    h: usize,
    px: Vec<Color>,
}

impl Grid {
    /// The colour at a place of the window, in points.
    fn at(&self, x: f32, y: f32) -> Color {
        let (x, y) = (x / SIZE.0 as f32 * self.w as f32 - 0.5, y / SIZE.1 as f32 * self.h as f32 - 0.5);
        let (x, y) = (x.clamp(0.0, (self.w - 1) as f32), y.clamp(0.0, (self.h - 1) as f32));
        let (x0, y0) = ((x as usize).min(self.w - 2), (y as usize).min(self.h - 2));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let i = y0 * self.w + x0;
        let (a, b, c, d) = (self.px[i], self.px[i + 1], self.px[i + self.w], self.px[i + self.w + 1]);
        std::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
    }

    /// Three box blurs make a soft one. Edges repeat.
    fn blur(&mut self, r: usize) {
        let n = (2 * r + 1) as f32;
        let mut line = vec![[0f32; 3]; self.w.max(self.h)];
        for _ in 0..3 {
            for (count, step, len, next) in [(self.h, 1, self.w, self.w), (self.w, self.w, self.h, 1)] {
                for j in 0..count {
                    (0..len).for_each(|i| line[i] = self.px[j * next + i * step]);
                    let get = |i: isize| line[i.clamp(0, len as isize - 1) as usize];
                    let mut sum = [0f32; 3];
                    (-(r as isize)..=r as isize).for_each(|i| (0..3).for_each(|k| sum[k] += get(i)[k]));
                    for i in 0..len {
                        self.px[j * next + i * step] = sum.map(|v| v / n);
                        let (new, old) = (get((i + r + 1) as isize), get(i as isize - r as isize));
                        (0..3).for_each(|k| sum[k] += new[k] - old[k]);
                    }
                }
            }
        }
    }
}

/// What is behind the glass: the finished room, small, and once more out of focus.
pub struct Backdrop {
    crisp: Grid,
    soft: Grid,
}

impl Backdrop {
    /// The room fills the window, so both have the same proportions.
    pub fn new(room: &Picture) -> Backdrop {
        let small = |n: usize| {
            let (w, h) = (room.w / n, room.h / n);
            let mut px = Vec::with_capacity(w * h);
            for y in 0..h {
                for x in 0..w {
                    let mut s = [0u32; 3];
                    for row in 0..n {
                        for p in room.bgra[((y * n + row) * room.w + x * n) * 4..][..n * 4].as_chunks::<4>().0 {
                            (0..3).for_each(|k| s[k] += p[2 - k] as u32);
                        }
                    }
                    px.push(s.map(|v| v as f32 / (n * n * 255) as f32));
                }
            }
            Grid { w, h, px }
        };
        let mut soft = small(8);
        soft.blur(3);
        Backdrop { crisp: small(4), soft }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    /// Bars and buttons.
    Regular,
    /// Panels with a lot to read. Apple's larger glass is thicker, too.
    Thick,
    /// The one button that matters most.
    Prominent,
}

/// What the user asked their system for, and the colours that go with it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wish {
    /// Less transparency.
    pub solid: bool,
    /// More contrast.
    pub edges: bool,
    pub panel: u32,
    pub ink: u32,
    pub faint: u32,
    pub gold: u32,
    pub on_gold: u32,
}

impl Default for Wish {
    fn default() -> Wish {
        Wish { solid: false, edges: false, panel: PANEL, ink: INK, faint: FAINT, gold: GOLD, on_gold: PAPER }
    }
}

impl Wish {
    /// With more contrast, but our own colours.
    pub fn new(solid: bool, edges: bool) -> Wish {
        Wish { solid, edges, faint: if edges { INK } else { FAINT }, ..Default::default() }
    }
}

/// The glass that a page needs: its panes, and the buttons that lie on the bare room. The first number is the item's.
pub fn panes(items: &[Item]) -> Vec<(usize, [i32; 4], i32, Style)> {
    let on = |i: &Item| items.iter().any(|p| matches!(p.kind, Kind::Pane | Kind::Panel) && p.at[0] <= i.at[0] && p.at[1] <= i.at[1] && p.at[0] + p.at[2] >= i.at[0] + i.at[2] && p.at[1] + p.at[3] >= i.at[1] + i.at[3]);
    let one = |i: &Item| match i.kind {
        Kind::Pane => Some((i.value as i32, Style::Regular)),
        Kind::Panel => Some((i.value as i32, Style::Thick)),
        Kind::Primary if !on(i) => Some((i.at[3] / 2, Style::Prominent)),
        Kind::Button | Kind::Symbol if !on(i) => Some((i.at[3] / 2, Style::Regular)),
        _ => None,
    };
    items.iter().enumerate().filter_map(|(n, i)| one(i).map(|(r, s)| (n, i.at, r, s))).collect()
}

fn luma(c: Color) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

pub fn rgb(c: u32) -> Color {
    [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// Keeps the colour of what is behind and takes away its brightness, so light words read on it in any room.
fn tone(c: Color, style: Style) -> Color {
    let (top, slope, vivid) = match style {
        Style::Regular => (0.36, 0.72, 1.6),
        _ => (0.24, 0.42, 1.5),
    };
    let l = luma(c).max(0.001);
    let to = top * (1.0 - (-l * slope / top).exp()) + if style == Style::Regular { 0.06 } else { 0.035 };
    let c = c.map(|v| ((l + (v - l) * vivid) * to / l).clamp(0.0, 1.0));
    // saturated light can still be too bright for words, green most of all
    let bright = luma(c.map(|v| v.powf(2.2)));
    let dim = (0.098 / bright.max(0.098)).powf(1.0 / 2.2);
    let c = c.map(|v| v * dim);
    if style == Style::Prominent { mix(c, rgb(GOLD), 0.9) } else { c }
}

/// A box with round corners: how far a point is from its edge, outside above 0, and which way is out.
fn shape(x: f32, y: f32, w: f32, h: f32, r: f32) -> (f32, f32, f32) {
    let (cx, cy) = (x - w / 2.0, y - h / 2.0);
    let (qx, qy) = (cx.abs() - w / 2.0 + r, cy.abs() - h / 2.0 + r);
    let (sx, sy) = (cx.signum(), cy.signum());
    if qx > 0.0 && qy > 0.0 {
        // Apple's corners turn in slowly; a full half circle stays one
        let n = if r * 2.0 > w.min(h) - 1.0 { 2.0 } else { 2.35 };
        let d = (qx.powf(n) + qy.powf(n)).powf(1.0 / n);
        let (gx, gy) = ((qx / d).powf(n - 1.0), (qy / d).powf(n - 1.0));
        let g = gx.hypot(gy);
        ((d - r) / g, gx / g * sx, gy / g * sy)
    } else if qx > qy {
        (qx - r, sx, 0.0)
    } else {
        (qy - r, 0.0, sy)
    }
}

/// How much light the rim of the glass catches: the lamp is above on the left, and a little comes through to the other side.
fn rim(nx: f32, ny: f32) -> f32 {
    let toward = -(nx * 0.55 + ny * 0.835);
    if toward > 0.0 { 0.2 + 0.7 * toward.powi(3) } else { 0.14 + 0.5 * (-toward).powi(4) }
}

/// A pane at a place of the window in points, `k` pixels to a point. The picture is `MARGIN` larger on every side.
pub fn pane(behind: &Backdrop, at: [i32; 4], radius: i32, k: f64, style: Style, wish: Wish) -> Picture {
    let k = k as f32;
    let m = MARGIN as f32;
    let [x0, y0, w, h] = at.map(|v| v as f32);
    let r = (radius as f32).min(w / 2.0).min(h / 2.0);
    let (pw, ph) = (((w + 2.0 * m) * k).round() as usize, ((h + 2.0 * m) * k).round() as usize);
    let mut bgra = vec![0u8; pw * ph * 4];
    // the glass is flat in the middle and rounds off towards the edge, where it bends what is behind it
    let bevel = r.min(20.0);
    let flat = rgb(if style == Style::Prominent { wish.gold } else { wish.panel });
    let (soft, crisp) = (&behind.soft, &behind.crisp);
    let point = |i: usize, out: &mut [u8; 4]| {
        let (px, py) = (i % pw, i / pw);
        let (x, y) = ((px as f32 + 0.5) / k - m, (py as f32 + 0.5) / k - m);
        let (d, nx, ny) = shape(x, y, w, h, r);
        let cover = (0.5 - d * k).clamp(0.0, 1.0);
        let below = shape(x, y - 7.0, w, h, r).0.max(0.0);
        let shade = if cover >= 1.0 { 0.0 } else { 0.34 * (-(below / 9.0).powi(2)).exp() * (1.0 - below / m).max(0.0) };
        let mut c = [0.0; 3];
        if cover > 0.0 {
            let deep = (-d).max(0.0);
            let t = (deep / bevel).min(1.0);
            if wish.solid {
                c = flat;
            } else {
                let bend = bevel * 2.1 * (1.0 - t).powf(2.0);
                // blue bends more than red
                let see = |g: &Grid, k: usize| {
                    let b = bend * [0.88, 1.0, 1.12][k];
                    g.at(x0 + x - nx * b, y0 + y - ny * b)[k]
                };
                let clear = if style == Style::Thick { 0.0 } else { 0.2 } + 0.7 * (1.0 - t).powf(0.7);
                let seen: Color = std::array::from_fn(|k| see(soft, k) * (1.0 - clear) + see(crisp, k) * clear);
                c = tone(seen, style);
                // the thick edge gathers light
                let glow = (0.05 + 0.14 * rim(nx, ny)) * (1.0 - t).powi(3);
                c = c.map(|v| v + (1.0 - v) * glow);
            }
            let line = (1.0 - (deep - 0.5 / k).max(0.0) / if wish.edges { 1.5 } else { 1.0 }).clamp(0.0, 1.0);
            let light = if wish.edges { 1.0 } else if wish.solid { 0.22 } else { rim(nx, ny) };
            c = c.map(|v| v + (1.0 - v) * light * line);
        }
        // a hint of noise hides the steps between two dark colours
        let n = (52.982_918 * (0.06711056 * px as f32 + 0.00583715 * py as f32).fract()).fract() - 0.5;
        let byte = |v: f32| (v * cover * 255.0 + n * cover + 0.5).clamp(0.0, 255.0) as u8;
        let a = ((cover + shade * (1.0 - cover)) * 255.0 + 0.5) as u8;
        *out = [byte(c[2]).min(a), byte(c[1]).min(a), byte(c[0]).min(a), a];
    };
    let point = &point;
    // all of the computer for a moment, so that a page opens at once
    let part = pw * ph.div_ceil(std::thread::available_parallelism().map_or(1, |n| n.get().min(8)));
    std::thread::scope(|s| {
        for (n, rows) in bgra.chunks_mut(part * 4).enumerate() {
            s.spawn(move || rows.as_chunks_mut::<4>().0.iter_mut().enumerate().for_each(|(i, out)| point(n * part + i, out)));
        }
    });
    Picture { w: pw, h: ph, bgra }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f32 {
        let l = |c: Color| luma(c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) })) + 0.05;
        (l(a) / l(b)).max(l(b) / l(a))
    }

    #[test]
    fn words_read_on_every_light() {
        for i in 0..729 {
            let behind = [i / 81, i / 9 % 9, i % 9].map(|v| v as f32 / 8.0);
            for (style, ink, faint) in [(Style::Regular, INK, FAINT), (Style::Thick, INK, FAINT), (Style::Prominent, PAPER, PAPER)] {
                let g = tone(behind, style);
                assert!(contrast(g, rgb(ink)) >= 4.5 && contrast(g, rgb(faint)) >= 4.5, "{style:?} over {behind:?} is {g:?}");
            }
        }
    }

    #[test]
    fn a_pane_ends_at_its_edge() {
        let behind = Backdrop::new(&Picture { w: 1080, h: 675, bgra: vec![200; 1080 * 675 * 4] });
        let p = pane(&behind, [100, 100, 200, 60], 30, 1.5, Style::Regular, Wish::default());
        assert_eq!((p.w, p.h), (384, 174));
        let alpha = |x: i32, y: i32| p.bgra[((y + MARGIN) as usize * 3 / 2 * p.w + (x + MARGIN) as usize * 3 / 2) * 4 + 3];
        assert_eq!((alpha(100, 30), alpha(4, 30), alpha(-MARGIN, 30)), (255, 255, 0));
        assert!(alpha(1, 1) < 200 && alpha(100, 64) > 20);
        assert!(p.bgra.as_chunks::<4>().0.iter().all(|c| c[..3].iter().all(|v| *v <= c[3])));
    }
}
