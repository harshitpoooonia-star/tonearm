//! Time set aside for music: one side of a record, one album, or the last half hour of the day. All end by stopping
//! the player.
use crate::deck::Track;
use std::time::Duration;

pub const LENGTH: Duration = Duration::from_secs(22 * 60);
pub const EVENING: Duration = Duration::from_secs(30 * 60);
/// How many steps the room takes to go dark.
pub const DARK: u8 = 8;
/// Longer than this, the end of the song isn't worth waiting for: a mix, a live set.
const PATIENCE: Duration = Duration::from_secs(10 * 60);
/// Stops this much before the song does, or the next one would be heard.
const EARLY: Duration = Duration::from_millis(700);

/// How many times faster it all goes. The checks on real machines can't sit through 22 minutes.
fn hurry() -> u32 {
    std::env::var("TONEARM_HURRY").ok().and_then(|v| v.parse().ok()).filter(|n| (1..=60).contains(n)).unwrap_or(1)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Side {
    /// `A`, `B` and so on. Only one side of a record has it.
    pub letter: Option<char>,
    /// The album to hear to its end with nothing else in the light, empty until one plays.
    pub album: Option<String>,
    /// The player stopped by itself where the last song would.
    pub hush: Option<Duration>,
    /// What the user set it aside for.
    pub purpose: String,
    from: Duration,
    until: Duration,
    /// When it ended.
    pub over: Option<Duration>,
    /// The player has stopped since.
    pub quiet: bool,
}

impl Side {
    pub fn new(letter: char, purpose: String, now: Duration) -> Self {
        Side { letter: Some(letter), purpose, ..Side::evening(now) }.until(now + LENGTH / hurry())
    }

    pub fn evening(now: Duration) -> Self {
        Side { letter: None, album: None, hush: None, purpose: String::new(), from: now, until: now + EVENING / hurry(), over: None, quiet: false }
    }

    /// One album, from where it is to its end.
    pub fn album(now: Duration) -> Self {
        Side { album: Some(String::new()), ..Side::evening(now) }
    }

    fn until(self, until: Duration) -> Self {
        Side { until, ..self }
    }

    /// Whether `to` is on another album than `from`, while one is being heard to its end. Learns which one that is.
    pub fn leaves(&mut self, from: &Track, to: &Track) -> bool {
        let Some(a) = &mut self.album else { return false };
        let (title, album) = (to.title.trim(), to.album.trim());
        // some players say the album a moment later, and some songs have none
        if a.is_empty() || *a == title && title == from.title.trim() {
            *a = if album.is_empty() { title } else { album }.into();
            return false;
        }
        if album.is_empty() { !title.is_empty() && *a == from.title.trim() } else { album != a }
    }

    pub fn length(&self) -> Duration {
        self.until - self.from
    }

    /// How far along it is, `0..=1`.
    pub fn done(&self, now: Duration) -> f32 {
        (now.saturating_sub(self.from).as_secs_f32() / self.length().as_secs_f32()).min(1.0)
    }

    /// Whole minutes to go, and 0 while the last song plays out.
    pub fn minutes(&self, now: Duration) -> u64 {
        self.until.saturating_sub(now).as_secs().div_ceil(60)
    }

    /// Steps towards the dark, `0..=DARK`, and how long this one lasts.
    pub fn dim(&self, now: Duration) -> (u8, Option<Duration>) {
        if self.letter.is_some() || self.album.is_some() {
            return (0, None);
        }
        let step = self.length() / (DARK as u32 + 1);
        let n = (now.saturating_sub(self.from).as_millis() / step.as_millis()).min(DARK as u128) as u8;
        (n, (n < DARK && self.over.is_none()).then(|| self.from + step * (n as u32 + 1) - now + Duration::from_millis(20)))
    }

    /// The moment to stop the player, given how much of the song is left if that is known.
    pub fn stop(&self, left: Option<Duration>, now: Duration) -> Duration {
        let end = now + left.unwrap_or_default();
        if end > self.until && end - self.until <= PATIENCE / hurry() { (end - EARLY).max(self.until) } else { self.until }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ends_with_the_song_unless_that_takes_too_long() {
        let s = Duration::from_secs;
        let side = Side::new('A', String::new(), s(100));
        let up = s(100) + LENGTH;
        assert_eq!(side.stop(Some(s(60)), s(100)), up, "a later song will be on by then");
        assert_eq!(side.stop(Some(s(200)), up - s(20)), up + s(180) - EARLY);
        assert_eq!(side.stop(Some(s(180)), up), up + s(180) - EARLY, "and it stays the same moment as time goes by");
        assert_eq!(side.stop(Some(s(3600)), up - s(20)), up, "nobody waits for an hour-long mix");
        assert_eq!(side.stop(None, up - s(20)), up, "radio has no end");
        assert_eq!((side.minutes(s(100)), side.minutes(up - s(61)), side.minutes(up - s(1)), side.minutes(up + s(9))), (22, 2, 1, 0));
    }

    #[test]
    fn an_album_ends_where_another_begins() {
        let t = |title: &str, album: &str| Track { title: title.into(), album: album.into(), ..Default::default() };
        let (none, mut s) = (Track::default(), Side::album(Duration::ZERO));
        assert!(!s.leaves(&none, &none) && !s.leaves(&none, &t("One", "")), "nothing is known yet");
        assert!(!s.leaves(&t("One", ""), &t("One", "Blue")), "the player says the album later");
        assert!(!s.leaves(&t("One", "Blue"), &t("Two", "Blue")));
        assert!(!s.leaves(&t("Two", "Blue"), &t("Three", "")) && !s.leaves(&t("Three", ""), &t("Three", "Blue")));
        assert!(!s.leaves(&t("Three", "Blue"), &none));
        assert!(s.leaves(&t("Three", "Blue"), &t("Four", "Red")));
        let mut s = Side::album(Duration::ZERO);
        assert!(!s.leaves(&none, &t("Single", "")) && !s.leaves(&t("Single", ""), &t("Single", "")));
        assert!(s.leaves(&t("Single", ""), &t("Next", "")), "a song without an album is one of its own");
    }

    #[test]
    fn the_evening_goes_dark_in_equal_steps() {
        let mut now = Duration::from_secs(7);
        let e = Side::evening(now);
        let mut seen = vec![];
        while let (n, Some(wait)) = e.dim(now) {
            seen.push(n);
            now += wait;
        }
        assert_eq!(seen, (0..DARK).collect::<Vec<_>>());
        assert_eq!(e.dim(now + EVENING), (DARK, None));
        assert!(now < Duration::from_secs(7) + EVENING, "dark before the music stops");
        assert_eq!(Side::new('B', String::new(), now).dim(now + LENGTH), (0, None));
    }
}
