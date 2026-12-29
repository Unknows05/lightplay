<p align="center"><img src="assets/lightplay.svg" width="96" alt="LightPlay logo"></p>

<h1 align="center">LightPlay</h1>

<p align="center">A warm, simple video player that also copies your camera cards, and checks every file.</p>

![Home screen with folders](docs/screenshots/light.png)

| Dark mode | Watching |
|---|---|
| ![Home screen in dark blue](docs/screenshots/dark.png) | ![A video playing](docs/screenshots/player.png) |

## Camera cards, without the worry

![Clips on a camera card](docs/screenshots/card-footage.png)

Plug in your card and LightPlay shows how full it is. Look through the clips and press
**Copy videos**. It puts them in a folder named `date - project - camera`, then reads
every copy back and compares it with the card before it says "done". It never deletes,
renames or changes anything on your card. Photos stay on the card unless you switch them on.

## What you get
- Plays almost any video or music file, with subtitles and several sound tracks
- **Home** with folders you can add or remove, and your recently played videos
- Continues where you stopped
- Records your screen, camera or sound
- A light look and a dark blue look

## Recording (Linux)
**Record** shows the screen or camera before you start, a microphone level bar, a
3-second count-down and three qualities. A button near the clock records the whole
screen without opening LightPlay, and you can give it a key in **Settings**.
Screen recording needs the Xorg desktop session.

## Which computers?
| | |
|---|---|
| **Linux** | Ready. [Download](https://github.com/Unknows05/lightplay/releases/latest) |
| **Windows** | Still being developed. A download will appear here when it is ready. |
| **Mac** | Still being developed. A download will appear here when it is ready. |

## Install on Linux

Pick **one** of the two ways. The first is the easiest.

### Way 1: Download the app (no Terminal)

For a 64-bit PC with Ubuntu 22.04 or newer, Debian 12 or newer, or a system based on them.
Everything LightPlay needs is inside the one file.

1. **[Download LightPlay](https://github.com/Unknows05/lightplay/releases/latest/download/LightPlay-x86_64.AppImage)** (about 90 MB).
2. Open your **Downloads** folder, right-click the file, and choose **Properties**.
3. Switch on **Executable as Program**, then close that window.
4. **Double-click** the file. LightPlay opens.
5. Press **Add LightPlay** when it asks. It is now in your applications like any other app, and you can delete the download.

**Update:** download the new file, open it, then go to **Settings** and press **Remove LightPlay from your applications**, then **Add LightPlay to your applications**. Your settings are kept.

**Remove it:** see [Uninstall](#uninstall).

### Way 2: Install with the Terminal (Ubuntu 24.04)

This builds LightPlay on your computer. You only do it once. It takes a few minutes, mostly waiting.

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

**Update:** `cd ~/lightplay && git pull && ./install.sh`

**Remove it:** see [Uninstall](#uninstall).

## Uninstall

Use the part that matches how you installed it.

### If you downloaded the app (Way 1)
1. Open **LightPlay**.
2. Press **Settings** at the top.
3. Press **Remove LightPlay from your applications**.
4. Close LightPlay. If the file you downloaded is still in **Downloads**, move it to the Trash.

If you never pressed **Add LightPlay**, just move the downloaded file to the Trash. If you chose a
shortcut key or switched on the icons near the clock, set them to off in **Settings** first.

### If you installed with the Terminal (Way 2)
1. Close LightPlay.
2. Open the Terminal (`Ctrl` + `Alt` + `T`), paste this line and press `Enter`:

```sh
cd ~/lightplay && ./install.sh --uninstall
```

3. To delete the downloaded code too: `rm -rf ~/lightplay`

### What stays, and how to delete it
Uninstalling keeps **your recordings** (in `Videos/lightplay` and `Music/lightplay`), the videos you
copied from cards, and your settings.

To delete the settings and the list of copied clips as well (your videos are not touched):

```sh
rm -rf ~/.config/lightplay ~/.local/share/lightplay ~/.cache/lightplay
```

The tools installed in Way 2 (`ffmpeg`, `libmpv2`, Rust) are left alone, because other apps may use them.

## If something goes wrong
- **Nothing happens when you double-click the downloaded file:** check step 3, that it may run as a program.
- **`cargo: command not found`** (Way 2): close the Terminal, open it again, and repeat step 4.
- **The video is black** (common in a virtual machine): start LightPlay with
  `LIGHTPLAY_MPV_OPTS=gpu-dumb-mode=yes` in front of the command.
- **Screen recording does not work:** on the login screen, choose *Ubuntu on Xorg*.
- Anything else: [open an issue](https://github.com/Unknows05/lightplay/issues) and say what you saw.

## Using it
- **Open a video:** press the **Open** folder, or drag a file onto the window.
- **Everything else:** the **More** button at the bottom right, or right-click the video.
- **Keys:** *More > Help and shortcuts* lists them.

## Licence
[GPL-3.0-or-later](LICENSE). Made by [Unknows05](https://github.com/Unknows05).
Playback is by [mpv](https://mpv.io); clip information and pictures are by [FFmpeg](https://ffmpeg.org).
