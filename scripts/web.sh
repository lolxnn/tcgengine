#!/bin/sh
# Build and run the simulator (web/, SvelteKit: docs/architectures/web.md). The engine as wasm, the
# card pool bundle and the rules text go to web/src/lib/assets/ (the page imports them, so their
# names carry a hash); the messages are compiled; then the dev server (hot reload, the relay at
# /relay, reports kept in reports/).
#   scripts/web.sh          the dev server, http://localhost:8000
#   scripts/web.sh build    the production build in web/build (run it with `node web/server.mjs`)
#   scripts/web.sh preview  the build, served by Vite
#   scripts/web.sh serve    the build, served by web/server.mjs as the Docker image does (port 8080)
set -e
cd "$(dirname "$0")/.."
cargo build -q --release -p tcg-play --target wasm32-unknown-unknown
mkdir -p web/src/lib/assets
cp target/wasm32-unknown-unknown/release/tcg_play.wasm web/src/lib/assets/
cargo run -q --release -p tcg-cli -- bundle
# The rules text, for the rule references in the log (fetched when one is opened).
cp docs/cr/cr.txt web/src/lib/assets/
[ -d web/node_modules ] || npm --prefix web install
npm --prefix web run -s messages
case "${1:-dev}" in
  build) npm --prefix web run build ;;
  preview) npm --prefix web run build && exec npm --prefix web run preview ;;
  serve) npm --prefix web run build && exec node web/server.mjs ;;
  *) exec npm --prefix web run dev ;;
esac
