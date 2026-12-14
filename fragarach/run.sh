#!/bin/bash
# Regenerate results from the pinned inputs: ./run.sh (training side) or ./run.sh --final (every result,
# including the held-out numbers; use it once per finished grammar version, not while developing).
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh
mkdir -p results build   # results/ is not tracked here (arch: fragarach.dropped)
for t in "$PY" "$GF_HOME/bin/gf" "$TOOLS/.ghcup/bin/cabal"; do [ -x "$t" ] || { echo "missing $t: run ./bootstrap.sh" >&2; exit 1; }; done
step() { echo "== $*"; }
exe() { (cd passes && cabal list-bin -v0 --builddir="$CABAL_BUILD" "exe:$1"); }   # path of a built pass
step split;       $PY harness/split.py
step lexicon;     $PY harness/lexicon.py
step prepare;     $PY harness/prepare.py
step census;      $PY harness/census.py > /dev/null
step references;  $PY harness/references.py > /dev/null
step gf lexicon;  $PY harness/gf_lexicon.py
step grammar;     bin/build-grammar; $PY harness/grammar_stats.py
step measure;     for s in train work dev; do $PY harness/measure.py $s > /dev/null; done
step haskell;     bin/build-passes 2>&1 | tail -3
PASSES="$(exe passes)" RESOLVE="$(exe resolve)" COMPILE="$(exe compile)" CONVERT="$(exe convert)"
awk -F'\t' '$2 != "0" {print $1 "\t" $6}' build/parses_train.tsv | "$PASSES" > results/pass_train.tsv
head -3 results/pass_train.tsv
step resolve
for s in work dev; do "$RESOLVE" < build/abilities_$s.tsv > results/bindings_$s.tsv; done
"$RESOLVE" build/bindings_work.tsv < build/abilities_work.tsv > /dev/null
cat results/bindings_dev.tsv
step compile      # whole cards to programs; the dev programs are never written, only counted
"$COMPILE" build/programs_work.txt < build/cards_work.tsv > results/compile_work.tsv
"$COMPILE" < build/cards_dev.tsv | tee results/compile_dev.tsv
step typed IR     # numbers only, for both sides: the IR's laws on every card, and how many programs have a full typed IR
(cd passes && cabal test -v0 --builddir="$CABAL_BUILD" laws --test-show-details=direct)
IR="$(exe ir)" TYPES="$(exe types)" SAY="$(exe say)"
for s in work dev; do
  "$IR" test < build/cards_$s.tsv > results/ir_$s.tsv
  "$TYPES" numbers < build/cards_$s.tsv > results/types_$s.tsv
done
# totality (plan, phase 5): every card's IR, unread abilities by stage, and whether the file reads back; dev's IR is never written
"$IR" read < build/cards_work.tsv 2> results/total_work.tsv > build/total_work.ir
fits() { tail -1 | awk '{print "cards read back\t" $1; print "cards not read back\t" $4}'; }
"$IR" check < build/total_work.ir | fits >> results/total_work.tsv
"$IR" read < build/cards_dev.tsv 2> results/total_dev.tsv | "$IR" check | fits >> results/total_dev.tsv
cat results/ir_dev.tsv results/total_dev.tsv
step circle       # English, IR, English, IR: one ability in 10 on work, one in 2 on dev; dev is run with numbers only
"$SAY" build/gf/Oracle.pgf build/cards_work.tsv 10 build/circle_work.txt build/circle_said.tsv > results/circle_work.tsv
$PY passes/explore/circle.py build/circle_said.tsv build/circle.tsv >> results/circle_work.tsv
"$SAY" again build/circle.tsv >> results/circle_work.tsv
"$SAY" build/gf/Oracle.pgf build/cards_dev.tsv 2 build/circle_dev.txt build/circle_dev_said.tsv numbers > results/circle_dev.tsv
$PY passes/explore/circle.py build/circle_dev_said.tsv build/circle_dev.tsv >> results/circle_dev.tsv
"$SAY" again build/circle_dev.tsv >> results/circle_dev.tsv
tail -1 results/circle_dev.tsv
step generated    # work only: programs made by moving subterms between abilities (Mutate.hs), one cell in 5, 2 per cell
"$SAY" gen build/gf/Oracle.pgf build/cards_work.tsv 5 2 build/gen_work.txt build/gen_said.tsv > results/gen_work.tsv
$PY passes/explore/circle.py build/gen_said.tsv build/gen_parsed.tsv >> results/gen_work.tsv
"$SAY" again build/gen_parsed.tsv >> results/gen_work.tsv
grep "programs said" results/gen_work.tsv
step wording      # work only: is the rendering the wording Oracle prints for that IR? Every work ability is said (minutes)
"$SAY" build/gf/Oracle.pgf build/cards_work.tsv 1 build/wording_work.txt build/wording_said.tsv > /dev/null
$PY harness/wording.py build/wording_work.txt build/cards_work.tsv build/wording_sample.txt > results/wording_work.tsv
head -4 results/wording_work.tsv
step convert      # programs to the engine's card language, checked with its tool, which is not pinned here
if [ -x ../target/release/tcg ]; then
  for s in work dev; do $PY harness/convert.py $s "$CONVERT" > results/convert_$s.tsv; done
  head -8 results/convert_dev.tsv
else echo "skipped: no engine tool"; fi
$PY harness/review_sheet.py 1 > /dev/null  # build/review.html, for a human reader
if [ "${1:-}" = --final ]; then step held-out; $PY harness/measure.py heldout; fi
