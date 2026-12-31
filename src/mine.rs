//! What the user made their own: notes on sleeves, records they love, words for the wall and, only if they switch it on,
//! a diary. It all stays in a few small files on this computer.
use crate::deck::{Deck, Out, Stage, Track};
use crate::light::Art;
use crate::log::civil;
use crate::wear::{LOVED, Wear, key};
use crate::pages::Page;
use crate::photo::Photo;
use crate::settings::*;
use crate::shelf::{self, Disc};
use crate::side::Side;
use crate::tape::Tape;
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::io::Write;
use std::ops::Range;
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
/// Looks for the chosen record in a player.
pub const FIND_SPOTIFY: usize = 57;
pub const FIND_APPLE: usize = 58;
/// One album to its end, with only the record in the light.
pub const ALBUM: usize = 59;
/// A chalk line on the record at this moment, or it goes again.
pub const MARK: usize = 60;
/// The page with what the user has put in the room.
pub const THINGS_PAGE: usize = 61;
/// Plus the number of a chalk line from the start of the song: drops the needle there.
pub const LINE: usize = 340;
/// Lines that fit on a record.
pub const LINES: usize = 8;
/// The page for a mixtape, the song on now for it, its two text boxes, the picture of it, and an empty one.
pub const TAPE_PAGE: usize = 62;
pub const ADD_SONG: usize = 63;
pub const TAPE_TITLE: usize = 64;
pub const TAPE_FOR: usize = 65;
pub const SAVE_TAPE: usize = 66;
pub const NEW_TAPE: usize = 67;
/// Plus the place of a song on the mixtape: takes it off.
pub const DROP: usize = 360;
/// Plus the place of a song on the mixtape: moves it up.
pub const UP: usize = 380;
/// Plus the number of a month from 0: opens its letter.
pub const MONTH: usize = 300;
/// Plus the place of a cover on the page: puts that record on the stand, or back.
pub const TAKE: usize = 320;
/// Covers on a page of the crate.
pub const NINE: usize = 9;

/// The most letters that fit each text box.
pub fn room_for(id: usize) -> usize {
    match id {
        PURPOSE => 80,
        WORDS => 120,
        DAY_LINE => 300,
        TAPE_TITLE => 48,
        TAPE_FOR => 30,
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

/// A song by itself, on whatever record it is.
fn song_key(t: &Track) -> Option<u64> {
    (!t.title.trim().is_empty()).then(|| key(&format!("{}\n{}", t.artist.trim(), t.title.trim()).to_lowercase()))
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

    /// The play as a line of the file.
    pub fn line(&self) -> String {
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
    /// A small copy of the cover that shows, and which one that is.
    art: (u64, Option<Art>),
    heard: Duration,
    /// Playing since.
    since: Option<Duration>,
}

/// A sleeve that is turned over.
pub struct Back {
    pub key: u64,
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
    /// Moments in a song, in milliseconds.
    chalk: BTreeMap<u64, Vec<u64>>,
    pub words: String,
    pub purpose: String,
    pub tape: Tape,
    /// The mixtape stands on the stand while its page is open.
    taping: bool,
    /// For the frame on the wall.
    pub photo: Option<Arc<Photo>>,
    /// Lines from a later version, kept as they are.
    strange: Vec<String>,
    /// A file is there but could not be read, so none must be written over.
    unreadable: bool,
    saved: String,
    pub back: Option<Back>,
    song: Option<Song>,
    /// The records in the diary, while it is on.
    pub discs: Option<Vec<Disc>>,
    /// The record that was on a year ago, and the day for which that is known.
    memory: Option<(u64, Option<(String, u64)>)>,
    /// The record that has been taken out of the crate.
    pub chosen: Option<u64>,
    /// The open page of the crate, and in which order that was.
    leaf: (u8, usize),
    /// What takes a while to work out, for as long as nothing changes.
    known: Known,
    /// Read when the diary is opened, dropped when it is closed.
    pub plays: Option<Vec<Play>>,
    pub day: u64,
    /// A button that deletes has been pressed once.
    pub sure: usize,
}

#[derive(Default)]
struct Known {
    colours: OnceCell<BTreeMap<u64, [u8; 3]>>,
    letter: OnceCell<(Vec<Disc>, Vec<String>)>,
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
pub(crate) fn replace(path: &Path, text: &[u8]) -> std::io::Result<()> {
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
            chalk: BTreeMap::new(),
            words: String::new(),
            purpose: String::new(),
            tape: Tape::default(),
            taping: false,
            photo: None,
            strange: vec![],
            unreadable: false,
            saved: String::new(),
            back: None,
            song: None,
            discs: None,
            memory: None,
            chosen: None,
            leaf: (0, 0),
            known: Known::default(),
            plays: None,
            day: 0,
            sure: 0,
        };
        let text = std::fs::read_to_string(m.file()).unwrap_or_else(|e| {
            m.unreadable = e.kind() != std::io::ErrorKind::NotFound;
            String::new()
        });
        m.tape = Tape::load(&std::fs::read_to_string(m.mixtape()).unwrap_or_else(|e| {
            m.unreadable |= e.kind() != std::io::ErrorKind::NotFound;
            String::new()
        }));
        if m.unreadable {
            crate::log::log("the notes can't be read");
        }
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["record", k, loved, text] if u64::from_str_radix(k, 16).is_ok() => _ = m.records.insert(u64::from_str_radix(k, 16).unwrap_or(0), Note { loved: loved == "loved", text: plain(text) }),
                ["day", d, text] if d.parse::<u64>().is_ok() => _ = m.days.insert(d.parse().unwrap_or(0), plain(text)),
                ["chalk", k, at] if u64::from_str_radix(k, 16).is_ok() && at.split(',').all(|v| v.parse::<u64>().is_ok()) => {
                    _ = m.chalk.insert(u64::from_str_radix(k, 16).unwrap_or(0), at.split(',').filter_map(|v| v.parse().ok()).take(LINES).collect());
                }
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

    fn mixtape(&self) -> PathBuf {
        self.dir.join("mixtape.txt")
    }

    fn diary(&self) -> PathBuf {
        self.dir.join("diary.txt")
    }

    fn covers(&self) -> PathBuf {
        self.dir.join("covers")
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
        for (k, at) in self.chalk.iter().filter(|c| !c.1.is_empty()) {
            out += &format!("chalk\t{k:016x}\t{}\n", at.iter().map(u64::to_string).collect::<Vec<_>>().join(","));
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

    fn keep_tape(&self) {
        if self.unreadable {
            return;
        }
        let done = if self.tape == Tape::default() { std::fs::remove_file(self.mixtape()) } else { replace(&self.mixtape(), self.tape.text().as_bytes()) };
        if let Err(e) = done.or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) {
            crate::log::log(&format!("the mixtape can't be saved: {:?}", e.kind()));
        }
    }

    /// Takes in what has been typed, and keeps it.
    pub fn absorb(&mut self) {
        for (id, text) in std::mem::take(&mut *TYPED.lock().unwrap()) {
            match id {
                PURPOSE => self.purpose = text,
                WORDS => self.words = text,
                NOTE => if let Some(b) = &self.back { self.records.entry(b.key).or_default().text = text },
                DAY_LINE => {
                    self.days.insert(self.day, text);
                    self.known = Known::default();
                }
                TAPE_TITLE | TAPE_FOR => {
                    *(if id == TAPE_FOR { &mut self.tape.to } else { &mut self.tape.title }) = text;
                    self.keep_tape();
                }
                _ => {}
            }
        }
        self.save();
    }

    /// How worn a record is: well worn if the user loves it, else by the days it has been on, as far as the diary knows.
    pub fn wear(&self, t: &Track) -> Option<Wear> {
        self.marks(record(t)?)
    }

    fn marks(&self, k: u64) -> Option<Wear> {
        if self.records.get(&k).is_some_and(|n| n.loved) {
            return Some((LOVED, k));
        }
        let days = self.discs.iter().flatten().find(|d| d.key == k)?.days;
        Some((shelf::handled(days), k)).filter(|w| w.0 > 0)
    }

    pub fn has_note(&self, t: &Track) -> bool {
        record(t).and_then(|k| self.records.get(&k)).is_some_and(|n| !n.text.trim().is_empty())
    }

    /// The chalk lines of this song, first one first.
    pub fn lines(&self, t: &Track) -> &[u64] {
        song_key(t).and_then(|k| self.chalk.get(&k)).map_or(&[], |v| v)
    }

    /// The line that the needle has just passed, which `MARK` wipes off.
    pub fn line_at(&self, t: &Track, at: Duration) -> Option<usize> {
        let at = at.as_millis() as u64;
        self.lines(t).iter().position(|m| (*m..*m + 6000).contains(&at))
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
        if on {
            self.remember(local / 86400);
        } else {
            (self.discs, self.memory) = (None, None);
        }
        let same = self.song.as_ref().is_some_and(|s| (&s.play.title, &s.play.artist) == (&t.title, &t.artist));
        if !same || !on {
            if on {
                self.put_down(now);
            }
            let play = || Play { at: local, seconds: 0, title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone() };
            self.song = (on && !t.title.is_empty()).then(|| Song { play: play(), art: (0, None), heard: Duration::ZERO, since: None });
        }
        if let Some(s) = &mut self.song {
            s.heard += s.since.take().map_or(Duration::ZERO, |then| now.saturating_sub(then));
            if t.playing {
                s.since = Some(now);
                if s.heard.is_zero() {
                    s.play.at = local;
                }
            }
            if s.art.0 != t.art_id {
                s.art = (t.art_id, t.art.as_ref().map(|a| a.small(shelf::KEPT)));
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
        let covers = self.covers();
        if let Some(d) = &mut self.discs
            && let Some(key) = shelf::put(d, &s.play)
        {
            if let Some(Err(e)) = s.art.1.map(|a| shelf::keep(&covers, key, &a)) {
                crate::log::log(&format!("a cover can't be kept: {:?}", e.kind()));
            }
            d[0].colour = shelf::colour_of(&covers, key);
        }
        if let Some(p) = &mut self.plays {
            p.push(s.play);
        }
        self.known = Known::default();
    }

    fn written_down(&self) -> Vec<Play> {
        let text = std::fs::read(self.diary()).unwrap_or_default();
        String::from_utf8_lossy(&text).lines().filter_map(Play::parse).collect()
    }

    /// Finds out once a day which records there are, and which one was on a year ago.
    fn remember(&mut self, today: u64) {
        if self.memory.as_ref().is_some_and(|m| m.0 == today) {
            return;
        }
        let plays = self.written_down();
        let covers = self.covers();
        self.memory = Some((today, shelf::memory(&plays, today, |k| shelf::file(&covers, k).exists())));
        if self.plays.is_none() {
            self.discs = Some(shelf::discs(&plays)); // else they are there, with their colours
        }
    }

    /// Something was saved, whether or not the diary is on now.
    pub fn kept(&self) -> bool {
        self.days.values().any(|t| !t.trim().is_empty()) || self.diary().exists()
    }

    fn read(&mut self, today: u64) {
        let plays = self.written_down();
        let mut discs = shelf::discs(&plays);
        // shortcut: opens every cover for a few bytes, keep the colours in one file when someone has many thousand records
        discs.iter_mut().for_each(|d| d.colour = shelf::colour_of(&self.covers(), d.key));
        (self.plays, self.discs, self.known, self.day) = (Some(plays), Some(discs), Known::default(), today);
    }

    /// The days that this part of the diary shows at once.
    pub fn span(&self, book: u8) -> Range<u64> {
        let (y, m, _) = civil(self.day);
        match book {
            YEAR => shelf::day_of(y, 1, 1)..shelf::day_of(y + 1, 1, 1),
            LETTER => shelf::month(y, m),
            _ => self.day..self.day + 1,
        }
    }

    /// The nearest day with something on it, before or after those. Today always counts.
    pub fn next_day(&self, later: bool, book: u8, today: u64) -> Option<u64> {
        let open = self.span(book);
        let days = self.plays.iter().flatten().map(Play::day).chain(self.days.iter().filter(|d| !d.1.trim().is_empty()).map(|d| *d.0)).chain([today]);
        if later { days.filter(|d| *d >= open.end).min() } else { days.filter(|d| *d < open.start).max() }
    }

    /// The crate in this order, and which page of it is open.
    pub fn sorted(&self, order: u8, today: u64) -> (Vec<&Disc>, usize) {
        let all = shelf::sorted(self.discs.as_deref().unwrap_or_default(), order, today);
        let leaf = if self.leaf.0 == order { self.leaf.1 } else { 0 };
        let last = all.len().saturating_sub(1) / NINE;
        (all, leaf.min(last))
    }

    /// The colour of every day.
    pub fn colours(&self) -> &BTreeMap<u64, [u8; 3]> {
        self.known.colours.get_or_init(|| shelf::colours(self.plays.as_deref().unwrap_or_default(), self.discs.as_deref().unwrap_or_default()))
    }

    /// The letter about the open month, and its three records.
    pub fn letter(&self, today: u64) -> &(Vec<Disc>, Vec<String>) {
        self.known.letter.get_or_init(|| {
            let (plays, all, days) = (self.plays.as_deref().unwrap_or_default(), self.discs.as_deref().unwrap_or_default(), self.span(LETTER));
            (shelf::top(plays, all, &days).into_iter().take(3).map(|d| d.0.clone()).collect(), shelf::letter(plays, all, &self.days, days, today))
        })
    }

    /// The covers on the open page.
    pub fn on_show(&self, set: &Values, today: u64) -> Vec<u64> {
        match set[BOOK] {
            CRATE => {
                let (all, leaf) = self.sorted(set[ORDER], today);
                all.iter().skip(leaf * NINE).take(NINE).map(|d| d.key).collect()
            }
            LETTER => self.letter(today).0.iter().map(|d| d.key).collect(),
            _ => vec![],
        }
    }

    /// Has the pictures ready that these items need.
    pub fn picture(&self, key: u64) {
        shelf::show(&self.covers(), key);
    }

    /// The chosen record.
    pub fn out(&self) -> Option<&Disc> {
        self.discs.iter().flatten().find(|d| Some(d.key) == self.chosen)
    }

    /// Where a player looks for the chosen record: in its app, and on the web.
    pub fn find(&self, id: usize) -> Option<(String, String)> {
        let d = self.out()?;
        let what = crate::lyrics::enc(&format!("{} {}", d.artist, d.name));
        Some(if id == FIND_SPOTIFY {
            (format!("spotify:search:{what}"), format!("https://open.spotify.com/search/{what}"))
        } else {
            let link = format!("https://music.apple.com/search?term={what}");
            (link.clone(), link)
        })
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
        // covers go with the last mention of their record
        let discs = shelf::discs(&left.lines().filter_map(Play::parse).collect::<Vec<_>>());
        shelf::tidy(&self.covers(), &discs);
        if let Some(old) = self.discs.replace(discs).map(|old| old.into_iter().map(|d| (d.key, d.colour)).collect::<BTreeMap<_, _>>()) {
            self.discs.iter_mut().flatten().for_each(|d| d.colour = old.get(&d.key).copied().flatten());
        } else {
            self.discs = None; // the diary is off
        }
        (self.memory, self.chosen, self.known) = (None, None, Known::default());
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
    pub fn lend(&self, deck: &mut Deck, stage: &mut impl Stage) -> bool {
        let same = deck.words == self.words && deck.photo.as_ref().map(Arc::as_ptr) == self.photo.as_ref().map(Arc::as_ptr);
        if !same {
            deck.words.clone_from(&self.words);
            deck.photo.clone_from(&self.photo);
        }
        // a record from the crate, or from a year ago while nothing plays
        let past = || self.memory.as_ref()?.1.as_ref().map(|(words, k)| (*k, words.as_str()));
        let want = self.chosen.map(|k| (k, "")).filter(|_| matches!(deck.set[BOOK], CRATE | LETTER)).or_else(|| past().filter(|_| deck.set[DIARY] == 1 && deck.track.title.is_empty()));
        // the mixtape comes before both, while somebody works on it
        let tape = self.taping.then(|| (key(&format!("{}{}", self.tape.text(), deck.set[DESIGN])), ""));
        let want = tape.or(want);
        let all = deck.track.length.as_millis() as f32;
        let chalk: Vec<f32> = self.lines(&deck.track).iter().map(|m| *m as f32 / all).filter(|m| *m < 1.0).collect();
        let same = same && chalk == deck.chalk;
        deck.chalk = chalk;
        let same = same && want == deck.out.as_ref().map(|o| (o.key, o.words.as_str()));
        if want != deck.out.as_ref().map(|o| (o.key, o.words.as_str())) {
            deck.out = want.map(|(k, words)| {
                if tape.is_some() {
                    return Out::new(k, &self.tape.sleeve(deck.set[DESIGN], 640, &mut |t, size, style| stage.letters(t, "", size, style)), None, words);
                }
                let art = shelf::cover(&self.covers(), k).unwrap_or_else(shelf::blank);
                Out::new(k, &art, self.marks(k), words)
            });
        }
        !same
    }

    /// Closes what the page before this one had open.
    pub fn turned(&mut self, to: Page) {
        self.sure = 0;
        self.taping = to == Page::Tape;
        if to != Page::Sleeve {
            self.back = None;
        }
        if to != Page::Diary {
            (self.plays, self.chosen, self.known) = (None, None, Known::default());
        }
    }

    /// Does what is ours to do, and says which page to turn to.
    pub fn command(&mut self, id: usize, deck: &mut Deck, now: Duration, stage: &mut impl Stage) -> Option<Page> {
        self.absorb();
        let (today, book) = (stage.local() / 86400, deck.set[BOOK]);
        let sure = std::mem::take(&mut self.sure) == id;
        match id {
            LISTEN => return Some(Page::Listen),
            THINGS_PAGE => return Some(Page::Things),
            TAPE_PAGE => return Some(Page::Tape),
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
            ALBUM => deck.set_aside(Side::album(now), now, stage),
            MARK => {
                let at = deck.at(now).min(deck.track.length);
                let (k, passed) = (song_key(&deck.track).filter(|_| !at.is_zero())?, self.line_at(&deck.track, at));
                let lines = self.chalk.entry(k).or_default();
                if let Some(i) = passed {
                    lines.remove(i);
                } else if lines.len() < LINES {
                    // nobody presses before they have heard it
                    lines.push(at.as_millis().saturating_sub(1500) as u64);
                    lines.sort_unstable();
                }
                self.save();
            }
            CARRY_ON => deck.carry_on(now, stage),
            LOVE => {
                if let Some(b) = &self.back {
                    let n = self.records.entry(b.key).or_default();
                    n.loved = !n.loved;
                    self.save();
                    deck.track.wear = self.wear(&deck.track);
                    deck.refresh(now, stage);
                }
            }
            EARLIER | LATER if book == CRATE => {
                let (all, leaf) = self.sorted(deck.set[ORDER], today);
                let last = all.len().saturating_sub(1) / NINE;
                self.leaf = (deck.set[ORDER], if id == LATER { (leaf + 1).min(last) } else { leaf.saturating_sub(1) });
            }
            EARLIER | LATER => {
                self.day = self.next_day(id == LATER, book, today).unwrap_or(self.day);
                (self.chosen, self.known.letter) = (None, OnceCell::new());
            }
            MONTH..TAKE => {
                let days = shelf::month(civil(self.day).0, (id - MONTH) as u64 % 12 + 1);
                (self.day, self.chosen, self.known.letter) = ((days.end - 1).min(today), None, OnceCell::new());
                deck.set[BOOK] = LETTER;
            }
            _ if (TAKE..TAKE + NINE).contains(&id) => {
                let key = self.on_show(&deck.set, today).get(id - TAKE).copied();
                self.chosen = key.filter(|_| key != self.chosen);
            }
            FORGET_DAY | FORGET_ALL | NEW_TAPE if !sure => self.sure = id,
            ADD_SONG => {
                self.tape.add(&deck.track);
                self.keep_tape();
            }
            NEW_TAPE => {
                self.tape = Tape::default();
                self.keep_tape();
            }
            _ if (DROP..DROP + self.tape.songs.len()).contains(&id) => {
                self.tape.songs.remove(id - DROP);
                self.keep_tape();
            }
            _ if (UP + 1..UP + self.tape.songs.len()).contains(&id) => {
                self.tape.songs.swap(id - UP, id - UP - 1);
                self.keep_tape();
            }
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
    if running { &[(CARRY_ON, "Let the music go on")] } else { &[(SIDE, "Play one side, 22 minutes"), (ALBUM, "One album in the dark"), (EVENING, "Wind down, 30 minutes")] }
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
        fn spin(&mut self, _: Option<f32>) {}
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
        assert_eq!(d.track.wear, m.wear(&d.track));
        // another song starts while the sleeve is open
        d.track = song("Two", "Nobody", "Red Album");
        typed(NOTE, "changed");
        m.absorb();
        assert!(!m.has_note(&d.track) && m.wear(&d.track).is_none());
        typed(WORDS, "Be here");
        m.absorb();

        let file = std::fs::read_to_string(dir.join("notes.txt")).unwrap();
        assert!(!["Somebody", "Blue", "One"].iter().any(|w| file.contains(w)), "{file}");
        let m = Mine::open(dir.clone());
        let other = song("Three", "somebody", "blue album ");
        assert!(m.has_note(&other) && m.wear(&other).is_some() && m.words == "Be here", "found by another song of it");
        assert!(!dir.join("diary.txt").exists(), "a note is not a diary");
        _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_mixtape_is_put_together_and_kept() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, mut q) = (folder("tape"), Quiet(0));
        let (mut d, mut m) = (Deck::new(load(|_| None)), Mine::open(dir.clone()));
        for t in ["One", "Two", "Three"] {
            d.play(song(t, "A", ""), NOW, &mut q);
            m.command(ADD_SONG, &mut d, NOW, &mut q);
        }
        assert!(!m.lend(&mut d, &mut q), "nothing stands there until its page is open");
        assert_eq!(m.command(TAPE_PAGE, &mut d, NOW, &mut q), Some(Page::Tape));
        m.turned(Page::Tape);
        assert!(m.lend(&mut d, &mut q) && d.out.is_some() && !m.lend(&mut d, &mut q));
        typed(TAPE_TITLE, "Sunday");
        m.absorb();
        d.set[DESIGN] = 2;
        assert!(m.lend(&mut d, &mut q), "the sleeve follows");
        m.command(UP + 2, &mut d, NOW, &mut q);
        m.command(DROP, &mut d, NOW, &mut q);
        m.command(UP, &mut d, NOW, &mut q);
        m.command(DROP + 2, &mut d, NOW, &mut q);
        m.turned(Page::Now);
        assert!(m.lend(&mut d, &mut q) && d.out.is_none());
        let mut m = Mine::open(dir.clone());
        assert_eq!((&*m.tape.title, m.tape.songs.iter().map(|s| &*s.title).collect::<Vec<_>>()), ("Sunday", vec!["Three", "Two"]));
        m.command(NEW_TAPE, &mut d, NOW, &mut q);
        assert_eq!(m.tape.songs.len(), 2, "it asks once more");
        m.command(NEW_TAPE, &mut d, NOW, &mut q);
        assert!(m.tape == Tape::default() && !dir.join("mixtape.txt").exists());
        _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_moment_is_marked_and_found_again() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, s, mut q) = (folder("chalk"), Duration::from_secs, Quiet(0));
        let on = |title: &str, at| Track { position: s(at), length: s(200), ..song(title, "Somebody", "Blue Album") };
        let (mut d, mut m) = (Deck::new(load(|_| None)), Mine::open(dir.clone()));
        m.command(MARK, &mut d, NOW, &mut q);
        assert!(m.chalk.is_empty(), "nothing is on");
        d.play(on("One", 101), NOW, &mut q);
        m.command(MARK, &mut d, s(0), &mut q);
        m.command(MARK, &mut d, s(20), &mut q);
        assert_eq!(m.lines(&d.track), [99_500, 119_500]);
        assert!(m.lend(&mut d, &mut q) && !m.lend(&mut d, &mut q));
        assert_eq!(d.chalk, [0.4975, 0.5975]);
        assert!(m.line_at(&d.track, s(121)) == Some(1) && m.line_at(&d.track, s(130)).is_none());
        m.command(MARK, &mut d, s(21), &mut q);
        assert_eq!(m.lines(&d.track), [99_500], "pressed again, it is wiped off");
        d.play(on("Two", 5), s(30), &mut q);
        assert!(m.lend(&mut d, &mut q) && d.chalk.is_empty(), "another song has its own");
        let file = std::fs::read_to_string(dir.join("notes.txt")).unwrap();
        assert!(!["Somebody", "Blue", "One"].iter().any(|w| file.contains(w)), "{file}");
        let m = Mine::open(dir.clone());
        assert_eq!(m.lines(&on("one", 0)), [99_500]);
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
        std::fs::write(dir.join("notes.txt"), "record\t00000000000000ff\t\thello\nmusic\tfrom a later version\nrecord\tzz\n").unwrap();
        let mut m = Mine::open(dir.clone());
        m.words = "x".into();
        m.save();
        assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "record\t00000000000000ff\t\thello\nwords\tx\nmusic\tfrom a later version\nrecord\tzz\n");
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

        assert_eq!((m.day, m.next_day(true, 0, 20_816)), (20_816, None));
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
    fn records_come_back_from_the_diary_and_leave_with_it() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, s, today) = (folder("crate"), Duration::from_secs, shelf::day_of(2026, 12, 28));
        let with = |name: &str, id: u64| Track { art_id: id, art: Some(Art { size: 64, rgb: [200, id as u8, 20].repeat(64 * 64) }), ..song(name, "A", name) };
        let mut m = Mine::open(dir.clone());
        let (year, before) = (shelf::day_of(2025, 12, 28), today - 90);
        for (i, (name, day)) in [("Old", year), ("Often", before), ("Often", before + 1), ("Often", before + 2), ("Often", before + 3), ("New", today)].into_iter().enumerate() {
            let now = s(i as u64 * 100);
            // the player shows the last cover for a moment
            let t = |id| Track { title: format!("Song {i}"), ..with(name, id) };
            m.follow(true, &t(9), now, day * 86400 + 100);
            m.follow(true, &t(name.len() as u64), now + s(1), day * 86400 + 101);
        }
        m.put_down(s(900));
        assert_eq!(std::fs::read_dir(dir.join("covers")).unwrap().count(), 3);
        assert_eq!(m.wear(&song("x", "A", "Often")).map(|w| w.0), Some(shelf::handled(4)));
        assert_eq!(m.wear(&song("x", "A", "New")), None);

        // the next morning nothing plays yet
        let (mut d, mut q) = (Deck::new(load(|_| None)), Quiet(today * 86400 + 50_000));
        let mut m = Mine::open(dir.clone());
        d.set[DIARY] = 1;
        m.follow(true, &Track::default(), NOW, q.0);
        assert!(m.lend(&mut d, &mut q) && !m.lend(&mut d, &mut q));
        assert_eq!(d.out.as_ref().map(|o| (o.key, &*o.words)), Some((record(&song("x", "A", "Old")).unwrap(), "A year ago today")));
        d.play(with("New", 3), NOW, &mut q);
        assert!(d.out.is_none() && !m.lend(&mut d, &mut q), "the present comes first");

        // one from the crate stands there while another plays
        m.command(DIARY_PAGE, &mut d, NOW, &mut q);
        (d.set[BOOK], d.set[ORDER]) = (CRATE, shelf::DUSTY);
        assert_eq!(m.on_show(&d.set, today).len(), 1);
        m.command(TAKE, &mut d, NOW, &mut q);
        assert_eq!(m.out().map(|d| (&*d.name, d.days)), Some(("Often", 4)));
        assert!(m.find(FIND_SPOTIFY).unwrap().0.ends_with("A%20Often"));
        assert!(m.lend(&mut d, &mut q) && d.out.is_some());
        m.command(EARLIER, &mut d, NOW, &mut q);
        m.command(TAKE, &mut d, NOW, &mut q);
        assert!(m.lend(&mut d, &mut q) && d.out.is_none(), "and goes back");
        m.command(MONTH + 8, &mut d, NOW, &mut q);
        assert_eq!((d.set[BOOK], m.letter(today).0.len()), (LETTER, 1));
        m.command(TAKE, &mut d, NOW, &mut q);
        m.lend(&mut d, &mut q);
        m.turned(Page::Now);
        assert!(m.lend(&mut d, &mut q) && d.out.is_none(), "closing the page puts it away");

        // covers go with the last day of their record
        m.command(DIARY_PAGE, &mut d, NOW, &mut q);
        d.set[BOOK] = 0;
        m.command(FORGET_DAY, &mut d, NOW, &mut q);
        m.command(FORGET_DAY, &mut d, NOW, &mut q);
        assert_eq!((m.discs.as_ref().unwrap().len(), std::fs::read_dir(dir.join("covers")).unwrap().count()), (2, 2));
        m.follow(false, &with("New", 3), NOW, q.0);
        d.track = Track::default();
        assert!(!m.lend(&mut d, &mut q) && m.wear(&song("x", "A", "Often")).is_none(), "off is off");
        m.command(FORGET_ALL, &mut d, NOW, &mut q);
        m.command(FORGET_ALL, &mut d, NOW, &mut q);
        assert_eq!(std::fs::read_dir(dir.join("covers")).unwrap().count(), 0);
        _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn days_have_names() {
        assert_eq!((date(0), date(20_815)), ("Thursday, 1 January".into(), "Monday, 28 December".into()));
    }
}
