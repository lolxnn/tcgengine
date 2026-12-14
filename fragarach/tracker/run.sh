#!/bin/bash
# The tracker, from the cards as they are compiled now: tracker/run.sh, then tracker/open.sh. About two minutes.
set -euo pipefail
cd "$(dirname "$0")/.."
source ./env.sh
(cd passes && cabal build -v1 --builddir="$CABAL_BUILD" exe:say > /dev/null)
SAY="$(cd passes && cabal list-bin -v0 --builddir="$CABAL_BUILD" exe:say)"
T=$BUILD/tracker; N=$(getconf _NPROCESSORS_ONLN)
rm -rf "$T"; mkdir -p "$T"
seq 0 $((N - 1)) | xargs -P "$N" -I{} sh -c "'$SAY' cards $BUILD/haskell/Oracle.pgf $BUILD/cards_work.tsv {} $N > $T/part.{}"
cat "$T"/part.* > "$T/facts.tsv"; rm "$T"/part.*
$PY tracker/build.py
