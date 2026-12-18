#!/bin/bash
# Regenerate results from the input (our corpus; FRAGARACH_INPUT=pinned: the pinned file of split.json): ./run.sh.
# Every card is work: the blind split was retired 2026-12-18 after its one final held-out measurement (arch:
# fragarach.measure.split; docs/reports/2026-12-18-fragarach-final-heldout.md). Writes to ../target/fragarach/ (env.sh).
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh
for t in "$PY" "$GF_HOME/bin/gf" "$TOOLS/.ghcup/bin/cabal"; do [ -x "$t" ] || { echo "missing $t: run ./bootstrap.sh" >&2; exit 1; }; done
step() { echo "== $*"; }
exe() { cabal list-bin -v0 --builddir="$CABAL_BUILD" exe:fragarach; }   # path of the built binary
step lexicon;     $PY harness/lexicon.py
step prepare;     $PY harness/prepare.py
step census;      $PY harness/census.py > /dev/null
step references;  $PY harness/references.py > /dev/null
step gf lexicon;  $PY harness/gf_lexicon.py
step grammar;     bin/build-grammar; $PY harness/grammar_stats.py
step measure;     $PY harness/measure.py work > /dev/null
step haskell;     bin/build-passes 2>&1 | tail -3
F="$(exe)"
awk -F'\t' '$2 != "0" {print $1 "\t" $6}' $BUILD/parses_work.tsv | "$F" passes > $RESULTS/pass_work.tsv
head -3 $RESULTS/pass_work.tsv
step resolve
"$F" resolve < $BUILD/abilities_work.tsv > $RESULTS/bindings_work.tsv
"$F" resolve $BUILD/bindings_work.tsv < $BUILD/abilities_work.tsv > /dev/null
step compile      # whole cards to programs
"$F" compile $BUILD/programs_work.txt < $BUILD/cards_work.tsv > $RESULTS/compile_work.tsv
step typed IR     # the IR's laws on every card, and how many programs have a full typed IR
cabal test -v0 --builddir="$CABAL_BUILD" laws --test-show-details=direct
"$F" ir test < $BUILD/cards_work.tsv > $RESULTS/ir_work.tsv
"$F" types numbers < $BUILD/cards_work.tsv > $RESULTS/types_work.tsv
# totality (plan, phase 5): every card's IR, unread abilities by stage, and whether the file reads back
"$F" ir read < $BUILD/cards_work.tsv 2> $RESULTS/total_work.tsv > $BUILD/total_work.ir
fits() { tail -1 | awk '{print "cards read back\t" $1; print "cards not read back\t" $4}'; }
"$F" ir check < $BUILD/total_work.ir | fits >> $RESULTS/total_work.tsv
tail -2 $RESULTS/total_work.tsv
step circle       # English, IR, English, IR: one ability in 10
"$F" say $BUILD/gf/Oracle.pgf $BUILD/cards_work.tsv 10 $BUILD/circle_work.txt $BUILD/circle_said.tsv > $RESULTS/circle_work.tsv
$PY harness/circle.py $BUILD/circle_said.tsv $BUILD/circle.tsv >> $RESULTS/circle_work.tsv
"$F" say again $BUILD/circle.tsv >> $RESULTS/circle_work.tsv
tail -1 $RESULTS/circle_work.tsv
step generated    # programs made by moving subterms between abilities (Mutate.hs), one cell in 5, 2 per cell
"$F" say gen $BUILD/gf/Oracle.pgf $BUILD/cards_work.tsv 5 2 $BUILD/gen_work.txt $BUILD/gen_said.tsv > $RESULTS/gen_work.tsv
$PY harness/circle.py $BUILD/gen_said.tsv $BUILD/gen_parsed.tsv >> $RESULTS/gen_work.tsv
"$F" say again $BUILD/gen_parsed.tsv >> $RESULTS/gen_work.tsv
grep "programs said" $RESULTS/gen_work.tsv
step wording      # is the rendering the wording Oracle prints for that IR? Every ability is said (minutes)
"$F" say $BUILD/gf/Oracle.pgf $BUILD/cards_work.tsv 1 $BUILD/wording_work.txt $BUILD/wording_said.tsv > /dev/null
$PY harness/wording.py $BUILD/wording_work.txt $BUILD/cards_work.tsv $BUILD/wording_sample.txt > $RESULTS/wording_work.tsv
head -4 $RESULTS/wording_work.tsv
step convert      # programs to the engine's card language, checked with its tool, which is not pinned here
if [ -x ../target/release/tcg ]; then
  $PY harness/convert.py work "$F" > $RESULTS/convert_work.tsv
  head -8 $RESULTS/convert_work.tsv
else echo "skipped: no engine tool"; fi
$PY harness/review_sheet.py 1 > /dev/null  # $BUILD/review.html, for a human reader
