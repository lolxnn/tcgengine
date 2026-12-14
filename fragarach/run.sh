#!/bin/bash
# Regenerate results from the input (our corpus; FRAGARACH_INPUT=pinned: the pinned file of split.json): ./run.sh
# (training side) or ./run.sh --final (every result, including the held-out numbers; use it once per finished grammar
# version, not while developing). Writes to ../target/fragarach/ (env.sh).
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh
for t in "$PY" "$GF_HOME/bin/gf" "$TOOLS/.ghcup/bin/cabal"; do [ -x "$t" ] || { echo "missing $t: run ./bootstrap.sh" >&2; exit 1; }; done
step() { echo "== $*"; }
exe() { (cd passes && cabal list-bin -v0 --builddir="$CABAL_BUILD" "exe:$1"); }   # path of a built pass
step lexicon;     $PY harness/lexicon.py
step prepare;     $PY harness/prepare.py
step census;      $PY harness/census.py > /dev/null
step references;  $PY harness/references.py > /dev/null
step gf lexicon;  $PY harness/gf_lexicon.py
step grammar;     bin/build-grammar; $PY harness/grammar_stats.py
step measure;     for s in train work dev; do $PY harness/measure.py $s > /dev/null; done
step haskell;     bin/build-passes 2>&1 | tail -3
PASSES="$(exe passes)" RESOLVE="$(exe resolve)" COMPILE="$(exe compile)" CONVERT="$(exe convert)"
awk -F'\t' '$2 != "0" {print $1 "\t" $6}' $BUILD/parses_train.tsv | "$PASSES" > $RESULTS/pass_train.tsv
head -3 $RESULTS/pass_train.tsv
step resolve
for s in work dev; do "$RESOLVE" < $BUILD/abilities_$s.tsv > $RESULTS/bindings_$s.tsv; done
"$RESOLVE" $BUILD/bindings_work.tsv < $BUILD/abilities_work.tsv > /dev/null
cat $RESULTS/bindings_dev.tsv
step compile      # whole cards to programs; the dev programs are never written, only counted
"$COMPILE" $BUILD/programs_work.txt < $BUILD/cards_work.tsv > $RESULTS/compile_work.tsv
"$COMPILE" < $BUILD/cards_dev.tsv | tee $RESULTS/compile_dev.tsv
step typed IR     # numbers only, for both sides: the IR's laws on every card, and how many programs have a full typed IR
(cd passes && cabal test -v0 --builddir="$CABAL_BUILD" laws --test-show-details=direct)
IR="$(exe ir)" TYPES="$(exe types)" SAY="$(exe say)"
for s in work dev; do
  "$IR" test < $BUILD/cards_$s.tsv > $RESULTS/ir_$s.tsv
  "$TYPES" numbers < $BUILD/cards_$s.tsv > $RESULTS/types_$s.tsv
done
# totality (plan, phase 5): every card's IR, unread abilities by stage, and whether the file reads back; dev's IR is never written
"$IR" read < $BUILD/cards_work.tsv 2> $RESULTS/total_work.tsv > $BUILD/total_work.ir
fits() { tail -1 | awk '{print "cards read back\t" $1; print "cards not read back\t" $4}'; }
"$IR" check < $BUILD/total_work.ir | fits >> $RESULTS/total_work.tsv
"$IR" read < $BUILD/cards_dev.tsv 2> $RESULTS/total_dev.tsv | "$IR" check | fits >> $RESULTS/total_dev.tsv
cat $RESULTS/ir_dev.tsv $RESULTS/total_dev.tsv
step circle       # English, IR, English, IR: one ability in 10 on work, one in 2 on dev; dev is run with numbers only
"$SAY" $BUILD/gf/Oracle.pgf $BUILD/cards_work.tsv 10 $BUILD/circle_work.txt $BUILD/circle_said.tsv > $RESULTS/circle_work.tsv
$PY passes/explore/circle.py $BUILD/circle_said.tsv $BUILD/circle.tsv >> $RESULTS/circle_work.tsv
"$SAY" again $BUILD/circle.tsv >> $RESULTS/circle_work.tsv
"$SAY" $BUILD/gf/Oracle.pgf $BUILD/cards_dev.tsv 2 $BUILD/circle_dev.txt $BUILD/circle_dev_said.tsv numbers > $RESULTS/circle_dev.tsv
$PY passes/explore/circle.py $BUILD/circle_dev_said.tsv $BUILD/circle_dev.tsv >> $RESULTS/circle_dev.tsv
"$SAY" again $BUILD/circle_dev.tsv >> $RESULTS/circle_dev.tsv
tail -1 $RESULTS/circle_dev.tsv
step generated    # work only: programs made by moving subterms between abilities (Mutate.hs), one cell in 5, 2 per cell
"$SAY" gen $BUILD/gf/Oracle.pgf $BUILD/cards_work.tsv 5 2 $BUILD/gen_work.txt $BUILD/gen_said.tsv > $RESULTS/gen_work.tsv
$PY passes/explore/circle.py $BUILD/gen_said.tsv $BUILD/gen_parsed.tsv >> $RESULTS/gen_work.tsv
"$SAY" again $BUILD/gen_parsed.tsv >> $RESULTS/gen_work.tsv
grep "programs said" $RESULTS/gen_work.tsv
step wording      # work only: is the rendering the wording Oracle prints for that IR? Every work ability is said (minutes)
"$SAY" $BUILD/gf/Oracle.pgf $BUILD/cards_work.tsv 1 $BUILD/wording_work.txt $BUILD/wording_said.tsv > /dev/null
$PY harness/wording.py $BUILD/wording_work.txt $BUILD/cards_work.tsv $BUILD/wording_sample.txt > $RESULTS/wording_work.tsv
head -4 $RESULTS/wording_work.tsv
step convert      # programs to the engine's card language, checked with its tool, which is not pinned here
if [ -x ../target/release/tcg ]; then
  for s in work dev; do $PY harness/convert.py $s "$CONVERT" > $RESULTS/convert_$s.tsv; done
  head -8 $RESULTS/convert_dev.tsv
else echo "skipped: no engine tool"; fi
$PY harness/review_sheet.py 1 > /dev/null  # $BUILD/review.html, for a human reader
if [ "${1:-}" = --final ]; then step held-out; $PY harness/measure.py heldout; fi
