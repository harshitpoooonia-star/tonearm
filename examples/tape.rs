//! Draws a mixtape's picture without the app: tape OUT.png DESIGN [SONGS]
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use tonearm::{lyrics::FACES, scene::LYRIC_SIZE, tape::*};

pub fn sample(n: usize) -> Tape {
    let songs = [("Harvest Moon", "Neil Young", 303, 0xc8803a), ("So What", "Miles Davis", 545, 0x2f5f8f), ("Pink Moon", "Nick Drake", 124, 0xd98a94), ("Clair de Lune", "Claude Debussy", 310, 0x7d8fa8), ("Just a Song Before I Go", "Crosby, Stills & Nash", 132, 0x8f9a4e), ("Teardrop", "Massive Attack", 330, 0x3b3f46), ("Dreams", "Fleetwood Mac", 257, 0xd8cdb2), ("Glory Box", "Portishead", 305, 0x24646b), ("This Must Be the Place", "Talking Heads", 296, 0xc4412f), ("Golden Hour", "Kacey Musgraves", 198, 0xe2ab3c)];
    let song = |&(t, a, seconds, c): &(&str, &str, u64, u32)| Song { title: t.into(), artist: a.into(), seconds, colour: [(c >> 16) as u8, (c >> 8) as u8, c as u8] };
    Tape { title: "Songs for the long way home".into(), to: "Mia".into(), songs: songs[..n].iter().map(song).collect() }
}

#[allow(dead_code)] // `window` only wants the songs and the letters
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let tape = sample(a.get(3).map_or(10, |v| v.parse().unwrap()));
    let rgb = tape.sheet(a[2].parse().unwrap(), &mut pen);
    image::RgbImage::from_raw(SHEET as u32, (rgb.len() / SHEET / 3) as u32, rgb).unwrap().save(&a[1]).unwrap();
}

/// One line in the middle, or something in two lines if it is too wide.
pub fn pen(text: &str, size: f64, style: u8) -> Vec<u8> {
    let (w, h) = LYRIC_SIZE;
    let font = FontRef::try_from_slice(FACES[style as usize - 1].1).unwrap();
    let f = font.as_scaled(PxScale::from(size as f32 * font.height_unscaled() / font.units_per_em().unwrap()));
    let mut out = vec![0u8; w * h];
    let wide: f32 = text.chars().map(|c| f.h_advance(f.glyph_id(c))).sum();
    let mut x = (w as f32 - wide) / 2.0;
    if x < 0.0 {
        return vec![255; w * h];
    }
    for c in text.chars() {
        let id = f.glyph_id(c);
        if let Some(o) = f.outline_glyph(id.with_scale_and_position(f.scale(), ab_glyph::point(x, (h as f32 - f.height()) / 2.0 + f.ascent()))) {
            let b = o.px_bounds();
            o.draw(|gx, gy, v| {
                let (px, py) = (gx as i32 + b.min.x as i32, gy as i32 + b.min.y as i32);
                if (0..w as i32).contains(&px) && (0..h as i32).contains(&py) {
                    let o = &mut out[py as usize * w + px as usize];
                    *o = (*o as f32 + v * 255.0).min(255.0) as u8;
                }
            });
        }
        x += f.h_advance(id);
    }
    out
}
