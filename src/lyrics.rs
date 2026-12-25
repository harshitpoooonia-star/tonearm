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

/// Takes the synced lyrics out of the service's answer; empty when it has none.
pub fn synced(json: &str) -> String {
    field(json, "syncedLyrics")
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
pub fn check_letters(draw: impl Fn(&str, &str, f64) -> Option<Vec<u8>>) {
    let (w, h) = LYRIC_SIZE;
    // first row, last row, left and right margin, brightest
    let ink = |line: &str, next: &str| {
        let px = draw(line, next, size(line)).expect("drawn");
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
        assert_eq!(synced(j), "[00:01.00] say \"hi\"\n[00:02.00] é🎵 \\o/");
        assert_eq!(synced(r#"{"syncedLyrics":null}"#) + &synced("") + &synced(r#"{"syncedLyrics":"\"#), "");
    }

    #[test]
    fn asks_safely_in_any_script() {
        let t = Track { title: "A&B=C #1".into(), artist: "é".into(), length: Duration::from_millis(200_600), ..Default::default() };
        assert_eq!(url(&t), "https://lrclib.net/api/get?artist_name=%C3%A9&track_name=A%26B%3DC%20%231&duration=201");
    }
}
