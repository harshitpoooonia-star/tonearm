//! Composes a still exactly as the app would: still COVER OUT.png [morning|bar] [paused] [cutout] [nolamp] [noalbum] [vivid] [day=HALFHOUR] [dim=STEP] [worn] [pile=COVER,COVER] [photo=PICTURE]
use tonearm::{light::*, photo::*, room::*, scene::*, wear};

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
    let look = Look { scene: has("morning") as usize + 2 * has("bar") as usize, lamp: !has("nolamp"), glow: if has("noalbum") { 0 } else { 2 + has("vivid") as u8 }, playing: !has("paused"), cutout: has("cutout"), day: number("day="), dim: number("dim=") };
    let worn = has("worn").then(|| wear::aged(&art, (wear::LOVED, 7)));
    let photo = a.iter().find_map(|x| x.strip_prefix("photo=")).map(|p| {
        let im = image::open(p).unwrap().thumbnail(KEPT as u32, KEPT as u32).to_rgb8();
        Photo { w: im.width() as usize, h: im.height() as usize, rgb: im.into_raw() }
    });
    let t = std::time::Instant::now();
    let r = render_room(Some(&art), worn.as_ref(), Some(&glow(&art)), look, &pile.iter().collect::<Vec<_>>(), photo.as_ref());
    let t1 = t.elapsed();
    let arm = render_arm(if look.playing { pose_at(0.3) } else { 0 }, &r.mix, look.scene, look.cutout);
    eprintln!("room {t1:?}, arm {:?}", t.elapsed() - t1);
    let mut out = r.back;
    let mut over = |x: usize, y: usize, p: [u8; 4]| {
        for (d, s) in out.bgra[(y * W + x) * 4..][..4].iter_mut().zip(p) {
            *d = (s as u32 + *d as u32 * (255 - p[3] as u32) / 255).min(255) as u8;
        }
    };
    for (i, p) in arm.bgra.as_chunks::<4>().0.iter().enumerate() {
        over(CROP[0] + i % arm.w, CROP[1] + i / arm.w, *p);
    }
    let n = LABEL_SIZE * 3;
    let to = square_to_quad(&LABEL);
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
    for (i, p) in r.spindle.bgra.as_chunks::<4>().0.iter().enumerate() {
        over(SPINDLE[0] + i % r.spindle.w, SPINDLE[1] + i / r.spindle.w, *p);
    }
    let rgba = out.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    image::RgbaImage::from_raw(W as u32, H as u32, rgba).unwrap().save(&a[1]).unwrap();
}
