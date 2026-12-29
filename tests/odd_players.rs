//! Players say strange things. None of it may stop the app, since a panic closes it.
use std::time::Duration;
use tonearm::{deck::*, light::Art, room::*, scene::*, settings::{PLAYER, SCENE}};

struct Quiet;
impl Stage for Quiet {
    fn room(&mut self, r: &Room) {
        assert_eq!(r.back.bgra.len(), r.back.w * r.back.h * 4);
    }
    fn arm(&mut self, _: &Picture, _: bool) {}
    fn letters(&mut self, _: &str, _: &str, _: f64, _: u8) -> Vec<u8> {
        vec![255; LYRIC_SIZE.0 * LYRIC_SIZE.1]
    }
    fn lyric(&mut self, _: Option<&Picture>) {}
    fn spin(&mut self, _: Option<f32>) {}
    fn wake(&mut self, _: Option<Duration>) {}
}

#[test]
fn nothing_a_player_says_can_stop_the_app() {
    let mut d = Deck::new(tonearm::settings::load(|k| match k { "AlbumLight" => Some(3), "Lyrics" => Some(2), _ => None }));
    let lengths = [0, 1, 210_000, u64::MAX / 2_000_000, u64::MAX];
    for (i, size) in [1usize, 2, 3, 7, 16, 95, 159, 161, 233, 300, 640, 1000].into_iter().enumerate() {
        for (j, grey) in [0u8, 255, 90].into_iter().enumerate() {
            let length = Duration::from_millis(lengths[(i + j) % 5]);
            for position in [Duration::ZERO, length / 2, length, length.saturating_mul(3)] {
                let now = Duration::from_secs((i * 60 + j) as u64);
                d.set[SCENE] = (i % 3) as u8;
                d.set[PLAYER] = (i % MACHINES.len()) as u8;
                let art = (j != 2 || i % 2 == 0).then(|| Art { size, rgb: vec![grey; size * size * 3] });
                let art_id = if art.is_some() { (i * 3 + j + 1) as u64 } else { 0 };
                let words = "[00:01.00]\u{1F3B5}\n[99999999:99.99]x\n[00:00.00]\n[-1:00]y".into();
                d.play(Track { title: "\u{202E}\u{0}🎧".repeat(i), artist: "a".into(), words, art_id, art, playing: true, position, length, ..Default::default() }, now, &mut Quiet);
                d.tick(now + Duration::from_secs(2), &mut Quiet);
                d.moment(1.0);
                d.lookup();
                d.seek(position, Duration::ZERO, now);
                d.tick(Duration::ZERO, &mut Quiet);
            }
        }
    }
}
