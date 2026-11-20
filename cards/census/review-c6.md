# Census slice c6: review, and the Commander census as a whole (2026-11-20)

## Slice c6

The last 54 of the seeded shuffle (seed 20261120, offset 300). The first conversion wrote 26
cards with 437k tokens (about 16,800 per card). Feywild Visitor was unblocked in review, so 27
are accepted.

### Blind second conversion, compared by compiled IR

Sonnet, isolated copies, 231k tokens.

| Batch | Compared | Identical | Different |
|---|---:|---:|---:|
| c6-01 | 10 | 8 | 2 |
| c6-02 | 9 | 7 | 2 |
| c6-03 | 8 | 6 | 2 |

- **The first conversion is right (4):**
  - Michelangelo: the second run's "second main phase" would also fire in later main phases.
  - Skanos: the second run doesn't treat a negative X as 0.
  - Feywild Visitor: the second run doesn't use `:each-player`, which didn't exist for it.
  - Livio: the second run puts the aegis counter on the departed permanent, so it's lost.
- **Equivalent (1):** K-9, Mark I.
- **The second run is right (1), the first time in six slices:** Anara grants the indestructible
  *keyword* ("commanders you control have indestructible"). The first used the bare
  `(indestructible)` modification, which `(has indestructible)` doesn't see. The pool's Bastion
  Protector and Darksteel Plate had the same flaw (flagged by a c3 agent); all three are fixed.

### Doubts, and what they found

Tests in `crates/tcg-harness/tests/it/census_c1.rs` and `commander.rs`.

- **"Whenever one or more creatures deal combat damage to a player"** triggers once for each
  player dealt damage (rulings), but Mindblade Render's "your opponents are dealt combat damage"
  triggers once (its ruling). New: `(one-or-more PATTERN :each-player)`, tested both ways. 72
  corpus cards; Feywild Visitor accepted.
- **A kernel defect: "whenever a commander dies" never triggered.** The commander designation
  was read from the live object, which had left. It now follows the card (903.3). No pooled card
  used it yet.
- **Tevesh Szat is blocked** on a new gap, `prose/departed-object-was` ("if the sacrificed
  permanent was a commander"): `holds` requires the object to exist, which other cards rely on.
  Its agent had cited `prose/can-be-your-commander`, a stale gap (the keyword exists); now
  marked built.
- Read as sound: Wintermoor Commander's toughness in every zone (characteristic-defining
  statics function in their object's zone), Sarevok, Michelangelo.
- **A pool-wide reading, recorded:** `(commander-casts you)` sums all your commanders' casts
  (The Swarmlord and eight earlier cards). 702.124e ("refers to either one") doesn't settle it.

### Prelude

`create-clues` (111.10f); `investigate` is now `(create-clues 1)`. IR unchanged for Madame Vastra
and three investigate cards.

## The Commander census as a whole

Six slices covered all 354 corpus cards that use the Commander variant and had no certain gap.

- **Accepted by the census:** 201 cards. Six more were converted after their gaps were built in
  between slices (Deflecting Swat, Slurrk, Nikara, Folk Hero, Kediss, Ironsoul Enforcer). With
  the cards converted before the census, 209 of the 354 (59%) are playable.
- **Cost:** 2.73M tokens for the first conversions (`cards/census/costs.tsv`), about 1.5M for
  the blind second runs.
- **The review found:**
  - 11 kernel defects: c2's three (a cleanup discard wasn't a discard, cleanup ignored
    waiting triggers, tokens didn't count as arriving), c3's five (retargeting read the wrong
    program, retargeting ignored legality, self-targeting, abilities on the stack couldn't be
    named, last known information kept no counters), and one each in c4 (emblem activations),
    c5 (free casts paid no commander tax) and c6 (commander death triggers);
  - 1 compiler defect (c1: `:up-to n` silently compiled as one target);
  - 3 silent traps (cards that compile and don't work): granted convoke (now refused by the
    compiler), and Nikara and Slurrk (fixed with the counters defect).
- **The second run caught the first conversion once (Anara) in 198 comparisons.** Its main
  value was the isolation of each difference; the doubts the agents recorded found most of the
  defects.
- **The largest open gaps from the census:** party size, activated-ability cost reduction,
  copying abilities, and "aura enters attached". Conditional mode count was built after the
  census (321d8b5). The initiative, with venture and dungeons, is quarantined by the owner
  (`quarantine/dungeons`).
