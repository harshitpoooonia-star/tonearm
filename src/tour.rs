//! The introduction plays made-up records on the real deck, so what people try there is what they get.
use crate::deck::*;
use crate::light::Art;
use crate::room::decode_art;
use crate::settings::*;
use std::time::Duration;

const LENGTH: Duration = Duration::from_secs(210);
const START: Duration = Duration::from_secs(70);
static COVERS: [&[u8]; 4] = [include_bytes!("../assets/tour/sun.jpg"), include_bytes!("../assets/tour/garden.jpg"), include_bytes!("../assets/tour/tide.jpg"), include_bytes!("../assets/tour/mono.jpg")];
const WORDS: [&str; 4] = ["Put the needle down", "and let the first note land", "The wall is warm with colour", "and the night is in your hand"];

pub struct Tour {
    pub step: usize,
    covers: Vec<Art>,
    cover: usize,
    lamp: u8,
    /// The lyrics are shown before anyone has chosen them, or there would be nothing to choose by.
    words: Option<u8>,
}

impl Tour {
    /// Takes over the deck. Give it a new one afterwards.
    pub fn begin(deck: &mut Deck, now: Duration, stage: &mut impl Stage) -> Tour {
        let covers: Vec<Art> = COVERS.iter().map(|c| decode_art(c)).collect();
        for (i, c) in covers.iter().enumerate().skip(1) {
            deck.stack(i as u64 + 1, c);
        }
        let mut t = Tour { step: 0, covers, cover: 0, lamp: 1, words: None };
        t.go(0, deck, now, stage);
        t
    }

    pub fn go(&mut self, step: usize, deck: &mut Deck, now: Duration, stage: &mut impl Stage) {
        self.step = step;
        self.cover = step % self.covers.len();
        self.show(deck);
        self.play(deck, now, stage);
    }

    fn show(&self, deck: &mut Deck) {
        let mut v = deck.set;
        v[LAMP_ON] = self.lamp;
        v[PILE_ON] = (self.step >= 2) as u8;
        v[LYRICS] = if self.step == 3 { self.words.unwrap_or(2) } else { 0 };
        v[GLOW] = ROWS[GLOW].default;
        (v[OWN], v[DAYLIGHT], v[WALL]) = (0, 0, 0);
        deck.show = Some(v);
    }

    fn play(&self, deck: &mut Deck, now: Duration, stage: &mut impl Stage) {
        let words = (0..LENGTH.as_secs() / 4).map(|i| format!("[{:02}:{:02}.00]{}\n", i * 4 / 60, i * 4 % 60, WORDS[i as usize % 4])).collect();
        let art = Some(self.covers[self.cover].clone());
        // A new title each time, or the deck would think the song goes on
        deck.play(Track { title: format!("Example {}", self.cover + 1), artist: "Tonearm".into(), words, art_id: self.cover as u64 + 1, art, playing: true, position: START, length: LENGTH, ..Default::default() }, now, stage);
    }

    /// A setting was changed during the introduction.
    pub fn changed(&mut self, row: usize, deck: &mut Deck, now: Duration, stage: &mut impl Stage) {
        if row == LYRICS {
            self.words = Some(deck.set[LYRICS]);
        }
        self.show(deck);
        deck.refresh(now, stage);
    }

    pub fn touch(&mut self, t: Touch, deck: &mut Deck, now: Duration, stage: &mut impl Stage) {
        match t {
            Touch::Lamp => {
                self.lamp ^= 1;
                self.show(deck);
                deck.refresh(now, stage);
            }
            Touch::Next => {
                self.cover = (self.cover + 1) % self.covers.len();
                self.play(deck, now, stage);
            }
            Touch::PlayPause => {
                let t = deck.now_playing(now);
                deck.play(Track { playing: !t.playing, ..t }, now, stage);
            }
            Touch::Seek(done) => {
                if let Some(to) = deck.moment(done) {
                    deck.seek(to, LENGTH, now);
                    deck.tick(now, stage);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::{Picture, Room};
    use crate::scene::LYRIC_SIZE;

    #[derive(Default)]
    struct Wall {
        rooms: usize,
        words: bool,
    }
    impl Stage for Wall {
        fn room(&mut self, _: &Room) {
            self.rooms += 1;
        }
        fn arm(&mut self, _: &Picture, _: bool) {}
        fn letters(&mut self, _: &str, _: &str, _: f64, _: u8) -> Vec<u8> {
            vec![255; LYRIC_SIZE.0 * LYRIC_SIZE.1]
        }
        fn lyric(&mut self, p: Option<&Picture>) {
            self.words = p.is_some();
        }
        fn spin(&mut self, _: Option<f32>) {}
        fn wake(&mut self, _: Option<Duration>) {}
    }

    #[test]
    fn every_step_shows_its_feature_and_saves_nothing() {
        let (set, now) = (load(|_| None), Duration::from_secs(5));
        let (mut d, mut w) = (Deck::new(set), Wall::default());
        let mut t = Tour::begin(&mut d, now, &mut w);
        for step in 0..crate::pages::STEPS {
            t.go(step, &mut d, now, &mut w);
            let v = d.show.unwrap();
            assert_eq!((w.words, v[PILE_ON]), (step == 3, (step >= 2) as u8), "step {step}");
        }
        t.go(3, &mut d, now, &mut w);
        d.set[LYRICS] = 0;
        t.changed(LYRICS, &mut d, now, &mut w);
        assert!(!w.words, "Off takes the words away");
        d.set[SCENE] = 2;
        t.changed(SCENE, &mut d, now, &mut w);
        assert_eq!(d.look().scene, 2);
        d.set[SCENE] = 0;
        assert_eq!(d.set, set);
        assert!(d.lookup().is_none(), "nothing is asked online for made-up songs");
    }

    #[test]
    fn what_people_try_there_works() {
        let now = Duration::from_secs(5);
        let (mut d, mut w) = (Deck::new(load(|_| None)), Wall::default());
        let mut t = Tour::begin(&mut d, now, &mut w);
        t.touch(Touch::Seek(0.5), &mut d, now, &mut w);
        assert_eq!(d.at(now), LENGTH / 2);
        t.touch(Touch::PlayPause, &mut d, now, &mut w);
        assert!(!d.track.playing && d.at(now) == LENGTH / 2);
        let (before, lamp) = (d.track.art_id, d.look().lamp);
        t.touch(Touch::Next, &mut d, now, &mut w);
        t.touch(Touch::Lamp, &mut d, now, &mut w);
        assert!(d.track.art_id != before && d.look().lamp != lamp);
    }
}
