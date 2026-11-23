# Opinion: how work should be ordered from here (2026-11-23)

Written at the owner's request after the XMage tier-3 and tier-4 sessions, to review at the start
of the next one. If adopted, it changes item 1 of "How work is ordered" in `docs/ROADMAP.md`;
once acted on, it moves to `docs/archive/opinions/`.

## The question

Are we still working toward K9: every card in the corpus either playable or blocked by a named
missing piece, with a known and small share of silently wrong cards?

## Where the work stands

| Indicator (2026-11-23) | Value |
|---|---|
| Cards playable | 3,394 of 32,495 (10.4%) |
| Cards blocked by a known missing piece | 3,502 |
| Cards not attempted yet | 25,515 (78%) |
| Missing pieces | 527 open, 112 built |
| XMage tests | 1,070 of 1,101 run pass; 3,495 miss cards, 1,940 unsupported |

## What is on track

- **Exact or blocked.** Every converted card is exact or wasn't written; every blocked card is
  on its row of `cards/gaps.tsv`.
- **XMage is a check, not the specification.**
  - Failures are judged against the rules: two are disputed with the rule (107.3m, 111.4).
  - Nine apparent card bugs turned out to be runner bugs, and the runner was fixed.
  - The engine was never bent to pass a test.
- **Silent errors get fixed at the root, with tests.** About fifteen kernel defects were fixed on
  2026-11-23, among them turn history (608.2h), life exchange (701.12a), "isn't a creature"
  (205.1a), and a departed source's grants.

## Where it is drifting

1. **XMage-ranked tiers have reached diminishing returns.** Tier 3 converted 185 cards; tier 4
   converted 251. Each is about a percent of the corpus. What remains is a long tail where a card
   unlocks one or two tests. XMage coverage became the de facto target, though the roadmap
   calls it a check.
2. **Missing pieces are registered much faster than built.** In one day, open pieces went from
   428 to 527 and built ones from 111 to 112. The pieces that block the most cards are untouched:

   | Missing piece | Cards blocked | Of them, only by this |
   |---|---|---|
   | prose/copy-spell-that-left-stack | 79 | ? |
   | keyword/suspend | 70 | 66 |
   | keyword/station | 66 | 64 |
   | prose/choose-damage-source | 65 | ? |
   | prose/each-player-may-then-act-simultaneously | 65 | ? |
   | cost/energy | 54 | 52 |
   | prose/the-ring-tempts-you | 54 | ? |
   | prose/outside-the-game | 53 | ? |
   | keyword/foretell | 51 | 51 |
   | keyword/echo | 50 | 50 |
   | keyword/connive | 50 | 48 |

   (`?`: the `sole` column is filled only for rows whose count was computed by pattern.)
3. **Doubts accumulate.** Each batch adds conversion doubts that no test confirms (the lists in
   `docs/ROADMAP.md`). The principle "calibration, not accuracy" asks that each suspected silent
   failure become a test, a fix or a refusal, not a note.
4. **78% of the corpus is unclassified.** K9's finish line is "playable or named". With most
   cards in neither state, every count in the registry is a lower bound, and the ranking of
   what to build is partly a guess.

## Proposal

1. **Build missing pieces in order of cards they unblock, then convert those cards.**
   - Rank by the cards a piece alone blocks (`sole`), then by all it blocks.
   - A session builds 2 to 4 pieces, each general and named after its rule, with harness tests
     citing the rules.
   - Batch agents then convert the cards each piece unblocks.
   - The XMage ratchet stays the check on every commit. XMage coverage rises as a consequence,
     not as the target.
2. **Classify the unattempted cards, cheaply first.**
   - **Mechanically:** a card whose Oracle text matches a gap row's pattern is blocked by that
     row, with no conversion attempt. Only 189 of the 527 open rows have a pattern;
     writing patterns for the large rows is part of this step. `scripts/certain-gaps.py` and the
     corpus store are the starting point. Their idea of what is supported must be fixed first
     (see the `gaps.py sync` note in `docs/ROADMAP.md`).
   - **By agents:** they look only at what remains unclassified, in batches. Each card ends
     playable or blocked with its rows.

   This also fills the `sole` counts, so the ranking in step 1 stops being a guess.
3. **Calibration in every session.**
   - Turn the oldest doubts into a harness test, a fix or a refusal.
   - Give priority to kernel-level silent errors, which touch many cards at once. Open now:
     - momentary state triggers (603.8);
     - simultaneous damage written one source at a time (`for-each`);
     - Copy Enchantment's 303.4f choice reading the printed card.
   - Now and then, double-convert a random sample of the pool (`scripts/census-blind.py`) and
     compare by compiled IR. This is the only measure we have of the silently-wrong share, the
     number that decides whether the engine is usable for research.
4. **XMage stays a guardrail.**
   - No more tiers chosen by XMage tests.
   - Runner fixes when cheap: unsupported forms that would unlock many tests.
   - Failures are still judged against the rules and listed as known or disputed.
5. **Settle the owner decisions that block cards.** Recommendations:
   - **Simultaneous "is dealt damage" from several sources:** one trigger for the total, as the
     2024 Screaming Nemesis and 2005 Dromad Purebred rulings say. XMage agrees. It affects 33
     cards and blocks Rite of Passage.
   - **"Last turn" on turn 1:** there was no last turn, so the condition is false. This follows
     XMage; the rules don't say.
   - **Digital-only mechanics (seek, conjure):** quarantine them in
     `docs/corpus/problematic-cards.md`. They are outside the paper scope.

## First steps next session

1. Review this opinion; if adopted, rewrite "How work is ordered" in `docs/ROADMAP.md` and archive
   this file.
2. The mechanical classification pass.
3. Build the top pieces of the re-ranked list (likely suspend, station, energy, foretell, echo,
   connive), each with its cards.
