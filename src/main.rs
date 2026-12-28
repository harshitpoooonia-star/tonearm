#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod letters;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::run();
    #[cfg(target_os = "macos")]
    mac::run();
    #[cfg(not(any(windows, target_os = "macos")))]
    eprintln!("Tonearm runs on Windows and macOS. Try: cargo run --example still");
}
