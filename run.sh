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
