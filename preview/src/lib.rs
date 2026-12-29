//! The app's own deck and lighting, with a web page as its window system.
use tonearm::{deck::*, light::Art, room::*, scene::*, settings::*};
use std::cell::RefCell;
use std::time::Duration;

#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn show(slot: i32, px: *const u8, w: usize, h: usize, quick: i32);
    fn turn(on: i32);
    fn letters(line: *const u8, n: usize, next: *const u8, m: usize, size: f64, out: *mut u8);
    fn hush();
    fn wake_in(ms: f64);
}

struct Page;

/// Canvas wants straight RGBA; the app's window systems want premultiplied BGRA.
fn send(slot: i32, p: &Picture, quick: bool) {
    let mut px = p.bgra.clone();
    for c in px.as_chunks_mut::<4>().0 {
        let a = c[3] as u32;
        let up = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a).min(255) as u8 };
        *c = [up(c[2]), up(c[1]), up(c[0]), c[3]];
    }
    unsafe { show(slot, px.as_ptr(), p.w, p.h, quick as i32) }
}

impl Stage for Page {
    fn room(&mut self, r: &Room) {
        send(0, &r.back, false);
        send(2, &r.label, false);
        send(3, &r.spindle, false);
    }
    fn arm(&mut self, p: &Picture, quick: bool) {
        send(1, p, quick);
    }
    fn letters(&mut self, line: &str, next: &str, size: f64, _style: u8) -> Vec<u8> {
        let mut out = vec![0; LYRIC_SIZE.0 * LYRIC_SIZE.1];
        unsafe { letters(line.as_ptr(), line.len(), next.as_ptr(), next.len(), size, out.as_mut_ptr()) };
        out
    }
    fn lyric(&mut self, p: Option<&Picture>) {
        match p {
            Some(p) => send(4, p, false),
            None => unsafe { hush() },
        }
    }
    fn spin(&mut self, on: Option<f32>) {
        unsafe { turn(on.is_some() as i32) }
    }
    fn wake(&mut self, after: Option<Duration>) {
        unsafe { wake_in(after.map_or(-1.0, |t| t.as_secs_f64() * 1000.0)) }
    }
}

thread_local!(static DECK: RefCell<Deck> =
    RefCell::new(Deck::new(load(|k| (k == "Desktop").then_some(1))))); // the page is all desktop

fn with(f: impl FnOnce(&mut Deck)) {
    DECK.with_borrow_mut(f)
}

fn ms(v: f64) -> Duration {
    Duration::from_secs_f64(v.max(0.0) / 1000.0)
}

#[unsafe(no_mangle)]
pub extern "C" fn room_for(bytes: usize) -> *mut u8 {
    Box::leak(vec![0u8; bytes].into_boxed_slice()).as_mut_ptr()
}

/// A new record. `rgb` must come from `room_for(size * size * 3)` and is taken over.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cover(rgb: *mut u8, size: usize, id: u32, playing: i32, at: f64, length: f64, now: f64) {
    let rgb = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(rgb, size * size * 3)) }.into_vec();
    let track = Track { title: id.to_string(), artist: "Preview".into(), album: String::new(), words: String::new(), art_id: id as u64, art: Some(Art { size, rgb }), playing: playing != 0, position: ms(at), length: ms(length), ..Default::default() };
    with(|d| d.play(track, ms(now), &mut Page));
}

#[unsafe(no_mangle)]
pub extern "C" fn transport(playing: i32, at: f64, now: f64) {
    with(|d| {
        let t = Track { playing: playing != 0, position: ms(at), ..d.track.clone() };
        d.play(t, ms(now), &mut Page);
    });
}

/// Changes one setting; the row numbers are those of `rows`.
#[unsafe(no_mangle)]
pub extern "C" fn set(row: usize, value: u8, now: f64) {
    with(|d| {
        d.set[row] = value;
        d.refresh(ms(now), &mut Page);
    });
}

/// The lyrics service's answer for this track, if the deck is asking. `json` must come from `room_for(n)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn words(json: *mut u8, n: usize, now: f64) {
    let json = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(json, n)) };
    with(|d| {
        if let Some(url) = d.lookup() {
            d.answer(&url, &String::from_utf8_lossy(&json), ms(now), &mut Page);
        }
    });
}

/// The settings table as JSON, ending in a zero.
#[unsafe(no_mangle)]
pub extern "C" fn rows() -> *const u8 {
    let r = ROWS.first_chunk::<6>().unwrap().each_ref().map(|r| format!("{{\"key\":{:?},\"label\":{:?},\"options\":{:?},\"value\":{},\"note\":{:?}}}", r.key, r.label, r.options, r.default, r.note));
    Box::leak(format!("[{}]\0", r.join(",")).into_boxed_str()).as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn tick(now: f64) {
    with(|d| d.tick(ms(now), &mut Page));
}

/// 0 nothing, 1 record, 2 sleeve, 3 lamp, 4 to 5 the needle at that part of the track
#[unsafe(no_mangle)]
pub extern "C" fn hit(x: f64, y: f64) -> f32 {
    match touch(&MACHINES[0], x, y) {
        None => 0.0,
        Some(Touch::PlayPause) => 1.0,
        Some(Touch::Next) => 2.0,
        Some(Touch::Lamp) => 3.0,
        Some(Touch::Seek(done)) => 4.0 + done,
    }
}

/// Room size, arm patch, spindle patch, label size, the label's 3x3 perspective,
/// the lyric size and its perspective: 31 numbers.
#[unsafe(no_mangle)]
pub extern "C" fn geometry() -> *const f64 {
    let p = &MACHINES[0]; // shortcut: the page has only the first deck, give it positions per player when it gets a picker
    let mut g = vec![W as f64, H as f64];
    g.extend(p.crop.iter().chain(&p.spindle).map(|v| *v as f64));
    g.push(LABEL_SIZE as f64);
    g.extend(square_to_quad(&p.label));
    g.extend([LYRIC_SIZE.0 as f64, LYRIC_SIZE.1 as f64]);
    g.extend(square_to_quad(&p.lyric));
    Box::leak(g.into_boxed_slice()).as_ptr()
}
