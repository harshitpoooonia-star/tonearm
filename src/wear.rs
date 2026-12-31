//! What years of love do to a sleeve: pale corners, scuffed edges and the ring of the record inside.
use crate::light::Art;

/// FNV-1a. Has to stay the same forever, since the notes are found by it.
pub fn key(s: &str) -> u64 {
    s.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

/// How worn a record is, `0..=LEVELS`, and what makes its marks its own.
pub type Wear = (u8, u64);
pub const LEVELS: u8 = 16;
/// What a record looks like that its owner says they love.
pub const LOVED: u8 = 12;

/// Smooth noise, `0..1`, about `n` lumps across the sleeve.
pub(crate) fn noise(seed: u64, x: f32, y: f32, n: f32) -> f32 {
    let (x, y) = (x * n, y * n);
    let at = |i: f32, j: f32| {
        let mut h = seed ^ (i as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (j as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        h = (h ^ h >> 29).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (h ^ h >> 32) as u32 as f32 / u32::MAX as f32
    };
    let soft = |t: f32| t * t * (3.0 - 2.0 * t);
    let (i, j, u, v) = (x.floor(), y.floor(), soft(x.fract()), soft(y.fract()));
    let row = |j: f32| at(i, j) * (1.0 - u) + at(i + 1.0, j) * u;
    row(j) * (1.0 - v) + row(j + 1.0) * v
}

/// The cover as this owner's copy would look.
pub fn aged(art: &Art, (level, seed): Wear) -> Art {
    const BOARD: [f32; 3] = [226.0, 218.0, 203.0];
    let (w, n) = (level.min(LEVELS) as f32 / LEVELS as f32, art.size as f32);
    let step = |from: f32, to: f32, v: f32| ((v - from) / (to - from)).clamp(0.0, 1.0);
    // a sleeve is never held in the same place twice, so the ring sits a little off
    let (cx, cy) = (0.5 + (noise(seed, 0.5, 0.5, 7.0) - 0.5) * 0.02, 0.5 + (noise(seed, 0.2, 0.7, 7.0) - 0.5) * 0.02);
    let mut out = art.clone();
    for (i, p) in out.rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let (x, y) = (((i % art.size) as f32 + 0.5) / n, ((i / art.size) as f32 + 0.5) / n);
        let grain = noise(seed, x, y, 90.0) * 0.6 + noise(seed ^ 1, x, y, 210.0) * 0.4;
        let patch = noise(seed ^ 2, x, y, 6.0);
        let (ex, ey) = (x.min(1.0 - x), y.min(1.0 - y));
        // the board shows through where hands and shelves rub: along the edges, most of all at the corners
        let reach = w * (0.006 + 0.022 * patch * patch);
        let edge = 1.0 - step(0.0, reach + 1e-4, ex.min(ey) - (grain - 0.5) * 0.012 * w);
        let corner = 1.0 - step(0.0, w * 0.075 * (0.5 + patch) + 1e-4, ex + ey - (grain - 0.5) * 0.05 * w);
        // the ring the record presses into the paper, broken up where the print holds
        let r = (x - cx).hypot(y - cy);
        let ring = (1.0 - ((r - 0.468) / (0.006 + 0.016 * w)).abs()).max(0.0) * step(0.62 - 0.38 * w, 0.95, grain * 0.55 + patch * 0.45 + 0.15 * w);
        let rub = (1.0 - ((r - 0.43) / 0.05).abs()).max(0.0) * step(0.55, 0.9, grain) * 0.35;
        let bare = (edge.max(corner) * 0.85).max((ring * 0.75).max(rub) * w.sqrt()).min(1.0);
        for (v, b) in p.iter_mut().zip(BOARD) {
            let faded = *v as f32 * (1.0 - 0.10 * w) + 16.0 * w;
            *v = (faded + (b - faded) * bare) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_wear_shows_more_and_every_copy_differs() {
        let new = Art { size: 160, rgb: [30, 40, 90].repeat(160 * 160) };
        let off = |a: &Art, b: &Art| a.rgb.iter().zip(&b.rgb).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>();
        assert!(aged(&new, (0, 7)).rgb == new.rgb, "a new record looks new");
        let marks: Vec<u64> = [2, 8, 16].map(|l| off(&aged(&new, (l, 7)), &new)).into();
        assert!(marks[0] > 0 && marks[1] > marks[0] * 2 && marks[2] > marks[1], "{marks:?}");
        assert!(off(&aged(&new, (12, 7)), &aged(&new, (12, 8))) > marks[2] / 10, "marks are the record's own");
        assert!(aged(&new, (12, 7)).rgb == aged(&new, (12, 7)).rgb, "and stay where they are");
    }
}
