#!/bin/sh
# Build and run the simulator (web/, Svelte 5 + Vite): the engine as wasm and the card pool
# bundle go to web/public; then the dev server (hot reload). `scripts/web.sh build` makes a
# static build in web/dist instead (any web server can serve it), and `preview` serves that.
set -e
cd "$(dirname "$0")/.."
cargo build -q --release -p tcg-play --target wasm32-unknown-unknown
mkdir -p web/public
cp target/wasm32-unknown-unknown/release/tcg_play.wasm web/public/
cargo run -q --release -p tcg-cli -- bundle
# The rules text, for the rule references in the log (fetched when one is opened).
cp docs/cr/cr.txt web/public/
[ -d web/node_modules ] || npm --prefix web install
case "${1:-dev}" in
  build) npm --prefix web run build ;;
  preview) npm --prefix web run build && exec npm --prefix web run preview ;;
  *) exec npm --prefix web run dev ;;
esac
