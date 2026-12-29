#!/bin/bash
# Build LightPlay.app and a .dmg on a Mac that has Homebrew's mpv, ffmpeg and dylibbundler.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$1
arch=$(uname -m)
app=dist/LightPlay.app
contents=$app/Contents
mkdir -p "$contents/MacOS" "$contents/Resources" "$contents/Frameworks"

cargo build --release
cp target/release/lightplay "$contents/MacOS/"
cp "$(brew --prefix ffmpeg)/bin/ffmpeg" "$(brew --prefix ffmpeg)/bin/ffprobe" "$contents/MacOS/"
cp -L "$(brew --prefix mpv)/lib/libmpv.2.dylib" "$contents/Frameworks/"
chmod u+w "$contents/MacOS/"* "$contents/Frameworks/"*

# The library still carries its Homebrew address as its own name.
install_name_tool -id @executable_path/../Frameworks/libmpv.2.dylib "$contents/Frameworks/libmpv.2.dylib"

# Copy every library these need into the app, and point them at the copies.
dylibbundler -b -of -cd -s "$(brew --prefix)/lib" -d "$contents/Frameworks" -p @executable_path/../Frameworks/ \
    -x "$contents/Frameworks/libmpv.2.dylib" -x "$contents/MacOS/ffmpeg" -x "$contents/MacOS/ffprobe" </dev/null

icons=dist/LightPlay.iconset
mkdir -p "$icons"
for size in 16 32 128 256 512; do
    sips -z $size $size assets/lightplay.png --out "$icons/icon_${size}x${size}.png" >/dev/null
    sips -z $((size * 2)) $((size * 2)) assets/lightplay.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$contents/Resources/LightPlay.icns"
cp LICENSE packaging/THIRD-PARTY.md "$contents/Resources/"

minimum=$(sw_vers -productVersion | cut -d. -f1).0
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleName</key><string>LightPlay</string>
    <key>CFBundleIdentifier</key><string>io.github.unknows05.lightplay</string>
    <key>CFBundleExecutable</key><string>lightplay</string>
    <key>CFBundleIconFile</key><string>LightPlay</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$minimum</string>
    <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST

# dylibbundler can write the same search path twice, and macOS then refuses the file.
for file in "$contents/Frameworks/"* "$contents/MacOS/"*; do
    otool -l "$file" | awk '/cmd LC_RPATH/{getline; getline; print $2}' | sort | uniq -c | while read -r count path; do
        while [ "$count" -gt 1 ]; do
            install_name_tool -delete_rpath "$path" "$file"
            count=$((count - 1))
        done
    done
done

# Apple silicon refuses to run changed, unsigned code: sign it for no one in particular.
find "$contents/Frameworks" "$contents/MacOS" -type f -exec codesign --force --sign - {} \;
codesign --force --sign - "$app"
codesign --verify --deep "$app"

# Nothing may still point at Homebrew, or it would fail on another Mac.
if otool -L "$contents/MacOS/"* "$contents/Frameworks/"* | grep -E '^\s+(/opt/homebrew|/usr/local)'; then
    echo "a library still points outside the app" >&2
    exit 1
fi

staging=dist/dmg
mkdir -p "$staging"
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
hdiutil create -volname LightPlay -srcfolder "$staging" -ov -format UDZO "dist/LightPlay-$version-$arch.dmg"
