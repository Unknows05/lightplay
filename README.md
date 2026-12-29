# LightPlay

A small video player in Rust that also copies your camera cards safely.
By [Unknows05](https://github.com/Unknows05).

## What it does
- Plays video and audio through libmpv: playlist, subtitles, audio tracks,
  chapters, speed, A-B repeat, picture controls, screenshots, resume.
- **Home**: frosted folders (Open at first; add Card footage, Recordings and
  Favorites) and a small row of recently played files, which can be turned off.
- **Camera cards**: play and select clips, then copy every file into a folder
  named `date - project - camera`. Each copy is read back from the disk and
  compared before it counts. LightPlay never deletes, renames or changes your
  clips. Eject an external drive before unplugging it.
- **Record** the screen, camera or sound (Linux).
- Light (warm) and dark (dark blue) themes.

**More** (bottom right, or right-click the video) holds everything else, and
*Help and shortcuts* lists the keys.

## Windows and Mac
Early builds are under [Releases](https://github.com/Unknows05/lightplay/releases):
a setup wizard for Windows and a `.dmg` for Mac. Recording and the card icon near
the clock are Linux only for now.

## Linux
    ./install.sh               # build and install into ~/.local, no sudo
    ./install.sh --uninstall
    cargo test

Needs Rust, `ffmpeg`, and on a system without libmpv also `apt-get`.
On a virtual machine with a black picture, run with
`LIGHTPLAY_MPV_OPTS=gpu-dumb-mode=yes`.

## Licence
GPL-3.0-or-later. LightPlay uses [mpv/libmpv](https://mpv.io) for playback and
[FFmpeg](https://ffmpeg.org) for clip information, thumbnails and recording.
