//! Draws the controls that lie on the glass, for the system that has none of these shapes: Windows. Each one is a
//! picture with nothing behind it. The real controls are Windows' own and lie below, for the keyboard and screen readers.
use crate::glass::{Wish, rgb};
use crate::pages::*;
use crate::room::Picture;
use crate::settings::ROWS;

/// Room around a control for its focus ring, in points.
pub const PAD: i32 = 4;

pub struct Words<'a> {
    pub text: &'a str,
    /// Of the letters and of a line, in pixels.
    pub size: f32,
    pub line: f32,
    pub bold: bool,
    /// Digits of one width.
    pub time: bool,
    /// Our own symbols instead of letters.
    pub symbol: bool,
    /// 0 is left, 1 right.
    pub side: f32,
    /// More than one line. Otherwise what doesn't fit is cut off with dots.
    pub wrap: bool,
}

pub trait Letters {
    /// How much of each pixel the words cover, from the top of a box of this size.
    fn draw(&self, words: &Words, w: usize, h: usize) -> Vec<u8>;
}

/// What is happening to a control. The numbers are options of a `Choice`, otherwise 0.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct State {
    pub hot: Option<usize>,
    pub down: bool,
    /// It has the keyboard, and the user is using it.
    pub focus: Option<usize>,
}

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

type Box4 = [f32; 4];

impl Canvas {
    fn dab(&mut self, [x, y, w, h]: Box4, color: u32, alpha: f32, cover: impl Fn(f32, f32) -> f32) {
        let c = rgb(color);
        for py in (y.floor().max(0.0) as usize)..((y + h).ceil().max(0.0) as usize).min(self.h) {
            for px in (x.floor().max(0.0) as usize)..((x + w).ceil().max(0.0) as usize).min(self.w) {
                let a = alpha * cover(px as f32 + 0.5, py as f32 + 0.5).clamp(0.0, 1.0);
                let p = &mut self.px[py * self.w + px];
                (0..3).for_each(|k| p[k] = c[k] * a + p[k] * (1.0 - a));
                p[3] = a + p[3] * (1.0 - a);
            }
        }
    }

    /// A box with round corners, filled or, with a line width, only its rim.
    fn round(&mut self, b: Box4, r: f32, color: u32, alpha: f32, line: Option<f32>) {
        self.dab(b, color, alpha, |x, y| {
            let d = edge(b, r, x, y);
            let solid = (0.5 - d).clamp(0.0, 1.0);
            line.map_or(solid, |l| solid - (0.5 - d - l).clamp(0.0, 1.0))
        });
    }

    /// Words in the middle of the height of a box, or from its top.
    fn words(&mut self, l: &impl Letters, [x, y, w, h]: Box4, words: &Words, color: u32, alpha: f32, top: bool) {
        let (bw, bh) = (w.round() as usize, h.round() as usize);
        let down = if top { 0.0 } else { ((h - words.line) / 2.0).round() };
        let (x, y) = (x.round(), y.round() + down);
        let ink = l.draw(words, bw, bh);
        self.dab([x, y, w.round(), bh as f32], color, alpha, |px, py| ink.get((py - y) as usize * bw + (px - x) as usize).map_or(0.0, |v| *v as f32 / 255.0));
    }

    fn picture(&mut self, p: &Picture, b: Box4, r: f32) {
        let [x, y, w, h] = b;
        for py in y as usize..((y + h) as usize).min(self.h) {
            for px in x as usize..((x + w) as usize).min(self.w) {
                let mut sum = [0f32; 4];
                for s in 0..9 {
                    let at = |o: usize, from: f32, size: f32, n: usize, s: i32| (((o as f32 + (s as f32 + 0.5) / 3.0 - from) / size * n as f32) as usize).min(n - 1);
                    let i = at(py, y, h, p.h, s / 3) * p.w + at(px, x, w, p.w, s % 3);
                    (0..4).for_each(|c| sum[c] += p.bgra[i * 4 + [2, 1, 0, 3][c]] as f32 / 2295.0);
                }
                let a = (0.5 - edge(b, r, px as f32 + 0.5, py as f32 + 0.5)).clamp(0.0, 1.0);
                self.px[py * self.w + px] = sum.map(|v| v * a);
            }
        }
    }
}

fn edge([x, y, w, h]: Box4, r: f32, px: f32, py: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0);
    let (dx, dy) = ((px - x - w / 2.0).abs() - w / 2.0 + r, (py - y - h / 2.0).abs() - h / 2.0 + r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

/// The switch at the end of a row, in points.
const SWITCH: (f32, f32) = (40.0, 22.0);

/// Draws one item at `k` pixels to a point, `PAD` larger on every side. Glass itself comes from
/// `glass::pane`: a button on the `bare` room has its own.
pub fn face(i: &Item, state: State, l: &impl Letters, cards: &[Picture], k: f64, wish: Wish, bare: bool) -> Option<Picture> {
    if matches!(i.kind, Kind::Pane | Kind::Panel) {
        return None;
    }
    let k = k as f32;
    let pad = PAD as f32 * k;
    // whole pixels from the window's corner, like the control below
    let px = |v: i32| (v as f32 * k).round();
    let (w, h) = (px(i.at[0] + i.at[2]) - px(i.at[0]), px(i.at[1] + i.at[3]) - px(i.at[1]));
    let mut c = Canvas { w: (w + 2.0 * pad).ceil() as usize, h: (h + 2.0 * pad).ceil() as usize, px: vec![] };
    c.px = vec![[0.0; 4]; c.w * c.h];
    let pad = pad.round();
    let all = [pad, pad, w, h];
    let inset = |b: Box4, m: f32| [b[0] + m, b[1] + m, b[2] - 2.0 * m, b[3] - 2.0 * m];
    let (size, line, bold) = i.kind.type_of();
    let words = Words { text: &i.text, size: size as f32 * k, line: (line as f32 * k).round(), bold, time: false, symbol: false, side: 0.0, wrap: false };
    let on = i.value == 1;
    let (ink, faint) = (wish.ink, wish.faint);
    let full = if i.live { 1.0 } else { 0.4 };
    // what the pointer adds to a fill
    let lift = |n: usize| if !i.live || state.hot != Some(n) { 0.0 } else if state.down { 0.16 } else { 0.08 };
    let ring = |c: &mut Canvas, b: Box4, r: f32| c.round(inset(b, -3.0 * k), r + 3.0 * k, wish.gold, 1.0, Some(2.0 * k));
    let rim = |c: &mut Canvas, b: Box4, r: f32| if wish.edges { c.round(b, r, ink, full, Some(k.max(1.0))) };
    match i.kind {
        Kind::Pane | Kind::Panel => {}
        Kind::Group => {
            c.round(all, 12.0 * k, ink, 0.07, None);
            for n in 1..i.value {
                let y = (pad + h * n as f32 / i.value as f32).round();
                c.dab([pad + 14.0 * k, y, w - 28.0 * k, k.round()], ink, 0.1, |_, _| 1.0);
            }
            rim(&mut c, all, 12.0 * k);
        }
        Kind::Title | Kind::Heading | Kind::Body => c.words(l, all, &Words { wrap: true, ..words }, ink, 1.0, true),
        Kind::Small => c.words(l, all, &Words { wrap: true, ..words }, faint, 1.0, true),
        Kind::Track => c.words(l, all, &words, ink, 1.0, false),
        Kind::Line => c.words(l, all, &words, faint, 1.0, false),
        Kind::Time => c.words(l, all, &Words { side: if i.at[2] > 0 { 0.5 } else { 0.0 }, time: true, ..words }, faint, 1.0, false),
        Kind::Symbol => {
            let r = w.min(h) / 2.0;
            let fill = if on { 0.22 } else { 0.0 } + lift(0) * 1.5;
            if fill > 0.0 {
                c.round(all, r, ink, fill, None);
            }
            if on {
                rim(&mut c, all, r);
            }
            let size = if i.at[3] >= 44 && i.id == PLAY { 26.0 } else if matches!(i.sym, Some(Sym::Close | Sym::Minimize)) { 15.0 } else { 20.0 };
            let glyph = i.sym.map_or(' ', Sym::glyph);
            let s = size * k;
            c.words(l, all, &Words { text: glyph.encode_utf8(&mut [0; 4]), size: s, line: s.round(), symbol: true, side: 0.5, ..words }, ink, full, false);
            if state.focus.is_some() {
                ring(&mut c, all, r);
            }
        }
        Kind::Button | Kind::Primary => {
            let r = h / 2.0;
            let main = i.kind == Kind::Primary;
            if main && !bare {
                c.round(all, r, wish.gold, full, None);
            } else if !bare {
                c.round(all, r, ink, 0.13 * full, None);
            }
            if lift(0) > 0.0 {
                c.round(all, r, 0xFFFFFF, lift(0) * if main { 2.0 } else { 1.0 }, None);
            }
            rim(&mut c, all, r);
            c.words(l, all, &Words { side: 0.5, ..words }, if main { wish.on_gold } else { ink }, full, false);
            if state.focus.is_some() {
                ring(&mut c, all, r);
            }
        }
        Kind::Check => {
            let (sw, sh) = (SWITCH.0 * k, SWITCH.1 * k);
            c.words(l, [pad, pad, w - sw - 8.0 * k, h], &words, ink, full, false);
            let b = [pad + w - sw, (pad + (h - sh) / 2.0).round(), sw, sh];
            if on {
                c.round(b, sh / 2.0, wish.gold, full, None);
            } else {
                c.round(b, sh / 2.0, ink, 0.2 * full, None);
            }
            if lift(0) > 0.0 {
                c.round(b, sh / 2.0, ink, lift(0), None);
            }
            rim(&mut c, b, sh / 2.0);
            let (kw, m) = (22.0 * k, 2.0 * k);
            let knob = [if on { b[0] + sw - kw - m } else { b[0] + m }, b[1] + m, kw, sh - 2.0 * m];
            c.round(knob, sh, if wish.edges { if on { wish.on_gold } else { ink } } else { 0xFFFFFF }, full, None);
            if state.focus.is_some() {
                ring(&mut c, b, sh / 2.0);
            }
        }
        Kind::Choice(row) => {
            let o = ROWS[row].options;
            c.round(all, h / 2.0, ink, 0.1, None);
            rim(&mut c, all, h / 2.0);
            for (n, text) in o.iter().enumerate() {
                let (from, to) = (w * n as f32 / o.len() as f32, w * (n + 1) as f32 / o.len() as f32);
                let b = inset([pad + from, pad, to - from, h], 2.0 * k);
                let chosen = i.value == n;
                let fill = if chosen { 0.24 } else { 0.0 } + lift(n);
                if chosen && wish.edges {
                    c.round(b, h / 2.0, wish.gold, 1.0, None);
                } else if fill > 0.0 {
                    c.round(b, h / 2.0, ink, fill, None);
                }
                c.words(l, b, &Words { text, side: 0.5, bold: chosen, ..words }, if chosen && wish.edges { wish.on_gold } else { ink }, full, false);
                if state.focus == Some(n) {
                    c.round(b, h / 2.0, wish.gold, 1.0, Some(2.0 * k));
                }
            }
        }
        Kind::Card(n) => {
            let name = 24.0 * k;
            let b = [pad, pad, w, (h - name).round()];
            if let Some(p) = cards.get(n) {
                c.picture(p, b, 12.0 * k);
            }
            if lift(0) > 0.0 {
                c.round(b, 12.0 * k, 0xFFFFFF, lift(0), None);
            }
            if on {
                c.round(b, 12.0 * k, wish.gold, 1.0, Some(3.0 * k));
            } else {
                c.round(b, 12.0 * k, ink, if wish.edges { 1.0 } else { 0.22 }, Some(k));
            }
            c.words(l, [pad, pad + h - name + 2.0 * k, w, name - 2.0 * k], &Words { side: 0.5, bold: on, ..words }, ink, 1.0, false);
            if state.focus.is_some() {
                ring(&mut c, b, 12.0 * k);
            }
        }
        Kind::Image(key) => {
            let r = if i.value == PLAIN { 0.0 } else { 3.0 * k };
            if let Some(p) = crate::shelf::picture(key) {
                c.picture(&p, all, r);
            } else {
                c.round(all, r, 0xA89274, 0.55, None);
                c.words(l, inset(all, 6.0 * k), &Words { side: 0.5, wrap: true, ..words }, ink, 1.0, true);
            }
            if lift(0) > 0.0 {
                c.round(all, r.max(4.0 * k), 0xFFFFFF, lift(0), None);
            }
            if on {
                ring(&mut c, all, r);
            } else if wish.edges {
                rim(&mut c, all, r);
            }
            if state.focus.is_some() {
                c.round(inset(all, -3.0 * k), r + 3.0 * k, ink, 1.0, Some(2.0 * k));
            }
        }
        Kind::Slider => {
            let (kw, kh) = (18.0 * k, 12.0 * k);
            let t = 4.0 * k;
            let bar = [pad, (pad + (h - t) / 2.0).round(), w, t];
            c.round(bar, t / 2.0, ink, 0.24 * full, None);
            if i.live {
                let x = (w - kw) * i.value.min(NOTCHES) as f32 / NOTCHES as f32;
                c.round([pad, bar[1], x + kw / 2.0, t], t / 2.0, ink, 1.0, None);
                let grow = if state.hot.is_some() || state.down { k } else { 0.0 };
                let knob = inset([pad + x, bar[1] + t / 2.0 - kh / 2.0, kw, kh], -grow);
                c.round(knob, kh, if wish.edges { ink } else { 0xFFFFFF }, 1.0, None);
                rim(&mut c, knob, kh);
                if state.focus.is_some() {
                    ring(&mut c, knob, kh / 2.0);
                }
            }
        }
        // the letters come from the control itself
        Kind::Edit | Kind::Note => {
            let r = if i.kind == Kind::Edit { h / 2.0 } else { 12.0 * k };
            c.round(all, r, if wish.edges { wish.panel } else { 0x000000 }, if wish.edges { 1.0 } else { 0.24 }, None);
            c.round(all, r, ink, if wish.edges { 1.0 } else { 0.18 }, Some(k));
            if state.focus.is_some() {
                ring(&mut c, all, r);
            }
        }
        Kind::Dots => {
            let (n, gap) = (STEPS as f32, 12.0 * k);
            for j in 0..STEPS {
                let here = j == i.value;
                let d = if here { 7.0 } else { 6.0 } * k;
                let x = pad + w / 2.0 + (j as f32 - (n - 1.0) / 2.0) * gap;
                c.round([x - d / 2.0, pad + h / 2.0 - d / 2.0, d, d], d, ink, if here { 1.0 } else { 0.4 }, None);
            }
        }
    }
    let bgra = c.px.iter().flat_map(|p| [p[2], p[1], p[0], p[3]].map(|v| (v * 255.0 + 0.5) as u8)).collect();
    Some(Picture { w: c.w, h: c.h, bgra })
}
