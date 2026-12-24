#!/bin/bash
# Builds Melora.app, a DMG and a ZIP from universal (or single-arch) Mach-O
# binaries. Run on macOS (locally or in GitHub Actions).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${VERSION:-$(grep '^version = "' "$ROOT/Cargo.toml" | head -1 | cut -d'"' -f2)}"
ARCH="${ARCH:-universal}"
BIN="${1:-$ROOT/dist/mac/Melora}"
CLI="${2:-$ROOT/dist/mac/melora-cli}"
OUT="${OUT:-$ROOT/dist/macos}"

test -f "$BIN" || { echo "missing binary: $BIN"; exit 1; }
test -f "$CLI" || { echo "missing CLI: $CLI"; exit 1; }
mkdir -p "$OUT"

APP="$OUT/Melora.app"
rm -rf "$APP" "$OUT/dmg-stage"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

install -m 755 "$BIN" "$APP/Contents/MacOS/melora"
install -m 755 "$CLI" "$APP/Contents/MacOS/melora-cli"
ICONSET="$WORK/Melora.iconset"
mkdir -p "$ICONSET"
for spec in "16 16x16" "32 16x16@2x" "32 32x32" "64 32x32@2x" "128 128x128" "256 128x128@2x" "256 256x256" "512 256x256@2x" "512 512x512" "1024 512x512@2x"; do
  set -- $spec
  sips -z "$1" "$1" "$ROOT/assets/melora-brand-icon-64.png" --out "$ICONSET/icon_$2.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$WORK/melora.icns"
install -m 644 "$WORK/melora.icns" "$APP/Contents/Resources/melora.icns"
install -m 644 "$ROOT/MACOS.md" "$APP/Contents/Resources/README.md" 2>/dev/null || true
install -m 644 "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"
install -m 644 "$ROOT/ATTRIBUTION.md" "$APP/Contents/Resources/ATTRIBUTION.md"
install -m 644 "$ROOT/crates/rustify-playplay/src/data/NOTICE.md" "$APP/Contents/Resources/PLAYPLAY_NOTICE.md"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Melora</string>
    <key>CFBundleExecutable</key>
    <string>melora</string>
    <key>CFBundleIconFile</key>
    <string>melora.icns</string>
    <key>CFBundleIdentifier</key>
    <string>com.melora.app</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Melora</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
</dict>
</plist>
EOF

# Never hide signing failures: a broken bundle must fail the packaging job.
# Developer ID signing is used whenever the release runner has a certificate;
# otherwise this is an ad-hoc development build and Gatekeeper may require approval.
if ! command -v codesign >/dev/null 2>&1; then
    echo "error: codesign is required to package a macOS application" >&2
    exit 1
fi

if [[ -n "${MACOS_SIGNING_IDENTITY:-}" ]]; then
    codesign --force --options runtime --timestamp --sign "$MACOS_SIGNING_IDENTITY" "$APP/Contents/MacOS/melora-cli"
    codesign --force --options runtime --timestamp --sign "$MACOS_SIGNING_IDENTITY" "$APP/Contents/MacOS/melora"
    codesign --force --options runtime --timestamp --sign "$MACOS_SIGNING_IDENTITY" "$APP"
else
    echo "::warning::No Developer ID certificate configured; producing an ad-hoc signed build. Gatekeeper may block first launch."
    codesign --force --sign - --timestamp=none "$APP/Contents/MacOS/melora-cli"
    codesign --force --sign - --timestamp=none "$APP/Contents/MacOS/melora"
    codesign --force --sign - --timestamp=none "$APP"
fi
codesign --verify --deep --strict --verbose=2 "$APP"

DMG="$OUT/Melora-${VERSION}-macos-${ARCH}.dmg"
ZIP="$OUT/Melora-${VERSION}-macos-${ARCH}.zip"
rm -f "$DMG" "$ZIP"
mkdir -p "$OUT/dmg-stage"
cp -R "$APP" "$OUT/dmg-stage/"
ln -s /Applications "$OUT/dmg-stage/Applications"
hdiutil create -fs HFS+ -volname "Melora ${VERSION}" -srcfolder "$OUT/dmg-stage" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$OUT/dmg-stage"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"

# Notarization lets a quarantined download pass Gatekeeper without a manual
# first-launch override. Require all Apple credentials together.
if [[ -n "${MACOS_SIGNING_IDENTITY:-}" && -n "${APPLE_ID:-}" && -n "${APPLE_APP_SPECIFIC_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
    xcrun notarytool submit "$DMG" --apple-id "$APPLE_ID" \
        --password "$APPLE_APP_SPECIFIC_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
    xcrun stapler staple "$DMG"
    xcrun stapler validate "$DMG"
else
    echo "::warning::DMG is not notarized. Configure MACOS_CERTIFICATE_P12, MACOS_CERTIFICATE_PASSWORD, APPLE_ID, APPLE_APP_SPECIFIC_PASSWORD, and APPLE_TEAM_ID secrets for Gatekeeper-ready distribution."
fi

echo "Created:"
ls -lh "$DMG" "$ZIP"
