//! Puts the snow on a screenshot, to judge it: snow SCREEN.png OUT.png PIXELS_PER_POINT POINTS_BELOW_THE_SNOW MINUTES [swept]
use image::RgbaImage;
use tonearm::{room::Picture, snow::*};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<f64>().unwrap();
    let mut im = image::open(&a[0]).unwrap().to_rgba8();
    let (scale, under) = (n(2), n(3));
    let (w, h) = (im.width() as f64 / scale, im.height() as f64 / scale - under);
    let mut d = Drift::new(w, 1);
    (0..(n(4) * 60.0 / GROWS as f64) as usize).for_each(|_| d.grow(GROWS));
    if a.len() > 5 {
        (0..40).for_each(|i| _ = d.pointer((w * 0.55) as f32 + i as f32 * 4.0, 5.0));
    }
    let t = std::time::Instant::now();
    let p = d.draw(scale);
    eprintln!("{} x {} in {:?}", p.w, p.h, t.elapsed());
    for f in flakes(w, h) {
        let q = flake(f.kind, scale);
        put(&mut im, &q, (f.x * scale) as i64, (f.along * h * scale) as i64);
    }
    put(&mut im, &p, 0, ((h - STRIP as f64) * scale) as i64);
    im.save(&a[1]).unwrap();
}

fn put(im: &mut RgbaImage, p: &Picture, x: i64, y: i64) {
    for (i, s) in p.bgra.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (x + (i % p.w) as i64, y + (i / p.w) as i64);
        if (0..im.width() as i64).contains(&x) && (0..im.height() as i64).contains(&y) {
            let d = im.get_pixel_mut(x as u32, y as u32);
            for k in 0..3 {
                d.0[k] = (s[2 - k] as u32 + d.0[k] as u32 * (255 - s[3] as u32) / 255).min(255) as u8;
            }
        }
    }
}
