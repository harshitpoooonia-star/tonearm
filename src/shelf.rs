//! What a diary adds up to: the records in it, their covers, a year in colour, a letter about a month. Nothing in here
//! writes unless the diary is on, and nothing leaves this computer.
use crate::light::{Art, glow, srgb_to_linear};
use crate::log::civil;
use crate::mine::{Play, record};
use crate::deck::Track;
use crate::room::Picture;
use crate::wear::noise;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The options of `ORDER`.
pub const OFTEN: u8 = 1;
pub const COLOUR: u8 = 2;
pub const DUSTY: u8 = 3;
/// Days without it, after which a record that was played on several days has gathered dust.
const DUST: u64 = 60;

/// One record of the diary.
#[derive(Clone, Debug, PartialEq)]
pub struct Disc {
    pub key: u64,
    pub name: String,
    pub artist: String,
    /// The days it was first and last on.
    pub first: u64,
    pub last: u64,
    /// When it was on last, to the second.
    pub at: u64,
    pub songs: u64,
    pub days: u64,
    pub seconds: u64,
    pub colour: Option<[u8; 3]>,
}

fn key_of(p: &Play) -> Option<u64> {
    record(&Track { title: p.title.clone(), artist: p.artist.clone(), album: p.album.clone(), ..Default::default() })
}

/// Counts one more play. The record that was on last is first.
pub fn put(discs: &mut Vec<Disc>, p: &Play) -> Option<u64> {
    let (key, day) = (key_of(p)?, p.day());
    let i = discs.iter().position(|d| d.key == key);
    let mut d = i.map_or_else(|| start(key, p), |i| discs.remove(i));
    count(&mut d, p, day);
    discs.insert(0, d);
    Some(key)
}

fn start(key: u64, p: &Play) -> Disc {
    let name = if p.album.trim().is_empty() { &p.title } else { &p.album };
    Disc { key, name: name.clone(), artist: p.artist.clone(), first: p.day(), last: 0, at: 0, songs: 0, days: 0, seconds: 0, colour: None }
}

fn count(d: &mut Disc, p: &Play, day: u64) {
    d.days += (d.last != day) as u64;
    (d.first, d.last, d.at) = (d.first.min(day), day.max(d.last), p.at.max(d.at));
    d.songs += 1;
    d.seconds += p.seconds;
}

/// The records in these plays, the one that was on last first.
pub fn discs(plays: &[Play]) -> Vec<Disc> {
    let mut all: BTreeMap<u64, Disc> = BTreeMap::new();
    for p in plays {
        if let Some(key) = key_of(p) {
            count(all.entry(key).or_insert_with(|| start(key, p)), p, p.day());
        }
    }
    let mut v: Vec<_> = all.into_values().collect();
    v.sort_by_key(|d| std::cmp::Reverse(d.at));
    v
}

/// The crate as the user sorted it.
pub fn sorted(discs: &[Disc], order: u8, today: u64) -> Vec<&Disc> {
    let mut v: Vec<&Disc> = discs.iter().filter(|d| order != DUSTY || d.days >= 3 && today.saturating_sub(d.last) >= DUST).collect();
    match order {
        OFTEN => v.sort_by_key(|d| std::cmp::Reverse((d.days, d.songs))),
        DUSTY => v.sort_by_key(|d| std::cmp::Reverse(d.days)),
        // around the wheel, then the greys from light to dark, then what has no cover
        COLOUR => v.sort_by_key(|d| d.colour.map_or((2, 0), |[r, g, b]| {
            let (r, g, b) = (r as i32, g as i32, b as i32);
            let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
            let c = hi - lo;
            if c * 5 < hi {
                return (1, 255 - hi);
            }
            let h = if hi == r { (g - b) * 60 / c } else if hi == g { 120 + (b - r) * 60 / c } else { 240 + (r - g) * 60 / c };
            (0, h.rem_euclid(360))
        })),
        _ => {}
    }
    v
}

/// How worn a record is from being played on so many days: nothing at first, and never as much as one the user loves.
pub fn handled(days: u64) -> u8 {
    if days < 4 { 0 } else { (1 + days / 4).min(crate::wear::LOVED as u64 - 3) as u8 }
}

// ------------------------------------------------------------ covers

/// Pixels across a kept cover, about.
pub const KEPT: usize = 320;
const MARK: &[u8; 4] = b"TC1\n";

/// Where a cover is, in the folder of the covers.
pub fn file(dir: &Path, key: u64) -> PathBuf {
    dir.join(format!("{key:016x}"))
}

/// The colour a cover is remembered by.
pub(crate) fn colour(art: &Art) -> [u8; 3] {
    let g = glow(art);
    let mean: [f32; 3] = std::array::from_fn(|k| art.rgb.iter().skip(k).step_by(3).map(|v| srgb_to_linear(*v)).sum::<f32>() * 3.0 / art.rgb.len() as f32);
    let vivid = |c: &[f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
    let plain = {
        let n = art.rgb.len() / 3;
        art.rgb.as_chunks::<3>().0.iter().map(|p| p.iter().max().unwrap() - p.iter().min().unwrap()).filter(|c| *c > 40).count() * 25 < n
    };
    let best = if plain { mean } else { g.wall.into_iter().chain(g.sleeve).max_by(|a, b| vivid(a).total_cmp(&vivid(b))).unwrap() };
    let hi = best[0].max(best[1]).max(best[2]).max(1e-4);
    // bright enough to see on dark glass, and dark covers still the darker ones
    let to = if plain { hi.clamp(0.1, 0.8) } else { 0.55 };
    // paint rather than light
    let c = best.map(|v| v / hi * to);
    let grey = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    c.map(|v| ((v + (grey - v) * 0.22).powf(1.0 / 2.2) * 255.0) as u8)
}

/// A cover at five bits a pixel: for each four by four pixels two colours, and how far each pixel is between them.
fn pack(art: &Art) -> Vec<u8> {
    let art = art.small(KEPT);
    let n = art.size / 4;
    let mut out = MARK.to_vec();
    out.extend((n as u16).to_le_bytes());
    out.extend(colour(&art));
    for b in 0..n * n {
        let p: [[f32; 3]; 16] = std::array::from_fn(|i| {
            let at = ((b / n * 4 + i / 4) * art.size + b % n * 4 + i % 4) * 3;
            std::array::from_fn(|k| art.rgb[at + k] as f32)
        });
        let mean: [f32; 3] = std::array::from_fn(|k| p.iter().map(|c| c[k]).sum::<f32>() / 16.0);
        let dot = |a: &[f32; 3], b: &[f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let off = p.map(|c| [c[0] - mean[0], c[1] - mean[1], c[2] - mean[2]]);
        // the direction in which the colours differ most
        let mut axis = *off.iter().max_by(|a, b| dot(a, a).total_cmp(&dot(b, b))).unwrap();
        for _ in 0..4 {
            let next = off.iter().fold([0.0; 3], |s: [f32; 3], c| {
                let d = dot(c, &axis);
                [s[0] + c[0] * d, s[1] + c[1] * d, s[2] + c[2] * d]
            });
            let len = dot(&next, &next).sqrt();
            if len < 1e-3 {
                break;
            }
            axis = next.map(|v| v / len);
        }
        let len = dot(&axis, &axis).sqrt().max(1e-3);
        axis = axis.map(|v| v / len);
        let along = off.map(|c| dot(&c, &axis));
        let (lo, hi) = along.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        for end in [lo, hi] {
            out.extend((0..3).map(|k| (mean[k] + axis[k] * end).round().clamp(0.0, 255.0) as u8));
        }
        let step = |v: f32| ((v - lo) / (hi - lo).max(1e-3) * 3.0).round() as u32;
        out.extend(along.iter().enumerate().fold(0, |bits, (i, v)| bits | step(*v) << (2 * i)).to_le_bytes());
    }
    out
}

fn unpack(b: &[u8]) -> Option<Art> {
    let n = u16::from_le_bytes(b.strip_prefix(MARK)?.get(..2)?.try_into().ok()?) as usize;
    let blocks = b.get(9..)?;
    if n == 0 || n > 256 || blocks.len() != n * n * 10 {
        return None;
    }
    let mut rgb = vec![0; n * n * 48];
    for (i, b) in blocks.as_chunks::<10>().0.iter().enumerate() {
        let bits = u32::from_le_bytes(b[6..].try_into().unwrap());
        for j in 0..16 {
            let t = bits >> (2 * j) & 3;
            let at = ((i / n * 4 + j / 4) * n * 4 + i % n * 4 + j % 4) * 3;
            (0..3).for_each(|k| rgb[at + k] = ((b[k] as u32 * (3 - t) + b[k + 3] as u32 * t + 1) / 3) as u8);
        }
    }
    Some(Art { size: n * 4, rgb })
}

/// Keeps a small copy of a cover, unless it is there already.
pub fn keep(dir: &Path, key: u64, art: &Art) -> std::io::Result<()> {
    if art.size < 16 {
        return Ok(());
    }
    let (path, new) = (file(dir, key), pack(art));
    if std::fs::read(&path).is_ok_and(|old| old == new) {
        return Ok(());
    }
    LENT.lock().unwrap().retain(|l| l.0 != key);
    crate::mine::replace(&path, &new)
}

pub fn cover(dir: &Path, key: u64) -> Option<Art> {
    unpack(&std::fs::read(file(dir, key)).ok()?)
}

/// The sleeve of a record that never had a cover.
pub fn blank() -> Art {
    Art { size: 32, rgb: [168, 146, 116].repeat(32 * 32) }
}

/// Only the first bytes are read, since a crate can hold thousands.
pub fn colour_of(dir: &Path, key: u64) -> Option<[u8; 3]> {
    use std::io::Read;
    let mut b = [0; 9];
    std::fs::File::open(file(dir, key)).ok()?.read_exact(&mut b).ok()?;
    b.starts_with(MARK).then(|| [b[6], b[7], b[8]])
}

/// Deletes the covers of records that are not in the diary any more.
pub fn tidy(dir: &Path, left: &[Disc]) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let key = f.file_name().to_str().and_then(|n| u64::from_str_radix(n, 16).ok());
        if key.is_none_or(|k| left.iter().all(|d| d.key != k)) {
            _ = std::fs::remove_file(f.path());
        }
    }
    LENT.lock().unwrap().clear();
}

/// Pictures that the open page shows, for `Kind::Image`. The one asked for last is last.
static LENT: Mutex<Vec<(u64, Arc<Picture>)>> = Mutex::new(vec![]);

fn lend(key: u64, make: impl FnOnce() -> Option<Picture>) {
    let mut l = LENT.lock().unwrap();
    let old = l.iter().position(|l| l.0 == key).map(|i| l.remove(i));
    let Some(new) = old.or_else(|| Some((key, Arc::new(make()?)))) else { return };
    if l.len() >= 24 {
        l.remove(0);
    }
    l.push(new);
}

/// Has the cover of a record ready to be drawn.
pub fn show(dir: &Path, key: u64) {
    lend(key, || {
        let a = cover(dir, key)?;
        Some(Picture { w: a.size, h: a.size, bgra: a.rgb.as_chunks::<3>().0.iter().flat_map(|c| [c[2], c[1], c[0], 255]).collect() })
    });
}

/// The picture of a `Kind::Image`, unless its record has none.
pub fn picture(key: u64) -> Option<Arc<Picture>> {
    LENT.lock().unwrap().iter().find(|l| l.0 == key).map(|l| l.1.clone())
}

// ------------------------------------------------------------ the year

/// Days since 1970 of a date.
pub fn day_of(y: u64, m: u64, d: u64) -> u64 {
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let (era, yoe) = (y / 400, y % 400);
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m + 2) / 5 + d - 1 - 719_468
}

/// The days of a month.
pub fn month(y: u64, m: u64) -> std::ops::Range<u64> {
    day_of(y, m, 1)..if m == 12 { day_of(y + 1, 1, 1) } else { day_of(y, m + 1, 1) }
}

/// The colour of every day: that of the record that was on longest. Without a cover it is grey.
pub fn colours(plays: &[Play], discs: &[Disc]) -> BTreeMap<u64, [u8; 3]> {
    let known: BTreeMap<u64, [u8; 3]> = discs.iter().filter_map(|d| Some((d.key, d.colour?))).collect();
    let mut days: BTreeMap<u64, BTreeMap<u64, u64>> = BTreeMap::new();
    for p in plays {
        if let Some(k) = key_of(p) {
            *days.entry(p.day()).or_default().entry(k).or_default() += p.seconds;
        }
    }
    days.into_iter().map(|(d, r)| (d, r.iter().max_by_key(|r| r.1).and_then(|r| known.get(r.0)).copied().unwrap_or([150; 3]))).collect()
}

/// Points of a day in the calendar, and of the whole month.
pub const DAY: usize = 12;
pub const MONTH: (i32, i32) = (7 * DAY as i32, 6 * DAY as i32);

/// A month as a calendar of small squares, weeks from Monday. Says which picture it is.
pub fn calendar(days: std::ops::Range<u64>, colours: &BTreeMap<u64, [u8; 3]>, today: u64) -> u64 {
    let s = 3; // pixels to a point
    let mine: Vec<_> = colours.range(days.clone()).collect();
    let key = crate::wear::key(&format!("calendar {days:?} {mine:?} {}", days.contains(&today).then_some(today).unwrap_or(0)));
    lend(key, || {
        let (w, h) = (MONTH.0 as usize * s, MONTH.1 as usize * s);
        let mut bgra = vec![0; w * h * 4];
        let first = (days.start as usize + 3) % 7; // 1 January 1970 was a Thursday
        for d in days.clone() {
            let i = first + (d - days.start) as usize;
            let (x0, y0) = ((i % 7 * DAY + 1) as f32 * s as f32, (i / 7 * DAY + 1) as f32 * s as f32);
            let (size, r) = ((DAY - 2) as f32 * s as f32, 2.5 * s as f32);
            let c = colours.get(&d);
            for y in y0 as usize..(y0 + size) as usize {
                for x in x0 as usize..(x0 + size) as usize {
                    let (px, py) = (x as f32 + 0.5 - x0 - size / 2.0, y as f32 + 0.5 - y0 - size / 2.0);
                    let (qx, qy) = (px.abs() - size / 2.0 + r, py.abs() - size / 2.0 + r);
                    let edge = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                    let ring = if d == today { (1.0 - (edge + 1.8).abs() / 1.8).max(0.0) } else { 0.0 };
                    let a = (0.5 - edge).clamp(0.0, 1.0) * if c.is_some() { 1.0 } else { (if d > today { 0.05 } else { 0.11 }) + ring * 0.9 };
                    // like ink on paper, not like a screen
                    let l = 1.0 + (noise(d, px, py, 0.4) - 0.5) * 0.12 - py / size * 0.1;
                    let c = c.copied().unwrap_or([255; 3]).map(|v| if ring > 0.0 { v as f32 + (255.0 - v as f32) * ring } else { (v as f32 * l).min(255.0) });
                    let o = (y * w + x) * 4;
                    (0..3).for_each(|k| bgra[o + k] = (c[2 - k] * a) as u8);
                    bgra[o + 3] = (a * 255.0) as u8;
                }
            }
        }
        Some(Picture { w, h, bgra })
    });
    key
}

// ------------------------------------------------------------ on this day

/// A record that was on a year ago today, or whole years, else a month or a week, and how to say so.
/// `there` knows which records have a cover to show.
pub fn memory(plays: &[Play], today: u64, there: impl Fn(u64) -> bool) -> Option<(String, u64)> {
    let (y, m, d) = civil(today);
    let on = |day: u64| {
        let mut r: BTreeMap<u64, u64> = BTreeMap::new();
        plays.iter().filter(|p| p.day() == day).filter_map(|p| Some((key_of(p)?, p.seconds))).for_each(|(k, s)| *r.entry(k).or_default() += s);
        r.into_iter().filter(|r| there(r.0)).max_by_key(|r| r.1).map(|r| r.0)
    };
    // 29 February only comes back with the next one
    let same = |y: u64, m: u64| Some(day_of(y, m, d)).filter(|day| civil(*day) == (y, m, d));
    let years = (1..=20).filter_map(|n| Some((if n == 1 { "A year ago today".into() } else { format!("{n} years ago today") }, same(y - n, m)?)));
    let last = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    let nearer = same(last.0, last.1).map(|d| ("A month ago today".to_string(), d)).into_iter().chain([("A week ago today".into(), today.saturating_sub(7))]);
    years.chain(nearer).find_map(|(words, day)| Some((words, on(day)?)))
}

// ------------------------------------------------------------ the letter

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.trim().into() } else { format!("{}…", s.chars().take(n - 1).collect::<String>().trim_end()) }
}

fn plural(n: u64, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub fn hours(seconds: u64) -> String {
    if seconds < 5400 { plural(seconds.div_ceil(60), "minute") } else { format!("{:.1} hours", seconds as f64 / 3600.0) }
}

fn nth(d: u64) -> String {
    let end = match (d % 10, d % 100) {
        (1, n) if n != 11 => "st",
        (2, n) if n != 12 => "nd",
        (3, n) if n != 13 => "rd",
        _ => "th",
    };
    format!("{d}{end}")
}

/// The records of a month, the one of most days first.
pub fn top<'a>(plays: &[Play], all: &'a [Disc], days: &std::ops::Range<u64>) -> Vec<(&'a Disc, u64)> {
    let part: Vec<Play> = plays.iter().filter(|p| days.contains(&p.day())).cloned().collect();
    let mut v = discs(&part);
    v.sort_by_key(|d| std::cmp::Reverse((d.days, d.seconds)));
    v.iter().filter_map(|d| Some((all.iter().find(|a| a.key == d.key)?, d.days))).collect()
}

/// A letter about a month, in paragraphs, from nothing but the diary.
pub fn letter(plays: &[Play], all: &[Disc], lines: &BTreeMap<u64, String>, days: std::ops::Range<u64>, today: u64) -> Vec<String> {
    let mine: Vec<&Play> = plays.iter().filter(|p| days.contains(&p.day())).collect();
    let now = days.contains(&today);
    if mine.is_empty() {
        return vec![if now { "Nothing yet this month. Put something on, and come back to read about it.".into() } else { "It was quiet here this month.".into() }];
    }
    let mut by_day: BTreeMap<u64, u64> = BTreeMap::new();
    mine.iter().for_each(|p| *by_day.entry(p.day()).or_default() += p.seconds);
    let date = |day: u64| nth(civil(day).2);
    let top = top(plays, all, &days);
    let mut out = vec![format!("{}{} on {}. {} of music.", if now { "So far, " } else { "" }, plural(mine.len() as u64, "song"), plural(by_day.len() as u64, "day"), {
        let h = hours(by_day.values().sum());
        if h.starts_with("1 ") { "One minute".into() } else { h }
    })];
    match top[..] {
        [(d, n), ..] if n > 1 => out.push(format!("The record of the month is {} by {}. It was on {}.", cut(&d.name, 40), cut(&d.artist, 30), if n as usize == by_day.len() { "every one of those days".into() } else { plural(n, "day") })),
        [_, _, _, _, ..] => out.push(format!("No record came back for a second day. You wandered through {} of them.", top.len())),
        _ => {}
    }
    let before = |d: &Disc| plays.iter().filter(|p| p.day() < days.start && key_of(p) == Some(d.key)).map(Play::day).max();
    let back = top.iter().filter_map(|(d, _)| {
        let first = mine.iter().filter(|p| key_of(p) == Some(d.key)).map(|p| p.day()).min()?;
        Some((first - before(d)?, first, d))
    }).filter(|b| b.0 >= DUST).max_by_key(|b| b.0);
    if let Some((gap, first, d)) = back {
        out.push(format!("On the {} you took out {} again, after {}.", date(first), cut(&d.name, 40), if gap < 700 { plural(gap / 30, "month") } else { plural(gap / 365, "year") }));
    }
    let fresh: Vec<_> = top.iter().filter(|(d, _)| days.contains(&d.first)).collect();
    if plays.iter().any(|p| p.day() < days.start) && !fresh.is_empty() {
        let first = fresh.iter().min_by_key(|f| f.0.first).unwrap().0;
        out.push(if fresh.len() == 1 { format!("One record was here for the first time: {}.", cut(&first.name, 40)) } else { format!("{} records were here for the first time, {} before the others.", fresh.len(), cut(&first.name, 40)) });
    }
    if let Some((d, text)) = lines.range(days.clone()).filter(|l| !l.1.trim().is_empty()).max_by_key(|l| l.1.chars().count().min(110)) {
        out.push(format!("On the {} you wrote: “{}”", date(*d), cut(&text.replace('\n', " "), 110)));
    }
    let mut parts = [0u64; 4];
    mine.iter().for_each(|p| parts[match p.at % 86400 / 3600 { 5..=11 => 0, 12..=17 => 1, 18..=21 => 2, _ => 3 }] += p.seconds);
    let (when, most) = parts.iter().enumerate().max_by_key(|p| p.1).unwrap();
    if by_day.len() > 3 && most * 100 >= parts.iter().sum::<u64>() * 45 {
        out.push(["Most of the music was in the morning.", "The afternoons had most of the music.", "Most of the music was in the evening.", "Most of the music was late, after ten at night."][when].into());
    }
    if by_day.len() > 3 {
        let (d, s) = by_day.iter().max_by_key(|d| d.1).unwrap();
        out.push(format!("The fullest day was the {}, with {}.", date(*d), hours(*s)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(day: u64, hour: u64, album: &str, seconds: u64) -> Play {
        Play { at: day * 86400 + hour * 3600, seconds, title: format!("{album} song"), artist: "Somebody".into(), album: album.into() }
    }

    #[test]
    fn dates_go_both_ways() {
        for day in (0..40_000).step_by(13) {
            let (y, m, d) = civil(day);
            assert_eq!(day_of(y, m, d), day);
            assert!(month(y, m).contains(&day) && (28..=31).contains(&month(y, m).count()));
        }
        assert_eq!([1, 2, 3, 4, 11, 12, 13, 21, 22, 31].map(nth), ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "31st"]);
    }

    #[test]
    fn the_crate_sorts_and_finds_dust() {
        let t = 20_000;
        let mut plays: Vec<Play> = (0..5).map(|i| play(t - 100 + i, 9, "Old love", 200)).collect();
        plays.extend([play(t - 90, 9, "Once", 200), play(t - 2, 9, "New", 200), play(t - 2, 10, "New", 200), play(t, 9, "Today", 100)]);
        let mut d = discs(&plays);
        let names = |v: Vec<&Disc>| v.iter().map(|d| d.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(sorted(&d, 0, t)), ["Today", "New", "Once", "Old love"]);
        assert_eq!(names(sorted(&d, OFTEN, t))[..2], ["Old love", "New"]);
        assert_eq!(names(sorted(&d, DUSTY, t)), ["Old love"]);
        assert_eq!((d[1].songs, d[1].days, d[3].days, d[3].first), (2, 1, 5, t - 100));
        for (d, c) in d.iter_mut().zip([Some([20, 30, 200]), None, Some([90, 90, 90]), Some([200, 20, 20])]) {
            d.colour = c;
        }
        assert_eq!(names(sorted(&d, COLOUR, t)), ["Old love", "Today", "Once", "New"], "red, blue, grey, none");
        let mut one = vec![];
        plays.iter().for_each(|p| _ = put(&mut one, p));
        one.iter_mut().zip(&d).for_each(|(a, b)| a.colour = b.colour);
        assert_eq!(one, d, "counted one by one or all at once");
        assert_eq!((handled(3), handled(4) > 0, handled(900) < crate::wear::LOVED), (0, true, true));
    }

    #[test]
    fn covers_survive_being_packed() {
        let n = 640;
        let art = Art { size: n, rgb: (0..n * n).flat_map(|i| [(i % n * 255 / n) as u8, 60, (i / n * 255 / n) as u8]).collect() };
        let packed = pack(&art);
        assert!(packed.len() < 70_000, "{}", packed.len());
        let back = unpack(&packed).unwrap();
        let small = art.small(KEPT);
        assert_eq!(back.size, small.size);
        let off = back.rgb.iter().zip(&small.rgb).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / back.rgb.len() as f64;
        assert!(off < 1.5, "off by {off}");
        assert!(unpack(&packed[..500]).is_none() && unpack(b"junk").is_none() && unpack(MARK).is_none());
        let red = Art { size: 64, rgb: [180, 20, 24].repeat(64 * 64) };
        let c = colour(&red);
        assert!(c[0] > 150 && c[1] < 90, "{c:?}");
        let grey = colour(&Art { size: 64, rgb: [120, 120, 122].repeat(64 * 64) });
        assert!(grey[0].abs_diff(grey[2]) < 12, "{grey:?}");
    }

    #[test]
    fn a_record_comes_back_on_its_day() {
        let today = day_of(2026, 12, 28);
        let year = play(day_of(2025, 12, 28), 9, "Last year", 100);
        let more = play(day_of(2025, 12, 28), 10, "Longer that day", 900);
        let month = play(day_of(2026, 11, 28), 9, "Last month", 100);
        let week = play(today - 7, 9, "Last week", 100);
        let say = |p: &[&Play]| memory(&p.iter().map(|p| (*p).clone()).collect::<Vec<_>>(), today, |_| true);
        assert_eq!(say(&[&year, &more, &month, &week]), Some(("A year ago today".into(), key_of(&more).unwrap())));
        assert_eq!(say(&[&month, &week]).unwrap().0, "A month ago today");
        assert_eq!(say(&[&week]).unwrap().0, "A week ago today");
        assert_eq!(say(&[&play(today, 9, "Now", 100)]), None);
        assert!(memory(&[], day_of(2028, 2, 29), |_| true).is_none());
        assert!(memory(&[], day_of(2026, 3, 31), |_| true).is_none());
    }

    #[test]
    fn a_letter_says_only_what_the_diary_knows() {
        let days = month(2026, 11);
        let s = days.start;
        let mut plays = vec![play(s - 100, 20, "Old love", 300)];
        plays.extend((0..6).map(|i| play(s + i * 2, 20, "The one", 1800)));
        plays.push(play(s + 13, 8, "Old love", 300));
        let all = discs(&plays);
        let lines = BTreeMap::from([(s + 4, "It rained.".to_string()), (s + 90, "not this month".into())]);
        let l = letter(&plays, &all, &lines, days.clone(), s + 50).join("\n");
        for part in ["7 songs on 7 days. 3.1 hours of music.", "The one by Somebody. It was on 6 days", "On the 14th you took out Old love again, after 3 months", "One record was here for the first time: The one", "On the 5th you wrote: “It rained.”", "in the evening", "The fullest day"] {
            assert!(l.contains(part), "{part} in\n{l}");
        }
        assert!(letter(&plays, &all, &lines, days, s + 14)[0].starts_with("So far, "));
        assert_eq!(letter(&plays, &all, &lines, month(2026, 5), s).len(), 1);
    }

    #[test]
    fn a_day_has_the_colour_of_what_was_on_longest() {
        let p = [play(10, 9, "A", 100), play(10, 10, "B", 300), play(11, 9, "A", 50)];
        let mut d = discs(&p);
        d.iter_mut().find(|d| d.name == "B").unwrap().colour = Some([1, 2, 3]);
        let c = colours(&p, &d);
        assert_eq!((c[&10], c[&11], c.len()), ([1, 2, 3], [150; 3], 2));
        let k = calendar(month(1970, 1), &c, 12);
        assert_eq!(k, calendar(month(1970, 1), &c, 12));
        assert_ne!(k, calendar(month(1970, 1), &c, 13));
        let p = picture(k).unwrap();
        assert!(p.bgra.len() == p.w * p.h * 4 && p.bgra.as_chunks::<4>().0.iter().all(|c| c[0] <= c[3] && c[2] <= c[3]));
    }
}
