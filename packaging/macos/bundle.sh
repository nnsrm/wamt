#!/usr/bin/env bash
# Assemble wamt-gui.app from target/release, then wrap it in a disk image.
#
# macOS only. create-dmg and hdiutil are the things that actually write a .dmg,
# and neither exists on Linux, so this script refuses to run anywhere else.
#
#   brew install create-dmg          # optional, hdiutil is the fallback
#   bash packaging/macos/bundle.sh
#
# Result: dist/wamt-gui.app and dist/wamt-gui-<version>-<arch>.dmg

set -euo pipefail

VERSION=0.1.0

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
RELEASE="$ROOT/target/release"
DIST="$ROOT/dist"
APP="$DIST/wamt-gui.app"
DMG="$DIST/wamt-gui-${VERSION}-$(uname -m).dmg"

if [[ "$(uname)" != Darwin ]]; then
  echo "bundle.sh must run on macOS: a .dmg is written by hdiutil/create-dmg," >&2
  echo "which only exist there. Build the .dmg on a Mac or in a macOS CI job." >&2
  exit 1
fi

if [[ ! -x "$RELEASE/wamt-gui" || ! -x "$RELEASE/wamt" ]]; then
  echo "==> cargo build --release -p wamt-cli -p wamt-gui"
  (cd "$ROOT" && cargo build --release --locked -p wamt-cli -p wamt-gui)
fi

echo "==> assembling $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 644 "$ROOT/packaging/macos/Info.plist" "$APP/Contents/Info.plist"
install -m 755 "$RELEASE/wamt-gui" "$APP/Contents/MacOS/wamt-gui"
# The command line tool rides along so one download gives you both.
install -m 755 "$RELEASE/wamt" "$APP/Contents/MacOS/wamt"
printf 'APPL????' > "$APP/Contents/PkgInfo"

if [[ -f "$ROOT/assets/wamt.icns" ]]; then
  install -m 644 "$ROOT/assets/wamt.icns" "$APP/Contents/Resources/wamt.icns"
else
  echo "   (no assets/wamt.icns: the app gets the generic Finder icon)"
fi

# Apple Silicon refuses to run an unsigned binary, and copying a file into a
# bundle can break the ad-hoc signature cargo's linker gave it. Re-sign ad hoc;
# replace "-" with a Developer ID identity to ship outside your own machine.
echo "==> codesign --sign - (ad hoc)"
codesign --force --deep --sign - "$APP"

if command -v create-dmg >/dev/null 2>&1; then
  echo "==> create-dmg"
  create-dmg \
    --overwrite \
    --volname "wamt ${VERSION}" \
    --window-pos 200 120 \
    --window-size 640 400 \
    --icon-size 96 \
    --app-drop-link 480 200 \
    --no-internet-enable \
    "$DMG" "$APP"
else
  echo "==> create-dmg not found, falling back to hdiutil"
  STAGING="$DIST/dmg-staging"
  rm -rf "$STAGING"
  mkdir -p "$STAGING"
  cp -R "$APP" "$STAGING/"
  ln -s /Applications "$STAGING/Applications"
  hdiutil create -quiet -volname "wamt ${VERSION}" -srcfolder "$STAGING" \
    -ov -format UDZO "$DMG"
  rm -rf "$STAGING"
fi

echo
echo "built:"
ls -lh "$DMG"
