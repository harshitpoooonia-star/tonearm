#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod mac_window;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod win_window;

fn main() {
    #[cfg(windows)]
    win::run();
    #[cfg(target_os = "macos")]
    mac::run();
    #[cfg(not(any(windows, target_os = "macos")))]
    eprintln!("Tonearm runs on Windows and macOS. Try: cargo run --example still");
}
