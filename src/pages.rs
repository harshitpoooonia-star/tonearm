//! What the window shows: the introduction, what is playing, the settings. Both apps turn these lists into their
//! system's own controls, so the words and the places are the same on both.
use crate::deck::Track;
use crate::mine::{self, DIARY_PAGE, LISTEN, MARK, Mine, SLEEVE, TAPE_PAGE, THINGS_PAGE};
use crate::panels;
use crate::side::Side;
use crate::scene::{MACHINES, SCENES};
use crate::settings::*;
use std::time::Duration;

pub use crate::mine::typed;

/// The inside of the window, in points: the whole room, 3/8 of its 2880 x 1800 pixels.
pub const SIZE: (i32, i32) = (1080, 675);
/// The top of the window moves it, where there is no control.
pub const TOP: i32 = 52;

pub const PAPER: u32 = 0x17130F;
/// Glass for people who asked their system for less transparency.
pub const PANEL: u32 = 0x2A241D;
pub const INK: u32 = 0xFFFFFF;
pub const FAINT: u32 = 0xDAD6D1;
pub const GOLD: u32 = 0xE8A84C;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Tour(usize),
    Now,
    Rooms,
    Players,
    Settings,
    /// Taking your time: a side, an album, winding down, the light.
    Listen,
    /// What the user has put on the desk and on the wall.
    Things,
    /// Songs in an order, for someone.
    Tape,
    /// The back of the sleeve that is on.
    Sleeve,
    Diary,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Liquid Glass, for controls to lie on. Its value is the radius of its corners. Never on another pane.
    Pane,
    /// Thicker glass, for a page to read.
    Panel,
    /// The box around a list of settings, on glass. Its value is the number of rows.
    Group,
    Title,
    /// The name of a track: one line, cut off with dots.
    Track,
    Heading,
    Body,
    Small,
    /// Like `Small`, but one line, cut off with dots.
    Line,
    /// Like `Line`, for a time: on the right, with digits of one width.
    Time,
    /// A button with only its symbol. The text is what a screen reader says and the tooltip shows. Value 1: chosen.
    Symbol,
    /// On glass it is filled, on the bare room it is glass itself. The same goes for `Primary`.
    Button,
    /// The button that Enter presses, one to a page at most.
    Primary,
    /// A switch, with its words on the left.
    Check,
    /// The options of a setting next to each other. Its id is `choice(row, 0)`, its value the chosen one.
    Choice(usize),
    /// Something to pick by its picture, a number in `CARDS`. Value 1: chosen.
    Card(usize),
    /// A picture from `shelf`, by its number there. The words are for a screen reader. Value 1: chosen, `PLAIN`: only the picture.
    Image(u64),
    /// Where the needle is, `0..=NOTCHES`.
    Slider,
    /// One line to type in.
    Edit,
    /// Several lines to type in.
    Note,
    /// Which step of the introduction this is.
    Dots,
}

impl Kind {
    /// Size of the letters, height of a line, and whether they are semibold. Apple's macOS text styles.
    pub fn type_of(self) -> (f64, f64, bool) {
        match self {
            Kind::Title => (22.0, 28.0, true),
            Kind::Track => (13.0, 18.0, true),
            Kind::Heading => (13.0, 18.0, true),
            Kind::Small | Kind::Line | Kind::Time | Kind::Card(_) | Kind::Image(_) => (12.0, 16.0, false),
            Kind::Primary => (13.0, 18.0, true),
            _ => (13.0, 18.0, false),
        }
    }
}

/// The symbols, in the order of `packaging/fonts.py`. Apple's licence keeps SF Symbols to Apple's systems, so Windows
/// has Phosphor's.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub enum Sym {
    Play, Pause, Previous, Next, Lamp, Rooms, Desktop, Settings, Close, Minimize, Back, Forward, Check, Record, Write,
    Bookmark, Timer, Horizon, Moon, Quote, Book, Calendar, Clock, Reset, Music, Microphone, Speaker, Trash, Plus, Chair,
    Text, Shuffle, Repeat, Tape, Up,
}

impl Sym {
    /// The place in our own font.
    pub fn glyph(self) -> char {
        char::from_u32(0xE000 + self as u32).unwrap()
    }

    /// The SF Symbol, all of them on macOS 13.
    pub fn sf(self) -> &'static str {
        const NAMES: [&str; 35] = [
            "play.fill", "pause.fill", "backward.fill", "forward.fill", "lamp.table.fill", "photo", "desktopcomputer", "gearshape", "xmark", "minus",
            "chevron.left", "chevron.right", "checkmark", "opticaldisc", "square.and.pencil", "bookmark.fill", "timer", "sun.and.horizon.fill", "moon.stars.fill",
            "quote.opening", "book.fill", "calendar", "clock.fill", "arrow.counterclockwise", "music.note", "music.mic", "speaker.wave.2.fill", "trash", "plus",
            "sofa.fill", "textformat", "shuffle", "repeat", "recordingtape", "chevron.up",
        ];
        NAMES[self as usize]
    }
}

pub const NOTCHES: usize = 1000;
/// An image without the shape of a sleeve.
pub const PLAIN: usize = 2;

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    /// The command it stands for, 0 for words.
    pub id: usize,
    pub kind: Kind,
    /// Left, top, width, height.
    pub at: [i32; 4],
    pub text: String,
    /// What a screen reader calls it, where that isn't its text.
    pub name: &'static str,
    pub sym: Option<Sym>,
    pub value: usize,
    pub live: bool,
}

impl Item {
    pub fn label(&self) -> &str {
        if self.name.is_empty() { &self.text } else { self.name }
    }
}

// Commands. Menus, the tray and the windows all use these.
pub const PLAY: usize = 1;
pub const NEXT: usize = 2;
pub const PREVIOUS: usize = 3;
pub const LAMP_SWITCH: usize = 4;
pub const OPEN: usize = 5;
pub const ON_DESKTOP: usize = 6;
pub const LOGIN: usize = 7;
pub const QUIT: usize = 8;
pub const LOGS: usize = 9;
pub const CONNECT: usize = 10;
pub const DISCONNECT: usize = 11;
pub const DASHBOARD_PAGE: usize = 12;
pub const SEEK: usize = 13;
pub const RESET: usize = 15;
pub const HELP: usize = 16;
pub const SETTINGS: usize = 17;
pub const NOW: usize = 18;
pub const TOUR: usize = 19;
pub const CLIENT: usize = 20;
pub const ROOMS: usize = 21;
pub const RECORD_PLAYERS: usize = 29;
/// The window's own buttons, on Windows.
pub const MINIMIZE: usize = 22;
pub const CLOSE: usize = 23;
pub const FORWARD: usize = 24;
pub const BACK: usize = 25;
pub const SKIP: usize = 26;
/// And the one after it, for Apple Music.
pub const ALLOW: usize = 27;
/// Plus the number of a display.
pub const DISPLAY: usize = 100;
/// Plus the number of a setting that is on or off.
pub const FLIP: usize = 200;

/// Picks an option of a setting.
pub const fn choice(row: usize, option: usize) -> usize {
    1000 + row * 10 + option
}

/// The setting and option that a command picks, if it is one.
pub fn chosen(id: usize) -> Option<(usize, u8)> {
    let (row, option) = (id.checked_sub(1000)? / 10, id % 10);
    ROWS.get(row).filter(|r| option < r.options.len()).map(|_| (row, option as u8))
}

/// Whether macOS lets Tonearm talk to a player.
pub const UNKNOWN: u8 = 0;
pub const ASKING: u8 = 1;
pub const ALLOWED: u8 = 2;
pub const REFUSED: u8 = 3;
pub const MISSING: u8 = 4;

/// Everything a page can depend on. What is slow to find out is only asked by the page that shows it.
pub struct Facts<'a> {
    pub mac: bool,
    pub set: &'a Values,
    pub track: &'a Track,
    /// Where the needle is by now.
    pub at: Duration,
    pub notice: Option<(String, &'static str)>,
    pub login: &'a dyn Fn() -> bool,
    pub displays: &'a dyn Fn() -> Vec<(String, bool)>,
    /// Connected, and how the last try went.
    pub spotify: &'a dyn Fn() -> (bool, String),
    /// Spotify, then Music.
    pub trust: [u8; 2],
    pub mine: &'a Mine,
    /// The time set aside, also once it is over.
    pub side: Option<&'a Side>,
    /// By the deck's clock.
    pub now: Duration,
    /// The day on the user's wall, since 1970.
    pub today: u64,
}

pub struct List(Vec<Item>);

impl List {
    pub fn add(&mut self, id: usize, kind: Kind, at: [i32; 4], text: impl Into<String>, value: usize) -> &mut Item {
        self.0.push(Item { id, kind, at, text: text.into(), name: "", sym: None, value, live: true });
        self.0.last_mut().unwrap()
    }
    pub fn say(&mut self, kind: Kind, at: [i32; 4], text: impl Into<String>) {
        self.add(0, kind, at, text, 0);
    }
    pub fn symbol(&mut self, id: usize, sym: Sym, at: [i32; 4], label: &str, on: bool) -> &mut Item {
        let i = self.add(id, Kind::Symbol, at, label, on as usize);
        i.sym = Some(sym);
        i
    }
    fn flip(&mut self, row: usize, at: [i32; 4], f: &Facts) -> &mut Item {
        self.add(FLIP + row, Kind::Check, at, ROWS[row].label, f.set[row] as usize)
    }
    /// The options of a setting as pictures, so many in a row. `first` is where its pictures start in `CARDS`.
    fn cards(&mut self, row: usize, first: usize, x: i32, y: i32, across: i32, (w, h): (i32, i32), f: &Facts) {
        for (i, name) in ROWS[row].options.iter().enumerate() {
            let n = i as i32;
            self.add(choice(row, i), Kind::Card(first + i), [x + n % across * (w + 8), y + n / across * (h + 8), w, h], *name, (f.set[row] as usize == i) as usize);
        }
    }
    /// The panel on the right, for a page next to the room. Put its items in `PANEL_IN`.
    pub fn panel(&mut self, title: &str) {
        self.add(0, Kind::Panel, PANEL_AT, "", 26);
        self.page_top(title, PANEL_AT, PANEL_IN[0]);
    }
    fn page_top(&mut self, title: &str, [x, y, w, _]: [i32; 4], from: i32) {
        self.say(Kind::Title, [from, y + 14, w - 80, 28], title);
        self.symbol(NOW, Sym::Close, [x + w - 44, y + 12, 32, 32], "Close", false);
    }
}

/// One card with its name under it.
pub const CARD_AT: (i32, i32) = (136, 112);
const PANEL_AT: [i32; 4] = [744, 60, 312, 599];
/// What a page can use of the panel.
pub const PANEL_IN: [i32; 4] = [760, 116, 280, 527];

/// Settings below each other, in boxes.
pub struct Column {
    pub x: i32,
    pub y: i32,
    pub w: i32,
}

const ROW: i32 = 38;

impl Column {
    pub fn heading(&mut self, l: &mut List, text: &str) {
        l.say(Kind::Heading, [self.x, self.y, self.w, 18], text);
        self.y += 24;
    }
    /// The box for the next so many rows.
    pub fn group(&mut self, l: &mut List, rows: i32) {
        l.add(0, Kind::Group, [self.x, self.y, self.w, rows * ROW], "", rows as usize);
    }
    /// The place of the next row.
    pub fn row(&mut self) -> [i32; 4] {
        self.y += ROW;
        [self.x + 14, self.y - ROW + 5, self.w - 28, 28]
    }
    pub fn flip<'a>(&mut self, l: &'a mut List, row: usize, f: &Facts) -> &'a mut Item {
        l.flip(row, self.row(), f)
    }
    fn pick(&mut self, l: &mut List, row: usize, f: &Facts) {
        let [x, y, w, h] = self.row();
        l.say(Kind::Body, [x, y + 5, 140, 18], ROWS[row].label);
        l.add(choice(row, 0), Kind::Choice(row), [x + w - 260, y, 260, h], ROWS[row].label, f.set[row] as usize);
    }
    /// A choice with its name above it, where the column is narrow.
    pub fn wide<'a>(&mut self, l: &'a mut List, row: usize, f: &Facts) -> &'a mut Item {
        self.heading(l, ROWS[row].label);
        self.y += 40;
        l.add(choice(row, 0), Kind::Choice(row), [self.x, self.y - 40, self.w, 28], ROWS[row].label, f.set[row] as usize)
    }
    pub fn note(&mut self, l: &mut List, lines: i32, text: impl Into<String>) {
        l.say(Kind::Small, [self.x, self.y + 6, self.w, lines * 16], text);
        self.y += lines * 16 + 6;
    }
}

pub const STEPS: usize = 7;
const PLAYERS: [&str; 2] = ["Spotify", "Apple Music"];

pub fn page(p: Page, f: &Facts) -> Vec<Item> {
    let mut l = List(vec![]);
    match p {
        Page::Tour(step) => tour(&mut l, step, f),
        Page::Now => player(&mut l, f, 192, p),
        Page::Rooms => {
            player(&mut l, f, 24, p);
            rooms(&mut l, f);
        }
        Page::Players => {
            player(&mut l, f, 24, p);
            players(&mut l, f);
        }
        Page::Listen | Page::Things | Page::Tape | Page::Sleeve | Page::Diary => {
            player(&mut l, f, 24, p);
            match p {
                Page::Listen => panels::listen(&mut l, f),
                Page::Things => panels::things(&mut l, f),
                Page::Tape => panels::tape(&mut l, f),
                Page::Sleeve => panels::sleeve(&mut l, f),
                _ => panels::diary(&mut l, f),
            }
        }
        Page::Settings => settings(&mut l, f),
    }
    if !matches!(p, Page::Tour(_)) {
        toolbar(&mut l, p, f);
    }
    if !f.mac {
        l.add(0, Kind::Pane, [988, 12, 76, 40], "", 20);
        l.symbol(MINIMIZE, Sym::Minimize, [992, 16, 32, 32], "Minimize", false);
        l.symbol(CLOSE, Sym::Close, [1028, 16, 32, 32], "Close Window", false);
    }
    l.0
}

/// The pages behind the symbols at the top. One line for each.
fn tools(f: &Facts) -> Vec<(Page, usize, Sym, &'static str)> {
    let mut t = vec![(Page::Rooms, ROOMS, Sym::Rooms, "Rooms"), (Page::Players, RECORD_PLAYERS, Sym::Record, "Record Players"), (Page::Things, THINGS_PAGE, Sym::Chair, "Your Things"), (Page::Tape, TAPE_PAGE, Sym::Tape, "Mixtape"), (Page::Listen, LISTEN, Sym::Timer, "Take Your Time"), (Page::Diary, DIARY_PAGE, Sym::Book, "Listening Diary"), (Page::Settings, SETTINGS, Sym::Settings, "Settings")];
    t.retain(|t| t.0 != Page::Diary || f.set[DIARY] == 1);
    t
}

fn toolbar(l: &mut List, p: Page, f: &Facts) {
    let tools = tools(f);
    // Windows' own buttons are in this corner
    let right = if f.mac { 1056 } else { 976 };
    let w = tools.len() as i32 * 40 + 8;
    l.add(0, Kind::Pane, [right - w - 52, 12, 40, 40], "", 20);
    l.symbol(ON_DESKTOP, Sym::Desktop, [right - w - 48, 16, 32, 32], "Turntable on the Desktop", f.set[DESKTOP] == 1);
    l.add(0, Kind::Pane, [right - w, 12, w, 40], "", 20);
    for (i, (page, id, sym, label)) in tools.into_iter().enumerate() {
        // pressed again, it goes back to the room
        l.symbol(if p == page { NOW } else { id }, sym, [right - w + 6 + i as i32 * 40, 16, 36, 32], label, p == page);
    }
}

fn tour(l: &mut List, step: usize, f: &Facts) {
    let (title, body, hint) = match step {
        0 => ("Your music lights the room", "Tonearm is a turntable for whatever you play. The cover stands next to it, and its colours light the wall and the desk.", "Try it: click the cover for another one."),
        1 => ("Play it by hand", "Click the record to play or pause, and the cover to skip. Click where the needle travels and the track jumps to that moment. The arm follows the music, from the edge to the middle.", "Try it: click the record, the needle's path or the lamp."),
        2 => ("Covers pile up", "What you have played stays on the desk: the last five covers, newest on top. Play one again and it comes off the pile.", "Try it: click the cover and watch the pile."),
        3 => ("Lyrics on the wall", "Tonearm can write the words on the wall in time with the song. Shall it?", "These words are only an example."),
        4 => (
            "Spotify and Apple Music",
            if f.mac {
                "macOS asks before Tonearm may talk to a player. Tonearm needs it to read the track, its cover and the position, and to pass on play, pause, skip and jump. It does nothing else there."
            } else {
                "Press play in Spotify, Apple Music, a browser or any other player, and the record starts. There is nothing to allow: Windows already shares what is playing with your apps. Tonearm reads the track, its cover and the position, and passes on play, pause, skip and jump."
            },
            if f.mac { "The button opens the player, then macOS asks. You can also do this later." } else { "No account is needed." },
        ),
        5 => ("Pick a room", "Four scenes for the same turntable. You can change it any time.", ""),
        _ => (
            "Where Tonearm lives",
            if f.mac { "Tonearm is a window like this one. Close it and Tonearm stays in the menu bar." } else { "Tonearm is a window like this one. Close it and Tonearm stays by the clock." },
            "Both are off until you switch them on. You can change them in Settings.",
        ),
    };
    // in front of the turntable, and clear of the pile
    let [x, y, w, h] = [24, 507, 700, 144];
    l.add(0, Kind::Panel, [x, y, w, h], "", 26);
    // how much of it the words take, the rest is for controls
    let words = match step { 3 | 6 => 316, 4 if f.mac => 396, 5 => 172, _ => 656 };
    l.say(Kind::Title, [x + 22, y + 14, words, 28], title);
    l.say(Kind::Body, [x + 22, y + 46, words, if words > 600 { 54 } else if words == 316 { 54 } else { 90 }], body);
    let right = x + 22 + words + 24;
    match step {
        3 => {
            l.add(choice(LYRICS, 0), Kind::Choice(LYRICS), [right, y + 18, 316, 30], ROWS[LYRICS].label, f.set[LYRICS] as usize);
            l.say(Kind::Small, [right, y + 58, 316, 64], ROWS[LYRICS].note);
        }
        4 if f.mac => {
            for (i, name) in PLAYERS.iter().enumerate() {
                let (text, live) = match f.trust[i] {
                    ASKING => (format!("{name}: waiting for you"), false),
                    ALLOWED => (format!("{name} is connected"), false),
                    REFUSED => (format!("Allow {name} in Settings"), true),
                    MISSING => (format!("{name} isn't installed"), true),
                    _ => (format!("Connect {name}"), true),
                };
                let at = [right, y + 16 + i as i32 * 40, 236, 32];
                if live {
                    l.add(ALLOW + i, Kind::Button, at, text, 0);
                } else {
                    l.say(Kind::Heading, [at[0], at[1] + 7, at[2], 18], text); // nothing to press, but something to know
                }
            }
            l.say(Kind::Small, [right, y + 98, 236, 32], hint);
        }
        5 => l.cards(SCENE, 0, x + w - 18 - 4 * 112 - 24, y + 25, 4, (112, 94), f),
        6 => {
            l.add(LOGIN, Kind::Check, [right, y + 12, 316, 28], LOGIN_LABEL, (f.login)() as usize);
            l.say(Kind::Small, [right, y + 40, 256, 16], "It opens this window then, too.");
            l.flip(DESKTOP, [right, y + 68, 316, 28], f);
            l.say(Kind::Small, [right, y + 96, 256, 32], "In place of your wallpaper, behind the icons. You can click the record there too.");
        }
        _ => {}
    }
    if !hint.is_empty() && !(step == 4 && f.mac) {
        l.say(Kind::Small, [x + 22, y + 104, words, if words > 600 { 16 } else { 32 }], hint);
    }
    l.add(0, Kind::Pane, [740, 613, 92, 24], "", 12);
    l.add(0, Kind::Dots, [746, 615, 80, 20], format!("Step {} of {STEPS}", step + 1), step);
    if step > 0 {
        l.symbol(BACK, Sym::Back, [844, 603, 44, 44], "Back", false);
    }
    l.add(FORWARD, Kind::Primary, [900, 603, 156, 44], if step + 1 < STEPS { "Next" } else { "Open Tonearm" }, 0);
    if step + 1 < STEPS {
        l.add(SKIP, Kind::Button, [if f.mac { 900 } else { 820 }, 12, 156, 40], "Skip Introduction", 0);
    }
}

const LOGIN_LABEL: &str = "Start Tonearm when I log in";

/// `3:07`
pub fn minutes(t: Duration) -> String {
    format!("{}:{:02}", t.as_secs() / 60, t.as_secs() % 60)
}

/// The bar at the bottom: what is playing, and the controls.
fn player(l: &mut List, f: &Facts, x: i32, p: Page) {
    let t = f.track;
    let silent = t.title.is_empty();
    if let Some((text, help)) = &f.notice {
        l.add(0, Kind::Pane, [x, 539, 696, 48], "", 24);
        let (y, h) = if text.len() > 88 { (547, 32) } else { (555, 16) };
        l.say(Kind::Small, [x + 20, y, 500, h], text.clone());
        l.add(HELP, Kind::Button, [x + 536, 547, 152, 32], *help, 0);
    }
    l.add(0, Kind::Pane, [x, 599, 696, 60], "", 30);
    // an album is heard without skipping
    let deep = f.side.is_some_and(|s| s.over.is_none() && s.album.is_some());
    l.symbol(PREVIOUS, Sym::Previous, [x + 12, 611, 36, 36], "Previous", false).live = !deep;
    l.symbol(PLAY, if t.playing { Sym::Pause } else { Sym::Play }, [x + 50, 607, 44, 44], if t.playing { "Pause" } else { "Play" }, false);
    l.symbol(NEXT, Sym::Next, [x + 96, 611, 36, 36], "Next", false).live = !deep;
    let y = if t.artist.is_empty() { 620 } else { 611 };
    l.say(Kind::Track, [x + 148, y, 172, 18], if silent { "Nothing playing" } else { &t.title });
    if !t.artist.is_empty() {
        l.say(Kind::Line, [x + 148, 630, 172, 16], t.artist.clone());
    }
    let known = !t.length.is_zero() && !silent;
    let time = |t: Duration| if known { minutes(t) } else { String::new() };
    l.say(Kind::Time, [x + 324, 621, 48, 16], time(f.at.min(t.length)));
    let done = if known { (f.at.as_secs_f64() / t.length.as_secs_f64()).min(1.0) } else { 0.0 };
    let s = l.add(SEEK, Kind::Slider, [x + 380, 617, 126, 24], "", (done * NOTCHES as f64) as usize / 8 * 8); // a point at a time: drawing less than that costs and doesn't show
    (s.live, s.name) = (known && !deep, "Position in the track");
    l.say(Kind::Time, [x + 510, 621, 48, 16], time(t.length));
    let marked = f.mine.line_at(t, f.at).is_some();
    l.symbol(MARK, Sym::Bookmark, [x + 572, 611, 36, 36], "Mark This Moment", marked).live = known && (marked || f.mine.lines(t).len() < mine::LINES);
    l.symbol(if p == Page::Sleeve { NOW } else { SLEEVE }, Sym::Write, [x + 610, 611, 36, 36], "Sleeve Notes", p == Page::Sleeve || f.mine.has_note(t)).live = mine::record(t).is_some();
    l.symbol(LAMP_SWITCH, Sym::Lamp, [x + 648, 611, 36, 36], "Lamp", f.set[LAMP_ON] == 1);
}

fn rooms(l: &mut List, f: &Facts) {
    l.panel("Rooms");
    let [x, y, w, _] = PANEL_IN;
    l.cards(SCENE, 0, x, y, 2, CARD_AT, f);
    let mut c = Column { x, y: y + 2 * (CARD_AT.1 + 8) + 12, w };
    c.group(l, 1);
    c.flip(l, DESKTOP, f);
    c.note(l, 1, "Behind your icons, in place of the wallpaper.");
    c.y += 10;
    c.wide(l, if f.set[OWN] == 1 { THEIR_SIZE } else { FRAMING }, f).live = f.set[DESKTOP] == 1;
}

/// What each one does besides turning, in the order of the setting.
const TOUCH: [&str; 8] = [
    "Click the record to play or pause. Click the needle's path to jump.",
    "Click the crank to wind it up or stop it. The needle's path works too.",
    "Click the motor beside it to start or stop the belt. The needle's path works too.",
    "Click a key, or the record. The arm slides: click its rail or the groove to jump.",
    "Click the square button to start or stop. Its row of lights counts through the song.",
    "Click the big knob to switch it on or off. The needle's path works too.",
    "Click the glass, or its rail to jump. Title, artist and length go to lrclib.net for the words.",
    "Click the brass key or the record. The needle's path works too.",
];

fn players(l: &mut List, f: &Facts) {
    l.panel("Record Players");
    let [x, y, w, _] = PANEL_IN;
    l.cards(PLAYER, SCENES, x, y, 2, CARD_AT, f);
    let rows = (MACHINES.len() as i32 + 1) / 2;
    l.say(Kind::Small, [x, y + rows * (CARD_AT.1 + 8) + 6, w, 32], TOUCH[f.set[PLAYER] as usize]);
}

fn settings(l: &mut List, f: &Facts) {
    let pane = l.0.len();
    l.add(0, Kind::Panel, [60, 60, 960, 0], "", 26);
    l.page_top("Settings", l.0[pane].at, 84);
    // the room on the left, the app on the right
    let mut c = Column { x: 84, y: 116, w: 436 };
    c.heading(l, "The room");
    c.group(l, 4);
    c.pick(l, GLOW, f);
    c.pick(l, LYRICS, f);
    c.flip(l, LAMP_ON, f);
    c.flip(l, PILE_ON, f);
    c.note(l, 2, ROWS[LYRICS].note);
    c.y += 14;
    c.heading(l, "On the desktop");
    let on = f.set[DESKTOP] == 1;
    let displays = (f.displays)();
    // shortcut: room for six displays, make this a list if someone has more
    let several = if displays.len() > 1 { displays.len().min(6) } else { 0 };
    c.group(l, 3 + several.div_ceil(2) as i32);
    c.flip(l, DESKTOP, f);
    c.flip(l, OWN, f).live = on;
    for pair in displays[..several].chunks(2).enumerate() {
        let [x, y, w, h] = c.row();
        for (j, (name, shown)) in pair.1.iter().enumerate() {
            let half = w / 2 - 6;
            l.add(DISPLAY + pair.0 * 2 + j, Kind::Check, [x + j as i32 * (half + 12), y, half, h], name.clone(), *shown as usize).live = on;
        }
    }
    c.flip(l, SNOW, f);
    if several < 5 {
        c.note(l, 1, ROWS[SNOW].note); // the window is no taller
    }
    let left = c.y;
    let mut c = Column { x: 560, y: 116, w: 436 };
    c.heading(l, "The app");
    c.group(l, 2);
    l.add(LOGIN, Kind::Check, c.row(), LOGIN_LABEL, (f.login)() as usize);
    c.flip(l, UPDATES, f);
    c.y += 20;
    c.heading(l, "Spotify on other devices");
    let (connected, said) = (f.spotify)();
    c.group(l, 1);
    let [x, y, w, _] = c.row();
    if connected {
        l.say(Kind::Body, [x, y + 5, 240, 18], "Connected");
        l.add(DISCONNECT, Kind::Button, [x + w - 110, y, 110, 28], "Disconnect", 0);
    } else {
        l.add(CLIENT, Kind::Edit, [x, y, 196, 28], "", 0).name = "Client ID";
        l.add(CONNECT, Kind::Button, [x + 204, y, 90, 28], "Connect", 0).live = said != WAITING;
        l.add(DASHBOARD_PAGE, Kind::Button, [x + 302, y, 106, 28], "Dashboard", 0);
    }
    let sharper = if f.mac { "" } else { ", and gets sharper covers" };
    c.note(l, 5, format!("Optional, needs Premium. Controls Spotify on your phone or speakers{sharper}. In the dashboard, create an app with the redirect address {} and paste its Client ID above.", crate::spotify::REDIRECT));
    if !said.is_empty() {
        c.note(l, 2, said);
    }
    c.y += 20;
    let more = f.set[DIARY] == 1 || f.mine.kept();
    c.heading(l, "Listening diary");
    c.group(l, 1 + more as i32);
    c.flip(l, DIARY, f);
    if more {
        let [x, y, w, _] = c.row();
        l.say(Kind::Body, [x, y + 5, 240, 18], "What it has so far");
        l.add(DIARY_PAGE, Kind::Button, [x + w - 110, y, 110, 28], "Open Diary", 0);
    }
    c.note(l, 2, ROWS[DIARY].note);
    let y = left.max(c.y) + 15;
    for (id, x, w, text) in [(TOUR, 84, 160, "Show Introduction"), (LOGS, 252, 148, "Open Log Folder"), (RESET, 700, 156, "Reset to Defaults"), (QUIT, 864, 132, "Quit Tonearm")] {
        l.add(id, Kind::Button, [x, y, w, 32], text, 0);
    }
    let end = y + 32 + 20;
    l.0[pane].at[3] = end - 60;
    if end <= 587 {
        player(l, &Facts { notice: None, ..*f }, 192, Page::Settings);
    }
}

pub const WAITING: &str = "Waiting for you to sign in, in your browser.";

/// The pictures to pick by, `CARD` pixels: the rooms, then the record players.
pub static CARDS: &[&[u8]] = &[
    include_bytes!("../assets/night/card.jpg"),
    include_bytes!("../assets/morning/card.jpg"),
    include_bytes!("../assets/bar/card.jpg"),
    include_bytes!("../assets/cafe/card.jpg"),
    include_bytes!("../assets/night/classic.jpg"),
    include_bytes!("../assets/night/horn/card.jpg"),
    include_bytes!("../assets/night/glass/card.jpg"),
    include_bytes!("../assets/night/upright/card.jpg"),
    include_bytes!("../assets/night/club/card.jpg"),
    include_bytes!("../assets/night/suitcase/card.jpg"),
    include_bytes!("../assets/night/speaker/card.jpg"),
    include_bytes!("../assets/night/jukebox/card.jpg"),
];
pub const CARD: (usize, usize) = (256, 160);
const _: () = assert!(CARDS.len() == SCENES + MACHINES.len() && TOUCH.len() == MACHINES.len() && ROWS[PLAYER].options.len() == MACHINES.len());

/// What has to change on screen: `None` when controls came, went or moved, so all of them have to be made again.
pub fn same_places(a: &[Item], b: &[Item]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a.id, a.kind, a.at) == (b.id, b.kind, b.at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every(mut check: impl FnMut(&str, Vec<Item>)) {
        let quiet = Track::default();
        let mine = Mine::open(std::env::temp_dir().join("tonearm-nowhere"));
        let song = Track { title: "A song".into(), artist: "Somebody".into(), playing: true, length: Duration::from_secs(210), ..Default::default() };
        for mac in [false, true] {
            for (track, n, connected, trust) in [(&quiet, 1, false, UNKNOWN), (&song, 6, true, ASKING), (&song, 2, false, REFUSED), (&quiet, 2, false, MISSING)] {
                let displays = || (0..n).map(|i| (format!("Display {} (2560×1440)", i + 1), true)).collect();
                for refused in [false, true] {
                    let f = Facts { mac, set: &load(|_| None), track, at: Duration::from_secs(67), notice: notice(refused, true, None, false), login: &|| false, displays: &displays, spotify: &|| (connected, WAITING.into()), trust: [trust; 2], mine: &mine, side: None, now: Duration::ZERO, today: 20_815 };
                    for p in (0..STEPS).map(Page::Tour).chain([Page::Now, Page::Rooms, Page::Players, Page::Settings]) {
                        check(&format!("{p:?} mac {mac}"), page(p, &f));
                    }
                }
            }
        }
        own(&mut check);
    }

    /// The pages in the panel, in every state they have.
    fn own(mut check: impl FnMut(&str, Vec<Item>)) {
        use crate::mine::*;
        let song = Track { title: "A song with quite a long name, live".into(), artist: "Somebody & Somebody Else".into(), album: "An album with a name that goes on and on".into(), ..Default::default() };
        let s = Duration::from_secs;
        for player in 0..MACHINES.len() {
            let mut set = load(|_| None);
            set[PLAYER] = player as u8;
            let mine = Mine::open(std::env::temp_dir().join("tonearm-nowhere"));
            check(&format!("Players {player}"), page(Page::Players, &Facts { mac: false, set: &set, track: &song, at: s(0), notice: None, login: &|| false, displays: &Vec::new, spotify: &|| (false, String::new()), trust: [UNKNOWN; 2], mine: &mine, side: None, now: s(0), today: 20_816 }));
        }
        let mut mine = Mine::open(std::env::temp_dir().join("tonearm-nowhere"));
        let over = |mut side: Side| {
            side.over = Some(s(9000));
            side
        };
        let sides = [None, Some(Side::new('A', String::new(), s(0))), Some(Side::new('Z', "x".repeat(80), s(0))), Some(Side::evening(s(0))), Some(over(Side::new('C', "read".into(), s(0)))), Some(over(Side::evening(s(0))))];
        for n in [0, 1, 25] {
            mine.day = 20_815;
            mine.back = Back::of(&song).filter(|_| n > 0);
            mine.plays = Some((0..n).map(|i| Play { at: 20_815 * 86400 + i * 300, seconds: 290, title: format!("{} {i}", song.title), artist: song.artist.clone(), album: if i % 2 == 0 { format!("An album with a name that goes on, {i}") } else { String::new() } }).collect());
            mine.discs = mine.plays.as_deref().map(crate::shelf::discs);
            mine.chosen = mine.discs.iter().flatten().next().map(|d| d.key);
            mine.tape.songs = (0..n.min(10)).map(|i| crate::tape::Song { title: format!("{} {i}", song.title), artist: song.artist.clone(), seconds: 3600, colour: [0; 3] }).collect();
            for sure in [0, FORGET_DAY, FORGET_ALL, NEW_TAPE] {
                mine.sure = sure;
                for on in 0..3 {
                    let mut set = load(|_| None);
                    (set[WALL], set[DIARY]) = (on, on.min(1));
                    for book in 0..4 {
                        (set[BOOK], set[ORDER]) = (book, on);
                        let f = Facts { mac: false, set: &set, track: &song, at: s(0), notice: None, login: &|| false, displays: &Vec::new, spotify: &|| (false, String::new()), trust: [UNKNOWN; 2], mine: &mine, side: None, now: s(0), today: 20_816 };
                        check(&format!("Diary {book} sorted {on} plays {n}"), page(Page::Diary, &f));
                    }
                    for side in &sides {
                        for now in [s(60), s(1319), s(9000)] {
                            let f = Facts { mac: false, set: &set, track: &song, at: s(0), notice: None, login: &|| false, displays: &Vec::new, spotify: &|| (false, String::new()), trust: [UNKNOWN; 2], mine: &mine, side: side.as_ref(), now, today: 20_816 };
                            [Page::Listen, Page::Things, Page::Tape, Page::Sleeve, Page::Diary].into_iter().for_each(|p| check(&format!("{p:?} wall {on} plays {n}"), page(p, &f)));
                        }
                    }
                }
            }
        }
    }

    fn holds(a: &Item, b: &Item) -> bool {
        let ([ax, ay, aw, ah], [bx, by, bw, bh]) = (a.at, b.at);
        ax <= bx && ay <= by && ax + aw >= bx + bw && ay + ah >= by + bh
    }

    #[test]
    fn nothing_overlaps_and_words_lie_on_glass() {
        every(|name, items| {
            let glass = |i: &Item| matches!(i.kind, Kind::Pane | Kind::Panel);
            for (i, a) in items.iter().enumerate() {
                let [x, y, w, h] = a.at;
                assert!(x >= 12 && y >= 12 && x + w <= SIZE.0 - 12 && y + h <= SIZE.1 - 12, "{name}: {a:?}");
                for b in &items[..i] {
                    let apart = x >= b.at[0] + b.at[2] || b.at[0] >= x + w || y >= b.at[1] + b.at[3] || b.at[1] >= y + h;
                    let inside = !glass(a) && (glass(b) || b.kind == Kind::Group) && holds(b, a);
                    assert!(apart || inside, "{name}: {a:?} on {b:?}");
                    assert!(a.id == 0 || a.id != b.id || a.id == NOW, "{name}: two of {a:?}");
                }
                let alone = matches!(a.kind, Kind::Symbol | Kind::Button | Kind::Primary);
                assert!(glass(a) || alone || items[..i].iter().any(|b| glass(b) && holds(b, a)), "{name}: {a:?} on the bare room");
            }
            assert!(items.iter().filter(|i| i.kind == Kind::Primary).count() <= 1, "{name}");
        });
    }

    #[test]
    fn the_glass_leaves_the_turntable_free() {
        use crate::deck::touch;
        every(|name, items| {
            if name.starts_with("Tour") || name.starts_with("Now") {
                for i in items {
                    let [x, y, w, h] = i.at;
                    let at = |x: i32, y: i32| MACHINES.iter().find_map(|p| touch(p, x as f64 * 8.0 / 3.0, y as f64 * 8.0 / 3.0));
                    assert!((x..x + w).step_by(4).all(|x| (y..y + h).step_by(4).all(|y| at(x, y).is_none())), "{name}: {i:?} covers something to click");
                }
            }
        });
    }

    /// The letters that Windows gets. Apple's are about as wide.
    #[test]
    fn words_fit_their_places() {
        use ab_glyph::{Font, FontRef, ScaleFont};
        let fonts = [include_bytes!("../assets/type/inter-regular.ttf").as_slice(), include_bytes!("../assets/type/inter-semibold.ttf")].map(|f| FontRef::try_from_slice(f).unwrap());
        every(|name, items| {
            for i in items {
                let (size, line, bold) = i.kind.type_of();
                let f = fonts[bold as usize].as_scaled(fonts[bold as usize].pt_to_px_scale(size as f32 * 0.75).unwrap());
                let wide = |t: &str| t.chars().map(|c| f.h_advance(f.glyph_id(c)) as f64).sum::<f64>() * 1.03;
                let [_, _, w, h] = i.at.map(f64::from);
                let w = match i.kind {
                    Kind::Title | Kind::Heading | Kind::Body | Kind::Small => w,
                    Kind::Button | Kind::Primary => w - 24.0,
                    Kind::Check => w - 48.0,
                    Kind::Card(_) => w - 8.0,
                    Kind::Choice(row) => {
                        let o = ROWS[row].options;
                        assert!(o.iter().all(|t| wide(t) <= w / o.len() as f64 - 6.0), "{name}: {i:?}");
                        continue;
                    }
                    _ => continue,
                };
                if !matches!(i.kind, Kind::Title | Kind::Body | Kind::Small) {
                    assert!(wide(&i.text) <= w, "{name}: {i:?} is {} wide", wide(&i.text));
                    continue;
                }
                let (mut lines, mut x) = (1.0, 0.0);
                for word in i.text.split(' ') {
                    let n = wide(word);
                    if x > 0.0 && x + n > w {
                        (lines, x) = (lines + 1.0, 0.0);
                    }
                    x += n + wide(" ");
                }
                assert!(lines * line <= h, "{name}: {i:?} needs {lines} lines");
            }
        });
    }

    #[test]
    fn every_symbol_is_in_the_font() {
        use ab_glyph::{Font, FontRef};
        let f = FontRef::try_from_slice(include_bytes!("../assets/type/symbols.ttf")).unwrap();
        assert!((0..=Sym::Up as u32).all(|i| f.glyph_id(char::from_u32(0xE000 + i).unwrap()).0 > 0));
        assert_eq!(Sym::Up.sf(), "chevron.up");
    }

    #[test]
    fn a_new_user_starts_with_nothing_switched_on_by_us() {
        every(|name, items| {
            if name.starts_with("Tour(6)") {
                for id in [LOGIN, FLIP + DESKTOP] {
                    assert_eq!(items.iter().find(|i| i.id == id).map(|i| i.value), Some(0), "{name}");
                }
            }
        });
    }

    #[test]
    fn commands_find_their_setting() {
        assert_eq!(chosen(choice(LYRICS, 2)), Some((LYRICS, 2)));
        assert_eq!((chosen(choice(LYRICS, 3)), chosen(FLIP), chosen(9999)), (None, None, None));
    }
}
