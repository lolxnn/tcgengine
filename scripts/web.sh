#!/bin/sh
# Build the simulator (web/): the engine as wasm, the card pool bundle; then serve the folder.
# Static files only: any web server works; this one is Python's.
set -e
cd "$(dirname "$0")/.."
cargo build -q --release -p tcg-play --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/tcg_play.wasm web/
cargo run -q --release -p tcg-cli -- bundle
echo "open http://localhost:${PORT:-8000}"
exec python3 -m http.server -d web "${PORT:-8000}"
