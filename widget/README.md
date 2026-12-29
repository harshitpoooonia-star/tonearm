# Tonearm on the iPhone's Home Screen

A widget that runs in the Claude app (iOS 26.4 or later), since the repository has no iPhone app. It shows Tonearm's own rooms and record players, a side of 22 minutes, and the song that ListenBrainz knows from Spotify or Apple Music.

- `widget.js`, `widget.json`: the widget. The published copy is an artifact: https://claude.ai/artifact/Nja5HdDFECEYewsTonGxCF
- `pictures.py`: bakes its 2,016 pictures (82 MB) with `examples/still`.

The pictures are not in the working tree. `PICTURES` in `widget.js` names the commit that holds them, and GitHub serves them from there: never rewrite that commit away. For new pictures: bake them into `widget/pictures`, commit and push, put that commit into `PICTURES`, and remove the folder in the next commit. Merge by squash, so that they stay out of the history of `main`.
