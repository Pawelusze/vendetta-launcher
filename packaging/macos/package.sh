#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

PRODUCT_NAME="Vendetta"
BUNDLE_ID="dev.cobble.launcher"
EXECUTABLE="vendetta"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/crates/launcher/Cargo.toml" | head -n 1)"
ARCH="$(uname -m)"
if [[ "$ARCH" == "arm64" ]]; then
  DMG_ARCH="aarch64"
else
  DMG_ARCH="$ARCH"
fi

BIN_PATH="$ROOT/target/release/$EXECUTABLE"
ICON_PATH="$ROOT/packaging/icons/icon.icns"
OUT_DIR="$ROOT/target/release/bundle/gpui"
APP_PATH="$OUT_DIR/$PRODUCT_NAME.app"
DMG_PATH="$OUT_DIR/${PRODUCT_NAME}_${VERSION}_${DMG_ARCH}.dmg"

if [[ "${SKIP_BUILD:-0}" != "1" ]] || [[ ! -x "$BIN_PATH" ]]; then
  cargo build --release -p cobble-launcher --offline
fi

if [[ ! -x "$BIN_PATH" ]]; then
  echo "error: missing release binary at $BIN_PATH" >&2
  exit 1
fi

rm -rf "$OUT_DIR"
mkdir -p "$APP_PATH/Contents/MacOS" "$APP_PATH/Contents/Resources"

cp "$BIN_PATH" "$APP_PATH/Contents/MacOS/$EXECUTABLE"
chmod +x "$APP_PATH/Contents/MacOS/$EXECUTABLE"
cp "$ICON_PATH" "$APP_PATH/Contents/Resources/icon.icns"

cat > "$APP_PATH/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>English</string>
	<key>CFBundleDisplayName</key>
	<string>$PRODUCT_NAME</string>
	<key>CFBundleExecutable</key>
	<string>$EXECUTABLE</string>
	<key>CFBundleIconFile</key>
	<string>icon.icns</string>
	<key>CFBundleIdentifier</key>
	<string>$BUNDLE_ID</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>$PRODUCT_NAME</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$VERSION</string>
	<key>CFBundleVersion</key>
	<string>$VERSION</string>
	<key>CSResourcesFileMapped</key>
	<true/>
	<key>LSApplicationCategoryType</key>
	<string>public.app-category.games</string>
	<key>LSMinimumSystemVersion</key>
	<string>11.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
</dict>
</plist>
EOF

codesign --force --deep --sign - "$APP_PATH"
codesign --verify --deep --strict "$APP_PATH"

WORK_DIR="$(mktemp -d)"
MOUNT_DEV=""
cleanup() {
  if [[ -n "$MOUNT_DEV" ]]; then
    hdiutil detach "$MOUNT_DEV" -quiet 2>/dev/null || hdiutil detach "$MOUNT_DEV" -force -quiet 2>/dev/null || true
  fi
  rm -rf "$WORK_DIR"
}
trap cleanup EXIT

STAGE_DIR="$WORK_DIR/stage"
BG_DIR="$STAGE_DIR/.background"
BG_FILE="dmg-background.png"
mkdir -p "$BG_DIR"

swift "$ROOT/packaging/macos/dmg-background.swift" "$BG_DIR/$BG_FILE"
cp -R "$APP_PATH" "$STAGE_DIR/$PRODUCT_NAME.app"
ln -s /Applications "$STAGE_DIR/Applications"

STAGE_KB="$(du -sk "$STAGE_DIR" | awk '{print $1}')"
IMAGE_MB="$(( (STAGE_KB / 1024) + 32 ))"
RW_DMG="$WORK_DIR/rw.dmg"

hdiutil create \
  -srcfolder "$STAGE_DIR" \
  -volname "$PRODUCT_NAME" \
  -fs HFS+ \
  -fsargs "-c c=64,a=16,e=16" \
  -format UDRW \
  -size "${IMAGE_MB}m" \
  -ov "$RW_DMG" >/dev/null

ATTACH_OUT="$(hdiutil attach -readwrite -noverify -noautoopen "$RW_DMG")"
MOUNT_DEV="$(echo "$ATTACH_OUT" | awk '$2 == "Apple_HFS" {print $1; exit}')"
if [[ -z "$MOUNT_DEV" ]]; then
  MOUNT_DEV="$(echo "$ATTACH_OUT" | awk 'NR==1 {print $1}')"
fi
MOUNT_POINT="$(echo "$ATTACH_OUT" | sed -n 's/.*\(\/Volumes\/.*\)$/\1/p' | head -n 1)"
VOL_NAME="$(basename "$MOUNT_POINT")"

if command -v SetFile >/dev/null 2>&1; then
  SetFile -a V "$MOUNT_POINT/.background" 2>/dev/null || true
fi

osascript - "$VOL_NAME" "$PRODUCT_NAME.app" "$BG_FILE" <<'APPLESCRIPT'
on run argv
  set volumeName to item 1 of argv
  set appName to item 2 of argv
  set bgFile to item 3 of argv
  set theXOrigin to 200
  set theYOrigin to 120
  set theWidth to 660
  set theHeight to 400
  set theBottomRightX to (theXOrigin + theWidth)
  set theBottomRightY to (theYOrigin + theHeight)
  set dsStore to "\"" & "/Volumes/" & volumeName & "/.DS_Store\""

  tell application "Finder"
    tell disk volumeName
      open
      tell container window
        set current view to icon view
        set toolbar visible to false
        set statusbar visible to false
        set the bounds to {theXOrigin, theYOrigin, theBottomRightX, theBottomRightY}
        set statusbar visible to false
      end tell
      set opts to the icon view options of container window
      tell opts
        set icon size to 128
        set text size to 12
        set arrangement to not arranged
      end tell
      set background picture of opts to file (".background:" & bgFile)
      set position of item appName of container window to {180, 180}
      set position of item "Applications" of container window to {480, 180}
      close
      open
      delay 1
      tell container window
        set statusbar visible to false
        set the bounds to {theXOrigin, theYOrigin, theBottomRightX - 10, theBottomRightY - 10}
      end tell
    end tell
    delay 1
    tell disk volumeName
      tell container window
        set statusbar visible to false
        set the bounds to {theXOrigin, theYOrigin, theBottomRightX, theBottomRightY}
      end tell
      update without registering applications
      delay 2
      close
    end tell
    set waitTime to 0
    repeat while waitTime < 10
      if (do shell script "[ -f " & dsStore & " ]; echo $?") is "0" then exit repeat
      delay 1
      set waitTime to waitTime + 1
    end repeat
  end tell
end run
APPLESCRIPT

if [[ ! -f "$MOUNT_POINT/.DS_Store" ]]; then
  echo "error: Finder did not write .DS_Store for styled DMG layout" >&2
  exit 1
fi

chmod -Rf go-w "$MOUNT_POINT" 2>/dev/null || true
sync
hdiutil detach "$MOUNT_DEV" -quiet
MOUNT_DEV=""

hdiutil convert "$RW_DMG" \
  -format UDZO \
  -imagekey zlib-level=9 \
  -ov \
  -o "$DMG_PATH" >/dev/null

echo "Bundle: $APP_PATH"
echo "DMG:    $DMG_PATH"
