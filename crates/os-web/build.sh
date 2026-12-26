#!/bin/sh
# Builds the demo for a web browser into target/demo, and shows it on this computer with `--open`.
# It needs Emscripten: https://emscripten.org/docs/getting_started/downloads.html
set -eu
cd "$(dirname "$0")/../.."
target=wasm32-unknown-emscripten
command -v emcc >/dev/null || { echo "emcc is missing. Install Emscripten and load its emsdk_env.sh" >&2; exit 1; }
rustup target add "$target"
cargo build --release -p os-web --target "$target"
built="${CARGO_TARGET_DIR:-target}/$target/release"
mkdir -p target/demo
cp crates/os-web/page/* packaging/salmos.svg "$built/salmos-web.js" "$built/salmos_web.wasm" target/demo/
echo "The demo is in target/demo"
if [ "${1:-}" = "--open" ]; then
  echo "Open http://localhost:8000"
  exec python3 -m http.server 8000 --bind 127.0.0.1 --directory target/demo
fi
