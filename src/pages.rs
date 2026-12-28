//! What the window shows: the introduction, what is playing, the settings. Both apps turn these lists into their
//! system's own controls, so the words and the places are the same on both.
use crate::deck::Track;
use crate::mine::{DIARY_PAGE, Mine};
use crate::panels;
use crate::side::Side;
use crate::scene::{LIGHTS, SCENES};
use crate::settings::*;
use std::time::Duration;

/// The inside of the window, in points. The room keeps its own proportions.
pub const SIZE: (i32, i32) = (1000, 560);
pub const STAGE: [i32; 4] = [0, 0, 680, 425];

pub const PAPER: u32 = 0x17130F;
pub const PANEL: u32 = 0x2A241D;
pub const EDGE: u32 = 0x4A4035;
pub const INK: u32 = 0xF4EADC;
pub const FAINT: u32 = 0xB5A795;
pub const GOLD: u32 = 0xE8A84C;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Tour(usize),
    Now,
    Settings,
    /// Taking your time: a side, winding down, the light and the wall.
    Listen,
    /// The back of the sleeve that is on.
    Sleeve,
    Diary,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Title,
    /// The name of a track: one line, cut off with dots.
    Track,
    Heading,
    Body,
    Small,
    /// Like `Small`, but one line, cut off with dots.
    Line,
    Button,
    /// The button that Enter presses.
    Primary,
    Check,
    /// The options of a setting next to each other. Its id is `choice(row, 0)`, its value the chosen one.
    Choice(usize),
    /// A room to pick, with its picture. Its id is `choice(SCENE, room)`.
    Card(usize),
    /// Where the needle is, `0..=NOTCHES`.
    Slider,
    /// One line to type in. Its name for a screen reader is in the words before it.
    Edit,
    /// Several lines to type in, where Enter starts a new one.
    Note,
}

pub const NOTCHES: usize = 1000;

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    /// The command it stands for, 0 for words.
    pub id: usize,
    pub kind: Kind,
    /// Left, top, width, height.
    pub at: [i32; 4],
    pub text: String,
    pub value: usize,
    pub live: bool,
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
        self.0.push(Item { id, kind, at, text: text.into(), value, live: true });
        self.0.last_mut().unwrap()
    }
    pub fn say(&mut self, kind: Kind, at: [i32; 4], text: impl Into<String>) {
        self.add(0, kind, at, text, 0);
    }
    /// The page is in the panel beside the room.
    pub fn panel(&mut self, title: &str) {
        self.say(Kind::Title, [760, 70, 200, 32], title);
        self.add(NOW, Kind::Button, [968, 68, 72, 32], "Done", 0);
    }
    pub fn flip(&mut self, row: usize, at: [i32; 4], f: &Facts) {
        self.add(FLIP + row, Kind::Check, at, ROWS[row].label, f.set[row] as usize);
    }
    fn rooms(&mut self, y: i32, f: &Facts) {
        for (i, name) in ROWS[SCENE].options.iter().enumerate() {
            self.add(choice(SCENE, i), Kind::Card(i), [704, y + i as i32 * 88, 272, 80], *name, (f.set[SCENE] as usize == i) as usize);
        }
    }
}

pub const STEPS: usize = 7;
const PLAYERS: [&str; 2] = ["Spotify", "Apple Music"];

pub fn page(p: Page, f: &Facts) -> Vec<Item> {
    let mut l = List(vec![]);
    match p {
        Page::Tour(step) => tour(&mut l, step, f),
        Page::Now => now(&mut l, f),
        Page::Settings => settings(&mut l, f),
        Page::Listen => panels::listen(&mut l, f),
        Page::Sleeve => panels::sleeve(&mut l, f),
        Page::Diary => panels::diary(&mut l, f),
    }
    l.0
}

fn tour(l: &mut List, step: usize, f: &Facts) {
    let (title, body, hint) = match step {
        0 => ("Your music lights the room", "Tonearm is a turntable for whatever you play. The cover stands next to it, and its colours light the wall and the desk.", "Try it: click the cover for another one."),
        1 => ("Play it by hand", "Click the record to play or pause, and the cover to skip.\n\nClick where the needle travels and the track jumps to that moment. The arm follows the music, from the edge to the middle.", "Try it: click the record, the needle's path or the lamp."),
        2 => ("Covers pile up", "What you have played stays on the desk: the last five covers, newest on top.\n\nPlay one again and it comes off the pile.", "Try it: click the cover and watch the pile."),
        3 => ("Lyrics on the wall", "Tonearm can write the words on the wall in time with the song. Shall it?", "These words are only an example."),
        4 => (
            "Spotify and Apple Music",
            if f.mac {
                "macOS asks before Tonearm may talk to a player. Tonearm needs it to read the track, its cover and the position, and to pass on play, pause, skip and jump. It does nothing else there."
            } else {
                "Press play in Spotify, Apple Music, a browser or any other player, and the record starts.\n\nThere is nothing to allow. Windows already shares what is playing with your apps. Tonearm reads the track, its cover and the position, and passes on play, pause, skip and jump."
            },
            if f.mac { "The button opens the player, then macOS asks. You can also do this later." } else { "No account is needed." },
        ),
        5 => ("Pick a room", "Three scenes for the same turntable. You can change it any time.", "Your choice is shown here, lit by the same cover."),
        _ => (
            "Where Tonearm lives",
            if f.mac { "Tonearm is a window like this one. Close it and Tonearm stays in the menu bar." } else { "Tonearm is a window like this one. Close it and Tonearm stays by the clock." },
            "Both are off until you switch them on. You can change them in Settings.",
        ),
    };
    l.say(Kind::Title, [704, 24, 272, 68], title);
    l.say(Kind::Body, [704, 100, 272, if step == 5 { 44 } else if f.mac && step == 4 { 132 } else { 224 }], body);
    match step {
        3 => {
            l.0.last_mut().unwrap().at[3] = 64;
            l.add(choice(LYRICS, 0), Kind::Choice(LYRICS), [704, 176, 272, 32], ROWS[LYRICS].label, f.set[LYRICS] as usize);
            l.say(Kind::Small, [704, 220, 272, 110], ROWS[LYRICS].note);
        }
        4 if f.mac => {
            for (i, name) in PLAYERS.iter().enumerate() {
                let (text, live) = match f.trust[i] {
                    ASKING => (format!("{name}: waiting for you"), false),
                    ALLOWED => (format!("{name} is connected"), false),
                    REFUSED => (format!("{name}: open Privacy Settings"), true),
                    MISSING => (format!("{name} isn't installed"), true),
                    _ => (format!("Connect {name}"), true),
                };
                l.add(ALLOW + i, Kind::Button, [704, 248 + i as i32 * 44, 272, 32], text, 0).live = live;
            }
        }
        5 => l.rooms(156, f),
        6 => {
            l.0.last_mut().unwrap().at[3] = 64;
            l.add(LOGIN, Kind::Check, [704, 184, 272, 28], LOGIN_LABEL, (f.login)() as usize);
            l.say(Kind::Small, [732, 212, 244, 36], "It opens this window then, too.");
            l.flip(DESKTOP, [704, 260, 272, 28], f);
            l.say(Kind::Small, [732, 288, 244, 54], "It takes the place of your wallpaper, behind the icons. You can click the record there too.");
        }
        _ => {}
    }
    l.say(Kind::Body, [24, 446, 640, 24], hint);
    l.say(Kind::Small, [24, 508, 60, 20], format!("{} of {STEPS}", step + 1));
    if step + 1 < STEPS {
        l.add(SKIP, Kind::Button, [88, 502, 176, 32], "Skip the introduction", 0);
    }
    if step > 0 {
        l.add(BACK, Kind::Button, [704, 502, 100, 32], "Back", 0);
    }
    l.add(FORWARD, Kind::Primary, [816, 502, 160, 32], if step + 1 < STEPS { "Next" } else { "Open Tonearm" }, 0);
}

const LOGIN_LABEL: &str = "Start Tonearm when I log in";

/// `3:07`
pub fn minutes(t: Duration) -> String {
    format!("{}:{:02}", t.as_secs() / 60, t.as_secs() % 60)
}

fn now(l: &mut List, f: &Facts) {
    let t = f.track;
    let silent = t.title.is_empty();
    l.say(Kind::Heading, [704, 20, 272, 24], ROWS[SCENE].label);
    l.rooms(52, f);
    l.flip(DESKTOP, [704, 332, 272, 28], f);
    l.say(Kind::Small, [732, 360, 244, 36], "Behind your icons, in place of the wallpaper.");
    l.say(Kind::Track, [24, 440, 640, 28], if silent { "Nothing playing" } else { &t.title });
    l.say(Kind::Line, [24, 468, 640, 20], t.artist.clone());
    l.add(PREVIOUS, Kind::Button, [24, 502, 88, 32], "Previous", 0);
    l.add(PLAY, Kind::Primary, [120, 502, 88, 32], if t.playing { "Pause" } else { "Play" }, 0);
    l.add(NEXT, Kind::Button, [216, 502, 88, 32], "Next", 0);
    let known = !t.length.is_zero() && !silent;
    // a screen reader takes the words before the slider as its name
    l.say(Kind::Line, [572, 509, 100, 20], if known { format!("{} of {}", minutes(f.at.min(t.length)), minutes(t.length)) } else { String::new() });
    let done = if known { (f.at.as_secs_f64() / t.length.as_secs_f64()).min(1.0) } else { 0.0 };
    l.add(SEEK, Kind::Slider, [320, 506, 240, 24], "Position in the track", (done * NOTCHES as f64) as usize).live = known;
    if let Some((text, help)) = &f.notice {
        l.say(Kind::Small, [704, 436, 272, 56], text.clone());
        l.add(HELP, Kind::Button, [704, 502, 164, 32], *help, 0);
    }
    l.add(SETTINGS, Kind::Button, [880, 502, 96, 32], "Settings", 0);
}

fn settings(l: &mut List, f: &Facts) {
    l.say(Kind::Title, [24, 20, 400, 34], "Settings");
    l.add(NOW, Kind::Primary, [816, 20, 160, 32], "Done", 0);
    // the room on the left, the app on the right
    l.say(Kind::Heading, [24, 76, 452, 24], "The room");
    for (row, y) in [(GLOW, 108), (LYRICS, 150)] {
        l.say(Kind::Body, [24, y + 6, 160, 22], ROWS[row].label);
        l.add(choice(row, 0), Kind::Choice(row), [188, y, 288, 32], ROWS[row].label, f.set[row] as usize);
    }
    l.say(Kind::Small, [24, 192, 452, 36], ROWS[LYRICS].note);
    l.flip(LAMP_ON, [24, 236, 452, 28], f);
    l.flip(PILE_ON, [24, 266, 452, 28], f);
    l.say(Kind::Heading, [24, 312, 452, 24], "On the desktop");
    l.flip(DESKTOP, [24, 342, 452, 28], f);
    let on = f.set[DESKTOP] == 1;
    l.flip(OWN, [24, 372, 452, 28], f);
    l.0.last_mut().unwrap().live = on;
    let displays = (f.displays)();
    // shortcut: room for six displays, make this a list if someone has more
    for (i, (name, shown)) in displays.iter().enumerate().take(6).filter(|_| displays.len() > 1) {
        let n = i as i32;
        l.add(DISPLAY + i, Kind::Check, [24 + n % 2 * 228, 402 + n / 2 * 30, 224, 28], format!("On {name}"), *shown as usize).live = on;
    }
    l.say(Kind::Heading, [524, 76, 452, 24], "The app");
    l.add(LOGIN, Kind::Check, [524, 108, 452, 28], LOGIN_LABEL, (f.login)() as usize);
    l.flip(UPDATES, [524, 138, 452, 28], f);
    l.say(Kind::Heading, [524, 184, 452, 24], "Spotify on other devices");
    let (connected, said) = (f.spotify)();
    let sharper = if f.mac { "" } else { ", and gets sharper covers" };
    l.say(Kind::Small, [524, 212, 452, 72], format!("Optional, needs Premium. Controls Spotify on your phone or speakers{sharper}. In the dashboard, create an app with the redirect address {} and paste its Client ID here.", crate::spotify::REDIRECT));
    if connected {
        l.add(DISCONNECT, Kind::Button, [524, 292, 120, 32], "Disconnect", 0);
    } else {
        l.add(0, Kind::Line, [524, 298, 64, 20], "Client ID", 0);
        l.add(CLIENT, Kind::Edit, [592, 294, 168, 28], "", 0);
        l.add(CONNECT, Kind::Button, [768, 292, 96, 32], "Connect", 0).live = said != WAITING;
        l.add(DASHBOARD_PAGE, Kind::Button, [872, 292, 104, 32], "Dashboard", 0);
    }
    l.say(Kind::Small, [524, 332, 452, 40], said);
    l.flip(DIARY, [524, 392, 316, 28], f);
    if f.set[DIARY] == 1 || f.mine.kept() {
        l.add(DIARY_PAGE, Kind::Button, [848, 390, 128, 32], "Open the diary", 0);
    }
    l.say(Kind::Small, [524, 422, 452, 36], ROWS[DIARY].note);
    l.add(TOUR, Kind::Button, [24, 508, 176, 32], "Show the introduction", 0);
    l.add(LOGS, Kind::Button, [524, 508, 136, 32], "Open log folder", 0);
    l.add(RESET, Kind::Button, [672, 508, 148, 32], "Reset to defaults", 0);
    l.add(QUIT, Kind::Button, [832, 508, 144, 32], "Quit Tonearm", 0);
}

pub const WAITING: &str = "Waiting for you to sign in, in your browser.";

/// The small pictures of the rooms, `CARD` pixels.
pub static CARDS: [&[u8]; SCENES] = [include_bytes!("../assets/night/card.jpg"), include_bytes!("../assets/morning/card.jpg"), include_bytes!("../assets/bar/card.jpg")];
pub const CARD: (usize, usize) = (256, 160);
const _: () = assert!(LIGHTS.len() == CARDS.len());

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
                let displays = || (0..n).map(|i| (format!("display {} (2560 x 1440)", i + 1), true)).collect();
                for refused in [false, true] {
                    let f = Facts { mac, set: &load(|_| None), track, at: Duration::from_secs(67), notice: notice(refused, true, None, false), login: &|| false, displays: &displays, spotify: &|| (connected, WAITING.into()), trust: [trust; 2], mine: &mine, side: None, now: Duration::ZERO, today: 20_815 };
                    for p in (0..STEPS).map(Page::Tour).chain([Page::Now, Page::Settings]) {
                        check(&format!("{p:?} mac {mac}"), page(p, &f));
                    }
                }
            }
        }
    }

    /// The pages in the panel, in every state they have.
    fn own(mut check: impl FnMut(&str, Vec<Item>)) {
        use crate::mine::*;
        let song = Track { title: "A song with quite a long name, live".into(), artist: "Somebody & Somebody Else".into(), album: "An album with a name that goes on and on".into(), ..Default::default() };
        let s = Duration::from_secs;
        let mut mine = Mine::open(std::env::temp_dir().join("tonearm-nowhere"));
        let over = |mut side: Side| {
            side.over = Some(s(9000));
            side
        };
        let sides = [None, Some(Side::new('A', String::new(), s(0))), Some(Side::new('Z', "x".repeat(80), s(0))), Some(Side::evening(s(0))), Some(over(Side::new('C', "read".into(), s(0)))), Some(over(Side::evening(s(0))))];
        for n in [0, 1, 25] {
            mine.day = 20_815;
            mine.back = Back::of(&song).filter(|_| n > 0);
            mine.plays = (n > 0).then(|| (0..n).map(|i| Play { at: 20_815 * 86400 + i * 300, seconds: 290, title: format!("{} {i}", song.title), artist: song.artist.clone(), album: String::new() }).collect());
            for sure in [0, FORGET_DAY, FORGET_ALL] {
                mine.sure = sure;
                for on in 0..3 {
                    let mut set = load(|_| None);
                    (set[WALL], set[DIARY]) = (on, on.min(1));
                    for side in &sides {
                        for now in [s(60), s(1319), s(9000)] {
                            let f = Facts { mac: false, set: &set, track: &song, at: s(0), notice: None, login: &|| false, displays: &Vec::new, spotify: &|| (false, String::new()), trust: [UNKNOWN; 2], mine: &mine, side: side.as_ref(), now, today: 20_816 };
                            [Page::Listen, Page::Sleeve, Page::Diary].into_iter().for_each(|p| check(&format!("{p:?} wall {on} plays {n}"), page(p, &f)));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_panel_holds_its_pages() {
        own(|name, items| {
            let [left, top, right, bottom] = panels::PANEL_ROOM;
            assert!(items.iter().filter(|i| i.kind == Kind::Primary).count() < 2, "{name}: two buttons for Enter");
            for (i, a) in items.iter().enumerate().skip(2) {
                let [x, y, w, h] = a.at;
                assert!(x >= left && y >= top && x + w <= right && y + h <= bottom, "{name}: {a:?}");
                for b in &items[..i] {
                    let apart = x >= b.at[0] + b.at[2] || b.at[0] >= x + w || y >= b.at[1] + b.at[3] || b.at[1] >= y + h;
                    assert!(apart, "{name}: {a:?} on {b:?}");
                    assert!(a.id == 0 || a.id != b.id, "{name}: two of {a:?}");
                }
            }
        });
    }

    #[test]
    fn nothing_overlaps_or_leaves_the_window() {
        every(|name, items| {
            for (i, a) in items.iter().enumerate() {
                let [x, y, w, h] = a.at;
                assert!(x >= 0 && y >= 0 && x + w <= SIZE.0 - 24 && y + h <= SIZE.1 - 16, "{name}: {a:?}");
                for b in &items[..i] {
                    let apart = x >= b.at[0] + b.at[2] || b.at[0] >= x + w || y >= b.at[1] + b.at[3] || b.at[1] >= y + h;
                    assert!(apart, "{name}: {a:?} on {b:?}");
                    assert!(a.id == 0 || a.id != b.id, "{name}: two of {a:?}");
                }
                let stage = !name.starts_with("Settings") && x < STAGE[2] && y < STAGE[3];
                assert!(!stage, "{name}: {a:?} hides the room");
            }
        });
    }

    #[test]
    fn words_fit_their_places() {
        every(fits);
        own(fits);
    }

    fn fits(name: &str, items: Vec<Item>) {
        for i in items {
            // average letter width and line height, a little on the wide side
            let (wide, tall) = match i.kind {
                Kind::Title => (12.6, 32.0),
                Kind::Heading => (8.2, 21.0),
                Kind::Body => (7.0, 20.0),
                Kind::Small => (6.3, 17.0),
                Kind::Button | Kind::Primary => (7.1, 20.0),
                Kind::Check => (7.1, 20.0),
                _ => continue,
            };
            let room = i.at[2] as f64 - match i.kind { Kind::Button | Kind::Primary | Kind::Check => 24.0, _ => 0.0 };
            let lines: f64 = i.text.split('\n').map(|t| (t.chars().count() as f64 * wide / room).ceil().max(1.0)).sum();
            assert!(lines * tall <= i.at[3] as f64 + 1.0, "{name}: {i:?} needs {lines} lines");
        }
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
