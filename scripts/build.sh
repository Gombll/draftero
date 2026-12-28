#!/usr/bin/env bash
# Versión final: deja en dist/ el ejecutable y la única DLL que necesita.
set -e
cd "$(dirname "$0")/.."
# Sin esto el ejecutable lleva dentro la ruta de tu carpeta de usuario.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(cygpath -w "$HOME")=~"
bash scripts/ui.sh --release
source scripts/env.sh
touch app/src/main.rs   # la interfaz va incrustada en el ejecutable
cargo build --release -p draftero
mkdir -p dist
cp target/release/draftero.exe target/release/WebView2Loader.dll dist/
ls -la dist
