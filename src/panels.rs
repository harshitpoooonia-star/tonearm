//! The pages of what is the user's own, in the panel beside the room.
use crate::mine::*;
use crate::pages::*;
use crate::settings::*;
use crate::shelf::{self, hours};
use std::time::Duration;

const X: i32 = PANEL_IN[0];
const Y: i32 = PANEL_IN[1];
const W: i32 = PANEL_IN[2];

fn plural(n: u64, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub fn listen(l: &mut List, f: &Facts) {
    l.panel("Take Your Time");
    let mut c = Column { x: X, y: Y, w: W };
    match f.side {
        None => {
            c.heading(l, "One side");
            l.say(Kind::Small, [X, 140, W, 32], "22 minutes of music, like one side of a record. Then it stops.");
            l.say(Kind::Small, [X, 180, W, 16], "What is it for? You can leave this empty.");
            l.add(PURPOSE, Kind::Edit, [X, 200, W, 28], f.mine.purpose.clone(), 0).name = "What is it for?";
            l.add(SIDE, Kind::Primary, [X, 236, W, 32], "Play Side A", 0);
            c.y = 288;
            c.heading(l, "One album");
            l.say(Kind::Small, [X, 312, W, 32], "Everything goes dark but the record. No skipping until the album ends.");
            l.add(ALBUM, Kind::Button, [X, 352, W, 32], "Listen in the Dark", 0);
            c.y = 404;
            c.heading(l, "Winding down");
            l.say(Kind::Small, [X, 428, W, 32], "Half an hour. The room gets darker, then the music stops.");
            l.add(EVENING, Kind::Button, [X, 468, W, 32], "Wind Down", 0);
        }
        Some(s) => {
            let left = s.minutes(f.now);
            let album = s.album.as_deref();
            let (name, how) = match (s.letter, s.over) {
                (_, None) if album.is_some() => ("Only the record".into(), "It plays to the end of the album, then the music stops and the light comes back."),
                (_, Some(_)) if album.is_some() => ("The record is over".into(), "The music has stopped and the light is back."),
                (Some(l), None) => (format!("Side {l}"), "The arm crosses the record once. The music stops with the song that is on by then."),
                (None, None) => ("Winding down".into(), "The room gets darker, and the music stops with the last song."),
                (Some(l), Some(_)) => (format!("Side {l} is over"), "The needle is up. Turn the record over, or leave it at that."),
                (None, Some(_)) => ("Good night".into(), "The music has stopped. The room stays dark until you play something."),
            };
            l.say(Kind::Title, [X, 116, W, 28], name);
            if let Some(a) = album {
                l.say(Kind::Line, [X, 148, W, 16], a);
            } else if s.over.is_none() {
                l.say(Kind::Body, [X, 148, W, 18], if left == 0 { "The last song".into() } else { format!("{} left", plural(left, "minute")) });
            }
            if !s.purpose.trim().is_empty() {
                l.say(Kind::Line, [X, 170, W, 16], s.purpose.trim());
            }
            l.say(Kind::Small, [X, 192, W, 32], how);
            let go_on = match (s.letter, s.over) {
                (letter, Some(_)) if letter.is_some() => {
                    l.add(SIDE, Kind::Primary, [X, 236, W, 32], format!("Play Side {}", after(letter)), 0);
                    "That Was Enough"
                }
                (_, Some(_)) if album.is_some() => "Done",
                (_, Some(_)) => "Bring the Light Back",
                _ => "Let the Music Go On",
            };
            l.add(CARRY_ON, Kind::Button, [X, if s.over.is_some() && s.letter.is_some() { 276 } else { 236 }, W, 32], go_on, 0);
        }
    }
    c.y = 528;
    c.group(l, 1);
    c.flip(l, DAYLIGHT, f);
    c.note(l, 2, ROWS[DAYLIGHT].note);
}

/// What stands on the desk and hangs on the wall.
pub fn things(l: &mut List, f: &Facts) {
    l.panel("Your Things");
    let mut c = Column { x: X, y: Y, w: W };
    for place in PLACES {
        c.wide(l, place, f);
    }
    c.group(l, 1);
    let [x, y, w, h] = c.row();
    let hangs = f.mine.photo.is_some();
    l.say(Kind::Body, [x, y + 5, if hangs { 60 } else { 130 }, 18], if hangs { "Photo" } else { "Photo on the wall" });
    if hangs {
        l.add(NO_PHOTO, Kind::Button, [x + w - 184, y, 92, h], "Take Down", 0);
    }
    l.add(PHOTO, Kind::Button, [x + w - 86, y, 86, h], "Choose…", 0).name = "Choose a photo for the wall";
    c.y += 16;
    c.wide(l, WALL, f);
    if f.set[WALL] == OWN_WORDS {
        l.add(WORDS, Kind::Edit, [X, c.y - 8, W, 28], f.mine.words.clone(), 0).name = "Your words for the wall";
        c.y += 28;
    }
    l.say(Kind::Small, [X, c.y - 6, W, 16], ROWS[WALL].note);
    c.y += 22;
    c.wide(l, LETTERING, f);
}

pub fn sleeve(l: &mut List, f: &Facts) {
    l.panel("Sleeve Notes");
    let (name, artist) = f.mine.back.as_ref().map_or(("", ""), |b| (&b.name, &b.artist));
    let (text, loved) = f.mine.written();
    l.say(Kind::Track, [X, Y, W, 18], name);
    l.say(Kind::Line, [X, 136, W, 16], artist);
    // the lines on the record as buttons too, for whoever can't click the record itself
    let marks = if f.mine.back.as_ref().map(|b| b.key) == record(f.track) { f.mine.lines(f.track) } else { &[] };
    let rows = marks.len().div_ceil(4) as i32;
    let tall = if rows > 0 { 268 - rows * 34 } else { 300 };
    l.add(NOTE, Kind::Note, [X, 164, W, tall], text, 0).name = "Notes about this record";
    if rows > 0 {
        l.say(Kind::Heading, [X, 176 + tall, W, 18], "Moments in this song");
        for (i, m) in marks.iter().enumerate() {
            let at = [X + i as i32 % 4 * 71, 200 + tall + i as i32 / 4 * 34, 67, 28];
            l.add(LINE + i, Kind::Button, at, minutes(Duration::from_millis(*m)), 0).live = f.side.is_none_or(|s| s.over.is_some());
        }
    }
    let mut c = Column { x: X, y: 464, w: W };
    c.note(l, 3, "Here again whenever this record plays. Saved on this computer only, without the name of the record.");
    c.y += 14;
    c.group(l, 1);
    l.add(LOVE, Kind::Check, c.row(), "I love this record", loved as usize);
    c.note(l, 2, "A loved sleeve shows the wear of being taken out often.");
}

pub fn diary(l: &mut List, f: &Facts) {
    l.panel("Listening Diary");
    let m = f.mine;
    let sure = |id: usize, text: &'static str| if m.sure == id { "Yes, Delete" } else { text };
    if f.set[DIARY] == 0 {
        l.say(Kind::Body, [X, Y, W, 72], "It's off, so nothing you play is written down. Switched on, it keeps what you played and when, small copies of the covers, and a line about each day.");
        l.say(Kind::Small, [X, 196, W, 48], "It stays in one folder on this computer. Anyone who uses your account here could open it.");
        l.add(FLIP + DIARY, Kind::Primary, [X, 248, W, 32], "Switch the Diary On", 0);
        if m.kept() {
            l.say(Kind::Heading, [X, 328, W, 18], "From before");
            l.say(Kind::Small, [X, 350, W, 32], "What was written down is still there. Keep it, or delete all of it.");
            l.add(FORGET_ALL, Kind::Button, [X, 392, W, 32], sure(FORGET_ALL, "Delete What Was Saved"), 0);
        }
        return;
    }
    l.add(choice(BOOK, 0), Kind::Choice(BOOK), [X, Y, W, 30], ROWS[BOOK].label, f.set[BOOK] as usize);
    match f.set[BOOK] {
        CRATE => return records(l, f),
        YEAR => return year(l, f),
        LETTER => return letter(l, f),
        _ => {}
    }
    let plays = m.plays.as_deref().unwrap_or_default();
    let (songs, seconds) = plays.iter().filter(|p| p.day() == m.day).fold((0, 0), |(n, s), p| (n + 1, s + p.seconds));
    head(l, f, date(m.day), if songs == 0 { "Nothing written down".into() } else { format!("{}, {}", plural(songs, "song"), hours(seconds)) }, ["Earlier Day", "Later Day"]);
    let rows = rows(plays, m.day);
    // shortcut: the last ten of a day, a list that scrolls when someone misses the rest
    let hidden = rows.len().saturating_sub(10);
    for (i, (time, what)) in rows[hidden..].iter().enumerate() {
        let y = 210 + i as i32 * 23;
        l.say(Kind::Small, [X, y, 40, 16], time.clone());
        l.say(Kind::Line, [X + 46, y, W - 46, 16], what.clone());
    }
    if songs == 0 {
        l.say(Kind::Small, [X, 210, W, 32], "A song counts once it has played for half a minute.");
    } else if hidden > 0 {
        l.say(Kind::Small, [X, 444, W, 16], format!("and {} before that", plural(hidden as u64, "record")));
    }
    l.say(Kind::Heading, [X, 474, W, 18], "A line about this day");
    l.add(DAY_LINE, Kind::Note, [X, 498, W, 88], m.line(), 0).name = "A line about this day";
    let some = songs > 0 || !m.line().trim().is_empty();
    l.add(FORGET_DAY, Kind::Button, [X, 600, 136, 32], sure(FORGET_DAY, "Delete This Day"), 0).live = some;
    l.add(FORGET_ALL, Kind::Button, [X + 144, 600, 136, 32], sure(FORGET_ALL, "Delete All"), 0).live = m.kept();
}

/// What the open part of the diary is about, and the way to the one before and after it.
fn head(l: &mut List, f: &Facts, title: String, about: String, turn: [&str; 2]) {
    l.say(Kind::Heading, [X, 158, W - 80, 18], title);
    l.say(Kind::Small, [X, 178, W - 80, 16], about);
    arrows(l, 160, turn, [false, true].map(|later| f.mine.next_day(later, f.set[BOOK], f.today).is_some()));
}

fn arrows(l: &mut List, y: i32, turn: [&str; 2], live: [bool; 2]) {
    l.symbol(EARLIER, Sym::Back, [X + W - 68, y, 32, 32], turn[0], false).live = live[0];
    l.symbol(LATER, Sym::Forward, [X + W - 32, y, 32, 32], turn[1], false).live = live[1];
}

fn short(day: u64) -> String {
    let d = date(day);
    format!("{} {}", d.split_once(", ").map_or(&*d, |d| d.1), crate::log::civil(day).0)
}

fn cover(l: &mut List, f: &Facts, n: usize, at: [i32; 4], d: &shelf::Disc) {
    f.mine.picture(d.key);
    let text = if d.artist.is_empty() { d.name.clone() } else { format!("{}, {}", d.name, d.artist) };
    l.add(TAKE + n, Kind::Image(d.key), at, text, (f.mine.chosen == Some(d.key)) as usize);
}

fn records(l: &mut List, f: &Facts) {
    let m = f.mine;
    l.add(choice(ORDER, 0), Kind::Choice(ORDER), [X, 154, W, 28], ROWS[ORDER].label, f.set[ORDER] as usize);
    let (all, leaf) = m.sorted(f.set[ORDER], f.today);
    if all.is_empty() {
        let why = if m.discs.as_ref().is_some_and(|d| !d.is_empty()) {
            "Nothing has gathered dust. A record you played on three days or more turns up here after two months without it."
        } else {
            "The crate is still empty. A record arrives once one of its songs has played for half a minute."
        };
        return l.say(Kind::Body, [X, 206, W, 72], why);
    }
    for (i, d) in all.iter().skip(leaf * NINE).take(NINE).enumerate() {
        let n = i as i32;
        cover(l, f, i, [X + n % 3 * 96, 196 + n / 3 * 96, 88, 88], d);
    }
    let from = leaf * NINE + 1;
    l.say(Kind::Small, [X, 490, W - 80, 16], if all.len() <= NINE { plural(all.len() as u64, "record") } else { format!("{from} to {} of {} records", (from + NINE - 1).min(all.len()), all.len()) });
    arrows(l, 482, ["Previous Page", "Next Page"], [leaf > 0, (leaf + 1) * NINE < all.len()]);
    let Some(d) = m.out() else {
        return l.say(Kind::Small, [X, 526, W, 48], "Take one out. It stands in the room in its own light, and whatever is playing plays on.");
    };
    l.say(Kind::Track, [X, 520, W, 18], d.name.clone());
    l.say(Kind::Line, [X, 539, W, 16], d.artist.clone());
    l.say(Kind::Line, [X, 558, W, 16], if d.days == 1 { format!("Once, on {}", short(d.last)) } else { format!("On {} days, last on {}", d.days, short(d.last)) });
    l.say(Kind::Small, [X, 582, W, 16], "Look for it in");
    l.add(FIND_SPOTIFY, Kind::Button, [X, 602, 136, 32], "Spotify", 0).name = "Look for it in Spotify";
    l.add(FIND_APPLE, Kind::Button, [X + 144, 602, 136, 32], "Apple Music", 0).name = "Look for it in Apple Music";
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn year(l: &mut List, f: &Facts) {
    let (m, y) = (f.mine, crate::log::civil(f.mine.day).0);
    let colours = m.colours();
    head(l, f, y.to_string(), format!("{} with music", plural(colours.range(m.span(YEAR)).count() as u64, "day")), ["Earlier Year", "Later Year"]);
    for (i, name) in MONTHS.iter().enumerate() {
        let days = shelf::month(y, i as u64 + 1);
        let (n, w) = (i as i32, shelf::MONTH.0);
        let (left, top) = (X + n % 3 * (w + 14), 206 + n / 3 * 99);
        l.say(Kind::Small, [left, top, w, 16], *name);
        let songs = plural(colours.range(days.clone()).count() as u64, "day");
        let picture = shelf::calendar(days.clone(), colours, f.today);
        l.add(MONTH + i, Kind::Image(picture), [left, top + 18, w, shelf::MONTH.1], format!("{name}: {songs} with music"), PLAIN).live = days.start <= f.today;
    }
    l.say(Kind::Small, [X, 604, W, 32], "A day has the colour of the record that played longest. Open a month to read its letter.");
}

/// How many lines these words take, rather one too many: the list is made before anyone has drawn a letter.
fn lines(text: &str, wide: f32) -> i32 {
    let of = |c: char| match c {
        'i' | 'j' | 'l' | 't' | 'f' | 'r' | 'I' | '.' | ',' | ':' | ' ' | '\'' | '(' | ')' => 4.6,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '…' => 13.0,
        'A'..='Z' | '&' => 10.0,
        c if c > '\u{2E80}' => 14.0,
        _ => 8.1,
    };
    let (mut n, mut x) = (1, 0.0);
    for word in text.split(' ') {
        let w: f32 = word.chars().map(of).sum();
        if x > 0.0 && x + w > wide {
            (n, x) = (n + 1, 0.0);
        }
        n += (w / wide) as i32; // a word longer than a line
        x += w + 4.6;
    }
    n
}

fn letter(l: &mut List, f: &Facts) {
    let m = f.mine;
    let (y, month, _) = crate::log::civil(m.day);
    let (top, text) = m.letter(f.today);
    head(l, f, format!("{} {y}", MONTHS[month as usize - 1]), "A letter from your diary".into(), ["Earlier Month", "Later Month"]);
    for (i, d) in top.iter().enumerate() {
        cover(l, f, i, [X + i as i32 * 96, 208, 88, 88], d);
    }
    let mut y = if top.is_empty() { 208 } else { 312 };
    for t in text {
        let h = lines(t, W as f32) * 18;
        if y + h > Y + 527 {
            break; // the most telling come first
        }
        l.say(Kind::Body, [X, y, W, h], t.clone());
        y += h + 9;
    }
}

/// Songs in an order, a title and someone to give them to. The sleeve stands in the room.
pub fn tape(l: &mut List, f: &Facts) {
    let t = &f.mine.tape;
    l.panel("Mixtape");
    l.say(Kind::Small, [X, Y, 160, 16], "Title");
    l.add(TAPE_TITLE, Kind::Edit, [X, 134, 164, 28], t.title.clone(), 0).name = "Title of the mixtape";
    l.say(Kind::Small, [X + 176, Y, 104, 16], "For");
    l.add(TAPE_FOR, Kind::Edit, [X + 176, 134, 104, 28], t.to.clone(), 0).name = "Who it is for";
    if t.songs.is_empty() {
        l.say(Kind::Small, [X, 176, W, 64], "Play a song and add it, then the next one. Ten songs fit. The sleeve is painted from the colours of their covers.");
    }
    for (i, s) in t.songs.iter().enumerate() {
        let y = 174 + i as i32 * 27;
        l.say(Kind::Line, [X, y + 5, 212, 16], if s.artist.trim().is_empty() { s.title.clone() } else { format!("{}, {}", s.title, s.artist) });
        if i > 0 {
            l.symbol(UP + i, Sym::Up, [X + 220, y, 28, 26], "Move Up", false);
        }
        l.symbol(DROP + i, Sym::Close, [X + 252, y, 28, 26], "Take Off", false);
    }
    l.add(ADD_SONG, Kind::Primary, [X, 456, W, 32], "Add This Song", 0).live = t.takes(f.track);
    let mut c = Column { x: X, y: 502, w: W };
    c.wide(l, DESIGN, f);
    l.say(Kind::Small, [X, 566, W, 16], if t.songs.is_empty() { "Saved on this computer only.".into() } else { format!("{}. Saved here only.", t.long()) });
    let sure = f.mine.sure == NEW_TAPE;
    l.add(SAVE_TAPE, Kind::Button, [X, 600, 164, 32], "Save as Picture…", 0).live = !t.songs.is_empty();
    l.add(NEW_TAPE, Kind::Button, [X + 176, 600, 104, 32], if sure { "Yes, Clear" } else { "Start Over" }, 0).live = *t != Default::default();
}
