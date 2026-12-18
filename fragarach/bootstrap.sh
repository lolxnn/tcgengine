#!/bin/bash
# Install the pinned toolchain inside the repository (../.toolchain/, its venv/ included); env.sh says what goes where.
# Linux x86_64 and macOS arm64. Safe to run again: what is already there is kept.
# Needs from the system: curl, tar, a C compiler and make; on Linux also ar, zstd and the gmp and ncurses libraries.
# No card data is downloaded here: the input is our corpus's cache (scripts/corpus.py downloads it once), or the
# pinned file of split.json for FRAGARACH_INPUT=pinned.
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh

GH=https://github.com/GrammaticalFramework/gf-core
UV=https://github.com/astral-sh/uv/releases/download/0.13.7
GHCUP=https://downloads.haskell.org/~ghcup/0.2.7.1
NEEDS="curl tar cc make"
case "$(uname -sm)" in
  "Linux x86_64")
    NEEDS="$NEEDS ar zstd"
    GF_FILE=gf.deb    GF_URL=$GH/releases/download/release-3.12/gf-3.12-ubuntu-24.04.deb
    GF_SHA=17aa5452b713f1e00a0755a1bad998a926acbffb96eefde2c3800ca72536b4d8
    UV_NAME=uv-x86_64-unknown-linux-gnu.tar.gz
    UV_SHA=c5221ff41b7892bfc223543883600125f6a47fe845093e0f5bdff4f359196d83
    GHCUP_NAME=x86_64-linux-ghcup-0.2.7.1
    GHCUP_SHA=d083ff040b5113d65189f2ee1e86d71ce6561c12d270cddb225a4d788a79d0cc ;;
  "Darwin arm64")
    GF_FILE=gf.pkg    GF_URL=$GH/releases/download/release-3.12/gf-3.12-macos-arm.pkg
    GF_SHA=661580906d71fda01c3b3614311de5273f512ca9c7fed8b3da9da82cc3eede2f
    UV_NAME=uv-aarch64-apple-darwin.tar.gz
    UV_SHA=81b811b57e4624df7ed3aac148e0359100d9962f3d9dce00aec533dc2e086731
    GHCUP_NAME=aarch64-apple-darwin-ghcup-0.2.7.1
    GHCUP_SHA=da6d0c9aa71ddb99eacd0c6a0465dae8a68c6641c5a9361eb591ceb61331e1ac ;;
  *) echo "unsupported platform $(uname -sm): see toolchain.json" >&2; exit 1 ;;
esac
for c in $NEEDS; do command -v "$c" > /dev/null || { echo "missing system command: $c" >&2; exit 1; }; done

step() { echo "== $*"; }
check() { if command -v sha256sum > /dev/null; then sha256sum -c -; else shasum -a 256 -c -; fi; }
get() {  # URL FILE SHA256
  if [ ! -f "$2" ]; then
    curl -fSL --progress-bar -o "$2.part" "$1"
    mv "$2.part" "$2"
  fi
  echo "$3  $2" | check
}
mkdir -p "$TOOLS/dl" "$TOOLS/src" "$TOOLS/bin"

step gf
get "$GF_URL" "$TOOLS/dl/$GF_FILE" "$GF_SHA"
get "$GH/archive/refs/tags/release-3.12.tar.gz" "$TOOLS/dl/gf-core.tar.gz" da9ef12c14befaa540979e4d2d891c9d2ccf288c0ab8ea67379262208ab1948f
if [ ! -d "$TOOLS/gf-pkg" ]; then
  rm -rf "$TOOLS/gf-pkg.part"
  if [ "$GF_FILE" = gf.pkg ]; then
    pkgutil --expand-full "$TOOLS/dl/gf.pkg" "$TOOLS/gf-pkg.part"
  else  # a .deb is an ar archive that holds data.tar.*
    mkdir "$TOOLS/gf-pkg.part"
    (cd "$TOOLS/gf-pkg.part" && ar x ../dl/gf.deb && tar xf data.tar.* && rm -f data.tar.* control.tar.* debian-binary)
  fi
  mv "$TOOLS/gf-pkg.part" "$TOOLS/gf-pkg"
fi
[ -d "$TOOLS/src/gf-core-release-3.12" ] || tar xzf "$TOOLS/dl/gf-core.tar.gz" -C "$TOOLS/src"
bin/gf --version

step haskell
get "$GHCUP/$GHCUP_NAME" "$TOOLS/dl/$GHCUP_NAME" "$GHCUP_SHA"
install -m 755 "$TOOLS/dl/$GHCUP_NAME" "$TOOLS/bin/ghcup"
for t in "ghc 9.6.7" "cabal 3.16.1.0"; do ghcup install $t --set; done
[ -n "${SKIP_HLS:-}" ] || ghcup install hls 2.14.0.0 --set   # for editors only; nothing here needs it
cabal update

step python
get "$UV/$UV_NAME" "$TOOLS/dl/$UV_NAME" "$UV_SHA"
tar xzf "$TOOLS/dl/$UV_NAME" -C "$TOOLS/bin" --strip-components=1
uv sync --locked --python 3.14.10
"$PY" -c 'import pgf'

step done
for kind in oracle_cards default_cards; do
  ls ../target/scryfall/$kind-*.jsonl.gz > /dev/null 2>&1 || { echo "still missing: the corpus's bulk files; run scripts/corpus.py once"; break; }
done
