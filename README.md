# Tonearm

A turntable for whatever you play, lit by the album's cover. In its own window and, if you like, on your desktop.

| [![Download for Windows](docs/get-windows.svg)](https://github.com/harshitpoooonia-star/tonearm/raw/downloads/Tonearm-Setup.exe) | [![Download for Mac](docs/get-mac.svg)](https://github.com/harshitpoooonia-star/tonearm/raw/downloads/Tonearm.dmg) |
|:---:|:---:|
| Windows 10 (1809) or 11 · 77 MB | macOS 13 or later, Apple silicon or Intel · about 85 MB |

![A record playing on a walnut desk, the wall glowing in the colours of its cover, played records piled at the side](docs/night.jpg)

| Morning | Listening bar |
|---|---|
| ![The morning room, sunlight from a window on the wall](docs/morning.jpg) | ![The listening bar, a black turntable and bottles in front of a slatted wall](docs/bar.jpg) |

![The six record players: classic, horn, glass, upright, club and suitcase](docs/players.jpg)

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
4. The introduction has a button for Spotify and one for Apple Music. Click it and macOS asks whether Tonearm may control that
   player: click **Allow**. That is how it sees what is playing. If you said no, Tonearm's window has a button to change it.

To remove Tonearm, quit it and drag it from Applications to the Trash.

## Using it

Tonearm always opens as a window. The first time, a short introduction shows what it can do on made-up records, asks what it
needs to ask and lets you pick a room. You can skip it, and see it again from Settings.

After that the room fills the window, and what you need floats on it as glass: the player at the bottom, the rooms and the
settings at the top right. On macOS 26 that is Apple's own Liquid Glass. Older Macs and Windows get glass that Tonearm draws
from the room behind it. If your system is set to less transparency or more contrast, the glass turns solid and gets clear edges.
Close it and Tonearm stays by the clock (Windows) or in the menu bar (Mac), where you can also play, skip, open the window
and quit.

Both of these are off until you switch them on:

- **The turntable on your desktop**, behind the icons, in place of the wallpaper.
- **Starting when you log in.** The window opens then, too.

![Tonearm's window](docs/window.jpg)

### Music videos on the sleeve

Play a song on YouTube or YouTube Music in your browser, and Tonearm plays its video on the record sleeve. The sound stays in the
browser. Click the sleeve and the YouTube tab comes to the front. On the Mac the tab also turns the record and the buttons work it; on
Windows they do that already.

1. In Tonearm's Settings, switch on **Music videos on the sleeve** and click **Add to Browser**. Tonearm puts a folder called "Tonearm
   for YouTube" on your computer and opens the place it is in.
2. Give that folder to your browser, once:

| Browser | How | It stays |
|---|---|---|
| Chrome, Brave, Opera, Vivaldi, Arc and others like them | Open `chrome://extensions`, switch on **Developer mode**, click **Load unpacked** and choose the folder | yes |
| Edge | The same at `edge://extensions` | yes |
| Firefox 140 or later | Open `about:debugging#/runtime/this-firefox`, click **Load Temporary Add-on** and choose `manifest.json` in the folder | until Firefox closes |
| Safari 26 | Safari > Settings > Advanced: switch on **Show features for web developers**. Then, under Developer, **Add Temporary Extension** and choose the folder | until Safari closes, at most a day |

3. Reload the YouTube tab. Settings in Tonearm then says that your browser is connected.

Firefox keeps only extensions that Mozilla has signed, and Safari only those from a paid Apple developer, so those two forget it.

The cover stays when a song has no video, when its owner doesn't allow it outside YouTube, while the room winds down or an album plays in the dark, and while your
system is set to less motion. Windows 10 may need [Microsoft's WebView2](https://developer.microsoft.com/microsoft-edge/webview2/).

**Something wrong?** Click Open Log Folder in Settings and send `log.txt`. It holds no track names.

## What it does

- **Light from the cover.** Its four quarters light the desk and its two main colours light the wall.
- **Six record players:** the classic one, a gramophone with a horn and a crank, a glass one with a motor of its own, one that
  stands upright, a DJ deck and a suitcase from the sixties. Each starts and stops in its own way, by the part made for it.
- **Three rooms:** night, morning and a listening bar. On the desktop you can also keep
  your own wallpaper behind the turntable.
- **Snow**, if you like. It falls while music plays and settles on the taskbar, or around the Dock. Brush it away with the
  pointer. Off by default, because it keeps the screen moving.
- **Click things.** The record plays and pauses, the sleeve skips, the lamp switches. Click where the needle travels and
  the track jumps to that moment.
- **A pile of played records.** The last five covers, newest on top. Play one again and it comes off the pile.
- **Synced lyrics on the wall**, if you turn them on in Settings. Plain, in chalk, in print, or as a neon sign filled
  with the colour of the cover.
- **Music videos on the sleeve,** off by default, [when you play YouTube in a browser](#music-videos-on-the-sleeve).
- **A photo of yours, in a frame** above the lamp, lit by the room it hangs in.
- **Things of yours on the desk.** A plant, a mug, books or a camera, in three places, each lit by the lamp and the cover.
- **Mixtapes.** Put up to ten songs you play in order, give the tape a title and say who it is for. Tonearm paints a sleeve from the
  colours of their covers, in one of three designs, and saves it as a picture for you to send.
- **Closer views.** The desktop can show the whole room, or move in on the sleeve and the turntable. Over your own
  wallpaper the turntable can stand smaller.
- **Sleeve notes.** Turn the sleeve over and write on the back. The note is there again whenever that record plays.
- **Loved records.** Their sleeves show the wear of being taken out often, and no two wear alike.
- **One side.** Set aside 22 minutes, for reading or for nothing. The arm crosses the record once, the music stops with
  the song, and you can turn the record over.
- **An album in the dark.** For one album everything but the record goes dark. The light comes back when the album is over.
- **Chalk marks.** Mark a moment you want to find again. A chalk line stays on the record there, and a click brings the arm to it.
- **Winding down.** Half an hour in which the room goes dark, and then the music stops.
- **A room that follows your day**, from the first light to the last, if you like. By your computer's clock.
- **Your own words on the wall**, or a quiet question for each song.
- **A listening diary, off by default.** What you played on a day, and a line about it. Once it's on, it also gives you:
  - **The crate.** Every record you have played. Sort them by colour, or see which ones gather dust. Take one out and it
    stands in the room in its own light, with buttons that look for it in Spotify or Apple Music.
  - **On this day.** While nothing plays, a record from a year ago today stands in the room, or one from a month or a week ago.
  - **A year in colour.** Every day has the colour of the record that played longest.
  - **A letter for each month,** written on your computer from nothing but the diary.
  - **Records that wear.** The more days you play one, the more its sleeve shows it.
- **Works with** any Windows player that shows up in the system media controls, and with Spotify and Apple Music on the Mac.

| On macOS | On Windows |
|---|---|
| ![Tonearm behind the Dock on a Mac](docs/mac.jpg) | ![Tonearm behind the desktop icons on Windows](docs/windows.jpg) |

## Privacy

No account needed and no telemetry. Sleeve notes, chalk marks, mixtapes, your words and the diary stay in a few files on your computer
(`%LOCALAPPDATA%\Tonearm` or `~/Library/Application Support/Tonearm`). The diary is off until you switch it on, nothing you
play is written down while it is off, and switching it off offers to delete what it has. The diary also keeps small copies
of the covers, which go when the diary goes. Notes and marks carry no names of records. A mixtape does,
but only of the songs you put on it.

Tonearm goes online only for:

- **Covers on the Mac:** Spotify's own link or, when the Music app has no picture, a search of Apple's catalogue by artist and title.
- **Lyrics, off by default:** artist, title and length go to [lrclib.net](https://lrclib.net), unless the Mac's Music app has
  timed lyrics saved in the track. Spotify and Apple don't let other apps read their synced lyrics.
- **New versions:** at start it reads one small file here on GitHub, and only tells you if there is a newer one. You can switch
  that off.
- **Music videos, off by default:** YouTube's own player shows them, without a sound, so YouTube sees the video play a second time. What
  the tab plays goes from your browser to Tonearm inside your computer, and only from a browser's extension, never from a web page.
- **Spotify on other devices, off by default:** see below.

<details>
<summary><b>Control Spotify on your phone or speakers</b> (optional, needs Premium)</summary>

1. Create an app in [Spotify's dashboard](https://developer.spotify.com/dashboard) with the redirect address
   `http://127.0.0.1:8000/callback`.
2. Paste its Client ID in Tonearm's window and press Connect.

It is used only when the player on this computer can't do what you asked. On Windows it also fetches a sharper cover for
the sleeve, 640 pixels instead of 233. The sign-in is kept in Windows Credential Manager or the Mac keychain, and Spotify
ends it after six months.
</details>

## What has been tested

| Tested on build machines | Not tested yet |
|---|---|
| macOS 15: the introduction, macOS's permission question, Apple Music playing, cover, light, jumping and pausing by click | Spotify, on any system |
| Windows 11 and Windows Server 2025: the introduction, a test player, cover, light, window, desktop and clicks | Apple Music on Windows |
| Windows Server 2022: the introduction, window and desktop, no music | Lyrics of real songs inside the apps |
| macOS 26: the introduction, permission question, window and desktop | Windows 10 PCs, large displays |
| Chromium and Firefox: the extension, with a stand-in for YouTube | The extension in Safari, and real videos: YouTube doesn't play for build machines |

## Why it is light

The room is path-traced once, ahead of time, with every light stored as its own layer. Light adds up, so a new
album only needs a weighted sum of those layers: one short burst of work per track. The system compositor turns
the record. In a 3:30 track the app wakes 37 times, only to move the arm, plus once per line if lyrics are on. Once
the arm is parked or the desktop is covered it does not wake at all. `cargo run --release --example cost` (add
`-- lyrics`) measures the shared core on Linux: about 1 s of CPU per track, 0.45% of one core, with or without lyrics.
Peak memory there is about 71 MB, over the 60 MB goal.

Measured by CI on build machines with a small display and a test track playing, added to what the system uses anyway:

| | App CPU, on the desktop | App CPU, window open | Compositor CPU | Memory |
|---|---|---|---|---|
| Windows Server 2025 (the Windows 11 desktop) | 0.03 to 0.05% | 0.04 to 0.17% | up to 0.5% | 14 to 22 MB |
| Windows 11, ARM, no graphics card | 0.08 to 0.17% | 0.10 to 0.26% | up to 2.7% | 30 to 37 MB |
| macOS 26, Apple silicon | 0.04 to 0.10% | 0.14 to 0.31% | up to 5.1% | 45 to 55 MB |
| macOS 26, Intel | 0.04 to 0.07% | 0.12 to 0.29% | up to 3.6% | 38 to 45 MB |
| macOS 15, Apple silicon | 0.04 to 0.08% | 0.11 to 0.21% | up to 2.7% | 43 to 47 MB |
| macOS 15, Intel | 0.04 to 0.08% | 0.10 to 0.26% | up to 2.3% | 40 to 47 MB |

The Macs' compositor numbers are for a turning record on machines without a real graphics card, where a small dot turning
alone already costs 1.3 to 2.5%. While the record stands still, as with Reduce Motion, it is up to 1%. Nobody has measured
a real Mac or PC yet.

## For developers

| Path | What it is |
|---|---|
| `scene/room.py`, `scene/players.py`, `scene/bake.py` | The 3D rooms and record players (Blender Cycles) and the step that packs it into `assets/` |
| `src/light.rs`, `src/room.rs` | Cover to colours, colours to picture |
| `src/pics.rs` | The baked pictures, which a Mac app keeps once for both processors |
| `src/deck.rs` | When to wake, tested with a fake player |
| `src/pages.rs`, `src/tour.rs` | What the window shows on both systems, and the introduction's made-up records |
| `src/glass.rs`, `src/face.rs`, `src/letters.rs` | The glass, the controls and the lettering that Tonearm draws itself |
| `src/mine.rs`, `src/panels.rs` | Sleeve notes, loved records, words for the wall and the diary; their pages |
| `src/shelf.rs` | What a diary adds up to: records, kept covers, the year, the letter |
| `src/snow.rs` | The flakes, and a drift that grows and can be brushed away |
| `src/photo.rs` | The frame on the wall and the light on it |
| `src/side.rs`, `src/wear.rs` | Time set aside for music; how a sleeve ages |
| `src/lyrics.rs`, `src/settings.rs` | Lyrics lookup and timing; the table of every setting |
| `src/spotify.rs` | Optional Spotify control: sign-in with PKCE and a few commands |
| `src/apple.rs` | Fills the gaps Apple Music leaves in covers and names |
| `src/win.rs`, `src/mac.rs` | The two native apps; `win_snow.rs` and `mac_snow.rs` belong to them |
| `src/tube.rs`, `src/film.html` | What the browser's extension says, and the page with YouTube's player; `win_film.rs` and `mac_film.rs` put it on the sleeve |
| `extension/` | The extension for every browser |
| `src/log.rs` | The log file |
| `packaging/` | Installers, and the checks CI runs on real desktops |
| `preview/` | The same core compiled for the browser |

### Build

    cargo test --release
    cargo build --release                                  # Windows
    packaging/mac.sh                                       # macOS, makes dist/Tonearm.dmg
    cargo run --release --example still tests/covers/sun.png out.png

CI runs the real app on Windows and macOS, goes through the introduction with a real mouse, clicks the record and the
needle's path, on Windows also straight from another window and with an icon in the way, plays a track in the real
Music app on the Mac, and fails when two measurements in a row are above 60 MB, 0.1% app CPU (0.2% on the Mac with the
window open) or 1% added compositor CPU. Two machines without a graphics card have higher limits: the Windows 11 one
is an ARM machine that translates the program, with 0.2% and 2%, or 3% while two records turn at once, and a Mac's
window server may use 2% more than it takes for a bare turning dot, or 3% with the window open.
