//! What Apple Music leaves out: covers for tracks its Mac app has no picture of, and tidy names from its Windows app.
use crate::deck::Track;
use crate::lyrics::{enc, field};

/// Apple's public catalogue search. No key or account.
// shortcut: searches the US store, add the person's own country if covers for local releases go missing
pub fn search(t: &Track) -> String {
    format!("https://itunes.apple.com/search?entity=song&limit=25&term={}", enc(&format!("{} {}", t.artist, t.title)))
}

/// The cover's address, only if artist and title are the ones asked for, best from the same album.
pub fn cover(json: &str, t: &Track) -> Option<String> {
    let same = |a: String, b: &str| a.to_lowercase() == b.to_lowercase();
    let hits: Vec<&str> = json.split("\"wrapperType\"").skip(1).filter(|r| same(field(r, "artistName"), &t.artist) && same(field(r, "trackName"), &t.title)).collect();
    let best = hits.iter().find(|r| same(field(r, "collectionName"), &t.album)).or(hits.first())?;
    Some(field(best, "artworkUrl100").replace("100x100bb", "640x640bb")).filter(|u| u.starts_with("https://"))
}

/// The Windows app reports "Artist — Album" as the artist and leaves the album empty.
pub fn untangle(artist: String, album: String) -> (String, String) {
    match artist.split_once(" — ") {
        Some((a, b)) if album.is_empty() => (a.into(), b.into()),
        _ => (artist, album),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_right_cover_or_none() {
        let hit = |artist: &str, album: &str, id: u8| format!(r#"{{"wrapperType":"track", "artistName":"{artist}", "collectionName":"{album}", "trackName":"Song \u0026 Dance", "artworkUrl100":"https://a.example/{id}.jpg/100x100bb.jpg"}}"#);
        let json = format!(r#"{{"results":[{},{},{}]}}"#, hit("Cover Band", "Hits", 1), hit("Band", "Best Of", 2), hit("Band", "First", 3));
        let t = |artist: &str, album: &str| Track { title: "song & dance".into(), artist: artist.into(), album: album.into(), ..Default::default() };
        assert_eq!(cover(&json, &t("BAND", "First")).unwrap(), "https://a.example/3.jpg/640x640bb.jpg");
        assert_eq!(cover(&json, &t("Band", "Live")).unwrap(), "https://a.example/2.jpg/640x640bb.jpg");
        assert_eq!(cover(&json, &t("Somebody Else", "First")), None, "a wrong cover is worse than none");
        assert_eq!(cover("", &t("Band", "First")), None);
    }

    #[test]
    fn splits_artist_from_album() {
        let u = |a: &str, b: &str| untangle(a.into(), b.into());
        assert_eq!(u("Band — First", ""), ("Band".into(), "First".into()));
        assert_eq!(u("Band — Duo", "First"), ("Band — Duo".into(), "First".into()));
        assert_eq!(u("Band", ""), ("Band".into(), "".into()));
    }
}
