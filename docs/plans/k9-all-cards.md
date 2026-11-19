# Plan: K9, all of Magic — draft

Status: **draft** (2026-11-19). The strategy K8 produces (`docs/plans/k8-corpus-analysis.md`),
from the probe's measurements (`cards/probe/`, `scripts/corpus-estimate.py`) and the outside
review (`docs/opinions/corpus-strategy-fable.md`). K9's exit, from v0.5 §9.5: every in-scope
card (`legal:commander OR restricted:vintage`, 32,659 Oracle cards) playable or rejected with a
named gap.

## 1. Where we start

| | |
|---|---|
| Cards playable now | 1,231 card files (the five K7 sets and the probe's playable cards), plus vanilla and basic cards read from their raw files |
| Still to do | about 31,400 Oracle cards (31,613 when K8 began, less the probe's 222 playable) |
| Playable with today's language, by the probe | **about 56%** of what's left: 69.7% ± 4.9% of the 25,320 cards with no certain gap, and about 68% of the certain-gap cards once their certain gaps are built |
| Certain gaps (known from structured fields) | 7,045 cards, 215 gaps; the top 100 cover about 88% of their occurrences |
| Prose gaps | 99 seen in the probe, **at least 352** in the corpus (Chao2, a lower bound); a prose gap in a new card is an unseen one about **two thirds** of the time (Good–Turing, checked on half 2: predicted 68%, observed 68%) |
| Gaps found per 100 cards | 37 in the 2020s, 6 to 18 in older eras, in both halves of the probe |
| Cost of one conversion attempt | about 5,800 tokens; one pass over the corpus about 185M tokens |
| Instrument | two independent conversions agree on outcome for 81 of 81 cards (kappa 1.00) and on gap ids for 94% |
| Defects | a random review of 20 playable probe cards found 2 defects, both in constructs, none in the agents' readings; that day's other engine bugs had the same shape |

## 2. Before K9 starts (entry conditions)

K9 converts tens of thousands of cards on top of today's constructs, so a wrong construct grows
expensive with every wave. These come first:

1. **Renderer (K8 T8).** IR back to Oracle-template English, one template per construct, diffed
   against the Oracle text; run over every converted card. Stop threshold (review): more than
   2–3% false-playables. It is the check that scales; the review sample's defects and the
   day's engine bugs were found by people reading closely, not by tests.
2. **Invariant spikes (K8 T9).** One time-capped spike per kernel assumption, each ending in a
   failing test and a diff estimate: one object is one card with one face (split, adventure,
   modal double-faced, meld, mutate); a player decides for themselves (724); the turn structure
   is fixed (extra turns and combats, 500.7–8); casting is atomic; text-changing effects (layer
   3); abilities as values; a single game (728, 730); and the last two multiplayer bounds (team
   variants, range of influence). The two-player assumption was the first found and removed.
3. **Provenance in card files (K8 T11):** each `.card` records its Oracle text hash and the
   versions of the constructs it uses, so a construct whose meaning changes flags its users.
4. **Derived state encoding:** today every new recorded fact means hand-written encoding and a
   golden re-pin.
5. **Card layout for scale (K8 T2):** card folders split by letter, sets in folders, before the
   bulk write.

## 3. The cycle

K9 runs in **waves**. Each wave:

1. **Build** the next constructs from the order (§4), with a mechanism test each, CR notes, and
   a renderer template.
2. **Convert** in batches of about 20 similar cards, with the probe's rules: no language changes
   by agents, every gap named by registry id, claims that a part composes compile-tested, the
   pool's `tcg check` (including printed fields) on every file.
3. **Check:** the renderer diff on every new card; 10% of batches converted twice (stop: kappa
   under 0.6, or gap ids agreeing under 70%); a random review sample at the rate of §5.
4. **Merge** new gaps into the registry, recording every merge decision
   (`cards/gap-aliases.tsv`).
5. **Re-estimate:** the discovery curve per era (new kernel-touching gaps per 100 cards), the
   defect rate, cost per card; revise the order.

**Census, then constructs (K8 §5, decided by the numbers).** About 70% of the cards with no
certain gap are playable with today's language, and converting them is the bulk of K9 (about
17,500 cards). Their blocked attempts (about 31%) cost about 45M tokens but produce exactly the
gap labels the order needs. So the first waves are a census of the cards with no certain gap,
era by era, highest yield first (2003–2014, about 85%; then 1993–2002 and 2015–2019; the 2020s,
59%, last). Cards with a certain gap wait for their construct. Each blocked card is retried
when all its gaps have closed.

## 4. Build order

Certain gaps are ranked by exact corpus counts: the cards for which a gap is the only certain
gap, times the probe's share of certain-gap cards with no other gap (68%, 58–77%). Prose gaps
are ranked by recurrence in the probe and their patterns' corpus counts; the census sharpens
them. Costs are put on the **kernel mechanism**, not the gap (one mechanism closes several).

| First constructs | Expected cards | Note |
|---|---:|---|
| Hybrid mana (cost/hybrid) | ~360 | the cost model; devotion needs it (dependency) |
| Cycling (and typecycling, landcycling) | ~250 | a keyword from a hand zone; the cycle trigger (87 cards) with it |
| Kicker (and multikicker) | ~170 | an optional additional cost and "if kicked" |
| Morph, megamorph, disguise | ~130 | face down exists; the turned-face-up trigger (119 cards) with it |
| Sagas | ~120 | a layout: lore counters, chapters (spike: rules objects on the card) |
| Partner, Commander as a format | ~120 + 39 | command zone, commander designation (903) |
| Crew, Vehicles | ~105 | |
| Ward | ~95 | a triggered keyword (counter unless paid) |
| Adventures, modal double-faced, split | ~95 + ~57 + ~50 | the object-model spike first (§2) |
| Prose, recurring: the Nth event each turn (93), reflexive triggers (365), copies with exceptions (213), cast from a zone, the monarch (63), card types among (85) | | |

The order beyond the first 20–30 constructs is noise (review); it is redone after each wave.

## 5. Quality

- **Renderer** on every card (§2).
- **Mechanism tests:** every construct built in K9 ships with one; the probe agents' engine
  questions (cards/probe/doubts.tsv) are tests too.
- **Review sampling.** The first sample: 2 defects in 20 (10%; 95% interval about 3% to 30%),
  both in constructs. Until the renderer runs, review 20 random playable cards per wave; once
  it runs, size the sample to keep the residual defect rate under 2% at 95% confidence.
- **Double conversion** of 10% of batches (§3).

## 6. Forecast (rough)

- Conversion: one pass about 185M tokens; retries of blocked cards after their constructs, about
  40% more; so **250–300M tokens** of agent work, at about 15 agent-seconds a card (about 130
  agent-hours, in parallel).
- Constructs: 215 certain gaps (many small keywords) and at least 352 prose gaps. The effort per
  construct isn't measured yet (the K8 effort ledger, T7, is still to build); it, not the
  conversion, decides K9's length.
- The tail: about two thirds of the gaps in new cards are unseen ones; the last few percent of
  the corpus will cost a construct for a handful of cards each. Where a construct serves one
  card, the card goes to `docs/corpus/problematic-cards.md` or stays gapped, by decision.

## 7. Stop and redesign if

- the renderer, or a review, finds more than 2–3% false-playables among converted cards;
- double-run agreement falls under kappa 0.6, or gap ids under 70%;
- a spike shows the object model can't express one card with several faces, or one permanent
  made of several cards, without changing existing card files;
- the discovery curve doesn't fall over two waves of the same era, once their constructs are
  built.

## 8. Decisions for you

1. **Entry conditions (§2):** all five before the first K9 wave (recommended), or start the
   census in parallel with the renderer.
2. **Census order (§3):** by era, highest yield first (recommended), or 2020s first (most
   cards, most gaps, Commander's era).
3. **Commander as a format** (command zone, commander designation, partner, color identity):
   in the first constructs (recommended, the corpus is Commander-legal), or later.
4. **Forge and XMage data (K8 T12)** as analysis input only, scored by the backtest: build it
   before K9 (it may sharpen the prose order), or skip.
