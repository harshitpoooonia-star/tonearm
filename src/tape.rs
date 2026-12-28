//! A mixtape: songs in an order, a title, someone it is for, and a sleeve painted from the colours of the songs.
use crate::deck::Track;
use crate::light::Art;
use crate::scene::LYRIC_SIZE;
use crate::settings::{HANDWRITTEN, PRINT};
use crate::shelf::colour;
use crate::wear::{key, noise};

/// Songs that fit, as few as on one side of a tape.
pub const SONGS: usize = 10;
/// Pixels across the sleeve and the list below it, as a picture to give away.
pub const SHEET: usize = 1600;

/// Draws words as `deck::Stage::letters` does.
pub type Pen<'a> = &'a mut dyn FnMut(&str, f64, u8) -> Vec<u8>;

#[derive(Clone, PartialEq, Debug)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub seconds: u64,
    pub colour: [u8; 3],
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Tape {
    pub title: String,
    pub to: String,
    pub songs: Vec<Song>,
}

const PAPER: [f32; 3] = [240.0, 231.0, 214.0];
const INK: [f32; 3] = [44.0, 37.0, 33.0];

type Px = [f32; 3];

fn mix(a: Px, b: Px, t: f32) -> Px {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t.clamp(0.0, 1.0))
}

fn step(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Sheet {
    w: usize,
    h: usize,
    px: Vec<Px>,
}

impl Sheet {
    fn rgb(&self) -> Vec<u8> {
        self.px.iter().flatten().map(|v| v.clamp(0.0, 255.0) as u8).collect()
    }

    /// One line of words: where it begins, or ends if `right`, its middle, how tall its letters are and how wide it may get.
    fn write(&mut self, pen: Pen, text: &str, style: u8, [x, y, tall, wide]: [f32; 4], colour: Px, right: bool) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let (w, h) = LYRIC_SIZE;
        let letters: usize = text.chars().map(|c| if c >= '\u{2E80}' { 2 } else { 1 }).sum();
        let mut size = (w as f32 * 1.7 / letters as f32).clamp(24.0, 190.0);
        let (strip, from, to) = loop {
            let s = pen(text, size as f64, style);
            let row = |y: usize| s[y * w..][..w].iter().any(|v| *v > 40);
            let used = (0..h).rev().find(|y| row(*y)).unwrap_or(0).saturating_sub((0..h).find(|y| row(*y)).unwrap_or(0)) as f32;
            // two lines: it was too wide
            if used > size * 1.5 && size > 14.0 {
                size *= 0.8;
                continue;
            }
            let column = |x: usize| (0..h).any(|y| s[y * w + x] > 40);
            break match ((0..w).find(|x| column(*x)), (0..w).rev().find(|x| column(*x))) {
                (Some(a), Some(b)) => (s, a as f32, b as f32 + 1.0),
                _ => return,
            };
        };
        let k = (tall / size).min(wide / (to - from));
        let left = if right { x - (to - from) * k } else { x };
        let n = ((1.0 / k).ceil() as usize).clamp(2, 6);
        let (y0, y1) = ((y - h as f32 / 2.0 * k).max(0.0) as usize, ((y + h as f32 / 2.0 * k) as usize).min(self.h));
        for py in y0..y1 {
            for px in left.max(0.0) as usize..((left + (to - from) * k).ceil() as usize).min(self.w) {
                let mut sum = 0.0;
                for i in 0..n * n {
                    let sx = (px as f32 + ((i % n) as f32 + 0.5) / n as f32 - left) / k + from - 0.5;
                    let sy = (py as f32 + ((i / n) as f32 + 0.5) / n as f32 - y) / k + h as f32 / 2.0 - 0.5;
                    let at = |x: f32, y: f32| if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 { 0.0 } else { strip[y as usize * w + x as usize] as f32 };
                    let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
                    let (ax, ay) = (sx.floor(), sy.floor());
                    sum += (at(ax, ay) * (1.0 - fx) + at(ax + 1.0, ay) * fx) * (1.0 - fy) + (at(ax, ay + 1.0) * (1.0 - fx) + at(ax + 1.0, ay + 1.0) * fx) * fy;
                }
                let p = &mut self.px[py * self.w + px];
                *p = mix(*p, colour, sum / (n * n) as f32 / 255.0 * 0.93);
            }
        }
    }
}

impl Tape {
    /// The song on now, if it can go on the tape.
    pub fn takes(&self, t: &Track) -> bool {
        self.songs.len() < SONGS && !t.title.trim().is_empty() && !self.songs.iter().any(|s| (&s.title, &s.artist) == (&t.title, &t.artist))
    }

    pub fn add(&mut self, t: &Track) {
        if self.takes(t) {
            self.songs.push(Song { title: t.title.clone(), artist: t.artist.clone(), seconds: t.length.as_secs(), colour: t.art.as_ref().map_or([150, 128, 104], colour) });
        }
    }

    pub fn load(text: &str) -> Tape {
        let mut tape = Tape::default();
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["title", t] => tape.title = t.into(),
                ["for", t] => tape.to = t.into(),
                ["song", seconds, c, title, artist] if tape.songs.len() < SONGS => {
                    if let (Ok(seconds), Ok(c)) = (seconds.parse(), u32::from_str_radix(c, 16)) {
                        tape.songs.push(Song { title: title.into(), artist: artist.into(), seconds, colour: [(c >> 16) as u8, (c >> 8) as u8, c as u8] });
                    }
                }
                _ => {}
            }
        }
        tape
    }

    pub fn text(&self) -> String {
        let flat = |s: &str| s.replace(char::is_control, " ");
        let mut out = format!("title\t{}\nfor\t{}\n", flat(&self.title), flat(&self.to));
        for s in &self.songs {
            let [r, g, b] = s.colour;
            out += &format!("song\t{}\t{r:02x}{g:02x}{b:02x}\t{}\t{}\n", s.seconds, flat(&s.title), flat(&s.artist));
        }
        out
    }

    /// A name for the picture that every system takes.
    pub fn file(&self) -> String {
        let name: String = self.title.trim().chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { ' ' } else { c }).collect();
        format!("{}.jpg", Some(name.trim_matches([' ', '.'])).filter(|n| !n.is_empty()).unwrap_or("Mixtape"))
    }

    /// `3 songs, 12 minutes`
    pub fn long(&self) -> String {
        let (n, m) = (self.songs.len(), (self.songs.iter().map(|s| s.seconds).sum::<u64>() + 30) / 60);
        format!("{n} song{}, {m} minute{}", if n == 1 { "" } else { "s" }, if m == 1 { "" } else { "s" })
    }

    /// The colours in order. Neighbours from one record still differ a little.
    fn colours(&self) -> Vec<Px> {
        let mut out: Vec<Px> = vec![];
        for (i, s) in self.songs.iter().enumerate() {
            let c = s.colour.map(f32::from);
            let near = out.last().is_some_and(|l| (0..3).map(|k| (l[k] - c[k]).abs()).sum::<f32>() < 45.0);
            out.push(if !near { c } else if i % 2 == 0 { mix(c, PAPER, 0.3) } else { mix(c, INK, 0.25) });
        }
        out
    }

    /// Where each song ends, as a part of the whole. A short one still shows.
    fn parts(&self) -> Vec<f32> {
        let long: Vec<f32> = self.songs.iter().map(|s| (s.seconds as f32).clamp(90.0, 600.0)).collect();
        let (all, mut sum) = (long.iter().sum::<f32>(), 0.0);
        long.iter().map(|l| { sum += l; sum / all }).collect()
    }

    /// Paints the sleeve into the top `n` pixels of a sheet `h` high.
    fn paint(&self, design: u8, n: usize, h: usize, pen: Pen) -> Sheet {
        let (colours, parts, seed) = (self.colours(), self.parts(), key(&self.title));
        let one = 1.0 / n as f32;
        // print that sits in the grain of the paper
        let grip = |x: f32, y: f32| 0.965 - 0.10 * step(0.62, 0.95, noise(3, x, y, 420.0)) - 0.05 * noise(4, x, y, 60.0);
        let mut px = vec![[0.0; 3]; n * h];
        let dot = |i: usize| -> Px {
            let (x, y) = (((i % n) as f32 + 0.5) * one, ((i / n) as f32 + 0.5) * one);
            let fibre = noise(1, x, y, 300.0) * 5.0 + noise(2, x * 0.35, y, 90.0) * 5.0 - 5.0;
            let mut p = PAPER.map(|v| v + fibre);
            if y < 1.0 && !colours.is_empty() {
                p = match design {
                    0 => rings(p, x, y, one, &colours, &parts, grip(x, y)),
                    1 => strokes(p, x, y, &colours, &parts, seed),
                    _ => hills(x, y, one, &colours, seed, fibre),
                };
            }
            p
        };
        let band = h.div_ceil(4) * n;
        std::thread::scope(|s| {
            for (b, part) in px.chunks_mut(band).enumerate() {
                let dot = &dot;
                s.spawn(move || part.iter_mut().enumerate().for_each(|(i, p)| *p = dot(b * band + i)));
            }
        });
        let mut s = Sheet { w: n, h, px };
        let title = self.title.trim();
        // a long title takes two lines, broken near its middle
        let mid = title.char_indices().filter(|c| c.1 == ' ').min_by_key(|c| (c.0 as i32 * 2 - title.len() as i32).abs()).map(|c| c.0).filter(|_| title.chars().count() > 14);
        let (a, b) = mid.map_or((title, ""), |m| title.split_at(m));
        let (tall, style) = if design == 0 { (0.105, PRINT) } else { (0.125, HANDWRITTEN) };
        for (i, line) in [a, b].into_iter().enumerate() {
            let y = 0.115 + i as f32 * tall * 1.02;
            s.write(pen, line, style, [0.065, y, tall, 0.87].map(|v| v * n as f32), INK, false);
        }
        s
    }

    /// The sleeve, `n` pixels wide and high.
    pub fn sleeve(&self, design: u8, n: usize, pen: Pen) -> Art {
        Art { size: n, rgb: self.paint(design, n, n, pen).rgb() }
    }

    /// The whole picture, `SHEET` pixels wide, straight RGB.
    pub fn sheet(&self, design: u8, pen: Pen) -> Vec<u8> {
        let w = SHEET;
        let mut s = self.paint(design, w, 1850 + 54 * self.songs.len().max(1), pen);
        let (left, right) = (104.0, w as f32 - 104.0);
        let to = self.to.trim();
        let soft = mix(PAPER, INK, 0.68);
        let long = self.long();
        s.write(pen, &if to.is_empty() { "Side A".into() } else { format!("For {to}") }, HANDWRITTEN, [left, 1706.0, 84.0, 860.0], INK, false);
        s.write(pen, &long, HANDWRITTEN, [right, 1712.0, 46.0, 460.0], soft, true);
        for (i, (song, c)) in self.songs.iter().zip(self.colours()).enumerate() {
            let y = 1812.0 + i as f32 * 54.0;
            for py in (y - 20.0) as usize..(y + 20.0) as usize {
                for px in left as usize..left as usize + 40 {
                    let d = (px as f32 + 0.5 - left - 16.0).hypot(py as f32 + 0.5 - y);
                    let p = &mut s.px[py * w + px];
                    *p = mix(*p, c, (14.5 - d).clamp(0.0, 1.0) * 0.95);
                }
            }
            let what = if song.artist.trim().is_empty() { song.title.clone() } else { format!("{}, {}", song.title, song.artist) };
            s.write(pen, &what, HANDWRITTEN, [left + 58.0, y, 48.0, 1160.0], INK, false);
            if song.seconds > 0 {
                s.write(pen, &format!("{}:{:02}", song.seconds / 60, song.seconds % 60), HANDWRITTEN, [right, y, 44.0, 120.0], soft, true);
            }
        }
        s.rgb()
    }
}

/// The songs as the grooves of one great record that is half out of the picture. The first is on the outside.
fn rings(p: Px, x: f32, y: f32, one: f32, colours: &[Px], parts: &[f32], grip: f32) -> Px {
    const R: f32 = 0.67;
    const HOLE: f32 = 0.105;
    let r = (x - 0.94).hypot(y - 0.96);
    let done = (R - r) / (R - HOLE);
    if r > R + one || r < HOLE - one {
        // the label and its hole
        let dot = ((0.018 - r) / one + 0.5).clamp(0.0, 1.0);
        return mix(p, INK, dot * 0.9);
    }
    let i = parts.iter().position(|e| done < *e).unwrap_or(parts.len() - 1);
    let from = if i == 0 { 0.0 } else { parts[i - 1] };
    let gap = 0.0045 / (R - HOLE);
    let soft = one / (R - HOLE);
    let ink = ((done - from - gap) / soft + 0.5).clamp(0.0, 1.0) * ((parts[i] - gap - done) / soft + 0.5).clamp(0.0, 1.0);
    // a few finer grooves, where the light would catch
    let groove = ((r * 520.0).sin() * 0.5 + 0.5).powi(6) * 0.05;
    mix(p, mix(colours[i], [255.0; 3], groove), ink * grip)
}

/// One stroke of a wide brush for each song, longer ones thicker.
fn strokes(p: Px, x: f32, y: f32, colours: &[Px], parts: &[f32], seed: u64) -> Px {
    const TOP: f32 = 0.36;
    const LOW: f32 = 0.945;
    let mut out = p;
    for (i, c) in colours.iter().enumerate() {
        let from = TOP + (LOW - TOP) * if i == 0 { 0.0 } else { parts[i - 1] };
        let to = TOP + (LOW - TOP) * parts[i];
        let s = seed ^ (i as u64 + 1) * 77;
        // a hand is never quite level
        let lean = (noise(s, x * 0.5, 0.3, 3.0) - 0.5) * 0.016;
        let (mid, half) = ((from + to) / 2.0 + lean, (to - from) / 2.0 - 0.004);
        let inside = half - (y - mid).abs();
        if inside < -0.01 {
            continue;
        }
        let hair = noise(s ^ 5, x * 0.012, y, 420.0);
        let edge = step(-0.0018, 0.0018, inside + (noise(s ^ 6, x, y, 30.0) - 0.5) * 0.005);
        let begin = 0.065 + noise(s ^ 7, 0.0, y, 34.0) * 0.010 + noise(s ^ 11, 0.0, y, 170.0) * 0.007;
        let end = 0.93 - noise(s ^ 8, 0.0, y, 46.0) * 0.075 - noise(s ^ 9, 0.5, 0.5, 9.0) * 0.05;
        let on = step(begin - 0.004, begin + 0.004, x) * step(end + 0.012, end - 0.012, x);
        // the brush runs dry on the way
        let dry = step(0.40, 1.0, (x - begin) / (end - begin)) * 0.80;
        let paint = 1.0 - step(0.30, 0.62, hair * 0.7 + noise(s ^ 10, x, y, 190.0) * 0.3) * dry;
        let body = mix(*c, if hair > 0.5 { [255.0; 3] } else { INK }, (hair - 0.5).abs() * 0.22);
        out = mix(out, body, edge * on * paint * 0.96);
    }
    out
}

/// A row of hills for each song, the last one nearest, under a sun in the colour of the first.
fn hills(x: f32, y: f32, one: f32, colours: &[Px], seed: u64, fibre: f32) -> Px {
    let n = colours.len() as f32;
    let haze = mix(PAPER, colours[0], 0.16);
    let sky = mix(mix(PAPER, colours[colours.len() - 1], 0.10), haze, step(0.0, 0.6, y));
    let sun = (0.105 - (x - 0.74).hypot(y - 0.43)) / one + 0.5;
    let mut p = mix(sky, mix(colours[0], [255.0, 244.0, 224.0], 0.18), sun.clamp(0.0, 1.0) * 0.95);
    for (i, c) in colours.iter().enumerate() {
        let near = (i as f32 + 1.0) / n;
        let base = 0.50 + 0.40 * i as f32 / n.max(3.0);
        let s = seed ^ (i as u64 + 1) * 131;
        let ridge = base - (noise(s, x, 0.5, 1.6 + near) - 0.5) * (0.09 + 0.45 / n.max(3.0)) - (noise(s ^ 2, x, 0.5, 6.0) - 0.5) * 0.035 - (noise(s ^ 3, x, 0.5, 26.0) - 0.5) * 0.006;
        let on = ((y - ridge) / one + 0.5).clamp(0.0, 1.0);
        if on > 0.0 {
            // far hills fade into the air, and mist lies at their feet
            let air = (1.0 - near) * 0.42 + step(0.02, 0.30, y - ridge) * 0.20;
            let body = mix(mix(*c, INK, 0.10 * near), haze, air);
            p = mix(p, body, on);
        }
    }
    p.map(|v| v + fibre)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    pub fn song(title: &str, artist: &str, seconds: u64) -> Track {
        Track { title: title.into(), artist: artist.into(), length: Duration::from_secs(seconds), art: Some(Art { size: 32, rgb: [200, 40, 30].repeat(1024) }), ..Default::default() }
    }

    #[test]
    fn songs_go_on_the_tape_once_and_come_back() {
        let mut t = Tape { title: "For the\tdrive".into(), to: "Mia".into(), ..Default::default() };
        t.add(&song("One", "A", 200));
        t.add(&song("One", "A", 200));
        t.add(&song("", "", 0));
        assert_eq!((t.file().as_str(), Tape::default().file().as_str()), ("For the drive.jpg", "Mixtape.jpg"));
        assert_eq!(Tape { title: "..a/b?".into(), ..Default::default() }.file(), "a b.jpg");
        assert_eq!((t.songs.len(), t.long().as_str()), (1, "1 song, 3 minutes"));
        let back = Tape::load(&(t.text() + "news\tfrom a later version\nsong\tx\ty\tz\tw\n"));
        assert_eq!((back.title.as_str(), &back.to, &back.songs), ("For the drive", &t.to, &t.songs));
        (0..20).for_each(|i| t.add(&song(&i.to_string(), "A", 60)));
        assert_eq!(t.songs.len(), SONGS);
    }

    #[test]
    fn every_design_shows_every_song() {
        // a pen that makes blocks and, like the real ones, breaks what is too wide
        let mut pen = |t: &str, size: f64, _: u8| {
            let (w, h) = LYRIC_SIZE;
            let (wide, tall) = (t.len() as f64 * size * 0.5, size);
            let lines = (wide / w as f64).ceil();
            let (hw, hh) = ((wide / lines / 2.0) as usize, (tall * lines / 2.0) as usize);
            (0..w * h).map(|i| if (i % w).abs_diff(w / 2) < hw && (i / w).abs_diff(h / 2) < hh.min(h / 2) { 255 } else { 0 }).collect()
        };
        let mut t = Tape { title: "A title that is rather long for a sleeve".into(), to: "someone".into(), ..Default::default() };
        for design in 0..3 {
            assert!(t.sleeve(design, 120, &mut pen).rgb.len() == 120 * 120 * 3, "an empty tape has a sleeve too");
        }
        for (i, c) in [[210, 30, 30], [30, 160, 60], [30, 60, 220]].into_iter().enumerate() {
            t.add(&song(&format!("A song with a very long name {i}").repeat(4), "B", 30 + i as u64 * 500));
            t.songs[i].colour = c;
        }
        for design in 0..3 {
            let a = t.sleeve(design, 320, &mut pen);
            for k in 0..3 {
                let n = a.rgb.as_chunks::<3>().0.iter().filter(|p| (0..3).all(|j| j == k || p[k] as i32 > p[j] as i32 + 40)).count();
                assert!(n > 320 * 320 / 60, "design {design} colour {k}: {n}");
            }
        }
        assert_eq!(t.sheet(1, &mut pen).len(), SHEET * 2012 * 3);
    }
}
