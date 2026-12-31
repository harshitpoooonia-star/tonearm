//! Measures what one track costs: CPU seconds for the relight, the arm's swing and its steps, and peak memory.
use tonearm::{deck::*, light::Art, room::*, scene::*};
use std::time::Duration;

#[derive(Default)]
struct Count {
    wakes: u32,
    next: Option<Duration>,
}
impl Stage for Count {
    fn room(&mut self, _: &Room) {}
    fn arm(&mut self, _: &Picture, _: bool) {}
    fn letters(&mut self, _: &str, _: &str, _: f64, _: u8) -> Vec<u8> {
        (0..LYRIC_SIZE.0 * LYRIC_SIZE.1).map(|i| if i % 8 == 0 { 200 } else { 0 }).collect()
    }
    fn lyric(&mut self, _: Option<&Picture>) {}
    fn spin(&mut self, _: Option<f32>) {}
    fn wake(&mut self, after: Option<Duration>) {
        self.next = after;
    }
}

/// CPU seconds this process has used, so a busy machine does not blur the result.
fn cpu() -> f64 {
    let s = std::fs::read_to_string("/proc/self/schedstat").expect("runs on Linux");
    s.split(' ').next().unwrap().parse::<f64>().unwrap() / 1e9
}

fn main() {
    let song = |id: u8| Track { title: id.to_string(), artist: "x".into(), art_id: id as u64, art: Some(Art { size: 640, rgb: [id * 40, 90, 160].repeat(640 * 640) }), playing: true, length: Duration::from_secs(210), ..Default::default() };
    // a line every three seconds, the busiest a song usually gets
    let words: String = (0..70).map(|i| format!("[00:{}]la la la {i}\\n", i * 3)).collect();
    let words = if std::env::args().any(|a| a == "lyrics") { format!("{{\"syncedLyrics\":\"{words}\"}}") } else { String::new() };
    let player = std::env::args().filter_map(|a| a.parse().ok()).next().unwrap_or(0);
    let mut d = Deck::new(tonearm::settings::load(|k| (k == "Lyrics").then_some(if words.is_empty() { 0 } else { 2 }).or((k == "Player").then_some(player))));
    if std::env::args().any(|a| a == "chalk") { d.chalk = vec![0.3, 0.6]; }
    let (mut s, mut now, n) = (Count::default(), Duration::ZERO, 5);
    let t = cpu();
    for id in 1..=n {
        d.play(song(id), now, &mut s);
        if let Some(url) = d.lookup() {
            d.answer(&url, &words, now, &mut s);
        }
        let end = now + Duration::from_secs(210);
        while let Some(w) = s.next.filter(|w| now + *w < end) {
            now += w;
            d.tick(now, &mut s);
            s.wakes += 1;
        }
        now = end;
    }
    let work = (cpu() - t) / n as f64;
    println!("per 3:30 track: {:.0} ms of work, {} wakes, {:.3}% of one core", work * 1000.0, s.wakes / n as u32, work / 210.0 * 100.0);
    if let Ok(m) = std::fs::read_to_string("/proc/self/status") {
        m.lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("RssAnon")).for_each(|l| println!("{l}"));
    }
}
