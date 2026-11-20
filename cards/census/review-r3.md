# Census slice r3: a third random sample of the uncovered corpus (2026-11-21)

The next 60 of the r1 shuffle (seed 20261121), after a second gap round (5 more gaps and the
token defect). **49 of 60 accepted (82%)**. With r1 and r2: 144 of 180 (80%) of cards never tried
before convert today. 369k tokens for the first conversion (about 7,500 per accepted card), 70k
for the sampled second run.

## Review

- **Every file checked**; every doubt read or tested.
- **Blind second run on a sample:** 15 cards, isolated. 14 identical; in the one difference the
  second run is right: Combustion Technique's "if that creature would die" needs it to still be
  a creature (dying is a creature going to the graveyard). Adopted.
- **Kernel defects found by the doubts, each with a test:**
  - "Can't cast" rules didn't apply to casting during resolution (a free cast, cascade): `play-free`
    now checks them (Haakon's doubt).
  - A discard moved elsewhere by a replacement (exiled instead, as madness does) wasn't a
    discard: discard patterns no longer require the graveyard, and a replacement's move keeps a
    discard's, cycling's or sacrifice's cause (Pitchstone Wall's doubt).
- **A compiler guard for a silent trap:** a player's protection from a quality compiled and did
  nothing (only protection from everything is enforced for players): refused now (Seht's Tiger).
- **Blocked in conversion, worth noting:** Ishgard, the Holy See: a land played from exile after
  its Adventure isn't offered (`prose/play-land-adventurer-from-exile`); Run Behind: a cost
  reduction that depends on the targets can't make a spell castable from hand
  (`prose/cost-reduction-conditioned-on-targets`, 43 corpus cards).

## Gaps

New: cost-reduction-conditioned-on-targets (43), modified-permanent (44), event-cause-controller
(20), most-common-color (9), play-land-adventurer-from-exile (4), attack-batch-attacked-players
(1). Batch-trigger-count ("that many") came up three times.
