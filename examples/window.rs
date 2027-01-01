//! Draws the app's window as Windows would, to look at a page without one: window COVER OUT.png [now|rooms|players|settings|things|album|mixtape|listen|side|over|evening|sleeve|diary|crate|year|letter|nodiary|tour0..6] [mac] [morning|bar] [k=2] [pile=COVER] [horn|glass|upright|club|suitcase] [solid] [edges] [notice] [silent]
#[path = "seed.rs"]
mod seed;
#[path = "tape.rs"]
mod mixtape;
use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont};
use std::time::Duration;
use tonearm::{deck::Track, face::*, glass, light::*, mine::*, pages::*, side::Side, wear, room::*, scene::*, settings::*};

struct Inter([FontRef<'static>; 3]);

impl Letters for Inter {
    fn draw(&self, words: &Words, w: usize, h: usize) -> Vec<u8> {
        let mut out = vec![0; w * h];
        let font = &self.0[if words.symbol { 2 } else { words.bold as usize }];
        let em = font.units_per_em().unwrap();
        let f = font.as_scaled(PxScale::from(words.size * font.height_unscaled() / em));
        let wide = |t: &str| t.chars().map(|c| f.h_advance(f.glyph_id(c))).sum::<f32>();
        let mut lines = vec![String::new()];
        if words.wrap {
            for word in words.text.split(' ') {
                let l = lines.last_mut().unwrap();
                let longer = if l.is_empty() { word.into() } else { format!("{l} {word}") };
                if wide(&longer) > w as f32 { lines.push(word.into()) } else { *l = longer }
            }
        } else {
            let mut t = words.text.to_string();
            while wide(&t) > w as f32 && t.chars().count() > 2 {
                t = t.trim_end_matches('…').chars().rev().skip(1).collect::<Vec<_>>().into_iter().rev().chain(['…']).collect();
            }
            lines = vec![t];
        }
        for (n, line) in lines.iter().enumerate() {
            let mut x = (w as f32 - wide(line)) * words.side;
            let y = n as f32 * words.line + (words.line - f.height()) / 2.0 + f.ascent();
            for c in line.chars() {
                let id: GlyphId = f.glyph_id(c);
                if let Some(o) = f.outline_glyph(id.with_scale_and_position(f.scale(), ab_glyph::point(x, y))) {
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
        }
        out
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| a.iter().any(|x| x == s);
    let k = a.iter().find_map(|x| x.strip_prefix("k=")).map_or(2.0, |v| v.parse().unwrap());
    let im = image::open(&a[0]).unwrap().to_rgb8();
    let songs = a.iter().find_map(|x| x.strip_prefix("songs=")).map_or(6, |v| v.parse().unwrap());
    let art = std::sync::Arc::new(if a.get(2).is_some_and(|n| n == "mixtape") {
        mixtape::sample(songs).sleeve(a.iter().find_map(|x| x.strip_prefix("design=")).map_or(0, |v| v.parse().unwrap()), 640, &mut mixtape::pen)
    } else {
        Art { size: im.width().min(im.height()) as usize, rgb: im.into_raw() }
    });
    let mut set = load(|_| None);
    set[SCENE] = has("morning") as u8 + 2 * has("bar") as u8;
    let num = |s: &str| a.iter().find_map(|x| x.strip_prefix(s)).map_or(0, |v| v.parse().unwrap());
    set[PLAYER] = ["classic", "horn", "glass", "upright", "club", "suitcase"].iter().position(|n| has(n)).unwrap_or(0) as u8;
    let machine = &MACHINES[set[PLAYER] as usize];
    let look = Look { player: set[PLAYER] as usize, scene: set[SCENE] as usize, lamp: true, glow: 2, playing: true, cutout: false, day: num("day="), dim: num("dim="), deep: false, things: [num("left="), num("middle="), num("front=")] };
    let under = a.iter().find_map(|x| x.strip_prefix("pile=")).map(|f| {
        let im = image::open(f).unwrap().to_rgb8();
        Art { size: im.width().min(im.height()) as usize, rgb: im.into_raw() }
    });
    let worn = has("worn").then(|| wear::aged(&art, (wear::LOVED, 7)));
    let r = render_room(Some(&art), worn.as_ref(), Some(&glow(&art)), look, &[under.as_ref().unwrap_or(&art)], &Own::default());
    let arm = render_arm(machine.pose_at(0.3), &r.mix, look, &Chalk::default());
    let mut room = r.back;
    let behind = glass::Backdrop::new(&room);
    let mut over = |x: usize, y: usize, p: &[u8; 4]| room.bgra[(y * W + x) * 4..][..4].iter_mut().zip(p).for_each(|(d, s)| *d = (*s as u32 + *d as u32 * (255 - p[3] as u32) / 255).min(255) as u8);
    let from = invert(&square_to_quad(&machine.label));
    for (x, y) in (0..W * H).map(|i| (i % W, i / W)).filter(|&(x, y)| inside(&machine.label, x as f64, y as f64)) {
        // the mean of 16 places in the pixel, as the label is larger than its place
        let mut sum = [0u32; 4];
        for s in 0..16 {
            let (u, v) = project(&from, x as f64 + (s % 4) as f64 / 4.0, y as f64 + (s / 4) as f64 / 4.0);
            let at = |t: f64| ((t * LABEL_SIZE as f64).max(0.0) as usize).min(LABEL_SIZE - 1);
            (0..4).for_each(|c| sum[c] += r.label.bgra[(at(v) * LABEL_SIZE + at(u)) * 4 + c] as u32);
        }
        over(x, y, &sum.map(|c| (c / 16) as u8));
    }
    for (pic, [x, y]) in [(&r.spindle, [machine.spindle[0], machine.spindle[1]]), (&arm, [machine.crop[0], machine.crop[1]])] {
        pic.bgra.as_chunks::<4>().0.iter().enumerate().for_each(|(i, p)| over(x + i % pic.w, y + i / pic.w, p));
    }
    let (w, h) = ((SIZE.0 as f64 * k) as usize, (SIZE.1 as f64 * k) as usize);
    let mut out = vec![255u8; w * h * 4];
    for (i, o) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
        let (fx, fy) = (x * W as f64 / w as f64 - 0.5, y * H as f64 / h as f64 - 0.5);
        let (x0, y0) = (fx.max(0.0) as usize, fy.max(0.0) as usize);
        let p = |x: usize, y: usize, c: usize| room.bgra[(y.min(H - 1) * W + x.min(W - 1)) * 4 + c] as f64;
        let (tx, ty) = (fx.max(0.0).fract(), fy.max(0.0).fract());
        (0..3).for_each(|c| o[c] = ((p(x0, y0, c) * (1.0 - tx) + p(x0 + 1, y0, c) * tx) * (1.0 - ty) + (p(x0, y0 + 1, c) * (1.0 - tx) + p(x0 + 1, y0 + 1, c) * tx) * ty) as u8);
    }
    let track = if has("silent") { Track::default() } else { Track { title: "Evening Sun".into(), artist: "The Harbour Four".into(), album: "Evening Sun".into(), playing: true, art: Some((*art).clone()), length: std::time::Duration::from_secs(303), ..Default::default() } };
    let name = a.get(2).map_or("now", |s| s.as_str());
    let p = match name {
        "rooms" => Page::Rooms,
        "players" => Page::Players,
        "settings" => Page::Settings,
        "things" => Page::Things,
        "mixtape" => Page::Tape,
        "listen" | "album" | "side" | "over" | "evening" => Page::Listen,
        "sleeve" => Page::Sleeve,
        "diary" | "crate" | "year" | "letter" | "nodiary" => Page::Diary,
        t if t.starts_with("tour") => Page::Tour(t[4..].parse().unwrap()),
        _ => Page::Now,
    };
    let minute = |m: u64| Duration::from_secs(m * 60);
    let mut side = match name {
        "side" | "over" => Some(Side::new('A', "Reading, phone in the drawer".into(), minute(0))),
        "album" => {
            let mut s = Side::album(minute(0));
            s.leaves(&track, &track);
            Some(s)
        },
        "evening" => Some(Side::evening(minute(0))),
        _ => None,
    };
    if name == "over" {
        side.as_mut().unwrap().over = Some(minute(23));
    }
    (set[DIARY], set[WALL]) = ((matches!(name, "diary" | "crate" | "year" | "letter")) as u8, (name == "things") as u8);
    for (p, v) in PLACES.into_iter().zip(look.things) {
        set[p] = v;
    }
    let mut mine = Mine::open(std::env::temp_dir().join("tonearm-nowhere"));
    mine.day = 20_815;
    mine.back = Back::of(&track);
    mine.words = "Be here".into();
    mine.tape = if name == "mixtape" { mixtape::sample(songs) } else { Default::default() };
    set[DESIGN] = num("design=");
    mine.photo = has("photo").then(|| std::sync::Arc::new(tonearm::photo::Photo { w: 1, h: 1, rgb: vec![0; 3] }));
    let songs = [("Harvest Moon", "Neil Young", 3, 300), ("So What", "Miles Davis", 1, 540), ("Pink Moon", "Nick Drake", 5, 180), ("Clair de Lune", "Claude Debussy", 1, 310)];
    mine.plays = Some(songs.iter().enumerate().flat_map(|(i, &(t, a, n, seconds))| (0..n).map(move |j| Play { at: 20_815 * 86400 + 30_000 + i as u64 * 9_000 + j * 300, seconds, title: t.into(), artist: a.into(), album: t.into() })).collect());
    if matches!(name, "crate" | "year" | "letter") {
        // a year with every cover there is next to the first one
        set[BOOK] = match name { "crate" => CRATE, "year" => YEAR, _ => LETTER };
        set[ORDER] = num("order=");
        let dir = std::env::temp_dir().join(format!("tonearm-shelf-{}", std::process::id()));
        let plays = seed::year(&dir, 20_815);
        let mut discs = tonearm::shelf::discs(&plays);
        discs.iter_mut().for_each(|d| d.colour = tonearm::shelf::colour_of(&dir.join("covers"), d.key));
        mine = Mine::open(dir);
        mine.day = 20_815 - num("back=") as u64;
        mine.chosen = Some(discs[1].key).filter(|_| has("out"));
        (mine.plays, mine.discs) = (Some(plays), Some(discs));
    }
    let items = page(p, &Facts {
        mac: has("mac"), set: &set, track: &track, at: std::time::Duration::from_secs(91),
        notice: has("notice").then(|| ("Press play in Spotify, Apple Music or any other player.".into(), "Open Spotify")),
        login: &|| false, store: false, displays: &|| vec![("Display 1 (2560×1440)".into(), true), ("Display 2 (1920×1080)".into(), false)],
        spotify: &|| (false, String::new()), trust: [ALLOWED, UNKNOWN],
        mine: &mine, side: side.as_ref(), now: minute(8), today: 20_815,
    });
    let mut over = |p: &Picture, x: i32, y: i32| {
        for (i, s) in p.bgra.as_chunks::<4>().0.iter().enumerate() {
            let (px, py) = (x + (i % p.w) as i32, y + (i / p.w) as i32);
            if (0..w as i32).contains(&px) && (0..h as i32).contains(&py) {
                let d = &mut out[(py as usize * w + px as usize) * 4..][..4];
                d.iter_mut().zip(s).take(3).for_each(|(d, v)| *d = (*v as u32 + *d as u32 * (255 - s[3] as u32) / 255).min(255) as u8);
            }
        }
    };
    let wish = glass::Wish::new(has("solid"), has("edges"));
    let px = |v: i32| (v as f64 * k).round() as i32;
    let t = std::time::Instant::now();
    for (_, at, r, style) in glass::panes(&items) {
        over(&glass::pane(&behind, at, r, k, style, wish), px(at[0] - glass::MARGIN), px(at[1] - glass::MARGIN));
    }
    let t1 = t.elapsed();
    let inter = Inter([include_bytes!("../assets/type/inter-regular.ttf").as_slice(), include_bytes!("../assets/type/inter-semibold.ttf"), include_bytes!("../assets/type/symbols.ttf")].map(|f| FontRef::try_from_slice(f).unwrap()));
    let cards: Vec<Picture> = CARDS.iter().map(|c| decode_picture(c)).collect();
    let panes = glass::panes(&items);
    for (n, i) in items.iter().enumerate() {
        if let Some(p) = face(i, State::default(), &inter, &cards, k, wish, panes.iter().any(|p| p.0 == n)) {
            over(&p, px(i.at[0]) - (PAD as f64 * k).round() as i32, px(i.at[1]) - (PAD as f64 * k).round() as i32);
        }
    }
    eprintln!("glass {t1:?}, controls {:?}", t.elapsed() - t1);
    let rgb = out.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    image::RgbImage::from_raw(w as u32, h as u32, rgb).unwrap().save(&a[1]).unwrap();
}
