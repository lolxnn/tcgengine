# K8: conclusions

*2026-11-20. What two days of analysis (K8, 2026-11-19 and 20) established, what it changed, and
what comes next. The detail is in `docs/archive/plans/k8-corpus-analysis.md` (the analysis),
`docs/archive/plans/k9-all-cards.md` (the plan it produced), `docs/archive/k9-briefing.md` (a self-contained
summary for outside readers) and the two outside reviews in `docs/opinions/`.*

## 1. The question

After K7, the engine played about 1,000 cards from five sets of 2010–2011. The goal is every card
in the corpus (`legal:commander OR restricted:vintage`, 32,659 Oracle cards), exactly, with no
per-card code. K8 asked how: in what unit, in what order, at what cost, with what checks, and
when to stop. It was meant to replace guessing with measurement before committing to the largest
phase of the project.

## 2. What we learned

**The unit of difficulty is the construct, not the card.** Most cards need no new construct:
about 55% of the remaining corpus converts with today's language, 71% of the cards with no
structural gap. The work is the vocabulary, and the vocabulary is finite but long-tailed: 215
certain gaps, at least 352 prose gaps, and about two thirds of the gaps in any new card are ones
not seen before.

**Only the compiler can tell what the engine supports.** Text features predict coverage only
moderately (recall 87%, precision 47% at best); Forge, another engine's structured description of
every card, does no better. Conversion attempts are the measuring instrument; statistics
generalize from a sample. The probe of 405 cards, drawn by era with a fixed seed and checked on
itself in two halves, held: half 1 predicted half 2's playable share and the rate of unseen gaps
(68% predicted, 68% observed).

**Some gaps are certain.** A fifth of the corpus is blocked by gaps readable from Scryfall's
structured fields, known exactly before any attempt: layouts, keywords, mana symbols, card types.
Hybrid mana is the largest (684 cards).

**The danger is construct behaviour.** About fifteen defects were found in code and cards that
had passed every existing test. Most were the kernel doing the wrong thing behind a correct card:
morbid ignoring dead tokens, "same name as" reading printed names, cost discards not being
discards, "once each turn" ignoring which object granted the ability, subtypes wiped by a
creature type. The rest were agents choosing a form that means something slightly different
(counters put one at a time where the card means at once, planeswalkers missing from targets).
None was caught by a test; all were found by reading the rules closely. Two independent
agents' verdicts agreed perfectly (kappa 1.00) while the files differed; comparing their compiled
IR found five wrong cards at once.

**Popular cards are harder.** 41% of the sample's EDHREC top 5,000 cards are playable, against
about 55% overall. Commander is the corpus's frame, and about 2,000 new cards arrive every year,
mostly in the hardest era.

**The architecture holds.** The two-player assumption, found by a question rather than by a card,
was removed in an afternoon: n players, combat with several defending players, leaving the game.
Every fix of these two days was local, with a test. This is the strongest signal that the
foundation is right.

## 3. What changed

- **Engine:** any number of players (800–803); leaving the game (800.4); creatures entering
  attacking (508.4); subtypes by set (205.1a, the CR's own lists); turn history by last known
  information (608.2h); names compared as they are now (201.2); cost discards are discards
  (701.9a); once-each-turn per ability instance (603.2h); the compiler rejects counters with
  unimplemented rules and triggers in unheard zones; `tcg check` compares printed fields with
  the card data; `tcg ir` prints a card's compiled form.
- **Cards:** 1,231 card files (about 220 from the probe); fifteen corrected (Tezzeret's loyalty,
  six planeswalker targets, five simultaneous counter placements, Lightning Blow removed by P1).
- **Tools:** the corpus store, certain-gap detector, gap registry with recorded merge decisions,
  construct inventory, probe runner (with second runs and agreement), estimator, history
  backtest, Forge survey; the agents' doubts as a review list.
- **Documents:** the K8 analysis, the K9 plan (three revisions), the briefing, two outside
  reviews, an opinion on the strategy.

## 4. Decisions taken

1. **Census in slices** is the unit of K9, with constructs built between slices, not set by set
   and not constructs first.
2. **Attempting is separated from accepting:** attempts start now as candidates; acceptance
   waits for the checks.
3. **The quality system is organized by where defects live:** conformance tests across axes for
   construct behaviour; the renderer, IR comparison of double runs and lints for composition;
   printed-field checks for card data; a light allowlist gate for silent acceptance.
4. **Agreement is measured by compiled IR**, not verdicts; second runs should use a different model
   or prompt.
5. **K9 needs a finish line:** coverage plus a published quarantine list, by an explicit rule.
6. **Forge is a cross-check of gap counts, not a predictor**, kept outside the repository.
7. **The engine assumes nothing about the number of players.**

## 5. Assessment

The two days were well spent. They found and fixed defects that would have been copied into
thousands of cards, they removed an assumption (two players) that would have cost far more later,
and they replaced a plan built on intuition with one built on measurements that were checked on
themselves and challenged by two outside reviews. Several of the coordinator's own framings were
wrong (the weakness of text prediction, the renderer as the main defence, a mix of two detector
versions) and were corrected by the data; that the method caught its own author's mistakes is a
reason to trust it.

Two cautions. First, the decisive number is still unmeasured: the effort of a construct. With
roughly 570 constructs ahead, half a day each and three days each are different projects. Second,
analysis has reached its useful limit: no new construct has been built since K7. The next step is
to build.

## 6. What comes next

**Phase M1: build about ten constructs and retry their cards.** Mixed kinds: hybrid mana (the cost
model), cycling and prowess (prelude compositions), reflexive triggers and the turned-face-up
trigger (kernel), one layout after its spike. Each with a conformance test, CR notes and an effort
ledger row. It answers, at small cost, the questions everything else rests on: what a construct
costs, whether new constructs disturb old ones, and whether the agents' gap lists are complete
(a card that stays blocked after all its named gaps close says they weren't).

Then the remaining measurements (the renderer's recall by mutation, a 2020s slice of attempts),
the owner's decisions in §15 of the K9 plan, and the first census slices.
