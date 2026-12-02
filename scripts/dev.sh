#!/usr/bin/env bash
# Build, test, validate, preview, benchmark, and optionally install/activate flash-pinyin-workout.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"
WASM="$ROOT_DIR/target/wasm32-unknown-unknown/release/flash_pinyin_workout.wasm"

DO_PREVIEW=0
DO_INSTALL=0
DO_BENCH=0
DATA_DIR=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --preview)  DO_PREVIEW=1; shift ;;
    --install)  DO_INSTALL=1; shift ;;
    --bench)    DO_BENCH=1; shift ;;
    --all)      DO_PREVIEW=1; DO_INSTALL=1; DO_BENCH=1; shift ;;
    --data-dir) DATA_DIR="$2"; shift 2 ;;
    -h|--help)
      echo "Usage: scripts/dev.sh [--preview] [--install] [--bench] [--all] [--data-dir <dir>]"
      exit 0
      ;;
    *) echo "Unknown arg: $1" >&2; exit 2 ;;
  esac
done

echo "[1/3] Running native unit tests..."
cargo test --manifest-path "$ROOT_DIR/Cargo.toml"

echo "[2/3] Building wasm32-unknown-unknown release plugin..."
cargo build --manifest-path "$ROOT_DIR/Cargo.toml" \
  --target wasm32-unknown-unknown --release
echo "Built -> $WASM ($(du -h "$WASM" | awk '{print $1}'))"

CLI=(flash-pinyin-cli)
if [[ -n "$DATA_DIR" ]]; then
  CLI+=(--data-dir "$DATA_DIR")
fi

echo "[3/3] Validating WASM ABI v1 + WGSL shaders in sandbox..."
"${CLI[@]}" theme validate --input "$WASM" --pretty

if [[ "$DO_PREVIEW" -eq 1 ]]; then
  echo "[Preview] Rendering Light & Dark animated previews..."
  "${CLI[@]}" theme preview \
    --input "$WASM" \
    --output-dir "$ROOT_DIR/dist/previews" \
    --image-format webp \
    --scene both --fps 20 --duration-ms 4400 --pretty
fi

if [[ "$DO_BENCH" -eq 1 ]]; then
  echo "[Bench] Running 120-frame steady-state benchmark..."
  "${CLI[@]}" theme bench --input "$WASM" --frames 120 --pretty
fi

if [[ "$DO_INSTALL" -eq 1 ]]; then
  echo "[Install] Installing and activating flash-pinyin-workout..."
  "${CLI[@]}" theme install --input "$WASM" --activate --force
  "${CLI[@]}" theme list --pretty
fi
