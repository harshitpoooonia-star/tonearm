//! Composes a still exactly as the app would: still COVER OUT.png [morning|bar|cafe] [horn|glass|upright|club|suitcase|speaker|jukebox] [paused] [cutout] [nolamp] [noalbum] [vivid] [day=HALFHOUR] [dim=STEP] [deep] [left=N] [middle=N] [front=N] [chalk=PART,PART] [at=PART] [worn] [pile=COVER,COVER] [photo=PICTURE] [line=WORDS font=FILE style=N] [view=N] [screen=WIDTHxHEIGHT]
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tonearm::{deck::{fit, ring, wall}, lyrics, settings::*, light::*, photo::*, room::*, scene::*, wear};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| a.iter().any(|x| x == s);
    let load = |p: &str| {
        let im = image::open(p).unwrap().to_rgb8();
        Art { size: im.width().min(im.height()) as usize, rgb: im.into_raw() }
    };
    let number = |k: &str| a.iter().find_map(|x| x.strip_prefix(k)?.parse().ok()).unwrap_or(0);
    let art = load(&a[0]);
    let pile: Vec<Art> = a.iter().filter_map(|x| x.strip_prefix("pile=")).flat_map(|x| x.split(',')).map(load).collect();
    let player = ["classic", "horn", "glass", "upright", "club", "suitcase", "speaker", "jukebox"].iter().position(|n| has(n)).unwrap_or(0);
    let p = &MACHINES[player];
    let at = a.iter().find_map(|x| x.strip_prefix("at=")?.parse().ok()).unwrap_or(0.3);
    let look = Look { player, scene: ["night", "morning", "bar", "cafe"].iter().position(|n| has(n)).unwrap_or(0), lamp: !has("nolamp"), glow: if has("noalbum") { 0 } else { 2 + has("vivid") as u8 }, playing: !has("paused"), cutout: has("cutout"), day: number("day="), dim: number("dim="), deep: has("deep"), things: ["left=", "middle=", "front="].map(&number) };
    let worn = has("worn").then(|| wear::aged(&art, (wear::LOVED, 7)));
    let photo = a.iter().find_map(|x| x.strip_prefix("photo=")).map(|p| {
        let im = image::open(p).unwrap().thumbnail(KEPT as u32, KEPT as u32).to_rgb8();
        Photo { w: im.width() as usize, h: im.height() as usize, rgb: im.into_raw() }
    });
    let rings: Vec<f32> = a.iter().filter_map(|x| x.strip_prefix("chalk=")).flat_map(|x| x.split(',')).map(|v| ring(p, v.parse().unwrap())).collect();
    let t = std::time::Instant::now();
    let r = render_room(Some(&art), worn.as_ref(), Some(&glow(&art)), look, &pile.iter().collect::<Vec<_>>(), &Own { photo: photo.as_ref(), chalk: &rings });
    let t1 = t.elapsed();
    let arm = render_arm(if look.playing { p.pose_at(at) } else { 0 }, &r.mix, look, &r.chalk);
    eprintln!("room {t1:?}, arm {:?}", t.elapsed() - t1);
    let mut out = r.back;
    let mut over = |x: usize, y: usize, p: [u8; 4]| {
        for (d, s) in out.bgra[(y * W + x) * 4..][..4].iter_mut().zip(p) {
            *d = (s as u32 + *d as u32 * (255 - p[3] as u32) / 255).min(255) as u8;
        }
    };
    let n = LABEL_SIZE * 3;
    let to = square_to_quad(&p.label);
    let mut acc = std::collections::HashMap::<(usize, usize), ([u32; 4], u32)>::new();
    for i in 0..n * n {
        let (u, v) = ((i % n) as f64 / n as f64, (i / n) as f64 / n as f64);
        let (x, y) = project(&to, u, v);
        let e = acc.entry((x as usize, y as usize)).or_default();
        let q = &r.label.bgra[(i / n / 3 * LABEL_SIZE + i % n / 3) * 4..][..4];
        (0..4).for_each(|k| e.0[k] += q[k] as u32);
        e.1 += 1;
    }
    for ((x, y), (s, c)) in acc {
        over(x, y, s.map(|v| (v / c) as u8));
    }
    for (i, c) in r.spindle.bgra.as_chunks::<4>().0.iter().enumerate() {
        over(p.spindle[0] + i % r.spindle.w, p.spindle[1] + i / r.spindle.w, *c);
    }
    for (i, c) in arm.bgra.as_chunks::<4>().0.iter().enumerate() {
        over(p.crop[0] + i % arm.w, p.crop[1] + i / arm.w, *c);
    }
    let text = |k: &str| a.iter().find_map(|x| x.strip_prefix(k));
    let screen = text("screen=").and_then(|s| s.split_once('x')).map_or((W as f64, H as f64), |(w, h)| (w.parse().unwrap(), h.parse().unwrap()));
    let mut set = tonearm::settings::load(|_| None);
    (set[FRAMING], set[OWN], set[PLAYER]) = (number("view="), look.cutout as u8, player as u8);
    let at = fit(screen.0, screen.1, &set);
    if let Some(line) = text("line=") {
        let (font, size, style) = (FontVec::try_from_vec(std::fs::read(text("font=").unwrap()).unwrap()).unwrap(), lyrics::size(line) as f32, number("style="));
        let f = font.as_scaled(PxScale::from(size * 1.2));
        let wide = |l: &str| l.chars().map(|c| f.h_advance(f.glyph_id(c))).sum::<f32>();
        let mut lines = vec![String::new()];
        for word in line.split(' ') {
            let l = lines.last_mut().unwrap();
            let longer = format!("{l}{}{word}", if l.is_empty() { "" } else { " " });
            if wide(&longer) > LYRIC_SIZE.0 as f32 { lines.push(word.into()) } else { *l = longer }
        }
        let mut cover = vec![0u8; LYRIC_SIZE.0 * LYRIC_SIZE.1];
        for (n, l) in lines.iter().enumerate() {
            let (mut x, y) = ((LYRIC_SIZE.0 as f32 - wide(l)) / 2.0, (LYRIC_SIZE.1 as f32 - lines.len() as f32 * f.height()) / 2.0 + n as f32 * f.height() + f.ascent());
            for c in l.chars() {
                let id = f.glyph_id(c);
                if let Some(o) = f.outline_glyph(id.with_scale_and_position(f.scale(), ab_glyph::point(x, y))) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, v| cover[(gy as usize + b.min.y as usize) * LYRIC_SIZE.0 + gx as usize + b.min.x as usize] = (v * 255.0).min(255.0) as u8);
                }
                x += f.h_advance(id);
            }
        }
        let words = letter(&cover, &r.ink, style, look.cutout);
        let m = invert(&square_to_quad(&wall(p, screen.0, at)));
        for y in 0..H * 3 / 5 {
            for x in 0..W {
                let (u, v) = project(&m, x as f64 + 0.5, y as f64 + 0.5);
                if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                    let q = (v * words.h as f64) as usize * words.w + (u * words.w as f64) as usize;
                    let s: [u8; 4] = words.bgra[q * 4..][..4].try_into().unwrap();
                    for (d, c) in out.bgra[(y * W + x) * 4..][..4].iter_mut().zip(s) {
                        *d = (c as u32 + *d as u32 * (255 - s[3] as u32) / 255).min(255) as u8;
                    }
                }
            }
        }
    }
    let rgba = out.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let all = image::RgbaImage::from_raw(W as u32, H as u32, rgba).unwrap();
    // what a display of this size shows
    let part = |v: f64| (v / at.0).round() as u32;
    image::imageops::crop_imm(&all, part(-at.1), part(-at.2), part(screen.0), part(screen.1)).to_image().save(&a[1]).unwrap();
}
