# Tonearm

A turntable on your desktop, lit by the album you are playing. Windows 10/11 and macOS 13+.

- The cover is a light source: its four quarters light the desk, its two main colours light the wall.
- Three rooms: night, morning and a listening bar.
- Played records pile up on the desk, the last five covers, newest on top. Play one again and it comes off the pile.
- Synced lyrics on the wall, in a colour that reads in the room's light. Off until you turn them on.
- Click the strip the needle travels along to put it down there: the track jumps to that moment.
- Click the record to play or pause, the sleeve to skip, the lamp to switch it.
- The tray or menu bar icon has the player buttons and Settings: room, strength of the cover light, lyrics, lamp,
  pile, your own wallpaper behind the turntable, which displays, open at login.
- Windows: any player that shows up in the system media controls. Mac: Spotify and Apple Music.
- Covers come from the player: Spotify's own cover, Apple Music's own picture, or Apple's public catalogue when the
  Music app has none.
- Lyrics come from the Music app on the Mac when a track has timed lyrics saved in it, otherwise from
  [lrclib.net](https://lrclib.net). Neither Spotify nor Apple lets other apps read their own synced lyrics.
- Optional: control Spotify on your phone or speakers too. Needs Premium and your own free app in
  [Spotify's dashboard](https://developer.spotify.com/dashboard) with the redirect address
  `http://127.0.0.1:8000/callback`; paste its Client ID in Settings. Commands go this way only when the player on this
  computer can't do them. On Windows it also fetches the 640 pixel cover for the sleeve, because Spotify gives the
  system one of 233. The light, the label and the small covers on the pile use the system's picture. Spotify ends each sign-in after six
  months. The sign-in is kept in Windows Credential Manager or the Mac keychain.
- No account needed and no telemetry. It only goes online for covers on the Mac (Spotify's link, or artist and title to
  Apple's catalogue) and, with lyrics on, to send artist, title and length to lrclib.net.
  With Spotify connected, it also sends your commands to Spotify and, on Windows,
  asks it for the current cover.

## Install

The builds are not signed with a paid certificate, so both systems warn the first time.

- Windows 10 or 11, 64-bit: run `Tonearm.exe`. If SmartScreen stops it: More info, Run anyway.
- macOS 13 or later, Apple silicon or Intel: unzip, move Tonearm to Applications and open it. macOS refuses once. Then
  open System Settings, Privacy & Security, scroll down and click Open Anyway. (On macOS 13 and 14, right-click the
  app and choose Open.) When it asks to control Spotify or Music, choose Allow: that is how it sees what is playing.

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

Not covered: a real Windows 10 PC, an Intel Mac, large displays, and Spotify itself.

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

## Build

    cargo test --release
    cargo build --release                                  # Windows
    packaging/mac.sh                                       # macOS, makes dist/Tonearm.zip
    cargo run --release --example still tests/covers/sun.png out.png

CI runs the real app on Windows and macOS, clicks the record and the needle's path, plays a track in the real Music app on the Mac,
and fails above 0.1% app CPU, 1% added compositor CPU or 60 MB.
