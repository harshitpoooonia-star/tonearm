//! The pages of what is the user's own, in the panel beside the room.
use crate::mine::*;
use crate::pages::*;
use crate::settings::*;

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
            c.heading(l, "Winding down");
            l.say(Kind::Small, [X, 312, W, 32], "Half an hour. The room gets darker, then the music stops.");
            l.add(EVENING, Kind::Button, [X, 352, W, 32], "Wind Down", 0);
        }
        Some(s) => {
            let left = s.minutes(f.now);
            let (name, how) = match (s.letter, s.over) {
                (Some(l), None) => (format!("Side {l}"), "The arm crosses the record once. The music stops with the song that is on by then."),
                (None, None) => ("Winding down".into(), "The room gets darker, and the music stops with the last song."),
                (Some(l), Some(_)) => (format!("Side {l} is over"), "The needle is up. Turn the record over, or leave it at that."),
                (None, Some(_)) => ("Good night".into(), "The music has stopped. The room stays dark until you play something."),
            };
            l.say(Kind::Title, [X, 116, W, 28], name);
            if s.over.is_none() {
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
                (_, Some(_)) => "Bring the Light Back",
                _ => "Let the Music Go On",
            };
            l.add(CARRY_ON, Kind::Button, [X, if s.over.is_some() && s.letter.is_some() { 276 } else { 236 }, W, 32], go_on, 0);
        }
    }
    c.y = 404;
    c.group(l, 1);
    c.flip(l, DAYLIGHT, f);
    c.note(l, 2, ROWS[DAYLIGHT].note);
    c.y = 500;
    c.heading(l, ROWS[WALL].label);
    l.add(choice(WALL, 0), Kind::Choice(WALL), [X, 524, W, 30], ROWS[WALL].label, f.set[WALL] as usize);
    let mut y = 562;
    if f.set[WALL] == OWN_WORDS {
        l.add(WORDS, Kind::Edit, [X, y, W, 28], f.mine.words.clone(), 0).name = "Your words for the wall";
        y += 36;
    }
    l.say(Kind::Small, [X, y, W, 16], ROWS[WALL].note);
}

pub fn sleeve(l: &mut List, f: &Facts) {
    l.panel("Sleeve Notes");
    let (name, artist) = f.mine.back.as_ref().map_or(("", ""), |b| (&b.name, &b.artist));
    let (text, loved) = f.mine.written();
    l.say(Kind::Track, [X, Y, W, 18], name);
    l.say(Kind::Line, [X, 136, W, 16], artist);
    l.add(NOTE, Kind::Note, [X, 164, W, 300], text, 0).name = "Notes about this record";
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
        l.say(Kind::Body, [X, Y, W, 72], "It's off, so nothing you play is written down. Switched on, it keeps what you played and when, and a line about each day.");
        l.say(Kind::Small, [X, 196, W, 48], "It stays in one file on this computer. Anyone who uses your account here could open it.");
        l.add(FLIP + DIARY, Kind::Primary, [X, 248, W, 32], "Switch the Diary On", 0);
        if m.kept() {
            l.say(Kind::Heading, [X, 328, W, 18], "From before");
            l.say(Kind::Small, [X, 350, W, 32], "What was written down is still there. Keep it, or delete all of it.");
            l.add(FORGET_ALL, Kind::Button, [X, 392, W, 32], sure(FORGET_ALL, "Delete What Was Saved"), 0);
        }
        return;
    }
    let plays = m.plays.as_deref().unwrap_or_default();
    let (songs, seconds) = plays.iter().filter(|p| p.day() == m.day).fold((0, 0), |(n, s), p| (n + 1, s + p.seconds));
    l.say(Kind::Heading, [X, Y, W - 80, 18], date(m.day));
    let time = if seconds < 5400 { plural(seconds.div_ceil(60), "minute") } else { format!("{:.1} hours", seconds as f64 / 3600.0) };
    l.say(Kind::Small, [X, 136, W - 80, 16], if songs == 0 { "Nothing written down".into() } else { format!("{}, {time}", plural(songs, "song")) });
    for (id, sym, text, x) in [(EARLIER, Sym::Back, "Earlier Day", X + W - 68), (LATER, Sym::Forward, "Later Day", X + W - 32)] {
        l.symbol(id, sym, [x, 118, 32, 32], text, false).live = m.next_day(id == LATER, f.today).is_some();
    }
    let rows = rows(plays, m.day);
    // shortcut: the last twelve of a day, a list that scrolls when someone misses the rest
    let hidden = rows.len().saturating_sub(12);
    for (i, (time, what)) in rows[hidden..].iter().enumerate() {
        let y = 168 + i as i32 * 23;
        l.say(Kind::Small, [X, y, 40, 16], time.clone());
        l.say(Kind::Line, [X + 46, y, W - 46, 16], what.clone());
    }
    if songs == 0 {
        l.say(Kind::Small, [X, 168, W, 32], "A song counts once it has played for half a minute.");
    } else if hidden > 0 {
        l.say(Kind::Small, [X, 446, W, 16], format!("and {} before that", plural(hidden as u64, "record")));
    }
    l.say(Kind::Heading, [X, 474, W, 18], "A line about this day");
    l.add(DAY_LINE, Kind::Note, [X, 498, W, 88], m.line(), 0).name = "A line about this day";
    let some = songs > 0 || !m.line().trim().is_empty();
    l.add(FORGET_DAY, Kind::Button, [X, 600, 136, 32], sure(FORGET_DAY, "Delete This Day"), 0).live = some;
    l.add(FORGET_ALL, Kind::Button, [X + 144, 600, 136, 32], sure(FORGET_ALL, "Delete All"), 0).live = m.kept();
}
