#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

MODE="release"
EXTRA_ARGS=()

for arg in "$@"; do
  case "$arg" in
    debug|--debug|-d)
      MODE="debug"
      ;;
    release|--release|-r)
      MODE="release"
      ;;
    -h|--help)
      cat <<'EOF'
Usage: ./run.sh [release|debug|--release|--debug|-r|-d] [--background] [-- <app args>]

  release (default)  Build/run optimized release binary (fast TinyASR inference)
  debug              Build/run debug binary with RUST_LOG=vocalize=debug,info
  --background       Run headless background daemon (global Ctrl+Alt+Space only)
EOF
      exit 0
      ;;
    *)
      EXTRA_ARGS+=("$arg")
      ;;
  esac
done

# Ensure Linux Wayland/X11 desktop icon & app_id mapping work during dev runs
# without overwriting an AppImage install in ~/.local/share/vocalize.
sync_dev_desktop_icon() {
  local data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
  local desktop="$data_home/applications/vocalize.desktop"
  local icon_png="$data_home/icons/hicolor/512x512/apps/vocalize.png"
  local icon_svg="$data_home/icons/hicolor/scalable/apps/vocalize.svg"

  if [[ -f "$ROOT_DIR/assets/icons/vocalize-logo.png" ]]; then
    mkdir -p "$(dirname "$icon_png")" "$(dirname "$icon_svg")"
    cp -f "$ROOT_DIR/assets/icons/vocalize-logo.png" "$icon_png"
    [[ -f "$ROOT_DIR/assets/icons/vocalize.svg" ]] && cp -f "$ROOT_DIR/assets/icons/vocalize.svg" "$icon_svg"
  fi

  if [[ ! -f "$desktop" ]] || ! grep -q 'Vocalize\.AppImage' "$desktop" 2>/dev/null; then
    mkdir -p "$(dirname "$desktop")"
    cat > "$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Vocalize
Comment=Local on-device voice typing
Exec=$ROOT_DIR/run.sh %U
Icon=$icon_png
Terminal=false
Categories=Utility;AudioVideo;
StartupWMClass=vocalize
EOF
  fi

  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$data_home/applications" 2>/dev/null || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$data_home/icons/hicolor" 2>/dev/null || true
}

sync_dev_desktop_icon

if [[ "$MODE" == "debug" ]]; then
  export RUST_LOG="${RUST_LOG:-vocalize=debug,info}"
  export RUST_BACKTRACE="${RUST_BACKTRACE:-1}"
  echo "[vocalize] Starting DEBUG build (RUST_LOG=$RUST_LOG)..."
  exec cargo run -- "${EXTRA_ARGS[@]}"
else
  export RUST_LOG="${RUST_LOG:-info}"
  echo "[vocalize] Starting RELEASE build (RUST_LOG=$RUST_LOG)..."
  exec cargo run --release -- "${EXTRA_ARGS[@]}"
fi
