# Tonearm on the iPhone's Home Screen

A widget that runs in the Claude app (iOS 26.4 or later), since the repository has no iPhone app. It shows Tonearm's own rooms and record players, a side of 22 minutes, and the song that ListenBrainz knows from Spotify or Apple Music.

- `widget.js`, `widget.json`: the widget. The published copy is an artifact: https://claude.ai/artifact/Nja5HdDFECEYewsTonGxCF
- `pictures.py`: bakes its 2,016 pictures (82 MB) with `examples/still`.

The pictures are not in the working tree. `PICTURES` in `widget.js` names the commit that holds them, and GitHub serves them from there: never rewrite that commit away. For new pictures: bake them into `widget/pictures`, commit and push, put that commit into `PICTURES`, and remove the folder in the next commit. Merge by squash, so that they stay out of the history of `main`.

Lyrics come from lrclib.net, as in the Mac app: artist, title and length go there. No service tells a widget how far a song is, so the lines keep time only after a tap on the line that is on, until the song ends or changes. Each line's bar is counted by iOS, so a late redraw never marks a wrong line; a pause or a jump in the player needs a new tap.

The widget can't play, pause or skip. Claude's Spotify connector has no tool for it, a widget may not hold a Spotify key, and its links open https addresses only, so it can't run a shortcut either. Apple's Shortcuts widget can stand under it for that.
