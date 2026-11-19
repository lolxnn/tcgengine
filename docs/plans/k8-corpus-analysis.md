# Plan: K8, corpus analysis (the strategy for all cards) — draft

Status: **draft, revision 2** (2026-11-19). Revision 1 assumed text analysis could predict what
the engine supports; §1 measures that and finds it can't, so the method changed.

Milestones as redefined on 2026-11-19:

- **K7 MVP** (closed): Magic 2012, Scars of Mirrodin, Mirrodin Besieged, New Phyrexia and
  Innistrad, every card playable or rejected with a named gap; the simulator plays them.
- **K8 Analysis** (this plan): the tooling and statistical methods that say *how* to do all of
  Magic, checked on real conversions. Its product is a strategy, not cards.
- **K9 All cards**: that strategy over the whole corpus (`legal:commander OR restricted:vintage`,
  32,659 Oracle cards).

Supersedes `docs/plans/next-sets.md` for anything after K7.

## 1. What we measured first (2026-11-19)

Scryfall `oracle_cards` bulk file; our cards are the 1,046 Oracle cards we play (converted,
vanilla, basic). Scripts: `scripts/oracle-analysis.py` and two experiments built on it (§3, T3).

**Whole lines of Oracle text almost never repeat.** After normalization (names, numbers, mana,
colors, types and subtypes replaced by placeholders) the corpus has 30,006 distinct ability lines;
26,010 occur on one card only. The top 1,000 cover 45% of line uses. Only 8.4% of the cards we
don't play are made entirely of lines we've already converted. Matching templates line by line is
not a viable route to mechanical conversion: Oracle text is compositional below the line.

**Text features don't predict coverage.** Backtest: predict each set's first conversion pass
from only the sets converted before it, then compare with the first-pass blocked list kept in git
(`445485d` SOM, `a71a8e1` ISD).

| Predictor ("blocked if it has a feature not seen before") | SOM recall | SOM precision | ISD recall | ISD precision |
|---|---:|---:|---:|---:|
| whole lines or sentences | 100% | 26% | 100% | 19% |
| slots (`oracle-analysis.py`: trigger, cost, verb, layer, …) | 87% | 32% | 68% | 21% |

Surface text flags almost everything (the language composes far more than the wording suggests:
77% of SOM and 84% of ISD converted on the first pass). The slots miss gaps the text doesn't show
(attached-to, at random, enchant player, an additional cost on a permanent spell) and raise
false alarms on wording the language already handles. Neither is near a usable recall.

**Conclusion: the compiler is the only reliable judge of coverage.** A conversion attempt by an
agent that can't change the language, checked by `tcg check`, is the measuring instrument. Text
features remain useful as cheap priors: for stratifying samples, batching similar cards, and
counting the cards that match a *specific* named gap (`scripts/gap-frequency.py` does that well,
because a named gap has a precise pattern).

**Gaps are a long tail.** In the first passes, M12 showed 52 distinct gaps over 79 blocked cards
(39 seen once), SOM 39 over 53 (30 once), ISD 20 over 40 (14 once). The Good–Turing estimate of
the chance that the next blocked card shows a gap not seen before was 0.49, 0.57 and 0.35. New
constructs will keep appearing for a long time; estimating how many is part of the strategy.

**Some features are certain.** Scryfall's structured fields need no prediction:
- 1,186 cards (3.6%) have a layout we don't model: saga 194, adventure 151, split 123, modal
  double-faced 98, prepare 67, class 34, mutate 34, leveler 25, meld 21, prototype 19, flip 19,
  case 13;
- 7,665 cards carry a Scryfall keyword no card we play uses (cycling 399, treasure 358, kicker
  230, ward 198, crew 182, …). Some are ability words with no rule of their own (threshold,
  delirium), so this overstates the gap.

**Our five sets are one era.** All are 2010–2011. `oracle_cards` gives the date of the printing
Scryfall chose, not the first printing, so the era spread needs `default_cards` (T1). Coverage
will fall with distance from our era; the sample must show by how much.

## 2. The method

1. **Probe conversion on a random sample.** Convert a stratified random sample with the K7
   batch process (agents following `.claude/skills/card-conversion`, no language change). Each
   card ends `playable` (kept, so no work is wasted) or blocked with **every** missing construct
   named, not only the first.
2. **Generalize with statistics.** From the sample: the share of the corpus that is playable
   today; each named gap's frequency; how many gaps we haven't seen; which gaps occur together.
3. **Count each named gap over the whole corpus** with its pattern, the pattern's precision and
   recall checked on the sample cards, where the truth is known.
4. **Order the constructs** by the cards they fully unlock per unit of cost.
5. **Check the method on itself:** the sample is drawn in two halves; estimates from the first
   half are predictions for the second, measured before K9 relies on them.

Text analysis doesn't decide anything; it stratifies, batches, and counts named gaps.

## 3. Tooling

**T1. Corpus store.** `oracle_cards` (one record per Oracle card) and `default_cards` (every
printing) bulk files, cached in `target/scryfall/`, reduced to `target/corpus/cards.jsonl`:
in-scope cards, Oracle fields and faces, keywords, layout, first-printing date, `edhrec_rank`, and
every set's card list in the `cards/sets/` format. Then `tcg set leb` (or any set) reports status
at once, reprints counted.

**T2. Card layout for scale.** Before any bulk write:
- `cards/sets/<set>/{cards.tsv, gaps.tsv, status.md}`; non-set lists (`compositions.tsv`,
  `stress.tsv`) move to `cards/lists/`;
- `cards/{oracle,raw,rulings}/<first letter>/…`, with every reader (`tcg-harness`, `tcg-play`,
  `tcg-lang` tests, `tcg set`, the import and image scripts, the card-conversion skill, docs)
  walking subdirectories. One mechanical commit.

**T3. Gap registry.** Today a gap is a free-text label per set file, and labels for the same
construct differ between sets ("attached-to predicate (301.5a)" and "…, with last known
information"). The registry (`cards/gaps.tsv`) gives each construct a stable id, its CR rule, a
cost class (M3), one or more Oracle patterns, the pattern's measured precision and recall, and
its corpus count. Set gap files and agent reports refer to ids; an agent proposes a new entry
when nothing fits, and the coordinator merges duplicates. `gap-frequency.py` reads the registry.

**T4. Construct inventory.** A `tcg constructs` command: for each converted `.card`, the IR
constructs it compiles to (statements, verbs, selectors, keywords, prelude definitions), and the
complete list of what the language offers (every compiler form, every `def…` in the prelude).
Uses: the reference an agent reads, the check that a registered gap really is missing, and
usage counts that show constructs used by only one card (the skill's warning sign).

**T5. Probe runner.** Draws the sample (strata from T1's structured fields: layout, card type,
color, first-printing era, uncovered keyword yes/no), splits it into agent batches of similar
cards, collects the reports in a fixed machine-readable form, runs `tcg check`, and writes
`target/corpus/probe.tsv`: card, stratum, outcome, missing gap ids, and the cost of the attempt
(agent tokens and time).

**T6. Corpus status.** For every corpus card: known status (playable, or blocked with gap ids)
where converted or probed; otherwise the estimate (certain gaps from T1, named gaps matched by
their patterns, and the probability that it's playable today, from the sample, per stratum).
Output `target/corpus/status.tsv` and a summary page.

**T7. Effort ledger.** From git history and the set pages of K6–K7, plus T5's measurements:
cards per session, gaps per 100 cards, constructs built per gap, review findings per set
(Innistrad's review found three engine bugs). Regenerated by a script; M5 and M6 read it.

## 4. Statistical methods

**M1. Backtests, kept as regression tests of the method.** The §1 backtest is a script: any
predictor (patterns, T6's estimate) is scored against the first-pass lists in git history, and
against each probe half. A predictor is trusted only for what it measures well.

**M2. Proportions with intervals.** The playable-today share, per stratum and weighted to the
corpus, with Wilson intervals. With 400 cards the corpus share is known to about ±5% at 95%
confidence; strata get wider intervals, which says where to sample more.

**M3. Cost classes.** Each gap gets a class with a cost range from T7: prelude composition, new
IR form, kernel primitive, change to the card model (layouts, hybrid mana in costs). Ranges, not
points.

**M4. Corpus frequency per gap.** Sample frequency × corpus size, with its interval, and the
pattern count corrected by the pattern's precision and recall measured on the sample. Where the
two disagree, the pattern is rewritten.

**M5. The unseen tail.** Good–Turing and the Chao1 estimator on the gap frequencies in the
sample: how many distinct gaps the corpus holds that we haven't seen, and the chance that a new
card reveals one. This bounds the long-run cost of one-off constructs, which decides how much of
the corpus is worth doing exactly versus leaving gapped (with `docs/corpus/problematic-cards.md`).

**M6. Unlock order.** Cards as sets of gaps; a card unlocks when all its gaps are built. Greedy
weighted set cover: repeatedly build the gap (or small bundle of gaps that occur together) with
the most newly unlocked cards per unit of cost, respecting dependencies (devotion is exact only
with hybrid symbols). It's within a known factor of optimal and easy to explain. Output: the
order, and the coverage curve (cards playable against constructs built), with the cost ranges
showing how stable the order is. Weighting by play (`edhrec_rank`) is an option (§6).

**M7. Forecast.** Combine M2 (cards that need only conversion), M6 (constructs to build, in
order), M5 (the tail) and the costs from T5 and T7 into K9's duration and cost as a range.
Re-fitted after each K9 wave: the strategy is a loop of build, re-probe, re-estimate.

**M8. Review sampling.** Review a random share of the probe's playable cards against the Oracle
text and rulings, giving a defect rate. From it, an acceptance sampling plan for K9 batches: how
many cards to review so that the defect rate is below a target (for example 1%) at 95% confidence,
with higher rates for riskier cards (layers, replacements, a construct new in that batch).

## 5. One decision the probe settles: census first, or constructs first?

Because a playable probe card is finished work, K9 could start by attempting **every** card
once (a census), then build constructs in unlock order and re-run the blocked cards. The cost of
that is the attempts on blocked cards. The alternative builds the big constructs first and
converts afterwards, with fewer wasted attempts but unlock estimates instead of exact data. The
probe measures the two numbers that decide it: the blocked share and the cost of a blocked
attempt. K8 recommends one with those numbers.

## 6. Decisions for you

1. **Sample size**: 400 cards in two halves of 200 (recommended: about ±5% on the corpus share,
   and the second half checks the first), or another size.
2. **Weighting by play**: order by unlocked cards only (recommended first), or also by
   `edhrec_rank`?
3. **Gap registry**: replace the free-text gap labels with registry ids in the existing set gap
   files (recommended), or only for new work.
4. **Layout work**: the 1,186 cards with unmodelled layouts are certain gaps; treat each layout
   as a construct in M6 like any other (recommended), or plan the card-model changes separately.

## 7. Exit

K8 ends when:

1. T1–T7 run from a clean checkout plus the cached bulk files;
2. the 400 probe cards are each playable or blocked with registry gap ids;
3. the first half's estimates are checked against the second half (M1), with the errors stated;
4. every corpus card has a status, known or estimated (T6);
5. `docs/plans/k9-all-cards.md` gives the construct order and coverage curve (M6), the forecast
   with its range (M7), the tail estimate (M5), the review plan (M8), the quarantine list, and
   the census-or-constructs choice (§5).
