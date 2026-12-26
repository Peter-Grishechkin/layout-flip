#!/bin/sh
# Builds "Layout Flip.app" into the given folder (dist by default): macOS ties the Accessibility permission
# and the login item to an app, not to a bare binary.
# The signature is ad-hoc, so after every rebuild the permission has to be given again.
set -eu
OUT=${1:-"$(dirname "$0")/dist"}
mkdir -p "$OUT"
APP="$(cd "$OUT" && pwd)/Layout Flip.app"
cd "$(dirname "$0")"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# keep the builder's home folder out of the binary
RUSTFLAGS="--remap-path-prefix=$HOME=/build" cargo build --release
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/layout-switcher "$APP/Contents/MacOS/"
cp assets/AppIcon.icns assets/OFL.txt "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.layout-flip</string>
<key>CFBundleName</key><string>Layout Flip</string>
<key>CFBundleExecutable</key><string>layout-switcher</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$VERSION</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSAppNapIsDisabled</key><true/>
<key>LSUIElement</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$APP"
echo "$APP"
