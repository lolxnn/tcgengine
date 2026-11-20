# Census slice r2: a second random sample of the uncovered corpus (2026-11-21)

The next 60 of the r1 shuffle (seed 20261121), after the gap round that followed r1 (nine gaps
built). **44 of 60 accepted (73%)**; r1 was 85%. Sixty cards measure the share only to about
±10 points, so the two slices together (95 of 120, 79%) are the better estimate. 364k tokens for
the first conversion (about 8,300 per accepted card), 80k for the sampled second run.

## Review

- **Every file checked**; every doubt read or tested.
- **Blind second run on a sample:** 15 cards (5 per batch, seeded, only cards with a file), all 15
  removed from every isolated copy. 11 identical; of 4 differences, the first conversion is right
  in 3 (Sarkhan the Masterless and Tal Shiar Analyst deal each opponent's damage at once; Ravenous
  Slime reads the power before the exile) and 1 is equivalent (Curious Obsession).
- **Tested:** Silver Bolt (the sacrificed artifact's damage, then "if a Werewolf is dealt damage
  this way").
- **Read as sound:** Sarkhan's +1 (planeswalkers stop being planeswalkers, keep legendary; its
  ruling), Dreadfeast Demon (a token copy of a departed object uses its last known card).
- **Quarantined:** cards that refer to stickers, ticket counters or attractions (14 corpus cards,
  none in the pool), following the documented decision on the sticker and attraction cards
  themselves (`quarantine/stickers`; Croakid Amphibonaut).
- **Built from a proposal:** `(colors-among SET)` (16 corpus cards), with a test.

## Gaps

New: attacked-or-blocked-this-combat (24), put-onto-battlefield-face-down-with-characteristics
(5), grant-protection-abilities-of-objects (7), targets-constrained-by-each-other (7),
block-as-though-untapped, gain-activated-abilities-except-mana, mana-burn (1 each). Most of the
16 blocked cards fall on gaps already registered (vote, aura-enters-attached, choose-damage-source,
copy-spell-that-left-stack, mutate, cascade).
