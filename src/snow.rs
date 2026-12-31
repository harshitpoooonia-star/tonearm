//! Snow for the desktop: flakes that the window system drops, and a drift along the bottom that grows and can be brushed away.
//! Lengths are in points. The drift keeps still between two steps, so nothing is drawn while nobody touches it.
use crate::{room::Picture, wear::noise};

/// How tall the strip is that holds the drift, and how deep the snow gets at most.
pub const STRIP: usize = 44;
const DEEP: f32 = 18.0;
/// Points between two measured depths.
const STEP: usize = 2;
/// Half the width of what the pointer sweeps away.
const REACH: f32 = 30.0;
/// Seconds between two moments at which the drift grows.
pub const GROWS: f32 = 20.0;
/// Milliseconds between two looks at the pointer: far from the snow, and close to it.
pub const LOOK: (u32, u32) = (250, 33);

pub struct Drift {
    /// Where wind and chance would have it.
    full: Vec<f32>,
    now: Vec<f32>,
    /// Where the pointer was at the last look.
    at: Option<f32>,
}

impl Drift {
    /// A thin first layer, so that switching the snow on shows something at once.
    pub fn new(width: f64, seed: u64) -> Self {
        let wave = |i: usize, long: f32, n: u64| noise(seed + n, (i * STEP) as f32, 0.0, 1.0 / long);
        let full: Vec<f32> = (0..width as usize / STEP + 2).map(|i| DEEP * (0.3 + 0.4 * wave(i, 420.0, 1) + 0.22 * wave(i, 130.0, 2) + 0.08 * wave(i, 34.0, 3))).collect();
        Self { now: full.iter().map(|h| h * 0.45).collect(), full, at: None }
    }

    pub fn grow(&mut self, seconds: f32) {
        let k = 1.0 - (-seconds / 420.0).exp();
        self.now.iter_mut().zip(&self.full).for_each(|(h, f)| *h += (f - *h).max(0.0) * k);
    }

    /// The pointer is at `x`, `above` the bottom. True if it moved snow. The second is when to look again, in milliseconds.
    pub fn pointer(&mut self, x: f32, above: f32) -> (bool, u32) {
        let near = above < 120.0 && x > -60.0 && x < (self.now.len() * STEP) as f32 + 60.0;
        let from = self.at.replace(x).filter(|_| near);
        if !near {
            self.at = None;
        }
        (from.is_some_and(|from| from != x && self.brush(from, x, above)), if near { LOOK.1 } else { LOOK.0 })
    }

    /// Sweeps from one place to another. Part of the snow is pushed along, the rest is gone.
    fn brush(&mut self, from: f32, to: f32, above: f32) -> bool {
        let (left, right, ahead) = (from.min(to), from.max(to), (to - from).signum());
        let mut taken = 0.0;
        for (i, h) in self.now.iter_mut().enumerate() {
            let x = (i * STEP) as f32;
            let off = (left - x).max(x - right).max(0.0) / REACH;
            if off < 1.0 && above < *h + 8.0 {
                let less = *h * (1.0 - off * off).powi(2) * 0.8;
                *h -= less;
                taken += less;
            }
        }
        if taken < 1.0 {
            return false;
        }
        // a small heap in front of the pointer
        let middle = to + ahead * REACH * 1.2;
        let heap = |i: usize| (1.0 - (((i * STEP) as f32 - middle) / (REACH * 0.8)).powi(2)).max(0.0);
        let all: f32 = (0..self.now.len()).map(heap).sum();
        for i in 0..self.now.len() {
            self.now[i] = (self.now[i] + heap(i) / all.max(1.0) * taken * 0.45).min(STRIP as f32 - 12.0);
        }
        true
    }

    /// The strip at so many pixels per point.
    pub fn draw(&self, scale: f64) -> Picture {
        let s = scale as f32;
        let (w, h) = ((((self.now.len() - 2) * STEP) as f32 * s) as usize, (STRIP as f32 * s) as usize);
        let mut bgra = vec![0; w * h * 4];
        for x in 0..w {
            let at = x as f32 / s / STEP as f32;
            let (i, t) = (at as usize, at.fract());
            let (a, b) = (self.now[i], self.now[i + 1]);
            let grain = noise(5, x as f32, 0.0, 0.8 / s) - 0.5;
            let top = a + (b - a) * t;
            let top = top + grain * 0.8 * (top / 3.0).min(1.0);
            let slope = ((self.now[(i + 5).min(self.now.len() - 1)] - self.now[i.saturating_sub(4)]) / (9 * STEP) as f32).clamp(-0.6, 0.6);
            for y in 0..h.min((top * s) as usize + 2) {
                let under = top - (y as f32 + 0.5) / s; // how far below the surface
                let cover = (under * s.max(1.4) / 1.4 + 0.5).clamp(0.0, 1.0) * (top / 1.2).clamp(0.0, 1.0);
                let n = noise(9, x as f32, y as f32, 1.0);
                let light = 1.0 - 0.24 * (1.0 - (-under.max(0.0) / 8.0).exp()) + slope * 0.13 + (n - 0.5) * 0.035 + if n > 0.996 { 0.1 } else { 0.0 };
                let cold = 1.0 - light.min(1.0); // shadows in snow are blue
                let c = [light + cold * 0.55, light + cold * 0.15, light - 0.012];
                let o = ((h - 1 - y) * w + x) * 4;
                for k in 0..3 {
                    bgra[o + k] = (c[k].clamp(0.0, 1.0) * cover * 252.0) as u8;
                }
                bgra[o + 3] = (cover * 255.0) as u8;
            }
        }
        Picture { w, h, bgra }
    }
}

pub struct Flake {
    /// Which of `FLAKES` it looks like.
    pub kind: usize,
    pub x: f64,
    /// Seconds from top to bottom, and how far along it is at the start, 0 to 1.
    pub falls: f64,
    pub along: f64,
    /// How far it drifts to each side, and the seconds that one way there and back takes.
    pub sway: f64,
    pub sways: f64,
}

/// Size of the picture and how strongly it shows: far, near and close by.
pub const FLAKES: [(f64, f32); 3] = [(5.0, 0.8), (9.0, 0.85), (18.0, 0.5)];

/// Enough flakes for a screen of this size, spread over it as if it had snowed for a while.
pub fn flakes(w: f64, h: f64) -> Vec<Flake> {
    let n = (w * h / 24_000.0).clamp(12.0, 110.0) as u64;
    (0..n)
        .map(|i| {
            let r = |k: u64| noise(100 + k, i as f32, 0.0, 1.0) as f64;
            let kind = [0, 0, 0, 1, 1, 1, 1, 2][i as usize % 8];
            let speed = [34.0, 52.0, 78.0][kind] * (0.8 + 0.4 * r(1));
            Flake { kind, x: w * (i as f64 + r(2)) / n as f64, falls: h / speed, along: r(3), sway: 8.0 + 16.0 * r(4), sways: 5.0 + 6.0 * r(5) }
        })
        .collect()
}

/// One of `FLAKES`: a small ball that is out of focus at its edge.
pub fn flake(kind: usize, scale: f64) -> Picture {
    let (size, strength) = FLAKES[kind];
    let n = (size * scale).ceil() as usize;
    let r = n as f32 / 2.0;
    let bgra = (0..n * n)
        .flat_map(|i| {
            let d = ((i % n) as f32 + 0.5 - r).hypot((i / n) as f32 + 0.5 - r) / r;
            let a = (-3.2 * d * d).exp() * ((1.0 - d) * 4.0).clamp(0.0, 1.0);
            [(a * strength * 255.0) as u8; 4]
        })
        .collect();
    Picture { w: n, h: n, bgra }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snow_grows_to_its_full_depth_and_no_further() {
        let mut d = Drift::new(1440.0, 1);
        let before = d.now.clone();
        d.grow(GROWS);
        assert!(d.now.iter().zip(&before).all(|(a, b)| a > b));
        (0..1000).for_each(|_| d.grow(GROWS));
        assert!(d.now.iter().all(|h| (DEEP * 0.3 - 0.1..=DEEP + 0.1).contains(h)));
    }

    #[test]
    fn the_pointer_sweeps_it_away_and_it_comes_back() {
        let mut d = Drift::new(1440.0, 1);
        (0..200).for_each(|_| d.grow(GROWS));
        let full = d.now.clone();
        assert_eq!(d.pointer(300.0, 500.0), (false, LOOK.0), "far above");
        assert_eq!(d.pointer(300.0, 40.0), (false, LOOK.1), "close, above the snow");
        assert_eq!(d.pointer(320.0, 40.0), (false, LOOK.1));
        for x in (320..=500).step_by(20) {
            d.pointer(x as f32, 6.0);
        }
        assert!(d.now[200] < 2.0, "swept: {}", d.now[200]);
        assert!(d.now[266] > full[266] + 2.0, "a heap in front");
        assert_eq!(d.now[500], full[500], "nothing elsewhere");
        assert!(!d.pointer(500.0, 6.0).0, "a pointer that rests moves nothing");
        (0..200).for_each(|_| d.grow(GROWS));
        assert!(d.now[200] > full[200] - 0.1);
    }

    #[test]
    fn any_screen_gets_a_strip_and_flakes() {
        for (w, h, s) in [(1024.0, 768.0, 1.0), (1512.0, 982.0, 2.0), (3440.0, 1440.0, 1.25), (853.0, 480.0, 1.5)] {
            let p = Drift::new(w, 3).draw(s);
            assert_eq!(p.bgra.len(), p.w * p.h * 4);
            assert!((p.w as f64 - w * s).abs() <= 3.0 * s && p.h as f64 == STRIP as f64 * s, "{}x{}", p.w, p.h);
            assert!(p.bgra.as_chunks::<4>().0.iter().all(|c| c[..3].iter().all(|v| *v <= c[3])), "colours fit under their cover");
            assert!(flakes(w, h).iter().all(|f| f.x <= w && f.falls > 3.0));
        }
        (0..3).for_each(|k| assert!(flake(k, 2.0).bgra.iter().any(|v| *v > 100)));
    }
}
