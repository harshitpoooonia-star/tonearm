//! Synced lyrics: where to ask, and which line is on.
use crate::deck::Track;
use crate::scene::LYRIC_SIZE;
use std::time::Duration;

pub type Lines = Vec<(Duration, String)>;

pub(crate) fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The lookup for a track at lrclib.net, a free service that needs no account.
pub fn url(t: &Track) -> String {
    let mut u = format!("https://lrclib.net/api/get?artist_name={}&track_name={}", enc(&t.artist), enc(&t.title));
    if !t.length.is_zero() {
        u += &format!("&duration={}", t.length.as_secs_f64().round());
    }
    u
}

/// The same song in any length, for when the service has nothing within two seconds of the player's.
pub fn wider(t: &Track) -> String {
    format!("https://lrclib.net/api/search?artist_name={}&track_name={}", enc(&t.artist), enc(&t.title))
}

/// Takes the synced lyrics out of the service's answer, of the recording nearest in length; empty when it has none.
pub fn synced(json: &str, length: Duration) -> String {
    /// Seconds. With more between them it is another version, sung at other times.
    const NEAR: f64 = 10.0;
    let off = |r: &str| {
        let theirs = r.split_once("\"duration\":").and_then(|d| d.1.split([',', '}']).next()?.trim().parse::<f64>().ok());
        theirs.filter(|_| !length.is_zero()).map_or(0.0, |d| (d - length.as_secs_f64()).abs())
    };
    // quotes inside words are escaped, so this can only be where a recording begins
    let all = json.split("{\"id\":").map(|r| (off(r), field(r, "syncedLyrics")));
    all.filter(|r| r.0 <= NEAR && !r.1.is_empty()).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(String::new(), |r| r.1)
}

/// The first text value under this name, or nothing.
pub(crate) fn field(json: &str, key: &str) -> String {
    let key = format!("\"{key}\"");
    // Quotes inside other values are escaped, so a key with a colon after it can only be the field itself.
    let value = |(at, k): (usize, &str)| json[at + k.len()..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"');
    let Some(rest) = json.match_indices(&key).find_map(value) else { return String::new() };
    let mut c = rest.chars();
    let mut out: Vec<u16> = vec![];
    while let Some(ch) = c.next().filter(|c| *c != '"') {
        let ch = if ch != '\\' {
            ch
        } else {
            match c.next() {
                Some('n') => '\n',
                Some('u') => {
                    let hex: String = c.by_ref().take(4).collect();
                    out.push(u16::from_str_radix(&hex, 16).unwrap_or(0xFFFD));
                    continue;
                }
                Some('t' | 'r' | 'b' | 'f') => ' ',
                Some(other) => other,
                None => break,
            }
        };
        out.extend_from_slice(ch.encode_utf16(&mut [0; 2]));
    }
    String::from_utf16_lossy(&out)
}

/// Letter height that lets a line wrap inside the space on the wall.
pub fn size(line: &str) -> f64 {
    let wide: usize = line.chars().map(|c| if c >= '\u{2E80}' { 2 } else { 1 }).sum();
    (LYRIC_SIZE.0 as f64 * 230.0 / (0.6 * wide.max(1) as f64)).sqrt().clamp(34.0, 82.0)
}

/// Typefaces for the wall that come with the app, in the order of the options of `LETTERING` after the first.
pub static FACES: [(&str, &[u8]); 3] = [
    ("Tonearm Chalk", include_bytes!("../assets/type/chalk.ttf")),
    ("Tonearm Neon", include_bytes!("../assets/type/neon.ttf")),
    ("Tonearm Print", include_bytes!("../assets/type/print.ttf")),
];

/// The typeface for these words: ours for Latin letters, the system's own for every other script, since it knows them all.
pub fn typeface(style: u8, words: &str) -> Option<&'static str> {
    let ours = |c: char| matches!(c, ' '..='~' | '\u{A1}'..='\u{17F}' | '–' | '—' | '‘'..='‚' | '“'..='„' | '…') && !matches!(c, '\u{AD}' | 'µ' | 'Ĳ' | 'ĳ' | 'ŉ' | 'ſ');
    FACES.get((style as usize).wrapping_sub(1)).filter(|_| words.chars().all(ours)).map(|f| f.0)
}

/// Reads LRC: `[01:02.50]words`, with several stamps on a repeated line. Anything else is skipped.
pub fn parse(lrc: &str) -> Lines {
    let mut out = Lines::new();
    for mut line in lrc.split(['\n', '\r']).map(str::trim) {
        let mut stamps = vec![];
        while let Some((stamp, rest)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
            let time = stamp.split_once(':').and_then(|(m, s)| Some(m.parse::<u32>().ok()? as f64 * 60.0 + s.parse::<f64>().ok()?));
            stamps.extend(time.and_then(|t| Duration::try_from_secs_f64(t).ok()));
            line = rest.trim_start();
        }
        out.extend(stamps.into_iter().map(|t| (t, line.to_string())));
    }
    out.sort_by_key(|l| l.0);
    out
}

/// The line being sung, the one after it, and when the picture next changes.
pub fn at(lines: &Lines, t: Duration) -> (&str, &str, Option<Duration>) {
    let next = lines.partition_point(|l| l.0 <= t);
    let text = |i: usize| lines.get(i).map_or("", |l| l.1.as_str());
    (if next > 0 { text(next - 1) } else { "" }, text(next), lines.get(next).map(|l| l.0))
}

/// For the tests of each system's text drawing: upright, centred, complete, with the next line below and greyer.
#[doc(hidden)]
pub fn check_letters(draw: impl Fn(&str, &str, f64, u8) -> Option<Vec<u8>>) {
    let (w, h) = LYRIC_SIZE;
    // first row, last row, left and right margin, brightest
    let ink = |line: &str, next: &str| {
        let px = draw(line, next, size(line), 0).expect("drawn");
        let on: Vec<_> = (0..w * h).filter(|i| px[*i] > 60).map(|i| (i % w, i / w)).collect();
        let (x, y) = (on.iter().map(|p| p.0), on.iter().map(|p| p.1));
        (y.clone().min().unwrap(), y.max().unwrap(), x.clone().min().unwrap(), w - 1 - x.max().unwrap(), *px.iter().max().unwrap(), px)
    };
    let one = ink("LLLL", "");
    assert!(one.4 > 240 && one.2.abs_diff(one.3) < 12 && (one.0 + one.1).abs_diff(h) < 60, "{:?}", (one.0, one.1, one.2, one.3, one.4));
    let row = |y: usize| one.5[y * w..][..w].iter().filter(|v| **v > 60).count();
    assert!(row(one.1 - 2) > row(one.0 + 2) * 2, "an L has its foot at the bottom");
    let next = ink("", "LLLL");
    assert!((120..200).contains(&next.4) && next.1 - next.0 < one.1 - one.0);
    let long = ink("a long line that has to wrap onto a second row to stay on the wall at all", "and one more below it");
    assert!(long.1 - long.0 > 2 * (one.1 - one.0) && long.0 > 0 && long.1 < h - 1);
    let count = |line: &str, style: u8| draw(line, "", 60.0, style).expect("drawn").iter().map(|v| *v as u32).sum::<u32>();
    let same = [0, 1, 2, 3].map(|style| count("Harvest Moon", style));
    assert!(same.iter().enumerate().all(|(i, a)| !same[..i].contains(a)), "four different typefaces: {same:?}");
    // Every script comes out as its own letters, not as the box that stands for a missing one.
    let shape = |c: char| draw(&c.to_string(), "", 60.0, 2).expect("drawn");
    let missing = shape('\u{10FFFE}');
    for (name, a, b) in [("Arabic", 'س', 'ع'), ("Hebrew", 'א', 'ש'), ("Hindi", 'क', 'म'), ("Thai", 'ก', 'ม'), ("Japanese", 'の', '愛'), ("Korean", '한', '글'), ("Russian", 'Ж', 'я'), ("Greek", 'Ω', 'λ')] {
        let (a, b) = (shape(a), shape(b));
        assert!(a.iter().any(|v| *v > 60) && a != b && a != missing && b != missing, "{name}");
    }
    // Arabic and Hebrew run from the right: the long word comes first and stands on the right, so the gap is left of the middle.
    for line in ["שששש ווו", "سسسس ااا"] {
        let px = draw(line, "", 60.0, 0).expect("drawn");
        let inked: Vec<usize> = (0..w).filter(|x| (0..h).any(|y| px[y * w + x] > 60)).collect();
        let gap = inked.windows(2).max_by_key(|p| p[1] - p[0]).expect("two words");
        assert!(gap[1] - gap[0] > 5 && gap[0] + gap[1] < w - 10, "{line}: from {} to {}, the gap at {gap:?}", inked[0], inked[inked.len() - 1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stamps_tags_repeats_and_junk() {
        let l = parse("[ar:Nobody]\n[00:10.50]one\n\n[00:05.00][01:00.00] chorus\nno stamp\n[99:xx]bad\n[00:20]\n");
        let want = [(5.0, "chorus"), (10.5, "one"), (20.0, ""), (60.0, "chorus")];
        assert_eq!(l, want.map(|(t, s)| (Duration::from_secs_f64(t), s.to_string())));
        let s = Duration::from_secs;
        assert_eq!(at(&l, s(0)), ("", "chorus", Some(s(5))));
        assert_eq!(at(&l, s(5)), ("chorus", "one", Some(Duration::from_millis(10500))));
        assert_eq!(at(&l, s(99)), ("chorus", "", None));
        assert_eq!(parse("[00:01]a\r[00:02]b\r\n[00:03]c").len(), 3, "the Music app ends lines the old Mac way");
        assert_eq!(at(&parse("[-1:00]x\n[00:nan]y"), s(1)), ("", "", None));
    }

    #[test]
    fn takes_the_words_out_of_the_answer() {
        let j = r#"{"trackName":"a \"syncedLyrics\":\"x","plainLyrics":"no","syncedLyrics":"[00:01.00] say \"hi\"\n[00:02.00] \u00e9\ud83c\udfb5 \\o/","z":1}"#;
        let any = Duration::ZERO;
        assert_eq!(synced(j, any), "[00:01.00] say \"hi\"\n[00:02.00] é🎵 \\o/");
        assert_eq!(synced(r#"{"syncedLyrics":null}"#, any) + &synced("", any) + &synced(r#"{"syncedLyrics":"\"#, any), "");
    }

    #[test]
    fn takes_the_recording_that_is_nearest_in_length() {
        let found = r#"[{"id":1,"duration":170.0,"syncedLyrics":"[00:01]far"},{"id":2,"duration":166.0,"syncedLyrics":null},{"id":3,"duration":168.0,"syncedLyrics":"[00:01]near"},{"id":4,"duration":240,"syncedLyrics":"[00:01]another"}]"#;
        let of = |s: f64| synced(found, Duration::from_secs_f64(s));
        assert_eq!((of(165.15), of(239.0)), ("[00:01]near".into(), "[00:01]another".into()));
        assert_eq!(of(200.0), "", "a recording of another length has its words at other times");
        assert_eq!(of(0.0), "[00:01]far", "a player that gives no length gets the first");
    }

    #[test]
    fn our_typefaces_have_every_letter_they_are_asked_for() {
        use ab_glyph::{Font, FontRef};
        for (i, (name, file)) in FACES.iter().enumerate() {
            let f = FontRef::try_from_slice(file).unwrap();
            for c in (' '..='\u{3000}').filter(|c| typeface(i as u8 + 1, &c.to_string()).is_some()) {
                assert_ne!(f.glyph_id(c).0, 0, "{name} has no {c:?}");
            }
        }
        assert_eq!((typeface(2, "Déjà vu – “Ça va?”"), typeface(2, "Привет"), typeface(0, "a")), (Some("Tonearm Neon"), None, None));
    }

    #[test]
    fn asks_safely_in_any_script() {
        let t = Track { title: "A&B=C #1".into(), artist: "é".into(), length: Duration::from_millis(200_600), ..Default::default() };
        assert_eq!(url(&t), "https://lrclib.net/api/get?artist_name=%C3%A9&track_name=A%26B%3DC%20%231&duration=201");
    }
}
