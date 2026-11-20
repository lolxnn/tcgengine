# Census slice c2: review (2026-11-20)

The second 60 of the seeded shuffle (seed 20261120, offset 60). The first conversion wrote 34
cards, with 493k tokens (about 8,200 per card). The review is as in c1.

## 1. Blind second conversion, compared by compiled IR

Sonnet, a reworded brief; 245k tokens.

| Batch | Compared | Identical | Different | Not written by the second run |
|---|---:|---:|---:|---:|
| c2-01 | 10 | 9 | 1 | 0 |
| c2-02 | 13 | 12 | 1 | 1 (Ardenn) |
| c2-03 | 10 | 5 | 5 | 0 |

**Weaker evidence than c1.** Two second runs saw parts of first conversions through unfiltered
searches. c2-01 saw Armix, Ace, Ellie, Cazur and Renari (and comments of Oloro and Tangleweave);
c2-02 saw Virtus, Joel, Merry and Minsc & Boo. Their agreement isn't independent. The brief's
filtering instruction isn't enough; the next slice should give second runs a copy of
`cards/oracle` without the batch's files.

**In every difference the first conversion is right:**
- **Equivalent:** Hellkite Courser (two ways to write "commanders you own in the command zone"),
  Crimson Honor Guard, Abdel Adrian, Ukkima (`this` against the leaving object).
- **Errors of the second run:**
  - Oloro and Brallin: each opponent's life loss or damage one at a time instead of at once.
  - Daretti's emblem: "dies" (creatures only) for an artifact, and a return check on the
    departed permanent, so nothing would ever return.
- **Ardenn:** the second run couldn't write it (`attach` takes an object or a player, not a mixed
  target). The first splits the target into the permanent case and the player case, which is
  exact.

## 2. Doubts, and what they found

Tests in `crates/tcg-harness/tests/it/census_c1.rs` (the census doubts file).

Three kernel defects, all older than M1 except the third, which is mine from c1:
1. **A discard to hand size at cleanup wasn't a discard.** It had its own cause, so "whenever a
   player discards" never saw it (514.1, 701.9a). Sangromancer and Nath of the Gilt-Leaf, already
   in the pool, were affected, as is Brallin.
2. **Cleanup ignored waiting triggers.** It gave priority only for state-based actions (514.3a),
   so triggers from a cleanup discard waited for the next turn.
3. **`(arrived-this-turn)` missed tokens created this turn.**

Read and confirmed sound:
- Ardenn: `controller-of` of a player is that player.
- Armix: "defending player" inside a reflexive ability.
- Leadership Vacuum: a move to the command zone adds no commander tax.

## 3. Found by the conversion agents

- **We Ride at Dawn: a silent trap.** "Spells you cast have convoke" compiles, but the
  castability check reads the card in hand, which doesn't have the granted keyword.
  The agent blocked it correctly; the gap `prose/spells-you-cast-have-cost-keyword` is
  registered. The general hazard, granted abilities to spells that matter before they are cast,
  is a follow-up: the compiler could refuse such grants.
- **A prelude proposal:** `investigate` by a given player ("each opponent may investigate",
  Wernog).
- **A pattern proposal for `prose/repeat-action-n-times`:** "copy it for each".

## 4. Result

34 cards accepted. New gaps are merged into `cards/gaps.tsv`; the largest by corpus count are
player-attacked-trigger (65), target-for-each-player (53) and life-gained-this-turn (49).
