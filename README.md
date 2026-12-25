# Tonearm

A turntable on your desktop, lit by the album you are playing.

**[Download for Windows](https://github.com/harshitpoooonia-star/tonearm/raw/downloads/Tonearm.exe)** (15 MB, Windows 10 or 11, 64-bit)
&nbsp;·&nbsp;
**[Download for Mac](https://github.com/harshitpoooonia-star/tonearm/raw/downloads/Tonearm-mac.zip)** (27 MB, macOS 13 or later, Apple silicon or Intel)

![A record playing on a walnut desk, the wall glowing in the colours of its cover, played records piled at the side](docs/night.jpg)

| Morning | Listening bar |
|---|---|
| ![The morning room, sunlight from a window on the wall](docs/morning.jpg) | ![The listening bar, a black turntable and bottles in front of a slatted wall](docs/bar.jpg) |

## Install

Tonearm is not signed with a paid certificate, so both systems warn you the first time you open it.

**Windows**

1. Run `Tonearm.exe`. There is nothing to install.
2. If SmartScreen appears, click More info, then Run anyway.

**Mac**

1. Unzip `Tonearm-mac.zip`, move Tonearm to Applications and open it. macOS blocks it once.
2. Open System Settings > Privacy & Security, scroll down and click **Open Anyway**. On macOS 13 or 14, right-click the
   app and choose Open instead.
3. When it asks to control Spotify or Music, click **Allow**. That is how it sees what is playing.

Then play something. Tonearm lives in the tray on Windows and in the menu bar on the Mac: Settings and Quit are there.

## What it does

- **Light from the cover.** Its four quarters light the desk and its two main colours light the wall.
- **Three rooms:** night, morning and a listening bar. Or keep your own wallpaper behind the turntable.
- **Click things.** The record plays and pauses, the sleeve skips, the lamp switches. Click where the needle travels and
  the track jumps to that moment.
- **A pile of played records.** The last five covers, newest on top. Play one again and it comes off the pile.
- **Synced lyrics on the wall**, if you turn them on in Settings.
- **Works with** any Windows player that shows up in the system media controls, and with Spotify and Apple Music on the Mac.

| On macOS | On Windows |
|---|---|
| ![Tonearm behind the Dock on a Mac](docs/mac.jpg) | ![Tonearm behind the desktop icons on Windows](docs/windows.jpg) |

## Privacy

No account needed and no telemetry. It goes online only for:

- **Covers on the Mac:** Spotify's own link or, when the Music app has no picture, a search of Apple's catalogue by artist and title.
- **Lyrics, off by default:** artist, title and length go to [lrclib.net](https://lrclib.net), unless the Mac's Music app has
  timed lyrics saved in the track. Spotify and Apple don't let other apps read their synced lyrics.
- **Spotify on other devices, off by default:** see below.

<details>
<summary><b>Control Spotify on your phone or speakers</b> (optional, needs Premium)</summary>

1. Create an app in [Spotify's dashboard](https://developer.spotify.com/dashboard) with the redirect address
   `http://127.0.0.1:8000/callback`.
2. Paste its Client ID in Tonearm's Settings and press Connect.

It is used only when the player on this computer can't do what you asked. On Windows it also fetches a sharper cover for
the sleeve, 640 pixels instead of 233. The sign-in is kept in Windows Credential Manager or the Mac keychain, and Spotify
ends it after six months.
</details>

## What has been tested

| Tested on build machines | Not tested yet |
|---|---|
| macOS 15, Apple silicon: Apple Music playing, cover, light, jumping and pausing by click | Spotify, on any system |
| Windows Server 2025 (the Windows 11 desktop): a test player, cover, light, pile, settings and clicks | Lyrics inside the apps |
| Windows Server 2022: starts, draws and opens Settings, no music | Windows 10 PCs, Intel Macs, large displays |

## Why it is light

The room is path-traced once, ahead of time, with every light stored as its own layer. Light adds up, so a new
album only needs a weighted sum of those layers: one short burst of work per track. The system compositor turns
the record. In a 3:30 track the app wakes 37 times, only to move the arm, plus once per line if lyrics are on. Once
the arm is parked or the desktop is covered it does not wake at all. `cargo run --release --example cost` (add
`-- lyrics`) measures the shared core on Linux: about 1 s of CPU per track, 0.45% of one core, with or without lyrics.
Peak memory there is about 71 MB, over the 60 MB goal.

Measured by CI on build machines with a 1024 x 768 display and a test track playing:

| | App CPU | Compositor CPU | Memory |
|---|---|---|---|
| Windows Server 2025 (the Windows 11 desktop) | up to 0.03% | up to 0.16% | 7 to 8 MB |
| macOS 15, Apple silicon | 0.03 to 0.05% | 0.26 to 0.39% | 31 to 37 MB |

## For developers

| Path | What it is |
|---|---|
| `scene/room.py`, `scene/bake.py` | The 3D scene (Blender Cycles) and the step that packs it into `assets/` |
| `src/light.rs`, `src/room.rs` | Cover to colours, colours to picture |
| `src/deck.rs` | When to wake, tested with a fake player |
| `src/lyrics.rs`, `src/settings.rs` | Lyrics lookup and timing; the one table every settings panel is built from |
| `src/spotify.rs` | Optional Spotify control: sign-in with PKCE and five commands |
| `src/apple.rs` | Fills the gaps Apple Music leaves in covers and names |
| `src/win.rs`, `src/mac.rs` | The two native apps |
| `preview/` | The same core compiled for the browser |

### Build

    cargo test --release
    cargo build --release                                  # Windows
    packaging/mac.sh                                       # macOS, makes dist/Tonearm.zip
    cargo run --release --example still tests/covers/sun.png out.png

CI runs the real app on Windows and macOS, clicks the record and the needle's path, plays a track in the real Music app on the Mac,
and fails above 0.1% app CPU, 1% added compositor CPU or 60 MB.
