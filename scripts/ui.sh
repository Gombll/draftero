#!/usr/bin/env bash
# Compila la interfaz a ui/dist/pkg. Uso: scripts/ui.sh [--release]
set -e
cd "$(dirname "$0")/.." && source scripts/env.sh
mode=debug; [ "$1" = --release ] && mode=release
cargo build -p ui --target wasm32-unknown-unknown --target-dir target-ui $1
wasm-bindgen --target web --no-typescript --out-dir ui/dist/pkg target-ui/wasm32-unknown-unknown/$mode/ui.wasm
