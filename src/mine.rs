//! What the user made their own: notes on sleeves, records they love, words for the wall and, only if they switch it on,
//! a diary. It all stays in a few small files on this computer.
use crate::deck::{Deck, Stage, Track};
use crate::log::civil;
use crate::wear::key;
use crate::pages::Page;
use crate::photo::Photo;
use crate::settings::*;
use crate::side::Side;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// Commands and text boxes. `pages` has the others.
pub const LISTEN: usize = 40;
pub const SLEEVE: usize = 41;
pub const DIARY_PAGE: usize = 42;
/// Starts a side, or the next one.
pub const SIDE: usize = 43;
pub const EVENING: usize = 44;
pub const CARRY_ON: usize = 45;
pub const LOVE: usize = 46;
pub const EARLIER: usize = 47;
pub const LATER: usize = 48;
pub const FORGET_DAY: usize = 49;
pub const FORGET_ALL: usize = 50;
pub const PURPOSE: usize = 51;
pub const WORDS: usize = 52;
pub const NOTE: usize = 53;
pub const DAY_LINE: usize = 54;
/// Asks for a picture file. Each system has its own way of asking.
pub const PHOTO: usize = 55;
pub const NO_PHOTO: usize = 56;

/// The most letters that fit each text box.
pub fn room_for(id: usize) -> usize {
    match id {
        PURPOSE => 80,
        WORDS => 120,
        DAY_LINE => 300,
        _ => 1000,
    }
}

/// What has been typed and not looked at yet. A text box says so at once, also while the app is busy.
static TYPED: Mutex<Vec<(usize, String)>> = Mutex::new(vec![]);

pub fn typed(id: usize, text: &str) {
    let mut t = TYPED.lock().unwrap();
    t.retain(|t| t.0 != id);
    t.push((id, text.replace("\r\n", "\n").chars().take(room_for(id)).collect()));
}

/// The record this song is on, as a number: whoever reads the file sees the notes, but no list of music.
/// Without an album, the song counts as a single.
// shortcut: an album by various artists counts once per artist, ask the player for the album's artist when someone minds
pub fn record(t: &Track) -> Option<u64> {
    let name = if t.album.trim().is_empty() { &t.title } else { &t.album };
    let artist = [", ", " & ", "; ", " feat. "].iter().fold(t.artist.as_str(), |a, cut| a.split(cut).next().unwrap_or(a));
    (!name.trim().is_empty()).then(|| key(&format!("{}\n{}", artist.trim(), name.trim()).to_lowercase()))
}

#[derive(Clone, Default, PartialEq, Debug)]
struct Note {
    loved: bool,
    text: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Play {
    /// Seconds since the start of 1970 by the user's own clock, since a day is where they were.
    pub at: u64,
    pub seconds: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
}

impl Play {
    fn parse(line: &str) -> Option<Play> {
        let p: Vec<&str> = line.split('\t').collect();
        let [at, seconds, title, artist, album] = p[..] else { return None };
        Some(Play { at: at.parse().ok()?, seconds: seconds.parse().ok()?, title: title.into(), artist: artist.into(), album: album.into() })
    }

    fn line(&self) -> String {
        let flat = |s: &str| s.replace(char::is_control, " ");
        format!("{}\t{}\t{}\t{}\t{}\n", self.at, self.seconds, flat(&self.title), flat(&self.artist), flat(&self.album))
    }

    pub fn day(&self) -> u64 {
        self.at / 86400
    }
}

/// The song on now, on its way into the diary.
struct Song {
    play: Play,
    heard: Duration,
    /// Playing since.
    since: Option<Duration>,
}

/// A sleeve that is turned over.
pub struct Back {
    key: u64,
    pub name: String,
    pub artist: String,
}

impl Back {
    pub fn of(t: &Track) -> Option<Back> {
        let name = if t.album.trim().is_empty() { &t.title } else { &t.album };
        Some(Back { key: record(t)?, name: name.clone(), artist: t.artist.clone() })
    }
}

pub struct Mine {
    dir: PathBuf,
    records: BTreeMap<u64, Note>,
    /// A line about a day, by its number since 1970.
    days: BTreeMap<u64, String>,
    pub words: String,
    pub purpose: String,
    /// For the frame on the wall.
    pub photo: Option<Arc<Photo>>,
    /// Lines from a later version, kept as they are.
    strange: Vec<String>,
    /// The file is there but could not be read, so it must not be written over.
    unreadable: bool,
    saved: String,
    pub back: Option<Back>,
    song: Option<Song>,
    /// Read when the diary is opened, dropped when it is closed.
    pub plays: Option<Vec<Play>>,
    pub day: u64,
    /// A button that deletes has been pressed once.
    pub sure: usize,
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace(['\t', '\r'], " ")
}

fn plain(s: &str) -> String {
    let (mut out, mut c) = (String::new(), s.chars());
    while let Some(ch) = c.next() {
        out.push(if ch != '\\' { ch } else if c.next() == Some('n') { '\n' } else { '\\' });
    }
    out
}

/// All of the file or none of it, also when the computer goes off in the middle.
fn replace(path: &Path, text: &[u8]) -> std::io::Result<()> {
    let new = path.with_extension("new");
    std::fs::create_dir_all(path.parent().unwrap_or(path))?;
    let mut f = std::fs::File::create(&new)?;
    f.write_all(text)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(new, path)
}

impl Mine {
    pub fn open(dir: PathBuf) -> Mine {
        let mut m = Mine {
            dir,
            records: BTreeMap::new(),
            days: BTreeMap::new(),
            words: String::new(),
            purpose: String::new(),
            photo: None,
            strange: vec![],
            unreadable: false,
            saved: String::new(),
            back: None,
            song: None,
            plays: None,
            day: 0,
            sure: 0,
        };
        let text = std::fs::read_to_string(m.file()).unwrap_or_else(|e| {
            m.unreadable = e.kind() != std::io::ErrorKind::NotFound;
            String::new()
        });
        if m.unreadable {
            crate::log::log("the notes can't be read");
        }
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["record", k, loved, text] if u64::from_str_radix(k, 16).is_ok() => _ = m.records.insert(u64::from_str_radix(k, 16).unwrap_or(0), Note { loved: loved == "loved", text: plain(text) }),
                ["day", d, text] if d.parse::<u64>().is_ok() => _ = m.days.insert(d.parse().unwrap_or(0), plain(text)),
                ["words", text] => m.words = plain(text),
                _ => m.strange.push(line.into()),
            }
        }
        m.saved = m.text();
        m.photo = std::fs::read(m.frame()).ok().and_then(|b| Photo::load(&b)).map(Arc::new);
        m
    }

    /// Where the files go.
    pub fn folder() -> PathBuf {
        if cfg!(windows) { crate::log::path().with_file_name("") } else { PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/Tonearm") }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("notes.txt")
    }

    fn diary(&self) -> PathBuf {
        self.dir.join("diary.txt")
    }

    fn frame(&self) -> PathBuf {
        self.dir.join("photo.rgb")
    }

    /// Puts this photo in the frame, as a copy, or takes the frame down.
    pub fn hang(&mut self, photo: Option<Photo>) {
        let done = match &photo {
            Some(p) => replace(&self.frame(), &p.save()),
            None => std::fs::remove_file(self.frame()),
        };
        if let Err(e) = done {
            crate::log::log(&format!("the photo can't be changed on disk: {:?}", e.kind()));
        }
        self.photo = photo.map(Arc::new);
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for (k, n) in self.records.iter().filter(|(_, n)| n.loved || !n.text.trim().is_empty()) {
            out += &format!("record\t{k:016x}\t{}\t{}\n", if n.loved { "loved" } else { "" }, escape(&n.text));
        }
        for (d, t) in self.days.iter().filter(|(_, t)| !t.trim().is_empty()) {
            out += &format!("day\t{d}\t{}\n", escape(t));
        }
        if !self.words.trim().is_empty() {
            out += &format!("words\t{}\n", escape(&self.words));
        }
        self.strange.iter().for_each(|l| out += &format!("{l}\n"));
        out
    }

    /// Writes what has changed. What fails is tried again the next time.
    fn save(&mut self) {
        let text = self.text();
        if self.unreadable || text == self.saved {
            return;
        }
        match replace(&self.file(), text.as_bytes()) {
            Ok(()) => self.saved = text,
            Err(e) => crate::log::log(&format!("the notes can't be saved: {:?}", e.kind())),
        }
    }

    /// Takes in what has been typed, and keeps it.
    pub fn absorb(&mut self) {
        for (id, text) in std::mem::take(&mut *TYPED.lock().unwrap()) {
            match id {
                PURPOSE => self.purpose = text,
                WORDS => self.words = text,
                NOTE => if let Some(b) = &self.back { self.records.entry(b.key).or_default().text = text },
                DAY_LINE => _ = self.days.insert(self.day, text),
                _ => {}
            }
        }
        self.save();
    }

    /// The seed of a loved record's marks.
    pub fn loved(&self, t: &Track) -> Option<u64> {
        record(t).filter(|k| self.records.get(k).is_some_and(|n| n.loved))
    }

    pub fn has_note(&self, t: &Track) -> bool {
        record(t).and_then(|k| self.records.get(&k)).is_some_and(|n| !n.text.trim().is_empty())
    }

    /// The sleeve that is turned over: the words on it, and whether it is loved.
    pub fn written(&self) -> (&str, bool) {
        self.back.as_ref().and_then(|b| self.records.get(&b.key)).map_or(("", false), |n| (&n.text, n.loved))
    }

    pub fn line(&self) -> &str {
        self.days.get(&self.day).map_or("", String::as_str)
    }

    // ------------------------------------------------------------ the diary

    /// Hears about the player. Writes nothing down unless the diary is on.
    pub fn follow(&mut self, on: bool, t: &Track, now: Duration, local: u64) {
        let same = self.song.as_ref().is_some_and(|s| (&s.play.title, &s.play.artist) == (&t.title, &t.artist));
        if !same || !on {
            if on {
                self.put_down(now);
            }
            let play = || Play { at: local, seconds: 0, title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone() };
            self.song = (on && !t.title.is_empty()).then(|| Song { play: play(), heard: Duration::ZERO, since: None });
        }
        if let Some(s) = &mut self.song {
            s.heard += s.since.take().map_or(Duration::ZERO, |then| now.saturating_sub(then));
            if t.playing {
                s.since = Some(now);
                if s.heard.is_zero() {
                    s.play.at = local;
                }
            }
            if s.play.album.is_empty() {
                s.play.album.clone_from(&t.album); // some players say it a moment later
            }
        }
    }

    /// The song is over: it counts if it was on for half a minute.
    pub fn put_down(&mut self, now: Duration) {
        let Some(mut s) = self.song.take() else { return };
        s.heard += s.since.map_or(Duration::ZERO, |then| now.saturating_sub(then));
        s.play.seconds = s.heard.as_secs();
        if s.play.seconds < 30 {
            return;
        }
        let add = || {
            std::fs::create_dir_all(&self.dir)?;
            std::fs::OpenOptions::new().create(true).append(true).open(self.diary())?.write_all(s.play.line().as_bytes())
        };
        if let Err(e) = add() {
            crate::log::log(&format!("the diary can't be written: {:?}", e.kind()));
        }
        if let Some(p) = &mut self.plays {
            p.push(s.play);
        }
    }

    /// Something was saved, whether or not the diary is on now.
    pub fn kept(&self) -> bool {
        self.days.values().any(|t| !t.trim().is_empty()) || self.diary().exists()
    }

    fn read(&mut self, today: u64) {
        let text = std::fs::read(self.diary()).unwrap_or_default();
        self.plays = Some(String::from_utf8_lossy(&text).lines().filter_map(Play::parse).collect());
        self.day = today;
    }

    /// The nearest day with something on it, before or after the open one. Today always counts.
    pub fn next_day(&self, later: bool, today: u64) -> Option<u64> {
        let days = self.plays.iter().flatten().map(Play::day).chain(self.days.iter().filter(|d| !d.1.trim().is_empty()).map(|d| *d.0)).chain([today]);
        if later { days.filter(|d| *d > self.day).min() } else { days.filter(|d| *d < self.day).max() }
    }

    fn forget(&mut self, day: Option<u64>) {
        let text = std::fs::read(self.diary()).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let left: String = text.lines().filter(|l| day.is_some() && Play::parse(l).is_none_or(|p| Some(p.day()) != day)).map(|l| format!("{l}\n")).collect();
        let done = if left.is_empty() {
            std::fs::remove_file(self.diary()).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
        } else {
            replace(&self.diary(), left.as_bytes())
        };
        if let Err(e) = done {
            return crate::log::log(&format!("the diary can't be deleted: {:?}", e.kind()));
        }
        self.days.retain(|d, _| day.is_some_and(|day| day != *d));
        if let Some(p) = &mut self.plays {
            p.retain(|p| day.is_some_and(|day| day != p.day()));
        }
        if self.song.as_ref().is_some_and(|s| day.is_none_or(|d| d == s.play.day())) {
            self.song = None;
        }
        self.save();
    }

    // ------------------------------------------------------------ commands

    /// Gives the deck the user's own words and photo, and says whether they are new to it.
    pub fn lend(&self, deck: &mut Deck) -> bool {
        let same = deck.words == self.words && deck.photo.as_ref().map(Arc::as_ptr) == self.photo.as_ref().map(Arc::as_ptr);
        if !same {
            deck.words.clone_from(&self.words);
            deck.photo.clone_from(&self.photo);
        }
        !same
    }

    /// Closes what the page before this one had open.
    pub fn turned(&mut self, to: Page) {
        self.sure = 0;
        if to != Page::Sleeve {
            self.back = None;
        }
        if to != Page::Diary {
            self.plays = None;
        }
    }

    /// Does what is ours to do, and says which page to turn to.
    pub fn command(&mut self, id: usize, deck: &mut Deck, now: Duration, stage: &mut impl Stage) -> Option<Page> {
        self.absorb();
        let today = stage.local() / 86400;
        let sure = std::mem::take(&mut self.sure) == id;
        match id {
            LISTEN => return Some(Page::Listen),
            NO_PHOTO => self.hang(None),
            SLEEVE => {
                self.back = Some(Back::of(&deck.track)?);
                return Some(Page::Sleeve);
            }
            DIARY_PAGE => {
                self.plays = None;
                if deck.set[DIARY] == 1 {
                    self.read(today);
                }
                return Some(Page::Diary);
            }
            SIDE => {
                let letter = after(deck.side.as_ref().and_then(|s| s.letter.filter(|_| s.over.is_some())));
                deck.set_aside(Side::new(letter, self.purpose.trim().into(), now), now, stage);
            }
            EVENING => deck.set_aside(Side::evening(now), now, stage),
            CARRY_ON => deck.carry_on(now, stage),
            LOVE => {
                if let Some(b) = &self.back {
                    let n = self.records.entry(b.key).or_default();
                    n.loved = !n.loved;
                    self.save();
                    deck.track.loved = self.loved(&deck.track);
                    deck.refresh(now, stage);
                }
            }
            EARLIER | LATER => self.day = self.next_day(id == LATER, today).unwrap_or(self.day),
            FORGET_DAY | FORGET_ALL if !sure => self.sure = id,
            FORGET_DAY => self.forget(Some(self.day)),
            FORGET_ALL => self.forget(None),
            _ => {}
        }
        None
    }
}

/// The side on the back of this one.
pub fn after(letter: Option<char>) -> char {
    letter.filter(|l| *l < 'Z').map_or('A', |l| (l as u8 + 1) as char)
}

/// What the tray and the menu bar offer, depending on whether time has been set aside.
pub fn own_menu(running: bool) -> &'static [(usize, &'static str)] {
    if running { &[(CARRY_ON, "Let the music go on")] } else { &[(SIDE, "Play one side, 22 minutes"), (EVENING, "Wind down, 30 minutes")] }
}

/// `Sunday, 27 December`
pub fn date(day: u64) -> String {
    const WEEK: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];
    const YEAR: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (_, m, d) = civil(day);
    format!("{}, {d} {}", WEEK[(day % 7) as usize], YEAR[m as usize - 1])
}

/// The songs of a day, albums in one row: when it started and what it was.
pub fn rows(plays: &[Play], day: u64) -> Vec<(String, String)> {
    let mut out: Vec<(&Play, usize)> = vec![];
    for p in plays.iter().filter(|p| p.day() == day) {
        match out.last_mut() {
            Some((first, n)) if !p.album.is_empty() && (&first.album, &first.artist) == (&p.album, &p.artist) => *n += 1,
            _ => out.push((p, 1)),
        }
    }
    out.into_iter()
        .map(|(p, n)| {
            let what = if n > 1 { format!("{} ({n} songs)", p.album) } else { p.title.clone() };
            (format!("{:02}:{:02}", p.at / 3600 % 24, p.at / 60 % 60), if p.artist.is_empty() { what } else { format!("{what}, {}", p.artist) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::{Picture, Room};

    struct Quiet(u64);
    impl Stage for Quiet {
        fn room(&mut self, _: &Room) {}
        fn arm(&mut self, _: &Picture, _: bool) {}
        fn letters(&mut self, _: &str, _: &str, _: f64, _: u8) -> Vec<u8> {
            vec![0; crate::scene::LYRIC_SIZE.0 * crate::scene::LYRIC_SIZE.1]
        }
        fn lyric(&mut self, _: Option<&Picture>) {}
        fn spin(&mut self, _: bool) {}
        fn wake(&mut self, _: Option<Duration>) {}
        fn local(&self) -> u64 {
            self.0
        }
    }

    /// What is typed goes through one place, so the tests take turns.
    static TURN: Mutex<()> = Mutex::new(());

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tonearm-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&d);
        d
    }

    fn song(title: &str, artist: &str, album: &str) -> Track {
        Track { title: title.into(), artist: artist.into(), album: album.into(), playing: true, ..Default::default() }
    }

    const NOW: Duration = Duration::ZERO;

    #[test]
    fn notes_come_back_with_their_record_and_name_nobody() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, mut s) = (folder("notes"), Quiet(86400 * 20_815));
        let mut d = Deck::new(load(|_| None));
        let mut m = Mine::open(dir.clone());
        assert_eq!(m.command(SLEEVE, &mut d, NOW, &mut s), None, "nothing is on");
        d.track = song("One", "Somebody, Else", "Blue Album");
        assert_eq!(m.command(SLEEVE, &mut d, NOW, &mut s), Some(Page::Sleeve));
        typed(NOTE, "first line\r\nC:\\new\tend ");
        m.command(LOVE, &mut d, NOW, &mut s);
        assert_eq!(m.written(), ("first line\nC:\\new\tend ", true), "as typed, or the letters would jump");
        assert_eq!(d.track.loved, m.loved(&d.track));
        // another song starts while the sleeve is open
        d.track = song("Two", "Nobody", "Red Album");
        typed(NOTE, "changed");
        m.absorb();
        assert!(!m.has_note(&d.track) && m.loved(&d.track).is_none());
        typed(WORDS, "Be here");
        m.absorb();

        let file = std::fs::read_to_string(dir.join("notes.txt")).unwrap();
        assert!(!["Somebody", "Blue", "One"].iter().any(|w| file.contains(w)), "{file}");
        let m = Mine::open(dir.clone());
        let other = song("Three", "somebody", "blue album ");
        assert!(m.has_note(&other) && m.loved(&other).is_some() && m.words == "Be here", "found by another song of it");
        assert!(!dir.join("diary.txt").exists(), "a note is not a diary");
        _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn nothing_is_lost_on_the_way_to_the_file() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = folder("file");
        std::fs::create_dir_all(&dir).unwrap();
        for t in ["a\nb", "\\n", "\\", "a\\\nb\\\\", ""] {
            assert_eq!(plain(&escape(t)), t);
        }
        std::fs::write(dir.join("notes.txt"), "record\t00000000000000ff\t\thello\nchalk\tfrom a later version\nrecord\tzz\n").unwrap();
        let mut m = Mine::open(dir.clone());
        m.words = "x".into();
        m.save();
        assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "record\t00000000000000ff\t\thello\nwords\tx\nchalk\tfrom a later version\nrecord\tzz\n");
        std::fs::write(dir.join("notes.txt"), [0xFF, 0xFE, 0]).unwrap();
        let mut m = Mine::open(dir.clone());
        m.words = "y".into();
        m.save();
        assert_eq!(std::fs::read(dir.join("notes.txt")).unwrap(), [0xFF, 0xFE, 0], "never written over what it can't read");
        _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_diary_is_written_only_while_it_is_on() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, s, day) = (folder("diary"), Duration::from_secs, 86400 * 20_815);
        let mut m = Mine::open(dir.clone());
        for on in [false, true] {
            m.follow(on, &song("Long", "A", "X"), s(0), day + 100);
            m.follow(on, &Track { playing: false, ..song("Long", "A", "X") }, s(100), day + 200);
            m.follow(on, &song("Long", "A", "X"), s(500), day + 600);
            m.follow(on, &song("Skipped", "A", "X"), s(520), day + 620);
            m.follow(on, &song("Other", "A", "X"), s(540), day + 640);
            m.follow(on, &song("Late", "B", "Y"), s(700), day + 86_400);
            m.put_down(s(800));
            assert_eq!(m.kept(), on, "nothing at all while it's off");
        }
        let (mut d, mut q) = (Deck::new(load(|_| None)), Quiet(day + 86_400));
        m.command(DIARY_PAGE, &mut d, NOW, &mut q);
        assert!(m.plays.is_none(), "and nothing is shown");
        d.set[DIARY] = 1;
        m.command(DIARY_PAGE, &mut d, NOW, &mut q);
        let p = m.plays.clone().unwrap();
        assert_eq!(p.iter().map(|p| (&*p.title, p.seconds)).collect::<Vec<_>>(), [("Long", 120), ("Other", 160), ("Late", 100)]);
        assert_eq!(rows(&p, 20_815), [("00:01".to_string(), "X (2 songs), A".to_string())]);

        assert_eq!((m.day, m.next_day(true, 20_816)), (20_816, None));
        m.command(EARLIER, &mut d, NOW, &mut q);
        typed(DAY_LINE, "rain");
        m.command(LATER, &mut d, NOW, &mut q);
        assert_eq!((m.day, m.line()), (20_816, ""), "the line stays with its day");
        m.command(EARLIER, &mut d, NOW, &mut q);
        assert_eq!(m.line(), "rain");
        m.command(FORGET_DAY, &mut d, NOW, &mut q);
        assert_eq!(m.plays.as_ref().unwrap().len(), 3, "asks first");
        m.command(FORGET_DAY, &mut d, NOW, &mut q);
        assert_eq!((m.plays.as_ref().unwrap().len(), m.line()), (1, ""));
        assert_eq!(std::fs::read_to_string(dir.join("diary.txt")).unwrap().lines().count(), 1);
        m.command(FORGET_ALL, &mut d, NOW, &mut q);
        m.command(EARLIER, &mut d, NOW, &mut q);
        m.command(FORGET_ALL, &mut d, NOW, &mut q);
        assert!(m.kept(), "another button in between takes it back");
        m.command(FORGET_ALL, &mut d, NOW, &mut q);
        assert!(!m.kept() && !dir.join("diary.txt").exists());
        _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn days_have_names() {
        assert_eq!((date(0), date(20_815)), ("Thursday, 1 January".into(), "Monday, 28 December".into()));
    }
}
