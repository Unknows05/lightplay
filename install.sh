#!/bin/sh
# Build lightplay and install it for the current user only. No sudo needed.
#   ./install.sh              build and install
#   ./install.sh --uninstall  remove the program (settings are kept)
set -eu

src=$(cd "$(dirname "$0")" && pwd)
prefix="$HOME/.local"
lib="$prefix/lib/lightplay"
apps="$prefix/share/applications"
icons="$prefix/share/icons/hicolor/scalable/apps"

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/lightplay-cards.desktop"
    "$prefix/bin/lightplay" --set-hotkey off 2>/dev/null || true
    pkill -u "$(id -u)" -f -- "$prefix/bin/lightplay --watch-cards" || true
    rm -rf "$lib"
    rm -f "$prefix/bin/lightplay" "$apps/lightplay.desktop" "$icons/lightplay.svg"
    update-desktop-database "$apps" 2>/dev/null || true
    echo "lightplay removed."
    exit 0
fi

(cd "$src" && cargo build --release)

# If the system has no libmpv, keep a private copy of it and of whatever it still needs.
if ! ldconfig -p | grep -q 'libmpv\.so\.2'; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    packages=$(apt-get install -s --no-install-recommends libmpv2 | awk '/^Inst/{print $2}')
    # $packages is a list of package names, so it is split on purpose
    (cd "$work" && apt-get download $packages)
    for deb in "$work"/*.deb; do dpkg -x "$deb" "$work/root"; done
    rm -rf "$lib"
    mkdir -p "$lib"
    find "$work/root" -name '*.so.*' -exec cp -P {} "$lib/" \;
fi

install -Dm755 "$src/target/release/lightplay" "$prefix/bin/lightplay"
install -Dm644 "$src/assets/lightplay.svg" "$icons/lightplay.svg"
# An old icon index in this folder would hide the new icon, so rebuild it.
if [ -f "$prefix/share/icons/hicolor/icon-theme.cache" ]; then
    gtk-update-icon-cache -q -f -t "$prefix/share/icons/hicolor" || true
fi
mkdir -p "$apps"
cat > "$apps/lightplay.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=LightPlay
GenericName=Media Player
Comment=Video player with camera card copy and check
Exec="$prefix/bin/lightplay" %F
Icon=lightplay
Terminal=false
Categories=AudioVideo;Video;Player;
StartupWMClass=lightplay
MimeType=video/mp4;video/x-matroska;video/webm;video/x-msvideo;video/quicktime;video/mpeg;video/x-flv;video/x-ms-wmv;video/3gpp;video/ogg;video/mp2t;audio/mpeg;audio/mp4;audio/flac;audio/ogg;audio/x-wav;audio/x-matroska;
DESKTOP
update-desktop-database "$apps" 2>/dev/null || true
# Start (or restart) the small card watcher, unless it was switched off in Settings.
if [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
    "$prefix/bin/lightplay" --install-watcher
fi
echo "Installed. Look for LightPlay in your applications."
