# Tonearm

A turntable for the music you are playing, lit by its album cover. In a window or, if you like, on your desktop.

| [![Download for Windows](docs/get-windows.svg)](https://github.com/harshitpoooonia-star/tonearm/raw/downloads/Tonearm-Setup.exe) | [![Download for Mac](docs/get-mac.svg)](https://github.com/harshitpoooonia-star/tonearm/raw/downloads/Tonearm.dmg) |
|:---:|:---:|
| Windows 10 (1809) or 11 · 13 MB | macOS 13 or later, Apple silicon or Intel · 28 MB |

![A record playing on a walnut desk, the wall glowing in the colours of its cover, played records piled at the side](docs/night.jpg)

| Morning | Listening bar |
|---|---|
| ![The morning room, sunlight from a window on the wall](docs/morning.jpg) | ![The listening bar, a black turntable and bottles in front of a slatted wall](docs/bar.jpg) |

## Install

Tonearm has no paid signing certificate yet, so both systems warn you once. Only go on if you downloaded it from this page.

**Windows**

1. Open `Tonearm-Setup.exe`. If a blue box says "Windows protected your PC", click **More info**, then **Run anyway**.
2. Click through the installer. It needs no administrator. Tonearm is then in the Start menu.

There is also a [version without installer](https://github.com/harshitpoooonia-star/tonearm/raw/downloads/Tonearm.exe). To remove Tonearm, use Settings > Apps > Installed apps.

**Mac**

1. Open `Tonearm.dmg` and drag Tonearm onto Applications.
2. Open Tonearm from Applications. macOS blocks it the first time:

   ![macOS saying it could not verify Tonearm](docs/gate.png)

   Click **Done**, not Move to Trash.
3. Open System Settings > Privacy & Security, scroll down to Security and click **Open Anyway**, then confirm.
4. Tonearm asks for one permission, when you click **Allow** next to Spotify or Apple Music: macOS then asks whether it may
   control that app. That is how it sees what is playing. If you say no, Tonearm still opens and Settings has the button.

To remove Tonearm, quit it and drag it from Applications to the Trash.

## Using it

The first time, a tour of seven short screens shows what Tonearm does, lets you pick a room and asks two questions. Both
start as no: show the turntable on your desktop, and start at login.

![The tour: a record's cover lighting the room](docs/tour.png)

After that Tonearm opens its window: what is playing, play controls, the rooms and the settings. Close it and Tonearm stays
by the clock (Windows) or in the menu bar (Mac), with play controls. Open it again there, or by starting Tonearm again.

![Tonearm's window](docs/window.png)

**On your desktop:** switch on "Show the turntable on my desktop" and it sits behind your icons, on the displays you choose.
Switch it off and your own wallpaper is back.

**Something wrong?** Click Open Log Folder in Settings and send `log.txt`. It holds no track names.

## What it does

- **Light from the cover.** Its four quarters light the desk and its two main colours light the wall.
- **Three rooms:** night, morning and a listening bar. On the desktop you can keep your own
  wallpaper behind the turntable.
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
- **New versions:** at start it reads one small file here on GitHub, and only tells you if there is a newer one. You can switch
  that off.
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

Every change runs on real desktops: the installer, the tour button by button, settings, closing and opening again, a crash,
an Explorer restart and uninstalling.

| Tested on build machines | Not tested yet |
|---|---|
| macOS 15, Apple silicon and Intel: also Apple Music playing, jumping and pausing by click | Spotify, on any system |
| Windows 11 (Arm) and Windows Server 2025: also a test player, cover, light and clicks | Lyrics inside the apps |
| Windows Server 2022: no music there | Windows 10 PCs, large displays, sleep and unplugging a display |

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
| Windows 11, Windows Server 2025, record still | 0.00% | 0.00% | 10 to 28 MB |
| macOS 15, Apple silicon, record turning | 0.06% | 0.33% | 38 MB |
| macOS 15, Intel, record turning | 0.03% | 0.16% | 41 MB |

The Windows build machines have no graphics card. There every moving pixel is work for the processor: a turning record cost
1.5 to 2% and even an 8 pixel dot about 1%. So on such PCs, mostly virtual machines, Tonearm keeps the record still. With a
graphics card it turns, which these machines can't measure.

## For developers

| Path | What it is |
|---|---|
| `scene/room.py`, `scene/bake.py` | The 3D scene (Blender Cycles) and the step that packs it into `assets/` |
| `src/light.rs`, `src/room.rs` | Cover to colours, colours to picture |
| `src/deck.rs` | When to wake, tested with a fake player |
| `src/lyrics.rs`, `src/settings.rs` | Lyrics lookup and timing; the one table every setting is built from |
| `src/spotify.rs` | Optional Spotify control: sign-in with PKCE and five commands |
| `src/apple.rs` | Fills the gaps Apple Music leaves in covers and names |
| `src/pages.rs` | The window and the tour, described once for both systems |
| `src/win.rs`, `src/win_window.rs`, `src/mac.rs`, `src/mac_window.rs` | The two native apps and their windows |
| `src/log.rs` | The log file |
| `packaging/` | Installers, and the checks CI runs on real desktops |
| `preview/` | The same core compiled for the browser |

### Build

    cargo test --release
    cargo build --release                                  # Windows
    packaging/mac.sh                                       # macOS, makes dist/Tonearm.dmg
    cargo run --release --example still tests/covers/sun.png out.png

CI runs the real app on Windows and macOS, walks through the tour, clicks the record and the needle's path, plays a track in the real Music app on the Mac,
and fails above 0.1% app CPU, 1% added compositor CPU or 60 MB.
