#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
DESKTOP_FILE="$AUTOSTART_DIR/vocalize.desktop"
BIN_PATH="$ROOT_DIR/target/release/vocalize"

MODE="background"
DO_UNINSTALL=0
DO_BUILD=0

for arg in "$@"; do
  case "$arg" in
    --gui)
      MODE="gui"
      ;;
    --background)
      MODE="background"
      ;;
    --build)
      DO_BUILD=1
      ;;
    --uninstall|--remove)
      DO_UNINSTALL=1
      ;;
    -h|--help)
      cat <<'EOF'
Usage: ./install-autostart.sh [--background|--gui] [--build] [--uninstall]

  --background  Launch Vocalize headless on login (default; global shortcut + pill HUD active)
  --gui         Launch Vocalize with the main window open on login
  --build       Rebuild the release binary before installing autostart
  --uninstall   Remove Vocalize from XDG autostart
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

if [[ "$DO_UNINSTALL" -eq 1 ]]; then
  if [[ -f "$DESKTOP_FILE" ]]; then
    rm -f "$DESKTOP_FILE"
    echo "[vocalize] Removed autostart entry: $DESKTOP_FILE"
  else
    echo "[vocalize] No autostart entry found at $DESKTOP_FILE"
  fi
  exit 0
fi

if [[ "$DO_BUILD" -eq 1 || ! -x "$BIN_PATH" ]]; then
  echo "[vocalize] Building release binary..."
  (cd "$ROOT_DIR" && cargo build --release)
fi

EXEC_CMD="$BIN_PATH"
if [[ "$MODE" == "background" ]]; then
  EXEC_CMD="$BIN_PATH --background"
fi

DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
ICON_PNG="$DATA_HOME/icons/hicolor/512x512/apps/vocalize.png"
ICON_SVG="$DATA_HOME/icons/hicolor/scalable/apps/vocalize.svg"
APP_DESKTOP="$DATA_HOME/applications/vocalize.desktop"

if [[ -f "$ROOT_DIR/assets/icons/vocalize-logo.png" ]]; then
  mkdir -p "$(dirname "$ICON_PNG")" "$(dirname "$ICON_SVG")"
  cp -f "$ROOT_DIR/assets/icons/vocalize-logo.png" "$ICON_PNG"
  [[ -f "$ROOT_DIR/assets/icons/vocalize.svg" ]] && cp -f "$ROOT_DIR/assets/icons/vocalize.svg" "$ICON_SVG"
fi

mkdir -p "$(dirname "$APP_DESKTOP")"
cat > "$APP_DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=Vocalize
Comment=Local on-device voice typing
Exec=$BIN_PATH %U
Path=$ROOT_DIR
Icon=$ICON_PNG
Terminal=false
Categories=Utility;AudioVideo;
StartupWMClass=vocalize
EOF

mkdir -p "$AUTOSTART_DIR"
cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=Vocalize
Comment=Local on-device voice typing powered by TinyASR
Exec=$EXEC_CMD
Path=$ROOT_DIR
Icon=$ICON_PNG
Terminal=false
StartupNotify=false
StartupWMClass=vocalize
X-GNOME-Autostart-enabled=true
EOF

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$DATA_HOME/applications" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$DATA_HOME/icons/hicolor" 2>/dev/null || true

echo "[vocalize] Installed autostart entry ($MODE mode): $DESKTOP_FILE"
echo "[vocalize] Exec=$EXEC_CMD"
