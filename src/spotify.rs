//! Controls Spotify wherever it is playing, with the person's own developer app (Spotify's "Personal access").
//! Besides commands it only asks for the address of the current cover. Light always comes from the system's picture.
//! Every call here waits for the network, so call it from a thread of its own.
use crate::lyrics::field;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Registered at Spotify. For this address it accepts any other port, so the app takes whichever is free.
pub const REDIRECT: &str = "http://127.0.0.1:8000/callback";
pub const DASHBOARD: &str = "https://developer.spotify.com/dashboard";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    PlayPause,
    Play,
    Pause,
    Next,
    Previous,
    Seek(Duration),
}

/// What the operating system does for this module.
pub trait System {
    /// Status and body. Status 0 means the request never got there.
    fn http(&self, method: &str, url: &str, bearer: Option<&str>, form: &str) -> (u16, String);
    fn random(&self) -> [u8; 32];
    fn sha256(&self, data: &[u8]) -> [u8; 32];
    fn browse(&self, url: &str);
    /// The system's password store. `None` deletes.
    fn keep(&self, secret: Option<&str>) -> bool;
    fn kept(&self) -> Option<String>;
}

pub struct Remote<S> {
    sys: S,
    access: Mutex<Option<(String, Instant)>>,
    said: Mutex<String>,
    /// One at a time: a refresh token works once, so two refreshes together would end the sign-in.
    turn: Mutex<()>,
}

const OFFLINE: &str = "Spotify could not be reached.";
const AGAIN: &str = "Spotify needs you to connect again.";

fn base64url(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..=c.len()).for_each(|i| out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    out
}

/// PKCE's proof: Spotify sees this hash first and the verifier only when the code is traded in.
pub fn challenge(sys: &impl System, verifier: &str) -> String {
    base64url(&sys.sha256(verifier.as_bytes()))
}

impl<S: System> Remote<S> {
    pub const fn new(sys: S) -> Self {
        Remote { sys, access: Mutex::new(None), said: Mutex::new(String::new()), turn: Mutex::new(()) }
    }

    pub fn connected(&self) -> bool {
        self.sys.kept().is_some()
    }

    /// How the last thing went, for the settings window.
    pub fn status(&self) -> String {
        let said = self.said.lock().unwrap().clone();
        match self.connected() {
            _ if !said.is_empty() => said,
            true => "Connected.".into(),
            false => String::new(),
        }
    }

    fn say(&self, r: Result<(), String>) -> bool {
        let ok = r.is_ok();
        *self.said.lock().unwrap() = r.err().unwrap_or_default();
        ok
    }

    pub fn disconnect(&self) {
        let _turn = self.turn.lock().unwrap(); // or a command under way would save the sign-in again
        *self.access.lock().unwrap() = None;
        self.sys.keep(None);
        _ = self.say(Ok(()));
    }

    /// Opens Spotify's own sign-in page and waits for the browser to come back.
    pub fn connect(&self, client: &str, patience: Duration) -> bool {
        self.say(self.sign_in(client.trim(), patience))
    }

    fn sign_in(&self, client: &str, patience: Duration) -> Result<(), String> {
        if client.len() != 32 || !client.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("A Client ID is 32 letters and digits. Copy it from your app in Spotify's dashboard.".into());
        }
        // This computer only: nothing on the network can reach it.
        let door = TcpListener::bind("127.0.0.1:0").and_then(|l| l.set_nonblocking(true).map(|_| l)).map_err(|_| "Could not wait for the browser.")?;
        let port = door.local_addr().map_err(|_| "Could not wait for the browser.")?.port();
        let (verifier, state) = (base64url(&self.sys.random()), base64url(&self.sys.random()));
        let back = format!("http%3A%2F%2F127.0.0.1%3A{port}%2Fcallback");
        let proof = challenge(&self.sys, &verifier);
        self.sys.browse(&format!(
            "https://accounts.spotify.com/authorize?client_id={client}&response_type=code&redirect_uri={back}&state={state}&scope=user-modify-playback-state%20user-read-currently-playing&code_challenge_method=S256&code_challenge={proof}"
        ));
        let code = wait_for_code(&door, &state, patience)?;
        let form = format!("grant_type=authorization_code&code={code}&redirect_uri={back}&client_id={client}&code_verifier={verifier}");
        self.trade(client, "", &form).map(|_| ())
    }

    /// Gets an access token and stores what is needed for the next one.
    fn trade(&self, client: &str, refresh: &str, form: &str) -> Result<String, String> {
        let (status, body) = self.sys.http("POST", "https://accounts.spotify.com/api/token", None, form);
        let token = field(&body, "access_token");
        if status != 200 || token.is_empty() {
            if body.contains("invalid_grant") {
                self.sys.keep(None);
                return Err(AGAIN.into());
            }
            return Err(if body.contains("invalid_client") { "Spotify doesn't know that Client ID.".into() } else { OFFLINE.into() });
        }
        // Spotify sometimes replaces the refresh token, and then the old one stops working.
        let new = field(&body, "refresh_token");
        let refresh = if new.is_empty() { refresh } else { &new };
        if !self.sys.keep(Some(&format!("{client}\n{refresh}"))) {
            return Err("The sign-in could not be saved on this computer.".into());
        }
        // They last an hour.
        *self.access.lock().unwrap() = Some((token.clone(), Instant::now() + Duration::from_secs(55 * 60)));
        Ok(token)
    }

    fn token(&self, fresh: bool) -> Result<String, String> {
        if let Some((t, _)) = self.access.lock().unwrap().as_ref().filter(|a| !fresh && a.1 > Instant::now()) {
            return Ok(t.clone());
        }
        let kept = self.sys.kept().ok_or("Not connected to Spotify.")?;
        let (client, refresh) = kept.split_once('\n').ok_or(AGAIN)?;
        self.trade(client, refresh, &format!("grant_type=refresh_token&refresh_token={}&client_id={client}", crate::lyrics::enc(refresh)))
    }

    fn call(&self, method: &str, what: &str) -> Result<(u16, String), String> {
        let url = format!("https://api.spotify.com/v1/me/player/{what}");
        let got = self.sys.http(method, &url, Some(&self.token(false)?), "");
        Ok(if got.0 == 401 { self.sys.http(method, &url, Some(&self.token(true)?), "") } else { got })
    }

    /// The largest cover of this track, if Spotify agrees that it is the one playing.
    pub fn cover(&self, title: &str) -> Option<String> {
        let _turn = self.turn.lock().unwrap();
        self.call("GET", "currently-playing").ok().filter(|r| r.0 == 200).and_then(|r| sleeve(&r.1, title))
    }

    pub fn send(&self, c: Command) -> bool {
        let _turn = self.turn.lock().unwrap();
        let r = match c {
            // Pausing what is already paused is refused with 403, which spares us asking what is playing.
            Command::PlayPause => self.call("PUT", "pause").and_then(|s| if s.0 == 403 { self.call("PUT", "play") } else { Ok(s) }),
            Command::Play => self.call("PUT", "play"),
            Command::Pause => self.call("PUT", "pause"),
            Command::Next => self.call("POST", "next"),
            Command::Previous => self.call("POST", "previous"),
            Command::Seek(t) => self.call("PUT", &format!("seek?position_ms={}", t.as_millis())),
        };
        self.say(r.and_then(|s| match s.0 {
            200..=299 => Ok(()),
            401 => Err(AGAIN.into()),
            403 => Err("Spotify refused. This needs Premium, and a device that accepts commands.".into()),
            404 => Err("Spotify isn't active on any device. Start something there first.".into()),
            429 => Err("Spotify's limit for your app is used up for now.".into()),
            _ => Err(OFFLINE.into()),
        }))
    }
}

/// Covers are listed widest first.
fn sleeve(json: &str, title: &str) -> Option<String> {
    json.match_indices("\"name\"").find(|(at, _)| field(&json[*at..], "name") == title)?;
    let url = field(&json[json.find("\"images\"")?..], "url");
    url.starts_with("https://i.scdn.co/").then_some(url)
}

/// Serves the one page the browser is sent back to. Anything else that knocks is turned away.
fn wait_for_code(door: &TcpListener, state: &str, patience: Duration) -> Result<String, String> {
    let end = Instant::now() + patience;
    while Instant::now() < end {
        let Ok((mut s, _)) = door.accept() else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        _ = s.set_nonblocking(false);
        _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let (mut buf, mut n) = ([0u8; 8192], 0);
        while n < buf.len() && !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            match s.read(&mut buf[n..]) {
                Ok(k) if k > 0 => n += k,
                _ => break,
            }
        }
        let head = String::from_utf8_lossy(&buf[..n]);
        let query = head.strip_prefix("GET /callback?").and_then(|r| r.split_whitespace().next()).unwrap_or("");
        let get = |k: &str| query.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).unwrap_or("");
        let ours = get("state") == state;
        let (code, text) = match (ours, get("code")) {
            (false, _) => ("404 Not Found", "Nothing here."),
            (true, "") => ("200 OK", "Tonearm was not connected. You can close this page."),
            (true, _) => ("200 OK", "Spotify signed you in. You can close this page and go back to Tonearm."),
        };
        _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
        if ours {
            let c = get("code");
            return if c.is_empty() { Err("Spotify was not connected, because the request was declined.".into()) } else { Ok(c.into()) };
        }
    }
    Err("Nobody signed in, so Spotify was not connected.".into())
}

/// For the tests of each system: the hash from the PKCE standard, and real randomness.
#[doc(hidden)]
pub fn check_system(sys: &impl System) {
    assert_eq!(challenge(sys, "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    assert_ne!(sys.random(), sys.random());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    #[derive(Default)]
    struct Fake {
        vault: Mutex<Option<String>>,
        log: Mutex<Vec<String>>,
        replies: Mutex<Vec<(u16, &'static str)>>,
        decline: bool,
    }

    impl System for &Fake {
        fn http(&self, method: &str, url: &str, bearer: Option<&str>, form: &str) -> (u16, String) {
            self.log.lock().unwrap().push(format!("{method} {} {} {form}", url.rsplit('/').next().unwrap(), bearer.unwrap_or("-")));
            let (s, b) = self.replies.lock().unwrap().remove(0);
            (s, b.into())
        }
        fn random(&self) -> [u8; 32] {
            [7; 32]
        }
        fn sha256(&self, d: &[u8]) -> [u8; 32] {
            [d.len() as u8; 32]
        }
        /// Plays the browser: a stray visitor, a forged answer, then the real one.
        fn browse(&self, url: &str) {
            let get = |k: &str| url.split(['?', '&']).find_map(|p| p.strip_prefix(k)).unwrap().to_string();
            assert!(!url.contains(&base64url(&[7; 32])) || get("code_challenge=") != base64url(&[7; 32]), "the verifier stays here");
            let port: u16 = get("redirect_uri=").split("%3A").nth(2).unwrap().split('%').next().unwrap().parse().unwrap();
            let (state, decline) = (get("state="), self.decline);
            std::thread::spawn(move || {
                for (path, want) in [("/favicon.ico".to_string(), "404"), ("/callback?code=evil&state=wrong".into(), "404"), (format!("/callback?{}&state={state}", if decline { "error=access_denied" } else { "code=abc" }), "200")] {
                    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
                    write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
                    let mut r = String::new();
                    s.read_to_string(&mut r).unwrap();
                    assert!(r.contains(want), "{path}: {r}");
                }
            });
        }
        fn keep(&self, s: Option<&str>) -> bool {
            *self.vault.lock().unwrap() = s.map(Into::into);
            true
        }
        fn kept(&self) -> Option<String> {
            self.vault.lock().unwrap().clone()
        }
    }

    const ID: &str = "0123456789abcdef0123456789abcdef";
    const GRANT: (u16, &str) = (200, r#"{"access_token":"A1","token_type":"Bearer","expires_in":3600,"refresh_token":"R1"}"#);

    fn fake(vault: Option<&str>, replies: &[(u16, &'static str)]) -> Fake {
        Fake { vault: Mutex::new(vault.map(|r| format!("{ID}\n{r}"))), replies: Mutex::new(replies.to_vec()), ..Default::default() }
    }

    #[test]
    fn signs_in_through_the_browser_and_ignores_forgeries() {
        let f = fake(None, &[GRANT, (204, "")]);
        let r = Remote::new(&f);
        assert!(r.connect(&format!(" {ID}\n"), Duration::from_secs(20)), "{}", r.status());
        assert_eq!((&f).kept().unwrap(), format!("{ID}\nR1"));
        assert!(r.send(Command::Next));
        let log = f.log.lock().unwrap();
        assert!(log[0].contains("code=abc&") && log[0].ends_with(&format!("code_verifier={}", base64url(&[7; 32]))));
        assert_eq!(log[1], "POST next A1 ");
    }

    #[test]
    fn says_why_when_it_does_not_connect() {
        let f = fake(None, &[]);
        let r = Remote::new(&f);
        assert!(!r.connect("https://evil.example/&x=", Duration::ZERO) && r.status().contains("32 letters"));
        let f = Fake { decline: true, ..fake(None, &[]) };
        let r = Remote::new(&f);
        assert!(!r.connect(ID, Duration::from_secs(20)) && r.status().contains("declined") && !r.connected());
    }

    #[test]
    fn refreshes_once_keeps_the_new_token_and_toggles_without_asking() {
        let new = (200, r#"{"access_token":"A2","refresh_token":"R2"}"#);
        let f = fake(Some("R0"), &[(200, r#"{"access_token":"A1"}"#), (401, ""), new, (403, ""), (204, "")]);
        let r = Remote::new(&f);
        // no refresh token in the first answer: R0 stays; then the access token is refused and renewed
        *r.access.lock().unwrap() = None;
        r.token(false).unwrap();
        assert!((&f).kept().unwrap().ends_with("\nR0"));
        assert!(!r.call("PUT", "pause").is_err() && (&f).kept().unwrap().ends_with("\nR2"));
        f.replies.lock().unwrap().splice(.., [(403, ""), (204, "")]);
        f.log.lock().unwrap().clear();
        assert!(r.send(Command::PlayPause));
        assert_eq!(*f.log.lock().unwrap(), ["PUT pause A2 ", "PUT play A2 "]);
        f.replies.lock().unwrap().push((204, ""));
        assert!(r.send(Command::Seek(Duration::from_millis(61_500))));
        assert!(f.log.lock().unwrap()[2].contains("position_ms=61500"));
    }

    #[test]
    fn quick_clicks_share_one_refresh() {
        let f = fake(Some("R0"), &[GRANT, (204, ""), (204, ""), (204, ""), (204, "")]);
        let r = Remote::new(&f);
        std::thread::scope(|s| (0..4).for_each(|_| _ = s.spawn(|| assert!(r.send(Command::Next)))));
        assert_eq!(f.log.lock().unwrap().iter().filter(|l| l.contains("POST token")).count(), 1);
    }

    #[test]
    fn only_a_dead_sign_in_is_thrown_away() {
        for (reply, kept, says) in [((0, ""), true, "reached"), ((503, "oops"), true, "reached"), ((400, r#"{"error":"invalid_client"}"#), true, "Client ID"), ((400, r#"{"error":"invalid_grant"}"#), false, "again")] {
            let f = fake(Some("R0"), &[reply]);
            let r = Remote::new(&f);
            assert!(!r.send(Command::Next));
            assert!(r.connected() == kept && r.status().contains(says), "{reply:?}: {}", r.status());
        }
        let f = fake(Some("R0"), &[GRANT, (404, "")]);
        let r = Remote::new(&f);
        assert!(!r.send(Command::Next) && r.status().contains("any device"));
        r.disconnect();
        assert!(!r.connected() && r.status().is_empty());
    }

    #[test]
    fn takes_the_widest_cover_of_the_right_track() {
        let json = r#"{ "context" : null, "item" : { "album" : { "images" : [ { "height" : 640, "url" : "https://i.scdn.co/image/big" }, { "url" : "https://i.scdn.co/image/small" } ], "name" : "First" }, "name" : "Say \"Hi\"" } }"#;
        assert_eq!(sleeve(json, "Say \"Hi\"").unwrap(), "https://i.scdn.co/image/big");
        assert_eq!(sleeve(json, "The one before"), None);
        assert_eq!(sleeve(&json.replace("i.scdn.co", "evil.example"), "Say \"Hi\""), None);
        assert_eq!(sleeve(r#"{"item":null}"#, "x"), None);
    }

    #[test]
    fn base64_without_padding() {
        assert_eq!([&b"f"[..], b"fo", b"foo", b"\xff\xef\xbe"].map(base64url), ["Zg", "Zm8", "Zm9v", "_---"]);
    }
}
