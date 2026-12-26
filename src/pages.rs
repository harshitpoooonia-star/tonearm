//! The app's window, described once: what stands where and what it says. Windows and macOS each draw this list with
//! their own controls, so both show the same pages. Sizes are in points, from the top left.
use crate::deck::{Deck, Stage, Touch, Track};
use crate::light::Art;
use crate::room::{Picture, picture};
use crate::settings::*;
use crate::spotify::REDIRECT;
use std::time::Duration;

pub const SIZE: (i32, i32) = (960, 620);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// The live room.
    Room,
    /// One line, large.
    Heading,
    Text,
    /// Smaller and greyer.
    Small,
    Button,
    /// The button most people want next.
    Primary,
    Check,
    /// One of several. Those next to each other with ids from the same setting belong together.
    Choice,
    /// A choice with a picture of a room.
    Scene(usize),
    Field,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub kind: Kind,
    /// Left, top, width, height.
    pub at: [i32; 4],
    /// What it does, see below. 0 for things that only say something.
    pub id: usize,
    pub text: String,
    pub on: bool,
}

impl Item {
    /// The same control, so a new text or tick is all it needs.
    pub fn same(&self, other: &Item) -> bool {
        (self.kind, self.at, self.id) == (other.kind, other.at, other.id)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Tour(usize),
    Main,
    Settings,
}

impl Page {
    pub fn touring(self) -> bool {
        matches!(self, Page::Tour(_))
    }
}

// What a control, a menu item or a second launch asks for.
pub const PLAY: usize = 1;
pub const NEXT: usize = 2;
pub const PREVIOUS: usize = 3;
pub const LAMP: usize = 4;
pub const SETTINGS: usize = 5;
pub const LOGIN: usize = 7;
pub const QUIT: usize = 8;
pub const LOGS: usize = 9;
pub const CLOSE: usize = 10;
pub const ESCAPE: usize = 11;
pub const OPEN: usize = 14;
pub const RESET: usize = 15;
pub const HELP: usize = 16;
pub const ONWARD: usize = 17;
pub const BACK: usize = 18;
pub const SKIP: usize = 19;
pub const RECORD: usize = 20;
pub const TOUR: usize = 21;
pub const CONNECT: usize = 23;
pub const DISCONNECT: usize = 24;
pub const DASHBOARD: usize = 25;
pub const CLIENT: usize = 26;
/// Plus the player's number.
pub const ALLOW: usize = 30;
pub const PRIVACY: usize = 32;
pub const PLAYER: usize = 33;
/// Plus the display's number.
pub const DISPLAY: usize = 100;
/// Plus ten times the setting's number, plus the option. A setting that is on or off just changes over.
pub const SET: usize = 1000;

/// Does what a `SET` id asks. False if it is no such id: any program can send one.
pub fn choose(set: &mut Values, id: usize) -> bool {
    let Some((row, option)) = id.checked_sub(SET).map(|n| (n / 10, n % 10)) else { return false };
    match ROWS.get(row) {
        Some(r) if r.options == ON_OFF && option == 0 => set[row] ^= 1,
        Some(r) if r.options != ON_OFF && option < r.options.len() => set[row] = option as u8,
        _ => return false,
    }
    true
}

/// How far a player on macOS lets us in.
pub const UNKNOWN: u8 = 0;
pub const ASKING: u8 = 1;
pub const ALLOWED: u8 = 2;
pub const REFUSED: u8 = 3;
/// It is running, and macOS wants to ask the user first.
pub const NEEDED: u8 = 4;
pub const ABSENT: u8 = 5;

/// Everything the window can show.
pub struct View {
    pub page: Page,
    /// The user's own settings, not what a tour page is demonstrating.
    pub set: Values,
    pub track: Track,
    pub notice: Option<(String, &'static str)>,
    pub login: bool,
    pub displays: Vec<(String, bool)>,
    /// Only on macOS, where each player has to be allowed.
    pub players: Vec<(&'static str, u8)>,
    /// Signed in to Spotify's own service, and what there is to say about it.
    pub spotify: (bool, String),
}

pub const WORDS_PAGE: usize = 3;
pub const PLAYERS_PAGE: usize = 4;
pub const PAGES: usize = 7;

const HEADINGS: [(&str, &str); PAGES] = [
    ("Welcome to Tonearm", "A turntable for whatever you're playing. Start a song in Spotify or Apple Music and its record is on the platter, turning, with the needle where the song is. This short tour is live: try things as you go."),
    ("The cover lights the room", "Every album brings its own light. Its colours fall on the wall, the table and the turntable, and change with the next record. Covers you've played pile up on the table beside it."),
    ("Play it by hand", "Click the record to pause or play. Click the grooves where the tonearm's needle runs to jump to that part of the song. Click the cover for the next track, and the lamp to switch it. Try it in the room above."),
    ("Lyrics on the wall", "Sing along: the current line is lit on the wall, in time with the music. The line you see now is an example. Lyrics stay off until you choose them."),
    ("Your music", if cfg!(windows) {
        "Tonearm works with Spotify, Apple Music, your browser and any other player that shows up in Windows' own media controls. There is nothing to allow or sign in to: just play something."
    } else {
        "Tonearm asks Spotify or Apple Music what's playing, for the cover and the needle, and passes on play, pause and skip. macOS needs your OK for each app. If you say no, Tonearm still opens and you can allow it later in Settings."
    }),
    ("Pick a room", "Same turntable, three places to listen. You can change rooms whenever you like."),
    ("Last two questions", "Both are off unless you turn them on, and both are in Settings later. When you close the window, Tonearm's icon stays in the menu bar or by the clock, with play controls."),
];

fn clock(t: Duration) -> String {
    format!("{}:{:02}", t.as_secs() / 60, t.as_secs() % 60)
}

pub fn page(v: &View) -> Vec<Item> {
    let mut all: Vec<Item> = vec![];
    let mut add = |kind, at: [i32; 4], id: usize, text: &str, on: bool| all.push(Item { kind, at, id, text: text.into(), on });
    let row = |r: usize| (SET + r * 10, ROWS[r].label, v.set[r] == 1);
    match v.page {
        Page::Tour(n) => {
            let n = n.min(PAGES - 1);
            const X: i32 = 600;
            add(Kind::Room, [0, 0, 960, 420], 0, "", false);
            let words = if n == 6 { [40, 472, 500, 84] } else { [40, 472, 520, 84] };
            add(Kind::Heading, [40, 434, 520, 32], 0, HEADINGS[n].0, false);
            add(Kind::Text, words, 0, HEADINGS[n].1, false);
            match n {
                1 => {
                    add(Kind::Button, [X, 438, 200, 34], RECORD, "Play Another Record", false);
                    add(Kind::Small, [X, 482, 320, 40], 0, "Watch the light change, and the last cover land on the pile.", false);
                }
                2 => {
                    add(Kind::Button, [X, 438, 100, 34], PLAY, if v.track.playing { "Pause" } else { "Play" }, false);
                    add(Kind::Button, [X + 110, 438, 100, 34], NEXT, "Next", false);
                    add(Kind::Button, [X + 220, 438, 100, 34], LAMP, "Lamp", false);
                    let state = if v.track.playing { "Playing" } else { "Paused" };
                    add(Kind::Small, [X, 482, 320, 40], 0, &format!("{state}. The needle was set down at {} of {}.", clock(v.track.position), clock(v.track.length)), false);
                }
                WORDS_PAGE => {
                    choices(&mut add, LYRICS, &v.set, [X, 438, 320]);
                    add(Kind::Small, [X, 482, 320, 56], 0, ROWS[LYRICS].note, false);
                }
                PLAYERS_PAGE if v.players.is_empty() => {
                    add(Kind::Button, [X, 438, 160, 34], PLAYER, "Open Spotify", false);
                    add(Kind::Small, [X, 482, 320, 56], 0, "Optional: with Spotify Premium, Tonearm can also control music on your phone and speakers. Set it up in Settings.", false);
                }
                PLAYERS_PAGE => {
                    players(&mut add, v, X, 438);
                    add(Kind::Small, [X, 518, 320, 40], 0, "Allow opens the app if it's closed, then macOS asks you. Music on a phone or speaker? See Settings.", false);
                }
                5 => scenes(&mut add, &v.set, X, 438),
                6 => {
                    let (id, text, on) = row(DESKTOP);
                    add(Kind::Check, [X, 438, 320, 24], id, text, on);
                    add(Kind::Small, [X + 22, 464, 298, 32], 0, "It sits behind your icons, like a wallpaper that moves. Switch it off and your own is back.", false);
                    add(Kind::Check, [X, 502, 320, 24], LOGIN, "Start Tonearm when I log in", v.login);
                    add(Kind::Small, [X + 22, 528, 298, 32], 0, "It starts quietly, without opening this window.", false);
                }
                _ => {
                    add(Kind::Small, [X, 442, 320, 56], 0, "The tour takes about a minute. Nothing here needs an account, and Tonearm collects nothing about you.", false);
                }
            }
            add(Kind::Small, [40, 577, 100, 20], 0, &format!("{} of {PAGES}", n + 1), false);
            if n + 1 < PAGES {
                add(Kind::Button, [600, 568, 110, 34], SKIP, "Skip Tour", false);
            }
            if n > 0 {
                add(Kind::Button, [720, 568, 90, 34], BACK, "Back", false);
            }
            add(Kind::Primary, [820, 568, 100, 34], ONWARD, if n + 1 < PAGES { "Continue" } else { "Start" }, false);
        }
        Page::Main => {
            add(Kind::Room, [0, 0, 616, 385], 0, "", false);
            let silent = v.track.title.is_empty();
            add(Kind::Heading, [20, 402, 580, 32], 0, if silent { "Nothing playing" } else { &v.track.title }, false);
            add(Kind::Text, [20, 436, 580, 22], 0, &v.track.artist, false);
            add(Kind::Button, [20, 470, 100, 34], PREVIOUS, "Previous", false);
            add(Kind::Primary, [130, 470, 110, 34], PLAY, if v.track.playing { "Pause" } else { "Play" }, false);
            add(Kind::Button, [250, 470, 100, 34], NEXT, "Next", false);
            add(Kind::Small, [20, 516, 580, 36], 0, "Or by hand: click the record to play or pause, its grooves to move the needle, the cover for the next track, and the lamp.", false);
            if let Some((text, help)) = &v.notice {
                add(Kind::Text, [20, 556, 390, 62], 0, text, false);
                add(Kind::Button, [420, 566, 180, 34], HELP, help, false);
            }
            const X: i32 = 636;
            add(Kind::Text, [X, 18, 304, 20], 0, "Room", false);
            scenes(&mut add, &v.set, X, 44);
            add(Kind::Text, [X, 146, 304, 20], 0, ROWS[GLOW].label, false);
            choices(&mut add, GLOW, &v.set, [X, 170, 304]);
            add(Kind::Text, [X, 220, 304, 20], 0, ROWS[LYRICS].label, false);
            choices(&mut add, LYRICS, &v.set, [X, 244, 304]);
            add(Kind::Small, [X, 282, 304, 50], 0, ROWS[LYRICS].note, false);
            for (i, r) in [LAMP_ON, PILE_ON, DESKTOP].into_iter().enumerate() {
                let (id, text, on) = row(r);
                add(Kind::Check, [X, 346 + 32 * i as i32, 304, 24], id, text, on);
            }
            add(Kind::Small, [X + 22, 436, 282, 36], 0, "Behind your icons, like a wallpaper that moves.", false);
            add(Kind::Button, [820, 566, 120, 34], SETTINGS, "Settings", false);
        }
        Page::Settings => {
            const R: i32 = 500;
            add(Kind::Heading, [40, 24, 400, 32], 0, "Settings", false);
            add(Kind::Text, [40, 76, 420, 20], 0, "Desktop", false);
            let (id, text, on) = row(DESKTOP);
            add(Kind::Check, [40, 102, 420, 24], id, text, on);
            let mut y = 134;
            for (i, (name, on)) in v.displays.iter().enumerate().filter(|_| v.set[DESKTOP] == 1) {
                add(Kind::Check, [62, y, 398, 24], DISPLAY + i, &format!("On {name}"), *on);
                y += 32;
            }
            if v.set[DESKTOP] == 1 {
                let (id, text, on) = row(OWN);
                add(Kind::Check, [62, y, 398, 24], id, text, on);
                y += 32;
            }
            y += 20;
            add(Kind::Text, [40, y, 420, 20], 0, "App", false);
            add(Kind::Check, [40, y + 26, 420, 24], LOGIN, "Start Tonearm when I log in", v.login);
            let (id, text, on) = row(UPDATES);
            add(Kind::Check, [40, y + 58, 420, 24], id, text, on);
            add(Kind::Small, [62, y + 84, 398, 34], 0, "Asks GitHub for the newest version number. Nothing is ever installed by itself.", false);

            let mut y = 76;
            if !v.players.is_empty() {
                add(Kind::Text, [R, y, 420, 20], 0, "Players on this Mac", false);
                players(&mut add, v, R, y + 28);
                y += 128;
            }
            add(Kind::Text, [R, y, 420, 20], 0, "Spotify on other devices", false);
            if v.spotify.0 {
                add(Kind::Button, [R, y + 30, 120, 34], DISCONNECT, "Disconnect", false);
                add(Kind::Small, [R, y + 74, 420, 40], 0, &v.spotify.1, false);
            } else {
                add(Kind::Small, [R, y + 26, 420, 72], 0, &format!("Optional, needs Premium. Controls Spotify on your phone or speakers, and gets sharper covers. In Spotify's dashboard, create an app with the redirect address {REDIRECT} and paste its Client ID here."), false);
                add(Kind::Field, [R, y + 108, 220, 28], CLIENT, "", false);
                add(Kind::Button, [R + 230, y + 105, 86, 34], CONNECT, "Connect", false);
                add(Kind::Button, [R + 324, y + 105, 96, 34], DASHBOARD, "Dashboard", false);
                add(Kind::Small, [R, y + 148, 420, 40], 0, &v.spotify.1, false);
            }
            for (x, w, id, text) in [(40, 104, TOUR, "Show Tour"), (154, 150, LOGS, "Open Log Folder"), (314, 154, RESET, "Reset to Defaults"), (478, 126, QUIT, "Quit Tonearm")] {
                add(Kind::Button, [x, 566, w, 34], id, text, false);
            }
            add(Kind::Primary, [820, 566, 100, 34], OPEN, "Done", false);
        }
    }
    all
}

fn choices(add: &mut impl FnMut(Kind, [i32; 4], usize, &str, bool), row: usize, set: &Values, [x, y, w]: [i32; 3]) {
    let all = ROWS[row].options;
    let each = (w + 6) / all.len() as i32;
    for (i, o) in all.iter().enumerate() {
        add(Kind::Choice, [x + each * i as i32, y, each - 6, 32], SET + row * 10 + i, o, set[row] as usize == i);
    }
}

fn scenes(add: &mut impl FnMut(Kind, [i32; 4], usize, &str, bool), set: &Values, x: i32, y: i32) {
    for (i, o) in ROWS[SCENE].options.iter().enumerate() {
        add(Kind::Scene(i), [x + 104 * i as i32, y, 96, 80], SET + SCENE * 10 + i, o, set[SCENE] as usize == i);
    }
}

fn players(add: &mut impl FnMut(Kind, [i32; 4], usize, &str, bool), v: &View, x: i32, y: i32) {
    for (i, (name, state)) in v.players.iter().enumerate() {
        let y = y + 40 * i as i32;
        let (says, id, button) = match *state {
            ALLOWED => ("allowed", 0, ""),
            ASKING => ("answer macOS's question", 0, ""),
            REFUSED => ("not allowed", PRIVACY, "Open Settings"),
            ABSENT => ("not on this Mac", 0, ""),
            _ => ("not asked yet", ALLOW + i, "Allow"),
        };
        add(Kind::Text, [x, y + 6, 206, 22], 0, &format!("{name}: {says}"), false);
        if id > 0 {
            add(Kind::Button, [x + 210, y, 110, 32], id, button, false);
        }
    }
}

/// The picture on a room's button, 288 x 168.
pub fn scene(n: usize) -> Picture {
    let all: [&[u8]; 3] = [include_bytes!("../assets/tour/night.jpg"), include_bytes!("../assets/tour/morning.jpg"), include_bytes!("../assets/tour/bar.jpg")];
    picture(all[n % 3])
}

/// A record for the tour. Covers and words are our own.
pub fn record(n: usize) -> Track {
    let (title, jpg): (_, &[u8]) = [("Low Sun", &include_bytes!("../assets/tour/sun.jpg")[..]), ("Tide Table", include_bytes!("../assets/tour/tide.jpg")), ("Night Garden", include_bytes!("../assets/tour/garden.jpg"))][n % 3];
    let p = picture(jpg);
    let art = Art { size: p.w, rgb: p.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect() };
    let lines = ["Lower the needle, let the room go gold", "One more side before the night gets old", "Colours on the wall and nowhere to be", "Turn it over, play it back to me"];
    let words = (0..26).map(|i| format!("[{:02}:{:02}.00]{}\n", i * 8 / 60, i * 8 % 60, lines[i % 4])).collect();
    Track { title: title.into(), artist: "Tonearm".into(), words, art_id: 1 + (n % 3) as u64, art: Some(art), playing: true, position: Duration::from_secs(48), length: Duration::from_secs(210), ..Default::default() }
}

/// What the deck has to show for this page: the user's settings, plus an example line on the page about lyrics.
pub fn shown(set: &Values, page: Page) -> Values {
    let mut v = *set;
    if page == Page::Tour(WORDS_PAGE) && v[LYRICS] == 0 {
        v[LYRICS] = 1;
    }
    v[OWN] &= v[DESKTOP] & !page.touring() as u8;
    v
}

/// A fresh deck for the tour, with one record already on the pile.
pub fn start(set: &Values) -> Deck {
    let mut d = Deck::new(shown(set, Page::Tour(0)));
    d.lay(&record(2));
    d
}

/// Answers a click during the tour, when no player is asked anything.
pub fn pretend(d: &mut Deck, t: Touch, now: Duration, stage: &mut impl Stage) {
    match t {
        Touch::PlayPause => {
            let t = d.now_playing(now);
            d.play(Track { playing: !t.playing, ..t }, now, stage);
        }
        Touch::Next => d.play(record(d.track.art_id as usize), now, stage),
        Touch::Seek(done) => {
            if let Some(at) = d.moment(done) {
                d.seek(at, d.track.length, now);
                d.tick(now, stage);
            }
        }
        Touch::Lamp => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn views() -> Vec<View> {
        let mut all = vec![];
        for page in (0..PAGES).map(Page::Tour).chain([Page::Main, Page::Settings]) {
            for full in [false, true] {
                let mut set = load(|_| None);
                set[DESKTOP] = full as u8;
                all.push(View {
                    page,
                    set,
                    track: if full { record(0) } else { Track::default() },
                    notice: notice(UNKNOWN, false, None, !full),
                    login: full,
                    displays: vec![("A display".into(), true); 3],
                    players: if full { vec![("Spotify", REFUSED), ("Apple Music", UNKNOWN)] } else { vec![] },
                    spotify: (false, String::new()),
                });
            }
        }
        all
    }

    #[test]
    fn nothing_overlaps_or_sticks_out() {
        for v in views() {
            let all = page(&v);
            for (i, a) in all.iter().enumerate() {
                let [x, y, w, h] = a.at;
                assert!(x >= 0 && y >= 0 && x + w <= SIZE.0 && y + h <= SIZE.1, "{a:?}");
                for b in &all[i + 1..] {
                    let [p, q, r, s] = b.at;
                    assert!(x + w <= p || p + r <= x || y + h <= q || q + s <= y, "{:?}: {a:?} on {b:?}", v.page);
                }
                assert!(a.id == 0 || all[i + 1..].iter().all(|b| b.id != a.id), "{a:?} twice");
            }
        }
    }

    #[test]
    fn a_new_user_starts_with_everything_off() {
        let v = &views()[0];
        assert_eq!((v.set[DESKTOP], v.set[LYRICS]), (0, 0));
        let all = page(&View { page: Page::Tour(PAGES - 1), login: false, set: v.set, track: Track::default(), notice: None, displays: vec![], players: vec![], spotify: (false, String::new()) });
        assert!(all.iter().filter(|i| i.kind == Kind::Check).all(|i| !i.on));
    }

    #[test]
    fn strange_ids_change_nothing() {
        let mut set = load(|_| None);
        for id in [0, 7, 999, SET + 3, SET + 9 * 10, SET + LAMP_ON * 10 + 1, usize::MAX] {
            assert!(!choose(&mut set, id), "{id}");
        }
        assert_eq!(set, load(|_| None));
        assert!(choose(&mut set, SET + LYRICS * 10 + 2) && choose(&mut set, SET + DESKTOP * 10));
        assert_eq!((set[LYRICS], set[DESKTOP]), (2, 1));
    }
}
