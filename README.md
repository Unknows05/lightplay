<p align="center"><img src="assets/lightplay.svg" width="96" alt="LightPlay logo"></p>

<h1 align="center">LightPlay</h1>

<p align="center">A warm, simple video player that also copies your camera cards, and checks every file.</p>

![Home screen with folders](docs/screenshots/light.png)

| Dark mode | Watching |
|---|---|
| ![Home screen in dark blue](docs/screenshots/dark.png) | ![A video playing](docs/screenshots/player.png) |

## Camera cards, without the worry

![Clips on a camera card](docs/screenshots/card-footage.png)

Plug in your card, look through the clips, and press **Copy everything**. LightPlay
puts them in a folder named `date - project - camera`, then reads every copy back
and compares it with the card before it says "done". It never deletes, renames or
changes anything on your card.

## What you get
- Plays almost any video or music file, with subtitles and several sound tracks
- **Home** with folders you can add or remove, and your recently played videos
- Continues where you stopped
- Records your screen, camera or sound
- A light look and a dark blue look

## Which computers?
| | |
|---|---|
| **Linux** | Ready. Made and used on Ubuntu 24.04. |
| **Windows** | Still being developed. A download will appear here when it is ready. |
| **Mac** | Still being developed. A download will appear here when it is ready. |

## Install on Linux (Ubuntu)

You only do this once. It takes a few minutes, mostly waiting.

**1. Open the Terminal.** Press `Ctrl` + `Alt` + `T`.

**2. Get the tools.** Copy this line, paste it with `Ctrl` + `Shift` + `V`, and press `Enter`.
It asks for your password; nothing shows while you type it, which is normal.

```sh
sudo apt update && sudo apt install -y git curl build-essential ffmpeg libmpv2
```

**3. Get Rust,** the language LightPlay is written in. When it asks a question, just press `Enter`.

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
```

**4. Download and install LightPlay.**

```sh
git clone https://github.com/Unknows05/lightplay.git
cd lightplay
./install.sh
```

**5. Done.** Press the `Super` (Windows) key, type **LightPlay**, and open it.

### Update to the newest version
```sh
cd ~/lightplay && git pull && ./install.sh
```

### Remove it
```sh
cd ~/lightplay && ./install.sh --uninstall
```

### If something goes wrong
- **`cargo: command not found`**: close the Terminal, open it again, and repeat step 4.
- **The video is black** (common in a virtual machine): start it with
  `LIGHTPLAY_MPV_OPTS=gpu-dumb-mode=yes ~/.local/bin/lightplay`
- **Screen recording does not work:** on the login screen, choose *Ubuntu on Xorg*.
- Anything else: [open an issue](https://github.com/Unknows05/lightplay/issues) and say what you saw.

## Using it
- **Open a video:** press the **Open** folder, or drag a file onto the window.
- **Everything else:** the **More** button at the bottom right, or right-click the video.
- **Keys:** *More > Help and shortcuts* lists them.

## Licence
[GPL-3.0-or-later](LICENSE). Made by [Unknows05](https://github.com/Unknows05).
Playback is by [mpv](https://mpv.io); clip information and pictures are by [FFmpeg](https://ffmpeg.org).
