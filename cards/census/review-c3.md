# Census slice c3: review (2026-11-20)

The third 60 of the seeded shuffle (seed 20261120, offset 120). The first conversion wrote 32
cards with 498k tokens (about 15,600 per accepted card); one was blocked in review (Krark), so 31
are accepted. The brief named the constructs built since c2.

## 1. Blind second conversion, compared by compiled IR

Sonnet, 276k tokens. **Isolated this time** (`scripts/census-blind.py`): each second run searched
a copy of `cards/oracle` without its batch's files, so no first conversion could leak.

| Batch | Compared | Identical | Different | Not written by the second run |
|---|---:|---:|---:|---:|
| c3-01 | 12 | 9 | 3 | 0 |
| c3-02 | 9 | 4 | 5 | 0 |
| c3-03 | 10 | 6 | 4 | 0 (Krark: blocked in review) |

**In every difference the first conversion is right:**
- **Equivalent (9):** Thrasios, Gray Harbor Merfolk, Stinging Study, Radiant, Flaming Fist,
  Skyfire Phoenix, Toothy, Raphael, Dihada. Four of these differ only in the order of an `and`'s
  arguments, which the IR keeps.
- **Errors of the second run (3):**
  - Judgment of Alexander: the damage dealt directly instead of by a reflexive trigger (603.12).
  - Cloakwood Hermit: tokens counted as creature cards.
  - Astarion's Thirst: counters put on even when nothing was exiled ("exiled this way").

## 2. Doubts, and what they found

Tests in `crates/tcg-harness/tests/it/census_c1.rs` (the census doubts file).

Five kernel defects, all older than the census:
1. **Retargeting read the wrong program.** `retarget` and `choose-new-targets` took target slots
   from the card's first spell ability. An ability on the stack got the slot index as its binding,
   a delayed trigger got nothing, and a spell cast from another face read the main face. They now
   use the program the object resolves with.
2. **Retarget ignored legality** (115.7). Spellskite could become a target the spell couldn't
   have; a slot it can't legally be now stays as it is.
3. **A spell or ability could target itself** (115.5). Spellskite could choose its own ability;
   a counterspell could choose itself.
4. **Abilities on the stack couldn't be named.** `(objects stack …)` is spells only, so the
   pool's Spellskite ("spell or ability") could only redirect spells. New: `(abilities
   [activated|triggered])`; Spellskite is now `(union (spells) (abilities))`. 61 corpus cards
   target abilities.
5. **Last known information kept no counters** (608.2h). Toothy drew nothing on leaving; Slurrk
   and Nikara were blocked on it. It now keeps them.

**Krark, the Thumbless is blocked.** Its ruling makes the copy even if the spell was countered;
`copy-spell` needs the spell on the stack (gap `prose/copy-spell-that-left-stack`). The pool's
Chandra, the Firebrand has the same rare inexactness.

Not tested, read as sound: Judgment of Alexander's reflexive trigger from a prevention's `:then`;
Stinging Study with no commander (an empty choice's mana value is 0).

## 3. Found by the conversion agents

- **Two more silent traps, caught by the agents:** Nikara and Slurrk would have compiled with
  triggers that never fire (the counters defect above). The agents blocked them; both are now
  unblocked.
- **Prelude proposals:** a `multicolored` predicate, a Treasure token, a Mutagen token.
- **Unblocked by this review:** Deflecting Swat (changing an ability's targets), Slurrk, Nikara.

## 4. Result

31 cards accepted. 19 new gaps are merged into `cards/gaps.tsv`; the largest by corpus count are
shares-a-creature-type (54), each-other-opponent (42) and pay-computed-amount-of-life (38).
Three gaps are built here: change-targets-of-ability, counters-as-last-existed,
last-known-counters.
