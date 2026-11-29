#!/usr/bin/env bash
set -euo pipefail

# Install scrdeck-host from source into ~/.local (default) or /usr/local (--system).
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
HOST_DIR="$(cd -- "$SCRIPT_DIR/../.." && pwd)"
REPO_ROOT="$(cd -- "$HOST_DIR/../.." && pwd)"

MODE="user"
WITH_SERVICE=0
UNINSTALL=0

for arg in "$@"; do
  case "$arg" in
    --user) MODE="user" ;;
    --system) MODE="system" ;;
    --with-service) WITH_SERVICE=1 ;;
    --uninstall) UNINSTALL=1 ;;
    -h|--help)
      cat <<'EOF'
Usage: install.sh [--user | --system] [--with-service] [--uninstall]

Options:
  --user           Install into ~/.local (default, no sudo required)
  --system         Install into /usr/local (requires root/sudo)
  --with-service   Install and enable headless systemd --user service (`scrdeck.service`)
  --uninstall      Remove installed scrdeck binary, desktop launcher, icons, and unit
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

if [[ "$MODE" == "system" ]]; then
  PREFIX="/usr/local"
  SYSTEMD_USER_DIR="/etc/systemd/user"
else
  PREFIX="${HOME}/.local"
  SYSTEMD_USER_DIR="${HOME}/.config/systemd/user"
fi

BIN_DIR="$PREFIX/bin"
APP_DIR="$PREFIX/share/applications"
ICON_BASE="$PREFIX/share/icons/hicolor"

if [[ "$UNINSTALL" -eq 1 ]]; then
  echo "==> Uninstalling scrdeck from $PREFIX..."
  if command -v systemctl >/dev/null 2>&1 && [[ "$MODE" == "user" ]]; then
    systemctl --user disable --now scrdeck.service 2>/dev/null || true
  fi
  rm -f "$BIN_DIR/scrdeck" \
        "$APP_DIR/scrdeck.desktop" \
        "$ICON_BASE/32x32/apps/scrdeck.png" \
        "$ICON_BASE/128x128/apps/scrdeck.png" \
        "$ICON_BASE/256x256/apps/scrdeck.png" \
        "$ICON_BASE/scalable/apps/scrdeck.svg" \
        "$SYSTEMD_USER_DIR/scrdeck.service"
  if [[ "$MODE" == "system" ]]; then
    rm -f "/etc/udev/rules.d/70-scrdeck-usb.rules"
    command -v udevadm >/dev/null 2>&1 && udevadm control --reload-rules || true
  fi
  echo "==> Uninstall complete."
  exit 0
fi

echo "==> Building scrdeck release binary..."
cargo build --manifest-path "$REPO_ROOT/Cargo.toml" --release -p scrdeck-host

mkdir -p \
  "$BIN_DIR" \
  "$APP_DIR" \
  "$ICON_BASE/32x32/apps" \
  "$ICON_BASE/128x128/apps" \
  "$ICON_BASE/256x256/apps" \
  "$ICON_BASE/scalable/apps"

install -m 0755 "$REPO_ROOT/target/release/scrdeck" "$BIN_DIR/scrdeck"
install -m 0644 "$SCRIPT_DIR/scrdeck.desktop" "$APP_DIR/scrdeck.desktop"
if [[ "$MODE" == "user" ]]; then
  # Point desktop launcher directly to ~/.local/bin/scrdeck in case user PATH lacks ~/.local/bin in GUI sessions
  sed -i "s|^Exec=scrdeck$|Exec=${BIN_DIR}/scrdeck|" "$APP_DIR/scrdeck.desktop"
fi
install -m 0644 "$HOST_DIR/icons/32x32.png" "$ICON_BASE/32x32/apps/scrdeck.png"
install -m 0644 "$HOST_DIR/icons/128x128.png" "$ICON_BASE/128x128/apps/scrdeck.png"
install -m 0644 "$HOST_DIR/icons/256x256.png" "$ICON_BASE/256x256/apps/scrdeck.png"
install -m 0644 "$HOST_DIR/icons/scrdeck.svg" "$ICON_BASE/scalable/apps/scrdeck.svg"

if [[ "$MODE" == "system" ]]; then
  mkdir -p "/etc/udev/rules.d"
  install -m 0644 "$SCRIPT_DIR/70-scrdeck-usb.rules" "/etc/udev/rules.d/70-scrdeck-usb.rules"
  if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules || true
    udevadm trigger --subsystem-match=usb || true
  fi
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q "$APP_DIR" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "$ICON_BASE" || true
fi

if [[ "$WITH_SERVICE" -eq 1 ]]; then
  mkdir -p "$SYSTEMD_USER_DIR"
  install -m 0644 "$SCRIPT_DIR/scrdeck.service" "$SYSTEMD_USER_DIR/scrdeck.service"
  if [[ "$MODE" == "user" ]]; then
    sed -i "s|^ExecStart=.*$|ExecStart=${BIN_DIR}/scrdeck --headless|" "$SYSTEMD_USER_DIR/scrdeck.service"
    if command -v systemctl >/dev/null 2>&1; then
      systemctl --user daemon-reload
      systemctl --user enable --now scrdeck.service
      echo "==> Enabled systemd --user service (scrdeck.service)"
    fi
  fi
fi

echo "==> Installed scrdeck to $BIN_DIR/scrdeck"
if [[ "$MODE" == "user" && ":${PATH}:" != *":${BIN_DIR}:"* ]]; then
  echo "    Note: add '$BIN_DIR' to your PATH to invoke 'scrdeck' directly from terminal."
fi
