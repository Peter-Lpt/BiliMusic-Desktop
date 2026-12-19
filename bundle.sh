#!/bin/sh
set -eu
cd "$(dirname "$0")"
case "$(uname -s)" in
  Darwin) ;;
  *) echo "Native bundling requires macOS and codesign." >&2; exit 1 ;;
esac
cargo build --locked
build_root=${CARGO_TARGET_DIR:-target}
output=${BM_BUNDLE_DIR:-target}
name="BiliMusic GPUI Local"
identifier=${BM_BUNDLE_ID:-local.bilimusic.gpui}
case "$identifier" in
  .*|*.|*..*|*[!A-Za-z0-9.-]*|'' ) echo "Invalid macOS bundle identifier." >&2; exit 1 ;;
esac
scratch=$(mktemp -d "${TMPDIR:-/tmp}/bilimusic-icon.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
mkdir "$scratch/BiliMusic.iconset"
xcrun clang -std=c11 -Wall -Wextra -framework CoreFoundation -framework CoreGraphics -framework ImageIO \
  scripts/macos-app-icon.c -o "$scratch/macos-app-icon"
"$scratch/macos-app-icon" "$scratch/BiliMusic.iconset"
iconutil -c icns "$scratch/BiliMusic.iconset" -o "$scratch/BiliMusic.icns"
dir="$output/$name.app/Contents"
mkdir -p "$dir/MacOS" "$dir/Resources"
cp "$scratch/BiliMusic.icns" "$dir/Resources/BiliMusic.icns"
cp "$build_root/debug/bili-music" "$dir/MacOS/BiliMusic"
cat > "$dir/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$identifier</string>
<key>CFBundleExecutable</key><string>BiliMusic</string>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleIconFile</key><string>BiliMusic.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.3.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$dir/.."
printf '%s\n' "$dir/.."
