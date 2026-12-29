//! Decides what to draw and, more importantly, when to do nothing. Shared by both systems.
use crate::light::{Art, Glow, glow};
use crate::lyrics::{self, Lines};
use crate::room::*;
use crate::scene::*;
use crate::settings::*;
use crate::side::Side;
use crate::wear::{self, aged};
use std::time::Duration;

/// Time since the app started. The deck never reads a clock itself, so tests and the web preview bring their own.
#[cfg(not(target_arch = "wasm32"))]
pub fn clock() -> Duration {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed()
}

/// Position and length from what Windows reports, all in its 100 ns ticks. `reported` is when the position was true.
/// Live streams claim to be 29,000 years long; those count as having no known length.
pub fn timeline(position: i64, end: i64, reported: i64, now: i64, playing: bool) -> (Duration, Duration) {
    const DAY: i64 = 864_000_000_000;
    let ticks = |t: i64| Duration::from_nanos(t as u64 * 100);
    let end = if (0..=7 * DAY).contains(&end) { end } else { 0 };
    let age = if playing { now.saturating_sub(reported).clamp(0, end) } else { 0 };
    (ticks(position.clamp(0, 7 * DAY) + age), ticks(end))
}

/// What the player says right now.
#[derive(Clone, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Lyrics the player itself handed over, if any. Only useful when they carry times.
    pub words: String,
    /// Identifies the picture, so the same cover is never mixed twice.
    pub art_id: u64,
    pub art: Option<Art>,
    /// The user loves the record in the picture. What makes its marks its own.
    pub loved: Option<u64>,
    pub playing: bool,
    pub position: Duration,
    pub length: Duration,
}

impl Track {
    pub fn name(&self) -> String {
        if self.artist.is_empty() { self.title.clone() } else { format!("{} - {}", self.title, self.artist) }
    }
}

/// The window system's side. Nothing here may start a timer or loop of its own.
pub trait Stage {
    fn room(&mut self, room: &Room);
    fn arm(&mut self, arm: &Picture, quick: bool);
    /// The system's own text drawing: `line` large, `next` smaller and greyer below it, centred, white on black,
    /// `LYRIC_SIZE` pixels, one byte each. `size` is the height of the large letters.
    fn letters(&mut self, line: &str, next: &str, size: f64) -> Vec<u8>;
    /// The lettering for the wall, or nothing.
    fn lyric(&mut self, p: Option<&Picture>);
    /// Handed to the system compositor, which turns the label without waking the app.
    /// Seconds for one turn, or `None` to stop.
    fn spin(&mut self, turn: Option<f32>);
    /// One timer. `None` means sleep until the player or the user does something.
    fn wake(&mut self, after: Option<Duration>);
    /// Asks the player to play or to pause.
    fn player(&mut self, _play: bool) {}
    /// Seconds since the start of 1970 by the clock on the user's wall.
    fn local(&self) -> u64 {
        0
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Touch {
    PlayPause,
    Next,
    Lamp,
    /// The needle, set down this far (0..1) into the track.
    Seek(f32),
}

/// How far into the track (0..1) the needle stands at this point, if it can reach it.
pub fn groove(p: &Machine, x: f64, y: f64) -> Option<f32> {
    /// How far off the path a click may be, where the record is 1 across.
    const REACH: f64 = 0.053;
    let (u, v) = project(&invert(&square_to_quad(&p.record)), x, y);
    let near = p.paths.iter().flat_map(|path| {
        path.windows(2).enumerate().map(move |(i, s)| {
            let ((ax, ay), (bx, by)) = ((s[0].0 as f64, s[0].1 as f64), (s[1].0 as f64, s[1].1 as f64));
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            ((u - ax - t * dx).hypot(v - ay - t * dy), (i as f64 + t) / (path.len() - 1) as f64)
        })
    });
    near.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|n| n.0 < REACH).map(|n| n.1 as f32)
}

/// What a click at this point of the room means, with this player in it.
pub fn touch(p: &Machine, x: f64, y: f64) -> Option<Touch> {
    let within = |r: &[(f32, f32); 2]| x > r[0].0 as f64 && x < r[1].0 as f64 && y > r[0].1 as f64 && y < r[1].1 as f64;
    if within(&LAMP) {
        Some(Touch::Lamp)
    } else if let Some(done) = groove(p, x, y) {
        Some(Touch::Seek(done))
    } else if within(&p.switch) || inside(&p.record, x, y) {
        Some(Touch::PlayPause)
    } else if inside(&SLEEVE, x, y) {
        Some(Touch::Next)
    } else {
        None
    }
}

/// Fills the screen with the room, cropping what doesn't fit: scale, left, top.
pub fn fit(w: f64, h: f64) -> (f64, f64, f64) {
    let s = (w / W as f64).max(h / H as f64);
    (s, (w - W as f64 * s) / 2.0, (h - H as f64 * s) / 2.0)
}

/// What a room was drawn from: the look, the cover, which picture of it, the pile.
type Drawn = (Look, u64, (bool, Option<u64>), Vec<u64>);

/// How long a player may take to do what it's asked.
const SLOW: Duration = Duration::from_secs(5);
/// The light outside changes this often, in seconds.
const HALF_HOUR: u64 = 1800;
/// Pixels across a cover on the pile.
const PILED: usize = 160;

pub struct Deck {
    pub set: Values,
    /// Shown in place of `set`, for the introduction. Never saved.
    pub show: Option<Values>,
    pub track: Track,
    seen: Duration,
    glow: Option<Glow>,
    drawn: Option<Drawn>,
    /// A finer picture for the sleeve, when there is one.
    sharp: Option<Art>,
    mix: Mix,
    ink: [u8; 3],
    /// Small copies of covers that have been played, newest last.
    pile: Vec<(u64, Art)>,
    played: bool,
    lines: Lines,
    asked: Option<String>,
    sung: (String, String, [u8; 3]),
    pose: usize,
    arm_drawn: bool,
    covered: bool,
    spinning: Option<f32>,
    /// The sleeve with its marks, and which one it is.
    worn: Option<(Art, u64, bool)>,
    /// Time set aside, while it runs and until the music goes on.
    pub side: Option<Side>,
    /// The user's own words for the wall.
    pub words: String,
    /// The question about lyrics is still out.
    waiting: bool,
    day: u8,
    dim: u8,
}

/// One for each song, always the same one, so a record becomes known by its question.
pub fn question(title: &str) -> &'static str {
    QUESTIONS_ASKED[(wear::key(title) % QUESTIONS_ASKED.len() as u64) as usize]
}

const QUESTIONS_ASKED: [&str; 24] = [
    "Which sound is furthest away?",
    "What enters last?",
    "Where does the singer breathe?",
    "What would you miss if it were gone?",
    "Which instrument is keeping a secret?",
    "Where in the room does this come from?",
    "What is the quietest thing you can hear?",
    "When did it first turn?",
    "What colour is this song?",
    "Who would you play this to?",
    "Where were you when you first heard this?",
    "What is the bass doing on its own?",
    "Which line would you keep?",
    "What time of day is it in this song?",
    "Is it leaning forward or lying back?",
    "What happens between the notes?",
    "What comes back, and what has changed?",
    "Can you follow one instrument to the end?",
    "What is the weather in this song?",
    "Which moment was a happy accident?",
    "What does the ending leave open?",
    "How big is the room they are playing in?",
    "What would this be without the drums?",
    "What is this song asking for?",
];

impl Deck {
    pub fn new(set: Values) -> Self {
        Deck {
            set,
            show: None,
            track: Track::default(),
            seen: Duration::ZERO,
            glow: None,
            drawn: None,
            sharp: None,
            mix: Mix::default(),
            ink: [0; 3],
            pile: vec![],
            played: false,
            lines: vec![],
            asked: None,
            sung: Default::default(),
            pose: 0,
            arm_drawn: false,
            covered: false,
            spinning: None,
            worn: None,
            side: None,
            words: String::new(),
            waiting: false,
            day: 0,
            dim: 0,
        }
    }

    fn shown(&self) -> &Values {
        self.show.as_ref().unwrap_or(&self.set)
    }

    /// Only the objects, over the user's own wallpaper. That needs a desktop.
    fn cutout(&self) -> bool {
        self.shown()[OWN] == 1 && self.shown()[DESKTOP] == 1
    }

    /// The record player that is shown.
    pub fn player(&self) -> &'static Machine {
        &MACHINES[self.shown()[PLAYER] as usize]
    }

    /// Puts a cover on the pile without playing it.
    pub fn stack(&mut self, art_id: u64, art: &Art) {
        self.pile.push((art_id, art.small(PILED)));
    }

    pub fn look(&self) -> Look {
        let v = self.shown();
        Look { player: v[PLAYER] as usize, scene: v[SCENE] as usize, lamp: v[LAMP_ON] == 1, glow: v[GLOW], playing: self.track.playing, cutout: self.cutout(), day: self.day, dim: self.dim }
    }

    pub fn play(&mut self, track: Track, now: Duration, stage: &mut impl Stage) {
        let next = (&track.title, &track.artist) != (&self.track.title, &self.track.artist);
        if next {
            self.lines = lyrics::parse(&track.words);
            (self.asked, self.waiting) = (None, false);
        }
        if let Some(s) = &mut self.side {
            match s.over {
                // The song ended before we could stop the player, or the player was slow to listen.
                None if next && s.minutes(now) == 0 && track.playing => {
                    s.over = Some(now);
                    stage.player(false);
                }
                Some(t) if track.playing && !s.quiet && now < t + SLOW => {
                    if next {
                        stage.player(false);
                    }
                }
                Some(_) if track.playing => self.side = None, // the user has gone on
                Some(_) => s.quiet = true,
                None => {}
            }
        }
        if track.art_id != self.track.art_id {
            self.glow = track.art.as_ref().map(glow);
            // The old record goes on the pile, and one played again comes off it.
            if let Some(art) = self.track.art.take_if(|_| self.played) {
                // one with marks keeps them
                let art = self.worn.as_ref().map_or(&art, |w| &w.0).small(PILED);
                self.pile.push((self.track.art_id, art));
            }
            self.worn = None;
            self.pile.retain(|p| p.0 != track.art_id);
            if self.pile.len() > PILE.len() {
                self.pile.remove(0);
            }
            self.played = false;
            self.sharp = None;
        }
        self.played |= track.playing;
        self.track = track;
        self.seen = now;
        self.refresh(now, stage);
    }

    /// The window system lost our pictures (new display, new graphics device): draw them again.
    pub fn redraw(&mut self, now: Duration, stage: &mut impl Stage) {
        self.drawn = None;
        self.sung = Default::default();
        self.spinning = None;
        self.refresh(now, stage);
    }

    /// No display shows the desktop: stop everything, including the compositor's animation.
    pub fn cover(&mut self, covered: bool, now: Duration, stage: &mut impl Stage) {
        if covered != self.covered {
            self.covered = covered;
            self.refresh(now, stage);
        }
    }

    pub fn refresh(&mut self, now: Duration, stage: &mut impl Stage) {
        // The first room is drawn even then, so the desktop is never left bare.
        if self.covered && self.drawn.is_some() {
            self.set_spin(false, stage);
            return self.tick(now, stage);
        }
        self.look_at_the_clock(now, stage);
        self.wear();
        let pile = if self.shown()[PILE_ON] == 1 { &self.pile[..] } else { &[] };
        let want = (self.look(), self.track.art_id, (self.sharp.is_some(), self.track.loved), pile.iter().map(|p| p.0).collect());
        if self.drawn.as_ref() != Some(&want) {
            let covers: Vec<&Art> = pile.iter().map(|p| &p.1).collect();
            let sleeve = self.worn.as_ref().map(|w| &w.0).or(self.sharp.as_ref());
            let room = render_room(self.track.art.as_ref(), sleeve, self.glow.as_ref(), want.0, &covers);
            stage.room(&room);
            (self.mix, self.ink) = (room.mix, room.ink);
            if self.drawn.as_ref().is_some_and(|d| d.0.player != want.0.player) {
                // another machine starts from rest, and the words move to its clear piece of wall
                (self.pose, self.sung) = (0, Default::default());
            }
            self.drawn = Some(want);
            self.arm_drawn = false;
        }
        self.tick(now, stage);
    }

    /// Gives a loved record its marks, once.
    fn wear(&mut self) {
        let Some(seed) = self.track.loved else { return self.worn = None };
        if self.worn.as_ref().is_none_or(|w| (w.1, w.2) != (seed, self.sharp.is_some())) {
            self.worn = self.sharp.as_ref().or(self.track.art.as_ref()).map(|a| (aged(a, (wear::LOVED, seed)), seed, self.sharp.is_some()));
        }
    }

    /// What the time means for the light, and how long that holds.
    fn look_at_the_clock(&mut self, now: Duration, stage: &impl Stage) -> Option<Duration> {
        let (dim, darker) = self.side.as_ref().map_or((0, None), |s| s.dim(now));
        let today = stage.local() % 86400;
        let light = self.shown()[DAYLIGHT] == 1;
        (self.dim, self.day) = (dim, if light { (today / HALF_HOUR) as u8 + 1 } else { 0 });
        darker.into_iter().chain(light.then(|| Duration::from_secs(HALF_HOUR - today % HALF_HOUR))).min()
    }

    /// A side of a record from now on, or the end of the evening.
    pub fn set_aside(&mut self, side: Side, now: Duration, stage: &mut impl Stage) {
        self.side = Some(side);
        if !self.track.playing {
            stage.player(true);
        }
        self.refresh(now, stage);
    }

    /// Music without an end again. The player is left alone.
    pub fn carry_on(&mut self, now: Duration, stage: &mut impl Stage) {
        self.side = None;
        self.refresh(now, stage);
    }

    /// The side that is running, not one that is over.
    pub fn running(&self) -> Option<&Side> {
        self.side.as_ref().filter(|s| s.over.is_none())
    }

    /// Stops the music when the time is up, and says when to look again.
    fn keep_time(&mut self, now: Duration, stage: &mut impl Stage) -> Option<Duration> {
        let (playing, length) = (self.track.playing, self.track.length);
        let left = (playing && !length.is_zero()).then(|| length.saturating_sub(self.at(now)));
        let s = self.side.as_mut().filter(|s| s.over.is_none())?;
        let stop = s.stop(left, now);
        if stop > now + Duration::from_millis(20) {
            return Some(stop - now);
        }
        (s.over, s.quiet) = (Some(now), !playing);
        if playing {
            stage.player(false);
        }
        None
    }

    /// During a side the arm tells how far that is, so there is no needle to put down.
    pub fn meant(&self, t: Touch) -> Touch {
        if matches!(t, Touch::Seek(_)) && self.running().is_some_and(|s| s.letter.is_some()) { Touch::PlayPause } else { t }
    }

    /// A finer picture for the sleeve. The light, the label and the pile stay with the player's own.
    pub fn sharpen(&mut self, art_id: u64, art: Art, now: Duration, stage: &mut impl Stage) {
        if art_id == self.track.art_id {
            (self.sharp, self.drawn) = (Some(art), None);
            self.refresh(now, stage);
        }
    }

    /// Corrects the clock, so jumping around in a track moves the arm at its next step.
    pub fn seek(&mut self, position: Duration, length: Duration, now: Duration) {
        (self.track.position, self.track.length, self.seen) = (position, length, now);
    }

    /// The moment a needle drop asks for. `None` when the length is unknown, as on radio.
    pub fn moment(&self, done: f32) -> Option<Duration> {
        // stops just short of the end, which would skip to the next track
        (!self.track.length.is_zero()).then(|| self.track.length.mul_f32(done.min(0.99)))
    }

    /// The current track with its clock brought up to date.
    pub fn now_playing(&self, now: Duration) -> Track {
        Track { position: self.at(now), ..self.track.clone() }
    }

    /// Where the needle is by now.
    pub fn at(&self, now: Duration) -> Duration {
        self.track.position + if self.track.playing { now.saturating_sub(self.seen) } else { Duration::ZERO }
    }

    /// Where to look up the words, once per song and only if they are wanted and the player had none.
    pub fn lookup(&mut self) -> Option<String> {
        let ask = self.shown()[LYRICS] > 0 && self.asked.is_none() && self.lines.is_empty() && !self.covered && self.track.playing && !self.track.title.is_empty() && !self.track.artist.is_empty();
        self.waiting |= ask;
        ask.then(|| self.asked.insert(lyrics::url(&self.track)).clone())
    }

    /// There are words, or an end, that depend on the exact position.
    pub fn singing(&self) -> bool {
        self.track.playing && (self.shown()[LYRICS] > 0 && !self.lines.is_empty() || self.running().is_some())
    }

    /// The answer to a `lookup`. Late answers for an earlier song are ignored.
    pub fn answer(&mut self, url: &str, json: &str, now: Duration, stage: &mut impl Stage) {
        if self.asked.as_deref() == Some(url) {
            self.lines = lyrics::parse(&lyrics::synced(json));
            self.waiting = false;
            self.tick(now, stage);
        }
    }

    /// Puts the current words on the wall and says how long they stay.
    fn sing(&mut self, now: Duration, stage: &mut impl Stage) -> Option<Duration> {
        let (mode, t) = (self.shown()[LYRICS], self.at(now));
        let (line, next, until) = match &self.side {
            Some(s) if s.over.is_none() && !s.purpose.trim().is_empty() => (s.purpose.trim(), "", None),
            Some(Side { over: Some(_), letter: Some(l), .. }) => (&*format!("Side {l} is over"), "", None),
            _ if mode > 0 && !self.lines.is_empty() => lyrics::at(&self.lines, t),
            _ if mode > 0 && self.waiting => ("", "", None), // or they would flash by before the lyrics
            _ => match self.shown()[WALL] {
                OWN_WORDS => (self.words.trim(), "", None),
                QUESTIONS if self.track.playing => (question(&self.track.title), "", None),
                _ => ("", "", None),
            },
        };
        let next = if mode == 2 { next } else { "" };
        let shown = !(line.is_empty() && next.is_empty());
        let want = (line.to_string(), next.to_string(), if shown { self.ink } else { [0; 3] });
        if want != self.sung {
            let p = shown.then(|| letter(&stage.letters(line, next, lyrics::size(line)), self.ink, self.cutout()));
            stage.lyric(p.as_ref());
            self.sung = want;
        }
        until.filter(|_| self.track.playing).map(|u| u - t + Duration::from_millis(10))
    }

    /// How far the needle is across the record, and how long the whole way takes: a song, or the side.
    fn way(&self, now: Duration) -> (f32, Duration) {
        if let Some(s) = self.running().filter(|s| s.letter.is_some()) {
            return (s.done(now), s.length());
        }
        let (t, all) = (self.at(now), self.track.length);
        (if all.is_zero() { 0.0 } else { (t.as_secs_f32() / all.as_secs_f32()).min(1.0) }, all)
    }

    /// Moves the arm at most one step and says when it next needs to move.
    pub fn tick(&mut self, now: Duration, stage: &mut impl Stage) {
        let side = self.keep_time(now, stage);
        if self.covered {
            return stage.wake(side);
        }
        let clock = self.look_at_the_clock(now, stage);
        if self.drawn.as_ref().is_some_and(|d| d.0 != self.look()) {
            return self.refresh(now, stage);
        }
        let (done, all) = self.way(now);
        let p = self.player();
        let goal = if self.track.playing { p.pose_at(done) } else { 0 };
        let next = if goal > self.pose { self.pose + 1 } else { self.pose - (goal < self.pose) as usize };
        let swinging = next != goal;
        if next != self.pose || !self.arm_drawn {
            stage.arm(&render_arm(next, &self.mix, self.look()), swinging);
            self.pose = next;
            self.arm_drawn = true;
        }
        self.set_spin(self.track.playing, stage);
        let words = self.sing(now, stage);
        let arm = if swinging {
            Some(Duration::from_millis(p.beat))
        } else if self.track.playing && done < 1.0 && !all.is_zero() {
            let step = 1.0 / (p.poses - 1 - p.lead_in) as f32;
            let next_at = (goal - p.lead_in + 1) as f32 * step;
            Some(all.mul_f32((next_at - done).max(0.0)) + Duration::from_millis(50))
        } else {
            None
        };
        stage.wake([arm, words, side, clock].into_iter().flatten().min());
    }

    fn set_spin(&mut self, on: bool, stage: &mut impl Stage) {
        let turn = on.then_some(self.player().turn);
        if turn != self.spinning {
            self.spinning = turn;
            stage.spin(turn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        rooms: usize,
        arms: usize,
        words: Vec<String>,
        spin: bool,
        wake: Option<Duration>,
        asked: Vec<bool>,
        local: u64,
    }

    impl Stage for Fake {
        fn room(&mut self, _: &Room) {
            self.rooms += 1;
        }
        fn arm(&mut self, _: &Picture, _: bool) {
            self.arms += 1;
        }
        fn letters(&mut self, line: &str, next: &str, _: f64) -> Vec<u8> {
            self.words.push(format!("{line}|{next}"));
            vec![255; LYRIC_SIZE.0 * LYRIC_SIZE.1]
        }
        fn lyric(&mut self, p: Option<&Picture>) {
            if p.is_none() {
                self.words.push("-".into());
            }
        }
        fn spin(&mut self, turn: Option<f32>) {
            self.spin = turn.is_some();
        }
        fn wake(&mut self, after: Option<Duration>) {
            self.wake = after;
        }
        fn player(&mut self, play: bool) {
            self.asked.push(play);
        }
        fn local(&self) -> u64 {
            self.local
        }
    }

    const POSES: usize = 32;
    const SET: Values = [0, 2, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0];

    fn song(id: u64) -> Track {
        Track {
            title: format!("Song {id}"),
            artist: "Someone".into(),
            album: String::new(),
            words: String::new(),
            art_id: id,
            art: Some(Art { size: 32, rgb: [200, 40, 60].repeat(32 * 32) }),
            loved: None,
            playing: true,
            position: Duration::ZERO,
            length: Duration::from_secs(210),
        }
    }

    /// Runs the clock until `until`, waking only when the deck asked for it. Returns the wake count.
    fn run(d: &mut Deck, s: &mut Fake, now: &mut Duration, until: Duration) -> usize {
        let mut n = 0;
        while let Some(w) = s.wake.filter(|w| *now + *w <= until) {
            *now += w;
            d.tick(*now, s);
            n += 1;
        }
        *now = until;
        n
    }

    #[test]
    fn starting_behind_a_full_screen_window_still_draws_one_room() {
        let (mut d, mut s) = (Deck::new(SET), Fake::default());
        d.cover(true, Duration::ZERO, &mut s);
        d.play(song(1), Duration::ZERO, &mut s);
        d.play(song(2), Duration::ZERO, &mut s);
        assert_eq!((s.rooms, s.spin, s.wake), (1, false, None));
        d.cover(false, Duration::ZERO, &mut s);
        assert!(s.rooms == 2 && s.spin);
    }

    #[test]
    fn a_live_stream_has_no_length() {
        let s = Duration::from_secs;
        assert_eq!(timeline(50_000_000, i64::MAX, 0, i64::MAX, true), (s(5), s(0)));
        assert_eq!(timeline(i64::MIN, i64::MIN, i64::MAX, i64::MIN, true), (s(0), s(0)));
        assert_eq!(timeline(50_000_000, 600_000_000, 100, 20_000_100, true), (s(7), s(60)));
        assert_eq!(timeline(50_000_000, 600_000_000, 100, 20_000_100, false), (s(5), s(60)));
    }

    #[test]
    fn a_whole_track_costs_one_room_and_a_handful_of_wakes() {
        let (mut d, mut s, mut now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(song(1), now, &mut s);
        let end = now + Duration::from_secs(210);
        let wakes = run(&mut d, &mut s, &mut now, end);
        assert_eq!(s.rooms, 1);
        assert!(s.spin && wakes <= POSES + 2, "{wakes} wakes");
        run(&mut d, &mut s, &mut now, end + Duration::from_secs(3600));
        assert_eq!(d.pose, POSES - 1);
        assert_eq!(s.wake, None, "a finished track must not keep the app awake");
    }

    #[test]
    fn paused_parks_the_arm_then_sleeps() {
        let (mut d, mut s, mut now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(song(1), now, &mut s);
        let t = now + Duration::from_secs(100);
        run(&mut d, &mut s, &mut now, t);
        d.play(Track { playing: false, ..song(1) }, now, &mut s);
        run(&mut d, &mut s, &mut now, t + Duration::from_secs(5));
        assert_eq!((d.pose, s.spin, s.wake), (0, false, None));
        let (rooms, arms) = (s.rooms, s.arms);
        run(&mut d, &mut s, &mut now, t + Duration::from_secs(86400));
        assert_eq!((s.rooms, s.arms), (rooms, arms));
    }

    #[test]
    fn covered_draws_nothing_even_when_tracks_change() {
        let (mut d, mut s, now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(song(1), now, &mut s);
        d.cover(true, now, &mut s);
        let before = (s.rooms, s.arms);
        for id in 2..9 {
            d.play(song(id), now, &mut s);
        }
        assert_eq!((s.rooms, s.arms, s.spin, s.wake), (before.0, before.1, false, None));
        d.cover(false, now, &mut s);
        assert_eq!((s.rooms, s.spin), (before.0 + 1, true));
    }

    #[test]
    fn a_finer_sleeve_leaves_light_and_pile_alone() {
        let (mut d, mut s, now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(song(1), now, &mut s);
        let light = d.mix;
        let blue = || Art { size: 8, rgb: [0, 0, 255].repeat(64) };
        d.sharpen(7, blue(), now, &mut s);
        assert!(d.sharp.is_none(), "it came too late, for another track");
        d.sharpen(1, blue(), now, &mut s);
        assert!(d.sharp.is_some() && d.mix == light);
        d.play(Track { art: Some(Art { size: 640, rgb: vec![9; 640 * 640 * 3] }), ..song(2) }, now, &mut s);
        assert!(d.sharp.is_none() && d.pile[0].1.rgb[0] == 200, "the pile has the player's picture");
        d.play(song(3), now, &mut s);
        assert_eq!((d.pile[1].1.size, d.pile[1].1.rgb.len()), (160, 160 * 160 * 3));
    }

    #[test]
    fn played_records_pile_up_and_come_back_off() {
        let (mut d, mut s, now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        let ids = |d: &Deck| d.pile.iter().map(|p| p.0).collect::<Vec<_>>();
        for id in 1..=8 {
            d.play(song(id), now, &mut s);
        }
        assert_eq!(ids(&d), [3, 4, 5, 6, 7]);
        d.play(song(5), now, &mut s);
        assert_eq!(ids(&d), [3, 4, 6, 7, 8], "the one playing is not on the pile");
        d.play(Track { playing: false, ..song(9) }, now, &mut s);
        d.play(song(10), now, &mut s);
        assert_eq!(ids(&d), [4, 6, 7, 8, 5], "one that never played is not piled up");
        d.set[PILE_ON] = 0;
        let rooms = s.rooms;
        d.refresh(now, &mut s);
        assert_eq!((s.rooms, d.drawn.as_ref().unwrap().3.len()), (rooms + 1, 0));
    }

    #[test]
    fn words_change_on_time_and_only_then() {
        let (mut d, mut s, mut now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(song(1), now, &mut s);
        assert_eq!(d.lookup(), None, "off means nothing is sent anywhere");
        d.set[LYRICS] = 2;
        let url = d.lookup().unwrap();
        assert_eq!(d.lookup(), None, "asked once");
        let json = r#"{"syncedLyrics":"[00:10.00]a\n[00:20.00]b\n[00:30.00]"}"#;
        d.answer("https://lrclib.net/another", json, now, &mut s);
        assert!(s.words.is_empty());
        d.answer(&url, json, now, &mut s);
        let wakes = run(&mut d, &mut s, &mut now, Duration::from_secs(210));
        assert_eq!(s.words, ["|a", "a|b", "b|", "-"]);
        assert!(wakes <= POSES + 5, "{wakes} wakes");
        run(&mut d, &mut s, &mut now, Duration::from_secs(3600));
        assert_eq!((s.words.len(), s.wake), (4, None), "nothing left to do after the last line");
        d.play(song(2), now, &mut s);
        assert!(d.lines.is_empty() && d.lookup().is_some());
        d.play(Track { words: "just words\rno times".into(), ..song(3) }, now, &mut s);
        assert!(d.lookup().is_some(), "words without times cannot be followed, so look further");
        d.play(Track { words: "[00:01.00]from the player".into(), ..song(4) }, now, &mut s);
        assert!(d.lines.len() == 1 && d.lookup().is_none(), "the player's own words come first and nothing is sent");
    }

    #[test]
    fn a_side_crosses_the_record_once_and_ends_with_a_song() {
        let (mut d, mut s, mut now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        let paused = |id| Track { playing: false, ..song(id) };
        d.play(paused(1), now, &mut s);
        d.set_aside(Side::new('A', "Finish the letter".into(), now), now, &mut s);
        assert_eq!((&s.asked[..], s.words.last().unwrap().as_str()), (&[true][..], "Finish the letter|"));
        let (mut wakes, mut end, mut pose) = (0, Duration::ZERO, 0);
        for id in 1..=7 {
            d.play(song(id), now, &mut s);
            assert!(d.pose >= pose && (id < 4 || d.pose > MACHINES[0].lead_in + 8), "one way, however many songs: {}", d.pose);
            pose = d.pose;
            assert_eq!(d.meant(Touch::Seek(0.5)), Touch::PlayPause);
            end = now + Duration::from_secs(210);
            if id == 4 {
                d.cover(true, now, &mut s); // it goes on behind a full-screen window
            }
            wakes += run(&mut d, &mut s, &mut now, end);
        }
        // 22 minutes are up in the seventh song, 60 seconds in
        assert_eq!(s.asked, [true, false], "once, and not before");
        let over = d.side.as_ref().unwrap().over.unwrap();
        assert!(end - over < Duration::from_secs(1) && over < end, "just before the song ends: {over:?} of {end:?}");
        assert!(wakes < POSES + 12, "{wakes} wakes");
        d.play(song(7), over, &mut s);
        assert!(d.side.is_some(), "a late word from the player doesn't count as going on");
        d.play(paused(7), now, &mut s);
        d.cover(false, now, &mut s);
        assert_eq!(s.words.last().unwrap(), "Side A is over|");
        run(&mut d, &mut s, &mut now, end + Duration::from_secs(60));
        assert_eq!((d.pose, s.wake), (0, None), "the arm is back and the app sleeps");
        d.play(song(8), now, &mut s);
        assert!(d.side.is_none() && s.words.last().unwrap() == "-" && s.asked.len() == 2);
    }

    #[test]
    fn a_song_that_slips_in_after_time_is_stopped() {
        let (mut d, mut s, mut now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(Track { length: Duration::from_secs(3600), ..song(1) }, now, &mut s);
        d.set_aside(Side::new('B', String::new(), now), now, &mut s);
        run(&mut d, &mut s, &mut now, Duration::from_secs(22 * 60 + 1));
        assert_eq!(s.asked, [false], "too long a wait for the end of this one");
        d.play(song(2), now, &mut s);
        assert_eq!(s.asked, [false, false], "the player was slow");
        d.carry_on(now, &mut s);
        assert!(d.side.is_none());

        d.set_aside(Side::new('A', String::new(), now), now, &mut s);
        s.wake = None; // the user skips just after time
        now += Duration::from_secs(22 * 60 + 5);
        d.play(song(3), now, &mut s);
        assert_eq!(s.asked.len(), 3);
        d.play(Track { playing: false, ..song(3) }, now, &mut s);
        d.play(song(3), now, &mut s);
        assert!(d.side.is_none() && s.asked.len() == 3, "playing on after the pause is the user's wish");
    }

    #[test]
    fn the_evening_darkens_and_the_next_song_brings_the_light_back() {
        let (mut d, mut s, mut now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(Track { length: Duration::from_secs(1900), ..song(1) }, now, &mut s);
        d.set_aside(Side::evening(now), now, &mut s);
        run(&mut d, &mut s, &mut now, Duration::from_secs(1905));
        assert_eq!((s.asked.as_slice(), d.look().dim, s.rooms), (&[false][..], crate::side::DARK, 9));
        d.play(Track { playing: false, ..song(1) }, now, &mut s);
        assert_eq!(d.look().dim, crate::side::DARK, "stays dark");
        d.play(song(2), now, &mut s);
        assert_eq!(d.look().dim, 0);
    }

    #[test]
    fn the_light_follows_the_clock_only_when_asked_and_seen() {
        let (mut d, mut s, mut now) = (Deck::new(SET), Fake { local: 86400 * 20_000 + 8 * 3600 + 1700, ..Default::default() }, Duration::ZERO);
        d.play(Track::default(), now, &mut s);
        assert_eq!((d.look().day, s.wake), (0, None));
        d.set[DAYLIGHT] = 1;
        d.refresh(now, &mut s);
        assert_eq!((d.look().day, s.wake), (17, Some(Duration::from_secs(100))));
        s.local += 100;
        let rooms = s.rooms;
        run(&mut d, &mut s, &mut now, Duration::from_secs(150));
        assert_eq!((d.look().day, s.rooms), (18, rooms + 1));
        d.cover(true, now, &mut s);
        assert_eq!(s.wake, None, "nobody looks");
    }

    #[test]
    fn the_wall_has_lyrics_first_then_what_the_user_chose() {
        let (mut d, mut s, now) = (Deck::new(SET), Fake::default(), Duration::from_secs(9));
        d.words = "Be here now".into();
        d.set[WALL] = OWN_WORDS;
        d.play(Track { playing: false, ..song(1) }, now, &mut s);
        assert_eq!(s.words, ["Be here now|"]);
        d.set[LYRICS] = 1;
        d.play(song(1), now, &mut s);
        let url = d.lookup().unwrap();
        d.tick(now, &mut s);
        assert_eq!(s.words.last().unwrap(), "-", "waits for the lyrics");
        d.answer(&url, r#"{"syncedLyrics":"[00:00.00]la"}"#, now, &mut s);
        assert_eq!(s.words.last().unwrap(), "la|");
        d.set[WALL] = QUESTIONS;
        d.play(song(2), now, &mut s);
        let url = d.lookup().unwrap();
        d.answer(&url, "", now, &mut s);
        let asked = s.words.last().unwrap().clone();
        assert!(asked.ends_with("?|"), "{asked}");
        assert_eq!(question("Song 2"), question("Song 2"));
    }

    #[test]
    fn a_loved_record_keeps_its_marks_on_the_pile() {
        let (mut d, mut s, now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(Track { loved: Some(5), ..song(1) }, now, &mut s);
        d.play(song(2), now, &mut s);
        assert!(d.pile[0].1.rgb != song(1).art.unwrap().rgb && d.worn.is_none());
        let rooms = s.rooms;
        d.track.loved = Some(6);
        d.refresh(now, &mut s);
        assert!(d.worn.is_some() && s.rooms == rooms + 1);
    }

    #[test]
    fn repeated_events_for_the_same_state_are_free() {
        let (mut d, mut s, now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        for _ in 0..50 {
            d.play(song(1), now, &mut s);
        }
        assert_eq!(s.rooms, 1);
    }

    /// The arm is whatever differs from the median of all poses. It has to be where a click means that pose.
    #[test]
    fn the_needle_is_drawn_where_the_clicks_are() {
        let look = Look { player: 0, scene: 0, lamp: true, glow: 0, playing: true, cutout: false, day: 0, dim: 0 };
        let first = &MACHINES[0];
        let arms: Vec<Picture> = (first.lead_in..first.poses).map(|p| render_arm(p, &[[1.0; 3]; 8], look)).collect();
        let ((w, h), at) = ((arms[0].w, arms[0].h), first.crop);
        // the label covers the arm, so there is nothing to see there
        let reach: Vec<(usize, f32)> = (0..w * h).filter_map(|i| {
            let (x, y) = ((at[0] + i % w) as f64, (at[1] + i / w) as f64);
            Some((i, groove(first, x, y).filter(|_| !inside(&first.label, x, y))?))
        }).collect();
        let mut seen = vec![vec![]; arms.len()];
        for (i, done) in reach {
            let v: Vec<i32> = arms.iter().map(|a| a.bgra[i * 4 + 1] as i32).collect();
            let mut mid = v.clone();
            mid.sort();
            v.iter().zip(&mut seen).filter(|(v, _)| (*v - mid[mid.len() / 2]).abs() > 40).for_each(|(_, s)| s.push(done));
        }
        for (k, s) in seen.iter().enumerate() {
            let (want, mean) = (k as f32 / (arms.len() - 1) as f32, s.iter().sum::<f32>() / s.len() as f32);
            assert!(s.len() > 50 && (mean - want).abs() < 0.125, "step {k}: {} pixels at {mean}, not {want}", s.len());
        }
    }

    /// The other players' arms come see-through, so there one can look: solid over the groove that plays, nothing further in.
    #[test]
    fn a_players_needle_is_drawn_where_the_clicks_are() {
        for (n, p) in MACHINES.iter().enumerate().skip(1) {
            let look = Look { player: n, scene: 0, lamp: true, glow: 0, playing: true, cutout: false, day: 0, dim: 0 };
            let (to, path, last) = (square_to_quad(&p.record), p.paths[0], p.poses - 1 - p.lead_in);
            for k in 0..=last {
                let arm = render_arm(p.lead_in + k, &[[1.0; 3]; 8], look);
                let cover = |t: f32| {
                    let at = t * (path.len() - 1) as f32;
                    let (a, b) = (path[at as usize], path[(at as usize + 1).min(path.len() - 1)]);
                    let (x, y) = project(&to, (a.0 + (b.0 - a.0) * at.fract()) as f64, (a.1 + (b.1 - a.1) * at.fract()) as f64);
                    let (x, y) = (x as usize - p.crop[0], y as usize - p.crop[1]);
                    (0..25).map(|i| arm.bgra[((y + i / 5 - 2) * arm.w + x + i % 5 - 2) * 4 + 3]).max().unwrap()
                };
                let t = k as f32 / last as f32;
                assert!(cover(t) > 200 && (t > 0.6 || cover(t + 0.4) < 128), "player {n}, step {k}: {} and {}", cover(t), cover((t + 0.4).min(1.0)));
            }
        }
    }

    #[test]
    fn another_player_starts_from_rest_and_keeps_the_place_in_the_song() {
        let (mut d, mut s, mut now) = (Deck::new(SET), Fake::default(), Duration::ZERO);
        d.play(song(1), now, &mut s);
        run(&mut d, &mut s, &mut now, Duration::from_secs(105));
        for n in (1..MACHINES.len()).chain([0]) {
            d.set[PLAYER] = n as u8;
            d.refresh(now, &mut s);
            assert!(d.pose <= 1 && s.spin, "player {n}");
            let t = now + Duration::from_secs(5);
            run(&mut d, &mut s, &mut now, t);
            assert!(d.pose.abs_diff(MACHINES[n].pose_at(d.way(now).0)) <= 1, "player {n}: the next step may be a moment away");
        }
        run(&mut d, &mut s, &mut now, Duration::from_secs(3600));
        assert_eq!(s.wake, None);
        for n in 0..MACHINES.len() {
            d.set[PLAYER] = n as u8;
            d.play(song(1), now, &mut s);
            let t = now + Duration::from_secs(105);
            run(&mut d, &mut s, &mut now, t);
            d.play(Track { playing: false, ..song(1) }, now, &mut s);
            let t = now + Duration::from_secs(6);
            run(&mut d, &mut s, &mut now, t);
            assert!(d.pose == 0 && s.wake.is_none() && !s.spin, "player {n} is still at work after the music");
        }
    }

    #[test]
    fn clicks_land_on_the_right_things() {
        let mid = |q: [(f32, f32); 4]| project(&square_to_quad(&q), 0.5, 0.5);
        let s = mid(SLEEVE);
        for p in MACHINES {
            let r = mid(p.record);
            assert_eq!(touch(p, r.0, r.1), Some(Touch::PlayPause));
            assert_eq!(touch(p, s.0, s.1), Some(Touch::Next));
            for path in p.paths {
                let m = square_to_quad(&p.record);
                let (a, b) = (project(&m, path[0].0 as f64, path[0].1 as f64), path[path.len() / 2]);
                assert!(matches!(touch(p, a.0, a.1), Some(Touch::Seek(t)) if t < 1e-3));
                let b = project(&m, b.0 as f64, b.1 as f64);
                assert!(matches!(touch(p, b.0, b.1), Some(Touch::Seek(t)) if (t - 0.5).abs() < 0.05));
            }
            if p.cut {
                let k = p.switch;
                assert_eq!(touch(p, (k[0].0 + k[1].0) as f64 / 2.0, (k[0].1 + k[1].1) as f64 / 2.0), Some(Touch::PlayPause));
            }
        }
        assert_eq!(touch(&MACHINES[0], (LAMP[0].0 + LAMP[1].0) as f64 / 2.0, (LAMP[0].1 + LAMP[1].1) as f64 / 2.0), Some(Touch::Lamp));
        assert_eq!(touch(&MACHINES[0], 5.0, 5.0), None);
        for (w, h) in [(3840.0, 2160.0), (3440.0, 1440.0), (1080.0, 1920.0), (1512.0, 982.0)] {
            let (k, x, y) = fit(w, h);
            assert!(x <= 0.0 && y <= 0.0 && W as f64 * k + x >= w - 1e-6 && H as f64 * k + y >= h - 1e-6);
        }
    }
}
