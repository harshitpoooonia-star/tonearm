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

pub const SCENE: usize = 0;
pub const GLOW: usize = 1;
pub const LYRICS: usize = 2;
pub const LAMP_ON: usize = 3;
pub const PILE_ON: usize = 4;
pub const OWN: usize = 5;

pub type Values = [u8; ROWS.len()];

pub const ROWS: [Row; 6] = [
    Row { key: "Scene", label: "Room", options: &["Night", "Morning", "Listening bar"], default: 0, note: "" },
    Row { key: "AlbumLight", label: "Light from the cover", options: &["Off", "Soft", "Natural", "Vivid"], default: 2, note: "" },
    Row { key: "Lyrics", label: "Lyrics on the wall", options: &["Off", "One line", "With the next line"], default: 0, note: "Unless the player shares timed lyrics itself, sends title, artist and length of each track to lrclib.net." },
    Row { key: "Lamp", label: "Lamp", options: ON_OFF, default: 1, note: "" },
    Row { key: "Pile", label: "Pile up played records", options: ON_OFF, default: 1, note: "" },
    Row { key: "OwnWallpaper", label: "Keep my own wallpaper", options: ON_OFF, default: 0, note: "" },
];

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
        assert_eq!(v, [0, 2, 0, 0, 1, 0]);
    }
}
