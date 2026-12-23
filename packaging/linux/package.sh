#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/launcher/Cargo.toml | head -n 1)"
OUT="$ROOT/target/release/bundle/linux"
STAGE="$OUT/deb"
APP_ID="dev.cobble.launcher"
BINARY="${BINARY:-$ROOT/target/release/vendetta}"
export COPYFILE_DISABLE=1

rm -rf "$OUT"
mkdir -p "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/applications"
install -m 755 "$BINARY" "$STAGE/usr/bin/vendetta"
for size in 32 64 128; do
  dir="$STAGE/usr/share/icons/hicolor/${size}x${size}/apps"
  mkdir -p "$dir"
  install -m 644 "packaging/icons/${size}x${size}.png" "$dir/$APP_ID.png"
done

cat > "$STAGE/usr/share/applications/$APP_ID.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Vendetta
Comment=Minecraft: Java Edition launcher
Exec=vendetta
Icon=$APP_ID
Terminal=false
Categories=Game;
StartupWMClass=$APP_ID
EOF

cat > "$STAGE/DEBIAN/control" <<EOF
Package: vendetta
Version: $VERSION
Architecture: amd64
Maintainer: Vendetta <noreply@users.noreply.github.com>
Section: games
Priority: optional
Depends: libc6, libfontconfig1, libfreetype6, libxkbcommon0, libxkbcommon-x11-0, libxcb1, libwayland-client0, libvulkan1
Recommends: mesa-vulkan-drivers, gnome-keyring | kwalletmanager, xdg-desktop-portal
Description: Third-party launcher for Minecraft: Java Edition
EOF

dpkg-deb -Zxz --root-owner-group --build "$STAGE" "$OUT/Vendetta_${VERSION}_linux_amd64.deb"

PORTABLE="$OUT/Vendetta"
mkdir -p "$PORTABLE"
install -m 755 "$BINARY" "$PORTABLE/vendetta"
install -m 644 packaging/icons/128x128.png "$PORTABLE/vendetta.png"
tar -C "$OUT" -czf "$OUT/Vendetta_${VERSION}_linux_x86_64.tar.gz" Vendetta
rm -rf "$STAGE" "$PORTABLE"
