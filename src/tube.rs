//! What YouTube plays in a browser, as told by our extension, and the film of it for the sleeve.
//! The extension knocks at a door that only this computer can reach, and only while the user wants it open.
use crate::room::inside;
use crate::scene::{SLEEVE, W};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The extension has the same number.
const PORT: u16 = 47824;
/// An answer may take this long while there is nothing to ask of the tab. Browsers give up after 30 seconds.
const PATIENCE: Duration = Duration::from_secs(20);
/// A tab that hasn't asked again for this long is gone.
const GONE: Duration = Duration::from_secs(5);

/// The page that YouTube's own player lies on, in perspective. YouTube wants to know who shows its videos, so the page
/// needs an address: the app's name, as its rules ask for.
pub const PAGE: &str = include_str!("film.html");
pub const HOST: &str = "app.tonearm.desktop";

/// What plays in the tab.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Tab {
    /// Safe to put into a script: letters, digits, - and _.
    pub id: String,
    pub playing: bool,
    /// Seconds into the song at the moment `at`, which is in milliseconds since 1970.
    position: f64,
    at: f64,
    rate: f64,
    pub length: Duration,
    /// There is a video, not just a cover, and YouTube lets it play outside its site.
    pub film: bool,
    /// Where its picture is, or nothing.
    pub cover: String,
    pub title: String,
    pub artist: String,
    pub album: String,
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as f64
}

impl Tab {
    fn read(text: &str) -> Option<Tab> {
        let mut l = text.split('\n');
        let mut next = || l.next().unwrap_or("").chars().take(400).collect::<String>();
        let id = next();
        if id.len() != 11 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return None;
        }
        let yes = |s: String| s == "1";
        let number = |s: String| s.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
        Some(Tab {
            id,
            playing: yes(next()),
            position: number(next())?,
            at: number(next())?,
            rate: number(next())?.clamp(0.0625, 16.0),
            length: Duration::try_from_secs_f64(number(next())?).unwrap_or_default(),
            film: yes(next()),
            cover: Some(next()).filter(|u| ["https://i.ytimg.com/", "https://lh3.googleusercontent.com/", "https://yt3.googleusercontent.com/", "https://yt3.ggpht.com/"].iter().any(|h| u.starts_with(h))).unwrap_or_default(),
            title: next(),
            artist: next(),
            album: next(),
        })
    }

    /// Where it is by now.
    pub fn position(&self) -> Duration {
        let gone = if self.playing { (now() - self.at).clamp(0.0, 1e9) / 1000.0 * self.rate } else { 0.0 };
        Duration::try_from_secs_f64(self.position + gone).unwrap_or_default()
    }

    /// Has the page on the sleeve play along.
    pub fn script(&self) -> String {
        format!("film('{}',{},{},{})", self.id, self.position, self.at, self.rate)
    }
}

/// Lays the player on the sleeve: its corners in pixels of the page, clockwise from the top left.
pub fn place(on: [(f64, f64); 4]) -> String {
    format!("place({:?})", on.map(|p| [p.0, p.1]))
}

/// Where the sleeve is on a display with this `fit`: a box in whole pixels around it, and its corners in there.
pub fn sleeve((k, x, y): (f64, f64, f64)) -> ([i32; 4], [(f64, f64); 4]) {
    let q = SLEEVE.map(|p| (p.0 as f64 * k + x, p.1 as f64 * k + y));
    let of = |f: fn(f64, f64) -> f64, v: fn(&(f64, f64)) -> f64| q.iter().map(v).reduce(f).unwrap();
    let (left, top) = (of(f64::min, |p| p.0).floor(), of(f64::min, |p| p.1).floor());
    let (right, end) = (of(f64::max, |p| p.0).ceil(), of(f64::max, |p| p.1).ceil());
    ([left as i32, top as i32, (right - left) as i32, (end - top) as i32], q.map(|p| (p.0 - left, p.1 - top)))
}

/// Smaller than this, YouTube's player must not be shown.
pub const LEAST: i32 = 200;

/// Writes the extension into this folder, for browsers to load it from there.
pub fn unpack(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let files: [(&str, &[u8]); 5] = [
        ("manifest.json", include_bytes!("../extension/manifest.json")),
        ("page.js", include_bytes!("../extension/page.js")),
        ("link.js", include_bytes!("../extension/link.js")),
        ("background.js", include_bytes!("../extension/background.js")),
        ("icon.png", include_bytes!("../extension/icon.png")),
    ];
    files.iter().try_for_each(|(name, b)| std::fs::write(dir.join(name), b))
}

/// Where that is, and how to go on from there.
pub const EXTENSION: &str = "Tonearm for YouTube";
pub const GUIDE: &str = "https://github.com/harshitpoooonia-star/tonearm#music-videos-on-the-sleeve";

/// Whether this is the song in the tab: the system's controls and the tab may word it a little differently.
pub fn same_song(tab: &Tab, title: &str) -> bool {
    let (a, b) = (tab.title.to_lowercase(), title.to_lowercase());
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

/// Nothing on this page of the app lies on the sleeve, where YouTube's player has to be seen whole.
pub fn clear(items: &[crate::pages::Item]) -> bool {
    let k = W as f64 / crate::pages::SIZE.0 as f64;
    items.iter().all(|i| {
        let [x, y, w, h] = i.at;
        (x..x + w).step_by(4).all(|x| (y..y + h).step_by(4).all(|y| !inside(&SLEEVE, x as f64 * k, y as f64 * k)))
    })
}

#[derive(Default)]
struct State {
    /// The name the tab gave itself, and what it said last.
    tab: Option<(String, Tab)>,
    order: Option<String>,
    open: bool,
    /// An extension has called since Tonearm started.
    met: bool,
    /// How many times the tab has asked for orders, and how many of those still wait for an answer.
    asked: u64,
    waiting: u32,
}

pub struct Link {
    state: Mutex<State>,
    bell: Condvar,
}

pub static LINK: Link = Link::new();

impl Link {
    const fn new() -> Self {
        Link { state: Mutex::new(State { tab: None, order: None, open: false, met: false, asked: 0, waiting: 0 }), bell: Condvar::new() }
    }

    pub fn tab(&self) -> Option<Tab> {
        self.state.lock().unwrap().tab.as_ref().map(|t| t.1.clone())
    }

    /// There is a browser that knows the way here.
    pub fn met(&self) -> bool {
        self.state.lock().unwrap().met
    }

    /// Asks something of the tab: play, pause, toggle, next, previous, seek SECONDS, or show.
    pub fn order(&self, what: impl Into<String>) {
        self.state.lock().unwrap().order = Some(what.into());
        self.bell.notify_all();
    }

    /// Opens the door. `news` is called, on a thread of the link, whenever the tab has something new to say.
    pub fn open(&'static self, news: fn()) -> std::io::Result<()> {
        if self.state.lock().unwrap().open {
            return Ok(());
        }
        self.serve(TcpListener::bind(("127.0.0.1", PORT))?, news);
        Ok(())
    }

    fn serve(&'static self, door: TcpListener, news: fn()) {
        self.state.lock().unwrap().open = true;
        std::thread::spawn(move || {
            for s in door.incoming() {
                if !self.state.lock().unwrap().open {
                    return;
                }
                if let Ok(s) = s {
                    std::thread::spawn(move || self.answer(s, news));
                }
            }
        });
    }

    pub fn close(&self) {
        self.shut(PORT);
    }

    fn shut(&self, port: u16) {
        let mut s = self.state.lock().unwrap();
        let was = s.open;
        *s = State { met: s.met, ..Default::default() };
        drop(s);
        self.bell.notify_all();
        if was {
            _ = TcpStream::connect(("127.0.0.1", port)); // so that it notices
        }
    }

    fn answer(&self, mut s: TcpStream, news: fn()) {
        let Some((what, origin, body)) = heard(&mut s) else { return };
        // Any page can send something here, but a browser always says which one it was, and only extensions are heard.
        let ours = ["chrome-extension://", "moz-extension://", "safari-web-extension://"].iter().any(|o| origin.starts_with(o));
        if ours && !std::mem::replace(&mut self.state.lock().unwrap().met, true) {
            news();
        }
        let (name, text) = body.split_once('\n').unwrap_or((&body, ""));
        let reply = match what.as_str() {
            _ if !ours || name.is_empty() || name.len() > 64 => None,
            "/tab" => {
                if self.say(name, Tab::read(text)) {
                    news();
                }
                Some(String::new())
            }
            "/gone" => {
                if self.say(name, None) {
                    news();
                }
                Some(String::new())
            }
            "/order" => self.wait(name),
            _ => None,
        };
        let (code, text) = reply.as_ref().map_or(("404 Not Found", ""), |t| ("200 OK", t));
        let allow = if ours { format!("Access-Control-Allow-Origin: {origin}\r\n") } else { String::new() };
        _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: text/plain\r\n{allow}Content-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
        drop(s);
        if what == "/order" && reply.is_some() {
            let before = self.state.lock().unwrap().asked;
            std::thread::sleep(GONE);
            let mut state = self.state.lock().unwrap();
            if state.waiting == 0 && state.asked == before && state.tab.take_if(|t| t.0 == name).is_some() {
                drop(state);
                news();
            }
        }
    }

    /// True if this changes anything. The tab that started last is the one that counts.
    fn say(&self, name: &str, new: Option<Tab>) -> bool {
        let mut s = self.state.lock().unwrap();
        let ours = s.tab.as_ref().is_some_and(|t| t.0 == name);
        if !s.open || !ours && !new.as_ref().is_some_and(|t| t.playing || s.tab.is_none()) {
            return false;
        }
        let new = new.map(|t| (name.to_string(), t));
        if !ours {
            s.order = None;
            self.bell.notify_all();
        }
        let news = s.tab != new;
        s.tab = new;
        news
    }

    /// Waits until there is something to ask of this tab, but not forever. `None` once the door is closed.
    fn wait(&self, name: &str) -> Option<String> {
        let mut s = self.state.lock().unwrap();
        s.asked += 1;
        s.waiting += 1;
        let end = Instant::now() + PATIENCE;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let order = if s.tab.as_ref().is_some_and(|t| t.0 == name) { s.order.take() } else { None };
            if order.is_some() || left.is_zero() || !s.open {
                s.waiting = s.waiting.saturating_sub(1);
                return s.open.then(|| order.unwrap_or_default());
            }
            s = self.bell.wait_timeout(s, left).unwrap().0;
        }
    }
}

/// The address, who sent it, and what it says. Nothing for a request that is no POST, too long or too slow.
fn heard(s: &mut TcpStream) -> Option<(String, String, String)> {
    const MOST: usize = 16 << 10;
    _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let (mut b, end) = (Vec::new(), Instant::now() + Duration::from_secs(5));
    loop {
        if let Some(head) = b.windows(4).position(|w| w == b"\r\n\r\n") {
            let words = String::from_utf8_lossy(&b[..head]).into_owned();
            let field = |k: &str| words.lines().filter_map(|l| l.split_once(':')).find(|l| l.0.eq_ignore_ascii_case(k)).map(|l| l.1.trim().to_string());
            let path = words.strip_prefix("POST ")?.split(' ').next()?.to_string();
            let long: usize = field("content-length")?.parse().ok().filter(|n| *n <= MOST)?;
            if b.len() >= head + 4 + long {
                return Some((path, field("origin")?, String::from_utf8_lossy(&b[head + 4..head + 4 + long]).into_owned()));
            }
        }
        let mut part = [0; 2048];
        let n = s.read(&mut part).ok().filter(|n| *n > 0)?;
        b.extend_from_slice(&part[..n]);
        if b.len() > 2 * MOST || Instant::now() > end {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    const SONG: &str = "9bZkp7q19f0\n1\n12.5\n1000\n1\n252\n1\nhttps://i.ytimg.com/vi/x/hq.jpg\nA Song\nSomeone\n";

    fn send(port: u16, path: &str, origin: &str, body: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "POST {path} HTTP/1.1\r\nHost: x\r\nOrigin: {origin}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut r = String::new();
        _ = s.read_to_string(&mut r);
        r
    }

    #[test]
    fn hears_extensions_only_and_brings_orders_to_the_tab_that_plays() {
        static L: Link = Link::new();
        static NEWS: AtomicUsize = AtomicUsize::new(0);
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = door.local_addr().unwrap().port();
        L.serve(door, || _ = NEWS.fetch_add(1, Relaxed));
        const EXT: &str = "chrome-extension://abc";
        for evil in ["https://evil.example", "https://www.youtube.com", "null", "https://chrome-extension://x"] {
            assert!(send(port, "/tab", evil, &format!("one\n{SONG}")).contains("404"), "{evil}");
        }
        assert_eq!(L.tab(), None);
        assert!(send(port, "/tab", EXT, &format!("one\n{SONG}")).contains("200"));
        assert!(L.tab().is_some_and(|t| t.film && t.title == "A Song" && t.length.as_secs() == 252 && t.album.is_empty()));
        // another tab that is only paused changes nothing, one that plays takes over
        send(port, "/tab", "moz-extension://u", &format!("two\n{}", SONG.replace("\n1\n12.5", "\n0\n3")));
        assert!(L.tab().unwrap().playing && NEWS.load(Relaxed) == 2);
        send(port, "/tab", "moz-extension://u", &format!("two\n{}", SONG.replace("A Song", "Another")));
        assert_eq!(L.tab().unwrap().title, "Another");
        send(port, "/gone", EXT, "one\n");
        assert!(L.tab().is_some());
        let waits = std::thread::spawn(move || send(port, "/order", EXT, "two\n"));
        std::thread::sleep(Duration::from_millis(100));
        L.order("seek 61.5");
        assert!(waits.join().unwrap().ends_with("\r\n\r\nseek 61.5"));
        // closing the tab without a word
        std::thread::sleep(GONE + Duration::from_millis(500));
        assert!(L.tab().is_none() && NEWS.load(Relaxed) == 4);
        L.shut(port);
        std::thread::sleep(Duration::from_millis(200));
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "the door is closed");
    }

    #[test]
    fn only_a_real_id_gets_into_a_script() {
        assert_eq!(Tab::read(SONG).unwrap().script(), "film('9bZkp7q19f0',12.5,1000,1)");
        for bad in [SONG.replacen("9bZkp7q19f0", "');evil()//", 1), SONG.replacen("12.5", "NaN", 1), SONG.replacen("9b", "", 1), "".into()] {
            assert_eq!(Tab::read(&bad), None, "{bad}");
        }
        assert!(Tab::read(&SONG.replace("i.ytimg.com", "evil.example")).unwrap().cover.is_empty());
    }

    #[test]
    fn a_song_goes_on_while_nothing_is_said() {
        let mut t = Tab { at: now() - 2000.0, position: 10.0, rate: 1.5, playing: true, ..Default::default() };
        assert!((t.position().as_secs_f64() - 13.0).abs() < 0.2);
        t.playing = false;
        assert_eq!(t.position(), Duration::from_secs(10));
    }

    #[test]
    fn nothing_lies_on_the_film() {
        use crate::{deck::{fit, wall}, room::{square_to_quad, project}, scene::*};
        let set = crate::settings::load(|_| None);
        let over = |x: f64, y: f64| inside(&SLEEVE, x, y);
        for p in MACHINES {
            assert!(!over(p.crop[2] as f64, p.crop[3] as f64) && p.crop[0] as f32 > SLEEVE[2].0, "the arm stays clear of it");
            for (w, h) in [(1280.0, 800.0), (1920.0, 1080.0), (3840.0, 2160.0), (3440.0, 1440.0)] {
                let m = square_to_quad(&wall(p, w, fit(w, h, &set)));
                for i in 0..=400 {
                    let (x, y) = project(&m, (i % 21) as f64 / 20.0, (i / 21) as f64 / 20.0);
                    assert!(!over(x, y), "words on the wall at {x} {y} of a {w} by {h} display");
                }
            }
        }
    }
}
