# The project's environment: sourced by bootstrap.sh, run.sh and bin/*, or by hand with `source env.sh`.
# The only place that says where tools, caches and build products live. All of it is inside the repository:
#   ../.toolchain/        installed tools, their caches and the Python packages (venv/), at the top of the tcgengine
#                         repository, outside target/ so that `cargo clean` keeps them (arch: fragarach.layout)
#   ../target/fragarach/  everything derived: build/ (large, intermediate) and results/ (the numbers)
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TOP="$(cd "$ROOT/.." && pwd)"
TOOLS="$TOP/.toolchain"
BUILD="$TOP/target/fragarach/build" RESULTS="$TOP/target/fragarach/results"
mkdir -p "$BUILD" "$RESULTS"

# Haskell: ghcup installs into $TOOLS/.ghcup; packages and cabal's configuration go to $TOOLS/cabal.
export GHCUP_INSTALL_BASE_PREFIX="$TOOLS" CABAL_DIR="$TOOLS/cabal"
CABAL_BUILD="$BUILD/cabal"

# Python: uv's own interpreter and cache, never the system's or the user's.
export UV_CACHE_DIR="$TOOLS/uv-cache" UV_PYTHON_INSTALL_DIR="$TOOLS/python" UV_PYTHON_PREFERENCE=only-managed
export UV_PYTHON_INSTALL_BIN=0 UV_NO_CONFIG=1 UV_PROJECT_ENVIRONMENT="$TOOLS/venv"
export PYTHONHASHSEED=0 PYTHONPYCACHEPREFIX="$BUILD/pycache"
PY="$TOOLS/venv/bin/python"

export PATH="$TOOLS/bin:$TOOLS/.ghcup/bin:$PATH"

# GF: the official package, unpacked and not installed, so its libraries must be pointed to (see bin/gf).
case "$(uname -s)" in
  Darwin) GF_HOME="$TOOLS/gf-pkg/Payload/usr/local" ;;
  *)      GF_HOME="$TOOLS/gf-pkg/usr"
          export LC_ALL=C.UTF-8 ;;   # the Haskell passes and Python read UTF-8 whatever the user's locale
esac

# Parallel parsers (harness/measure.py, circle.py). Each measure.py parser may use 2 GB at most (a sentence that needs more
# is counted as too costly); most use under 100 MB.
export WORKERS="${WORKERS:-12}"
