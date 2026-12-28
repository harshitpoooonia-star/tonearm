//! Composes a still exactly as the app would: still COVER OUT.png [morning|bar] [horn|glass|upright|club|suitcase] [at=0.3] [paused] [cutout] [nolamp] [noalbum] [vivid] [day=HALFHOUR] [dim=STEP] [worn] [pile=COVER,COVER]
use tonearm::{light::*, room::*, scene::*, wear};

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
    let player = ["classic", "horn", "glass", "upright", "club", "suitcase"].iter().position(|n| has(n)).unwrap_or(0);
    let p = &MACHINES[player];
    let at = a.iter().find_map(|x| x.strip_prefix("at=")?.parse().ok()).unwrap_or(0.3);
    let look = Look { player, scene: has("morning") as usize + 2 * has("bar") as usize, lamp: !has("nolamp"), glow: if has("noalbum") { 0 } else { 2 + has("vivid") as u8 }, playing: !has("paused"), cutout: has("cutout"), day: number("day="), dim: number("dim=") };
    let worn = has("worn").then(|| wear::aged(&art, (wear::LOVED, 7)));
    let t = std::time::Instant::now();
    let r = render_room(Some(&art), worn.as_ref(), Some(&glow(&art)), look, &pile.iter().collect::<Vec<_>>());
    let t1 = t.elapsed();
    let arm = render_arm(if look.playing { p.pose_at(at) } else { 0 }, &r.mix, look);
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
    let rgba = out.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    image::RgbaImage::from_raw(W as u32, H as u32, rgba).unwrap().save(&a[1]).unwrap();
}
