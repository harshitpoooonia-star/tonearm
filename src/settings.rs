//! Every setting, once. The settings windows, the web preview and the saved values are all built from this table.
pub struct Row {
    /// Name it is saved under.
    pub key: &'static str,
    pub label: &'static str,
    /// Exactly `ON_OFF` for a checkbox, anything else for a list.
    pub options: &'static [&'static str],
    pub default: u8,
    pub note: &'static str,
}

pub const ON_OFF: &[&str] = &["Off", "On"];

const THINGS: &[&str] = &["Empty", "Plant", "Mug", "Books", "Camera"];

pub const SCENE: usize = 0;
pub const GLOW: usize = 1;
pub const LYRICS: usize = 2;
pub const LAMP_ON: usize = 3;
pub const PILE_ON: usize = 4;
pub const OWN: usize = 5;
/// From here on the web preview leaves them out.
pub const DESKTOP: usize = 6;
pub const UPDATES: usize = 7;
pub const DAYLIGHT: usize = 8;
pub const WALL: usize = 9;
/// Whether what was played may be written down. Off until the user says so.
pub const DIARY: usize = 10;
/// Which record player stands in the room.
pub const PLAYER: usize = 11;
/// How the words on the wall are written.
pub const LETTERING: usize = 12;
/// How near the desktop looks at the room.
pub const FRAMING: usize = 13;
/// How large the things stand over the user's own wallpaper.
pub const THEIR_SIZE: usize = 14;
/// Snow in front of everything, down to the taskbar or the Dock.
pub const SNOW: usize = 15;
/// What the diary is open at.
pub const BOOK: usize = 16;
pub const CRATE: u8 = 1;
pub const YEAR: u8 = 2;
pub const LETTER: u8 = 3;
/// How the crate is sorted. `shelf` has the options.
pub const ORDER: usize = 17;
/// What stands on the desk: on the left, in front of the sleeve, in front of the player. The options of all three are
/// nothing and the things of `scene::THINGS`.
pub const PLACES: [usize; 3] = [18, 19, 20];
/// How the sleeve of a mixtape is painted. `tape` has the options.
pub const DESIGN: usize = 21;
/// Music videos that play in the browser, on the sleeve. `tube` knows how.
pub const FILM: usize = 22;
/// The options of `LETTERING` that the drawing knows more about than a typeface.
pub const HANDWRITTEN: u8 = 1;
pub const NEON: u8 = 2;
pub const PRINT: u8 = 3;
/// The options of `WALL` that put something there.
pub const OWN_WORDS: u8 = 1;
pub const QUESTIONS: u8 = 2;

pub type Values = [u8; ROWS.len()];

pub const ROWS: [Row; 23] = [
    Row { key: "Scene", label: "Room", options: &["Night", "Morning", "Listening bar"], default: 0, note: "" },
    Row { key: "AlbumLight", label: "Light from the cover", options: &["Off", "Soft", "Natural", "Vivid"], default: 2, note: "" },
    Row { key: "Lyrics", label: "Lyrics on the wall", options: &["Off", "One line", "Two lines"], default: 0, note: "To find lyrics, sends title, artist and length of each track to lrclib.net, unless the player has them itself." },
    Row { key: "Lamp", label: "Lamp", options: ON_OFF, default: 1, note: "" },
    Row { key: "Pile", label: "Pile up played records", options: ON_OFF, default: 1, note: "" },
    Row { key: "OwnWallpaper", label: "Keep my wallpaper behind it", options: ON_OFF, default: 0, note: "" },
    // a new name, so whoever had the room on the desktop by default is asked first
    Row { key: "Desktop", label: "Turntable on my desktop", options: ON_OFF, default: 0, note: "" },
    Row { key: "Updates", label: "Look for new versions when Tonearm starts", options: ON_OFF, default: 1, note: "" },
    Row { key: "DayLight", label: "The room follows my day", options: ON_OFF, default: 0, note: "Morning light in the morning, dusk at dusk, by your computer's clock." },
    Row { key: "Wall", label: "Words on the wall", options: &["Empty", "My words", "A question"], default: 0, note: "Lyrics come first. Each song has its question." },
    Row { key: "Diary", label: "Keep a listening diary", options: ON_OFF, default: 0, note: "Writes down what you play and when, on this computer only. While it's off, nothing is written down." },
    Row { key: "Player", label: "Record player", options: &["Classic", "Horn", "Glass", "Upright", "Club", "Suitcase"], default: 0, note: "" },
    Row { key: "Lettering", label: "Lettering on the wall", options: &["Clean", "Chalk", "Neon", "Print"], default: 0, note: "" },
    Row { key: "Framing", label: "View of the room", options: &["Whole room", "Closer", "Close-up"], default: 0, note: "" },
    Row { key: "Size", label: "Size on the desktop", options: &["Full", "Medium", "Small"], default: 0, note: "" },
    Row { key: "Snow", label: if cfg!(target_os = "macos") { "Snow around the Dock" } else { "Snow on the taskbar" }, options: ON_OFF, default: 0, note: "Falls while music plays and settles. Brush it away with the pointer." },
    Row { key: "Book", label: "What to look at", options: &["Days", "Crate", "Year", "Letter"], default: 0, note: "" },
    Row { key: "Order", label: "Sort the crate by", options: &["Latest", "Often", "Colour", "Dusty"], default: 0, note: "" },
    Row { key: "PlaceLeft", label: "Left on the desk", options: THINGS, default: 0, note: "" },
    Row { key: "PlaceMiddle", label: "In front of the sleeve", options: THINGS, default: 0, note: "" },
    Row { key: "PlaceFront", label: "In front of the player", options: THINGS, default: 0, note: "" },
    Row { key: "Design", label: "Sleeve", options: &["Rings", "Brush", "Hills"], default: 0, note: "" },
    Row { key: "Film", label: "Music videos on the sleeve", options: ON_OFF, default: 0, note: "When your browser plays a song on YouTube, its video plays here too, in YouTube's own player. The sound stays in the browser." },
];

/// Saved once the introduction has been finished or skipped.
pub const TOURED: &str = "Toured";

/// The one thing worth telling the user right now, and the button that helps.
pub fn notice(refused: bool, broke: bool, update: Option<&str>, silent: bool) -> Option<(String, &'static str)> {
    if refused {
        Some(("macOS isn't letting Tonearm see your player. Switch it on under Tonearm in Privacy & Security > Automation.".into(), "Privacy Settings"))
    } else if let Some(v) = update {
        Some((format!("Tonearm {v} is available. You have {}.", env!("CARGO_PKG_VERSION")), "Download Page"))
    } else if broke {
        Some(("Tonearm didn't close properly last time. If it keeps happening, send the log file.".into(), "Open Log Folder"))
    } else {
        silent.then(|| (if cfg!(windows) { "No music yet. Start a song in Spotify, Apple Music, a browser or any other player." } else { "No music yet. Start a song in Spotify or Apple Music." }.into(), "Open Spotify"))
    }
}

pub const PAGE: &str = "https://github.com/harshitpoooonia-star/tonearm";
pub const LATEST: &str = "https://github.com/harshitpoooonia-star/tonearm/raw/downloads/version.txt";

/// The version in the answer, if it is one and newer than this.
pub fn newer(answer: &str) -> Option<String> {
    let parts = |v: &str| v.split('.').map(|p| p.parse::<u16>().ok()).collect::<Option<Vec<_>>>().filter(|p| p.len() == 3);
    let v = answer.trim();
    (parts(v)? > parts(env!("CARGO_PKG_VERSION"))?).then(|| v.into())
}

/// Saved values, with anything missing or out of range back at its default.
pub fn load(saved: impl Fn(&str) -> Option<u8>) -> Values {
    ROWS.each_ref().map(|r| saved(r.key).filter(|v| (*v as usize) < r.options.len()).unwrap_or(r.default))
}

#[cfg(test)]
mod tests {
    #[test]
    fn bad_saved_values_fall_back() {
        let v = super::load(|k| match k {
            "Scene" => Some(9),
            "Lamp" => Some(0),
            _ => None,
        });
        assert_eq!(v, [0, 2, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn only_a_newer_version_is_news() {
        assert_eq!(super::newer("999.0.0\n").as_deref(), Some("999.0.0"));
        for old in [env!("CARGO_PKG_VERSION"), "0.0.9", "", "<html>404</html>", "9.9", "99999999.0.0"] {
            assert_eq!(super::newer(old), None, "{old}");
        }
    }
}
