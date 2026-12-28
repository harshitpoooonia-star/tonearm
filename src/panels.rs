//! The pages of what is the user's own. They sit in the panel beside the room, `PANEL_ROOM`.
use crate::deck::Track;
use crate::mine::*;
use crate::pages::*;
use crate::settings::*;

/// Left, top, right, bottom.
pub const PANEL_ROOM: [i32; 4] = [760, 112, 1040, 643];
const X: i32 = PANEL_ROOM[0];
const W: i32 = PANEL_ROOM[2] - X;

fn plural(n: u64, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub fn listen(l: &mut List, f: &Facts) {
    l.panel("Take your time");
    match f.side {
        None => {
            l.say(Kind::Heading, [X, 112, W, 22], "One side");
            l.say(Kind::Small, [X, 138, W, 54], "22 minutes, like one side of a record. The arm crosses once, and the music stops with the song.");
            l.say(Kind::Small, [X, 200, W, 18], "What is it for? You can leave this empty.");
            l.add(PURPOSE, Kind::Edit, [X, 220, W, 28], f.mine.purpose.clone(), 0);
            l.add(SIDE, Kind::Primary, [X, 258, W, 32], "Play side A", 0);
            l.say(Kind::Heading, [X, 308, W, 22], "Winding down");
            l.say(Kind::Small, [X, 334, W, 36], "Half an hour. The room gets darker, then the music stops.");
            l.add(EVENING, Kind::Button, [X, 378, W, 32], "Wind down", 0);
        }
        Some(s) => {
            let left = s.minutes(f.now);
            let (name, how) = match (s.letter, s.over) {
                (Some(l), None) => (format!("Side {l}"), "The music stops with the song that is on by then."),
                (None, None) => ("Winding down".into(), "The room gets darker, and the music stops with the last song."),
                (Some(l), Some(_)) => (format!("Side {l} is over"), "The needle is up. Turn the record over, or leave it at that."),
                (None, Some(_)) => ("Good night".into(), "The music has stopped. The room stays dark until you play something or press the button."),
            };
            l.say(Kind::Heading, [X, 112, W, 22], name);
            if s.over.is_none() {
                l.say(Kind::Body, [X, 140, W, 22], if left == 0 { "The last song".into() } else { format!("{} left", plural(left, "minute")) });
            }
            if !s.purpose.trim().is_empty() {
                l.say(Kind::Line, [X, 168, W, 20], s.purpose.trim());
            }
            l.say(Kind::Small, [X, 196, W, 54], how);
            let go_on = match (s.letter, s.over) {
                (Some(letter), Some(_)) => {
                    l.add(SIDE, Kind::Primary, [X, 258, W, 32], format!("Play side {}", after(Some(letter))), 0);
                    "That was enough"
                }
                (None, Some(_)) => "Bring the light back",
                _ => "Let the music go on",
            };
            l.add(CARRY_ON, Kind::Button, [X, 300, W, 32], go_on, 0);
        }
    }
    l.flip(DAYLIGHT, [X, 430, W, 28], f);
    l.say(Kind::Small, [X, 458, W, 36], ROWS[DAYLIGHT].note);
    l.say(Kind::Heading, [X, 504, W, 22], ROWS[WALL].label);
    l.add(choice(WALL, 0), Kind::Choice(WALL), [X, 530, W, 32], ROWS[WALL].label, f.set[WALL] as usize);
    if f.set[WALL] == OWN_WORDS {
        l.add(WORDS, Kind::Edit, [X, 572, W, 28], f.mine.words.clone(), 0);
    }
    l.say(Kind::Small, [X, 608, W, 34], ROWS[WALL].note);
}

pub fn sleeve(l: &mut List, f: &Facts) {
    l.panel("Sleeve notes");
    let (name, artist) = f.mine.back.as_ref().map_or(("", ""), |b| (&b.name, &b.artist));
    let (text, loved) = f.mine.written();
    l.say(Kind::Heading, [X, 112, W, 22], name);
    l.say(Kind::Line, [X, 136, W, 20], artist);
    l.add(NOTE, Kind::Note, [X, 166, W, 282], text, 0);
    l.say(Kind::Small, [X, 456, W, 54], "Here again whenever this record plays. Saved on this computer only, without the name of the record.");
    l.add(LOVE, Kind::Check, [X, 520, W, 28], "I love this record", loved as usize);
    l.say(Kind::Small, [X, 550, W, 36], "A loved sleeve shows the wear of being taken out often.");
}

pub fn diary(l: &mut List, f: &Facts) {
    l.panel("Listening diary");
    let m = f.mine;
    let sure = |id: usize, text: &'static str| if m.sure == id { "Yes, delete" } else { text };
    if f.set[DIARY] == 0 {
        l.say(Kind::Body, [X, 112, W, 84], "It's off, so nothing you play is written down. Switched on, it keeps what you played and when, and a line about each day.");
        l.say(Kind::Small, [X, 204, W, 54], "It stays in one file on this computer. Anyone who uses your account here could open it.");
        l.add(FLIP + DIARY, Kind::Primary, [X, 268, W, 32], "Switch the diary on", 0);
        if m.kept() {
            l.say(Kind::Heading, [X, 324, W, 22], "From before");
            l.say(Kind::Small, [X, 350, W, 36], "What was written down until now is still there. Keep it, or delete all of it.");
            l.add(FORGET_ALL, Kind::Button, [X, 396, W, 32], sure(FORGET_ALL, "Delete what was saved"), 0);
        }
        return;
    }
    let plays = m.plays.as_deref().unwrap_or_default();
    let (songs, seconds) = plays.iter().filter(|p| p.day() == m.day).fold((0, 0), |(n, s), p| (n + 1, s + p.seconds));
    l.say(Kind::Heading, [X, 112, W, 22], date(m.day));
    l.say(Kind::Small, [X, 138, W, 18], if songs == 0 { "Nothing yet. Songs count after 30 s.".into() } else { format!("{}, {}", plural(songs, "song"), if seconds < 5400 { plural(seconds.div_ceil(60), "minute") } else { format!("{:.1} hours", seconds as f64 / 3600.0) }) });
    for (id, text, x) in [(EARLIER, "Earlier", X), (LATER, "Later", X + 144)] {
        l.add(id, Kind::Button, [x, 164, 136, 32], text, 0).live = m.next_day(id == LATER, f.today).is_some();
    }
    let rows = rows(plays, m.day);
    // shortcut: the last ten of a day, a list that scrolls when someone misses the rest
    let hidden = rows.len().saturating_sub(10);
    for (i, (time, what)) in rows[hidden..].iter().enumerate() {
        let y = 208 + i as i32 * 24;
        l.say(Kind::Small, [X, y, 40, 20], time.clone());
        l.say(Kind::Line, [X + 44, y, W - 44, 20], what.clone());
    }
    if hidden > 0 {
        l.say(Kind::Small, [X, 450, W, 18], format!("and {} before that", plural(hidden as u64, "record")));
    }
    l.say(Kind::Small, [X, 478, W, 18], "A line about this day");
    l.add(DAY_LINE, Kind::Note, [X, 498, W, 72], m.line(), 0);
    let some = songs > 0 || !m.line().trim().is_empty();
    l.add(FORGET_DAY, Kind::Button, [X, 584, 136, 32], sure(FORGET_DAY, "Delete this day"), 0).live = some;
    l.add(FORGET_ALL, Kind::Button, [X + 144, 584, 136, 32], sure(FORGET_ALL, "Delete all"), 0).live = m.kept();
}

/// Whether there is a record whose sleeve can be turned over.
pub fn has_sleeve(t: &Track) -> bool {
    record(t).is_some()
}
