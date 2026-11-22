# Plan: K8, corpus analysis (the strategy for all cards) — draft

Status: **draft, revision 4** (2026-11-19). Revision 2 found that text analysis can't predict
what the engine supports; revision 3 added the measurements that shape the method (era, certain
gaps, calibration, the tail, throughput). Revision 4 takes in the outside review
(`docs/archive/opinions/corpus-strategy-fable.md`, of `docs/archive/opinions/corpus-strategy.md`) and the
multiplayer work done meanwhile: see §8, which overrides the sections above where they differ.

K7 closed as the MVP: Magic 2012, Scars of Mirrodin, Mirrodin Besieged, New Phyrexia and
Innistrad, about 1,000 Oracle cards, all playable or rejected with a named gap. K8 builds the
tools and the statistics that decide how to do the rest of Magic; its product is a strategy, not
cards. K9 carries it out over the corpus: `legal:commander OR restricted:vintage`, 32,659 Oracle
cards, of which we play 1,046 and 31,613 remain. This plan supersedes `docs/archive/plans/next-sets.md`
for everything after K7.

The numbers below come from Scryfall's `oracle_cards` and `default_cards` bulk files
(2026-11-19), `scripts/oracle-analysis.py`, `docs/cr/cr.txt`, and the git history of K6–K7. The
scripts that produced them become K8's first tools (§5).

## 1. What we know

**The corpus isn't our era.** Dated by first paper printing, the 31,613 remaining cards are
5,868 from 1993–2002, 4,512 from 2003–2009, 2,788 from 2010–2014, 4,994 from 2015–2019 and
13,451 from 2020–2026. Our five sets are all from 2010–2011, which is only 9% of what's left; 43%
was printed in the 2020s. Every estimate drawn from our history is an estimate about our era,
and has to be re-measured on the rest.

**Oracle text is compositional below the line.** After normalizing names, numbers, mana,
colors, types and subtypes, the corpus has 30,006 distinct ability lines, and 26,010 of them occur
on a single card. Only 8.4% of the remaining cards consist entirely of lines we have already
converted. No route through line or sentence templates leads to mechanical conversion; agents
compose, and the compiler checks.

**Text analysis can't tell what the engine supports.** We backtested on history: predict the
first conversion pass of Scars of Mirrodin from Magic 2012 alone, and of Innistrad from the two
sets before it, then compare with the first-pass blocked lists in git (`445485d`, `a71a8e1`). A
card counts as predicted blocked when it has a text feature no earlier card had.

| Feature | SOM recall | SOM precision | ISD recall | ISD precision |
|---|---:|---:|---:|---:|
| whole lines or sentences | 100% | 26% | 100% | 19% |
| slots (trigger, cost, verb, layer, … from `oracle-analysis.py`) | 87% | 32% | 68% | 21% |

The surface flags nearly every card, because the language handles far more than the wording
suggests (77% of SOM and 84% of ISD converted on the first pass). The slots miss gaps that aren't
visible in the words: attached-to, at random, enchant player, an additional cost on a permanent
spell. Calibrated, the signal is weak. A card with no unseen slot value was blocked 10% of the
time (95% interval 7–15%, n = 201), one with one unseen value 22% (16–29%), two 35%, three or
more 30%. A feature that moves the probability from 10% to 30% can order a sample but can't decide
a card. Applied to the corpus, the calibration would say 79% of cards are playable today, but
that is how a 2011 set would fare, not a 2024 one.

**Some gaps are certain, and they behave well.** Two of Scryfall's fields are structured rather
than prose. A card whose layout we don't model (saga, adventure, split, modal double-faced,
prepare, class, mutate, leveler, meld, prototype, flip, case) is blocked. So is a card carrying a
keyword ability (CR 702) or keyword action (701) that none of our cards has. Ability words
(207.2c: threshold, landfall, …) have no rules of their own and don't count. These certain gaps
block 6,184 cards, 20% of the corpus: 8% of 1993–2002 cards, 20%, 14%, 19%, and 26% of the 2020s.
There are 212 of them, 181 shared by ten or more cards and only 4 by a single card. The top 25
account for 45% of their occurrences and the top 100 for 80%. For most cards a certain gap is the
only certain gap: cycling is on 399 cards and the only one on 376, kicker 230 and 225, ward 198 and
152, sagas 194 and 173. Unlike prose gaps, these are known exactly, card by card, before
anything is converted.

**Prose gaps are a long tail.** In the first passes, Magic 2012 showed 51 distinct gaps over 79
blocked cards, 39 of them on one card only; SOM 39 over 53 (30 once); ISD 20 over 40 (14 once).
New gaps per 100 cards attempted fell from 22 to 17 to 8 as the language grew, within one era.
The share of blocked cards whose gap had been seen before was only 43–65%, and the incidence-based
Chao2 estimate of distinct gaps in a population like each set was 118–177. So the sets were far
from exhausting their own gaps; on the corpus the tail can only be estimated, never enumerated
from a sample.

**Throughput, in our era.** Scars of Mirrodin went from import to 234 of 234 in about 1 h 40 min
of session time, Innistrad in about 1 h 35 min for 254, each including 20–40 new constructs.
That's roughly 130 cards an hour with the agents in parallel. The agents' token cost was never
recorded, and it's the number a forecast needs most.

## 2. The method

The facts above split the corpus into two kinds of difficulty, and the method treats them
differently.

**Certain gaps are counted, not estimated.** For every card we know whether it carries an
unmodelled layout or an undefined keyword, which one, and whether it carries others. These 212
constructs can be ranked today by the cards they could unlock. They don't need a sample.

**Prose gaps are estimated by probing.** For the 25,406 cards with no certain gap, only a
conversion attempt tells whether they're playable today. We draw a stratified random sample and
convert it the K7 way: agents that follow `.claude/skills/card-conversion` and can't change the
language. Every card ends `playable` (kept, so the work isn't lost) or blocked with **every**
missing construct named against the gap registry, not only the first one found. The K7 reports
named one gap per card, which hid the second gaps that an unlock model needs. The sample gives
the share of cards playable today per era, the frequency of each prose gap with an interval, and
the gaps that occur together.

**The two meet in the unlock estimate.** A construct unlocks a card when it's the card's last
missing gap. For a certain gap *g*, the cards for which it's the only certain gap are known; the
probe tells how likely such a card is to have no prose gap in its era stratum. The expected unlock
is the sum of those probabilities over its cards. For cycling that's 376 cards times the
playable-today share of their eras. For a prose gap the sample's co-occurrence gives the same
quantity, with a wider interval. Each named gap also gets an Oracle pattern, as
`scripts/gap-frequency.py` already does. For a specific construct a pattern counts well, unlike
the general features above, and the sample measures its precision and recall, because the truth
is known for the sample's cards.

**The order comes from cost-weighted greedy set cover.** Cards are sets of gaps; repeatedly
build the construct (or a small bundle that occurs together) with the most expected unlocks per
unit of cost, respecting dependencies (devotion is exact only once hybrid symbols count). Costs
are ranges by class: prelude composition, new IR form, kernel primitive, change to the card model.
The classes are calibrated from K6–K7 and from the probe's measured attempts. Greedy set cover is
within a known factor of the best order and simple to audit. The output is the order and its
coverage curve (cards playable against constructs built), with the cost ranges showing how
stable the order is.

**The tail sets the stopping point.** Chao2 on the probe's prose-gap frequencies estimates how
many distinct gaps the corpus holds that the sample hasn't seen, and Good–Turing estimates the
chance that the next card reveals one. Together they bound the cost of the last few percent:
where each further construct unlocks a handful of cards. That is where cards go to
`docs/corpus/problematic-cards.md` or stay gapped by decision, not by default.

**The method checks itself.** The probe is drawn in two halves. Everything estimated from the
first half (playable share per era, gap frequencies, pattern counts, unlock estimates) is a
prediction for the second, and is scored before K9 relies on it. The SOM and ISD backtest stays
as a script, so any new predictor is scored against history first. During K9 the loop continues:
after each wave the blocked cards are re-attempted, the estimates re-fitted, and the order
revised.

**Quality is sampled too.** A random share of the probe's playable cards is reviewed against
the Oracle text and rulings, giving a defect rate with an interval. Innistrad's review found
three engine bugs, so the rate isn't zero. From it comes an acceptance sampling plan for K9: how
many cards per batch to review so that the defect rate stays below a target, for example 1% at 95%
confidence, with higher rates for riskier cards (layers, replacements, a construct new in that
batch).

## 3. The probe

**Probe A, 320 cards with no certain gap,** stratified by era in proportion to the corpus with a
floor of 30: 68 from 1993–2002, 45 from 2003–2009, 30 from 2010–2014, 51 from 2015–2019, 125 from
the 2020s. Whatever the true playable share (60–90%), the corpus-wide estimate is within about ±3
to ±5 points at 95% confidence; per era within ±5 to ±18 points. That's enough to see how much
coverage falls outside our era, which is the main unknown.

**Probe B, 85 cards with a certain gap,** in proportion to their eras (45 from the 2020s), to
measure how often those cards *also* have prose gaps. That is what separates the cards cycling
could unlock from the cards that merely carry it.

**What a sample of this size finds.** A gap present on 300 cards appears in the probe with
probability 98%, on 100 cards 72%, on 30 cards 32%. The large prose gaps will be named, and the
smaller ones estimated as a population through Chao2. K9's waves find them as they come, and
that's acceptable because each is worth little.

Each half of the probe takes half of each stratum, drawn with a fixed seed recorded in the plan.

## 4. Census first, or constructs first?

A playable probe card is finished work, so K9 could begin by attempting every card once (a
census), then build constructs in order and re-attempt the blocked cards. The cost is the
attempts on cards that turn out blocked: at least 20% of the corpus (the certain gaps), more for
prose gaps. Those certain-gap cards needn't be attempted before their construct exists. That
leaves a census of the 25,406 others against building the top certain gaps first. The probe
measures what decides it: the blocked share of the 25,406 and the cost of a blocked attempt
against a playable one.

## 5. Tooling

**T1. Corpus store.** `oracle_cards` and `default_cards`, cached in `target/scryfall/`, reduced to
`target/corpus/cards.jsonl`: in-scope cards, Oracle fields and faces, keywords with their CR class
(702, 701, ability word), layout, first paper printing (date, set, set type), `edhrec_rank`; and
every set's card list in the `cards/sets/` format, so `tcg set leb` reports any set at once.

**T2. Card layout for scale.** Before any bulk write: `cards/sets/<set>/{cards.tsv, gaps.tsv,
status.md}`, non-set lists to `cards/lists/`, and `cards/{oracle,raw,rulings}/<first letter>/…`,
with every reader walking subdirectories. One mechanical commit.

**T3. Gap registry** (`cards/gaps.tsv`, `scripts/gaps.py`; built 2026-11-19): one row per gap
with a stable id (`layout/…`, `keyword/…`, `prose/…`, `quarantine/…`), status, CR rule, cost
class, corpus count, and, for certain gaps, the cards for which it's the only one. Certain rows
are generated from T1 and kept in sync (207 of them); a layout's own keyword (mutate, level up,
prototype, solved, meld) is part of the layout's row. Prose rows are curated: seeded from the 14
open gaps of the K7 set files, with each one's Oracle pattern; later from probe reports. Still to
add: each pattern's measured precision and recall, once the probe gives truth to measure them on.

**T4. Construct inventory** (`scripts/constructs.py`; built 2026-11-19): the 386 constructs the
language offers, read from the compiler's match arms, the options it reads, the prelude's
definitions and the intrinsic keywords; per converted card, the constructs it uses; `--find NAME`
for the cards using one. Every symbol a converted card uses as a form is in the inventory (the
script reports any that aren't: none). 78 constructs are used by one card only. It's a script
like the other K8 tools rather than a `tcg` subcommand, since it reads sources, not compiled IR.

**T5. Probe runner** (`scripts/probe.py`; built 2026-11-19): `draw` drew the sample once, seed
20261119, into `cards/probe/sample.tsv`: probe A 320 cards (68, 46, 30, 51 and 125 by era), probe
B 85 (8, 12, 8, 13, 44), each stratum split into half 1 (202 cards) and half 2 (203), each half
cut into ten batches of about 20 cards of similar type. `import` wrote their raw and rulings
files from the bulk files. `prompt BATCH` gives an agent its instructions and the report format
(`cards/probe/reports/BATCH.json`: every card playable or blocked, every gap by registry id or
NEW with rule and pattern). `collect` runs `tcg check` on every sample card and validates the
reports against it and the registry (a card reported playable must check playable; a blocked one
must have no file and a named gap; ids must exist), writing `cards/probe/results.tsv`. `cost`
records each batch's tokens and time in `cards/probe/costs.tsv`. Vanilla cards (3 in the sample)
are playable with no file.

**T6. Estimators** (`scripts/corpus-estimate.py`): stratified shares with Wilson intervals,
expected unlocks, greedy order and coverage curve, Chao2 and Good–Turing, the forecast, the
review sampling plan; the history backtest as a test. Writes `target/corpus/status.tsv` (every
card: known status, or certain gaps plus estimated playability) and a summary page.

**T7. Effort ledger:** from git history and T5, cards per hour, gaps per 100 cards, constructs per
gap, review defects, and token cost, by set and by probe stratum.

## 6. Decisions for you

1. **Probe size:** 320 + 85 as above (recommended), or larger in the 2020s stratum, where most of
   the corpus is.
2. **Weighting by play:** order by unlocked cards only (recommended first), or weight cards by
   `edhrec_rank` so popular cards come earlier at equal cost.
3. **Gap registry:** rewrite the existing set gap files with registry ids (recommended), or use
   ids only for new work.
4. **Layouts:** treat each unmodelled layout as a construct in the order like any other
   (recommended), or plan the card-model changes as their own track.

## 7. Exit

K8 ends when T1–T7 and T8–T12 (§8) run from a clean checkout plus the cached bulk files; the
probe's cards are each playable or blocked with every gap named by registry id; the instrument
check (§8, M1) meets its thresholds; the first half's estimates have been scored against the
second, with the errors stated; every corpus card has a known or estimated status; the renderer
has been run over every converted card, with the false-playables found fixed; each spike of §8 has
ended in a failing test and a diff estimate; and `docs/archive/plans/k9-all-cards.md` gives the construct
order with its coverage curve, the discovery curve per stratum, the forecast with its range, the
review plan, the quarantine list, and the census-or-constructs choice.

## 8. Revision 4: the outside review and the multiplayer work (2026-11-19)

**Corrections to the premises.**
- *Engine change isn't shown to decline.* MBS and NPH share SOM's block, so their lower kernel
  churn (about 400 lines per 100 cards, against 680 for SOM and 650 for ISD) is mostly reused
  mechanics; across unrelated sets it is flat. The planning quantity is the **discovery curve**:
  new kernel-touching gaps per 100 cards, per stratum and per wave. Chao2 stays as a lower bound,
  not a planning number.
- *Token cost doesn't decide the strategy.* One pass over the corpus is about 145M tokens at the
  pilot's rate; the failed attempts that a predictor could avoid are about a third, and they
  produce the gap labels the plan needs. The binding costs are kernel work per mechanism and
  catching well-typed wrong cards. So **no predictive semantic model** (parser, CR linking, LLM
  triage) is built: a blocked card lists all its gap ids and is retried when all have closed.
- *The CR isn't the key.* Gap and construct ids are; CR numbers are many-to-many attributes for
  tests and traceability.
- *Missing facts are one class of three.* Of the pilot's seven new gaps, two are missing facts.
  The three classes: facts (history facts, folds over events; provenance facts, stamped on the
  carrier at creation), **broken invariants** (the expensive ones), and effects on rules objects
  (text-changing effects, abilities as values, entering as a copy).

**The probe (M1, changed and already in `scripts/probe.py`).**
- Masking: after a gap, the agent reads on as if it were filled, so every gap of a card is listed
  (otherwise unlock counts are inflated: in the pilot, 6 of 19 cards without a certain gap were
  blocked on prose alone).
- Certain-gap cards: their known gap is named in the prompt; the agent reports only the others.
- Instrument check: two batches of each half are converted twice by independent agents
  (`prompt --dup`, `agreement`). Stop thresholds: Cohen's kappa on playable versus blocked under
  about 0.6, or gap ids agreeing on under about 70% of the cards both call blocked.
- The sample is adequate for the playable share and poor for discovering gaps: a gap on 100
  cards is seen at least twice with probability 37%, on 30 cards 6%. Gaps are found in waves, not
  enumerated by the probe. Greedy set cover is trusted for roughly the top 20 to 30 gaps only, and
  costs are put on the kernel mechanism, not the gap (one mechanism often closes several).

**New tools.**
- **T8. Renderer:** IR back to Oracle-template English, one template per construct, diffed
  against the Oracle text (v0.5 §7 already plans it). The scalable check for false-playables; run
  first over the 1,046 converted cards. Stop threshold: more than 2 to 3% false-playables. (It
  would have caught Lava Axe, Sorin's Vengeance, Taste of Blood and one more, which target only
  players where the text says "player or planeswalker".) Random-play fuzzing over the pool stays
  as the cheap complement.
- **T9. Invariant inventory and spikes:** write down what the kernel assumes; for each assumption,
  one card that breaks it, as a time-capped spike ending in a failing test and a diff estimate,
  **before** bulk conversion. Ranked by blast radius: a kernel-only change costs the same at any
  card count; a change to the language surface or to a construct's meaning scales with the cards
  already converted. Candidates: one object is one card with one face (split, adventure, modal
  double-faced, meld, mutate, face-down, prototype, Rooms); a player decides for themselves (724,
  hidden information); the turn structure is fixed (extra combats, ending the turn, phasing);
  casting is atomic (backing out after a mana ability); text-changing effects (layer 3);
  abilities as values; a single game (728, 730). The two-player assumption was the first found and
  is removed (commits `46519c4`, `533ef0d`, `5c4b5d7`; open parts in the CR notes of 800.4).
- **T10. Facts inventory:** event payloads and the facts cards read, beside the construct
  inventory; a fact is recorded only when a card reads it.
- **T11. Provenance in card files:** each `.card` records the Oracle text hash and the versions of
  the constructs it was converted against, so a construct whose meaning changes flags its users
  for review.
- **T12. Prior-art mining:** Forge's card scripts and XMage's card classes read as structured
  fields (effect types, trigger modes, watcher classes) for analysis only, as another predictor
  scored by the backtest; nothing of their code or architecture enters the engine (Forge is
  GPL-licensed).

**Engine hygiene before more facts.** State encoding and hashing derived rather than written by
hand per field: the mana provenance change touched 19 files, and the multiplayer work needed three
hand-written encoding edits and two golden re-pins.

**Intrinsic keywords.** The boundary is drawn by hook, not by keyword: the kernel owns a closed set
of extension points (block restriction, damage result, damage assignment, damage-step partition,
targeting legality, attack tapping, timing permission) and keywords contribute to them. A test:
could a card grant the behaviour in prose without the keyword? If so, it must be a hook. The
hook count should plateau while keywords grow. (Fable's grep test, "named by a rule outside its
own 702 entry", is noisy as stated: flying is named 14 times in examples and lists, and trample
fails it although it changes damage assignment.)
