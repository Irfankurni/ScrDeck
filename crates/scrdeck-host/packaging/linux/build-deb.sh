 #!/usr/bin/env bash
set -euo pipefail

# Build a Debian (.deb) desktop package for scrdeck-host without requiring tauri-cli.
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
HOST_DIR="$(cd -- "$SCRIPT_DIR/../.." && pwd)"
REPO_ROOT="$(cd -- "$HOST_DIR/../.." && pwd)"

VERSION="$(grep -m1 '^version = ' "$HOST_DIR/Cargo.toml" | cut -d'"' -f2)"
DPKG_ARCH="$(dpkg --print-architecture)"
PKG_NAME="scrdeck-host"
OUT_DIR="$REPO_ROOT/target/bundle"
STAGE_DIR="$REPO_ROOT/target/deb-staging/${PKG_NAME}_${VERSION}_${DPKG_ARCH}"
DEB_PATH="$OUT_DIR/${PKG_NAME}_${VERSION}_${DPKG_ARCH}.deb"

command -v cargo >/dev/null 2>&1 || { echo "Error: cargo not found in PATH" >&2; exit 1; }
command -v dpkg-deb >/dev/null 2>&1 || { echo "Error: dpkg-deb not found" >&2; exit 1; }

echo "==> Building scrdeck-host v${VERSION} (${DPKG_ARCH}) in release mode..."
cargo build --manifest-path "$REPO_ROOT/Cargo.toml" --release -p scrdeck-host

BIN_PATH="$REPO_ROOT/target/release/scrdeck"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Error: expected binary not found at $BIN_PATH" >&2
  exit 1
fi

echo "==> Staging Debian package filesystem..."
rm -rf "$STAGE_DIR"
mkdir -p \
  "$OUT_DIR" \
  "$STAGE_DIR/DEBIAN" \
  "$STAGE_DIR/usr/bin" \
  "$STAGE_DIR/usr/share/applications" \
  "$STAGE_DIR/usr/share/icons/hicolor/32x32/apps" \
  "$STAGE_DIR/usr/share/icons/hicolor/128x128/apps" \
  "$STAGE_DIR/usr/share/icons/hicolor/256x256/apps" \
  "$STAGE_DIR/usr/share/icons/hicolor/scalable/apps" \
  "$STAGE_DIR/usr/lib/systemd/user" \
  "$STAGE_DIR/usr/lib/udev/rules.d"

install -m 0755 "$BIN_PATH" "$STAGE_DIR/usr/bin/scrdeck"
install -m 0644 "$SCRIPT_DIR/scrdeck.desktop" "$STAGE_DIR/usr/share/applications/scrdeck.desktop"
install -m 0644 "$SCRIPT_DIR/scrdeck.service" "$STAGE_DIR/usr/lib/systemd/user/scrdeck.service"
install -m 0644 "$SCRIPT_DIR/70-scrdeck-usb.rules" "$STAGE_DIR/usr/lib/udev/rules.d/70-scrdeck-usb.rules"
install -m 0644 "$HOST_DIR/icons/32x32.png" "$STAGE_DIR/usr/share/icons/hicolor/32x32/apps/scrdeck.png"
install -m 0644 "$HOST_DIR/icons/128x128.png" "$STAGE_DIR/usr/share/icons/hicolor/128x128/apps/scrdeck.png"
install -m 0644 "$HOST_DIR/icons/256x256.png" "$STAGE_DIR/usr/share/icons/hicolor/256x256/apps/scrdeck.png"
install -m 0644 "$HOST_DIR/icons/scrdeck.svg" "$STAGE_DIR/usr/share/icons/hicolor/scalable/apps/scrdeck.svg"

INSTALLED_SIZE_KB="$(du -sk "$STAGE_DIR" | awk '{print $1}')"

cat > "$STAGE_DIR/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${DPKG_ARCH}
Maintainer: ScrDeck Team <dev@scrdeck.local>
Installed-Size: ${INSTALLED_SIZE_KB}
Depends: ffmpeg, libwebkit2gtk-4.1-0, libayatana-appindicator3-1 | libappindicator3-1, libxdotool2 | libxdo3, libxcb-shm0, libxcb-randr0
Recommends: adb, libva-drm2, va-driver-all | intel-media-va-driver | mesa-va-drivers
Description: ScrDeck desktop host (GUI + headless QUIC display & input daemon)
 Transforms Android tablets and iPads into an external hardware-accelerated
 display, precision touchpad, keyboard companion, and clipboard sync peer
 over LAN QUIC or USB ADB tunnel.
EOF

cat > "$STAGE_DIR/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules || true
  udevadm trigger --subsystem-match=usb || true
fi
EOF
chmod 0755 "$STAGE_DIR/DEBIAN/postinst"

dpkg-deb --root-owner-group --build "$STAGE_DIR" "$DEB_PATH"
echo "==> Package created: $DEB_PATH"
echo "    Install with: sudo apt install \"$DEB_PATH\""
