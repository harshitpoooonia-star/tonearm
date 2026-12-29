//! A small file that says what the app did last, so a crash on someone else's computer can be understood.
//! It holds no track names and is never sent anywhere.
use std::io::Write;
use std::path::PathBuf;

/// Where the file is. Its folder is made on the first write.
pub fn path() -> PathBuf {
    let from = |k| PathBuf::from(std::env::var_os(k).unwrap_or_default());
    let dir = if cfg!(windows) { from("LOCALAPPDATA").join("Tonearm") } else { from("HOME").join("Library/Logs/Tonearm") };
    dir.join("log.txt")
}

/// What the last line of a proper goodbye starts with.
pub const QUIT: &str = "quit";

/// The app was running and never said goodbye. Ask before the first line of a new run.
pub fn broke() -> bool {
    let text = std::fs::read(path()).unwrap_or_default();
    ended_badly(&String::from_utf8_lossy(&text))
}

fn ended_badly(text: &str) -> bool {
    text.lines().last().and_then(|l| l.split_once("Z ")).is_some_and(|(_, what)| !what.starts_with(QUIT))
}

pub fn log(what: &str) {
    if cfg!(test) {
        return; // or the app would later take a test for a run that broke off
    }
    let p = path();
    _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
    let big = std::fs::metadata(&p).is_ok_and(|m| m.len() > 200_000);
    let file = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(p);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
    if let Ok(mut f) = file {
        _ = writeln!(f, "{} {what}", utc(now));
    }
}

/// Writes down where the program broke. Not the message, which can quote a title.
pub fn watch() {
    std::panic::set_hook(Box::new(|p| log(&format!("CRASH at {}", p.location().map_or("an unknown place".into(), |l| l.to_string())))));
}

/// Year, month and day of a day counted from the start of 1970, by the usual arithmetic.
pub fn civil(day: u64) -> (u64, u64, u64) {
    let z = day + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    (yoe + era * 400 + (m <= 2) as u64, m, d)
}

/// `2026-12-25 18:30:22Z`
fn utc(t: u64) -> String {
    let (y, m, d) = civil(t / 86400);
    format!("{y}-{m:02}-{d:02} {:02}:{:02}:{:02}Z", t / 3600 % 24, t / 60 % 60, t % 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_run_without_a_goodbye_is_noticed() {
        assert!(!super::ended_badly(""));
        assert!(!super::ended_badly("2026-12-25 18:30:22Z running\n2026-12-25 18:31:22Z quit by the user\n"));
        assert!(super::ended_badly("2026-12-25 18:30:22Z CRASH at src/x.rs:1:1\n"));
    }

    #[test]
    fn dates_are_right() {
        assert_eq!(super::utc(1_798_223_422), "2026-12-25 18:30:22Z");
        assert_eq!(super::utc(951_782_400), "2000-02-29 00:00:00Z");
    }
}
