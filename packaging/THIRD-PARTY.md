# Programs shipped with LightPlay

LightPlay itself is GPL-3.0-or-later: <https://github.com/Unknows05/lightplay>

| Part | Used for | Licence | Where it comes from | Source code |
|---|---|---|---|---|
| mpv / libmpv | playback | GPL-2.0-or-later | Windows: <https://github.com/shinchiro/mpv-winbuild-cmake> (release 20261210); macOS: Homebrew | <https://github.com/mpv-player/mpv> |
| FFmpeg | clip information, thumbnails | GPL-3.0 | Windows: <https://github.com/GyanD/codexffmpeg> (release 9.1); macOS: Homebrew | <https://ffmpeg.org/download.html> |
| Vulkan loader | graphics, only if Windows has none | Apache-2.0 | Windows: <https://vulkan.lunarg.com> (runtime 1.4.370.0) | <https://github.com/KhronosGroup/Vulkan-Loader> |

The Linux single file (AppImage) holds mpv, FFmpeg and the libraries they need exactly as Ubuntu 22.04 ships them;
their licences and source code are at <https://packages.ubuntu.com>.

The libraries these are built from keep their own licences; see the pages above.
