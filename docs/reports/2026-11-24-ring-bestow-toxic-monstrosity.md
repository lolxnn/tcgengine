# Session report: 2026-11-24 (second), toxic, monstrosity, the Ring, bestow

From commit `647a0d3f`. GitHub CI doesn't run (account billing), so the local gate is the only check.

## Pieces built

| Piece | Form | Cards |
|---|---|---|
| Monstrosity, 701.37; adapt, 701.46 | named designations (`designate`, `designated`, `designation-value`), prelude verbs | 54 of 60 |
| Toxic, 702.164 | prelude keyword on `toxic-value`; values add up | 36 of 38 |
| The Ring tempts you, 701.54 | prelude verb, `emblems`, `add-supertypes`, `it` in `block-restriction` | 50 of 55 |
| Bestow, 702.103 | card field `bestow`, cast face, `Object.bestowed` | 38 of 43 |

Six agents converted the cards. Sauron, the Necromancer was withdrawn on review: its agent reported
that the ruling replaces every subtype, which `set-subtypes` doesn't do
(`prose/copy-exception-replaces-all-subtypes`).

## Engine defects found and fixed

Each had a failing harness test first, unless noted.

- **615.5**: a prevention's additional effect happened once per damage source (the planned slot).
- **608.2b**: a spell whose "up to" targets were all illegal still resolved. Found from a doubt of
  Ring batch A, confirmed by reading the code.
- **Rules without bindings**: protection from a chosen color did nothing for damage, blocking,
  targeting or attaching, and "can't be blocked by target creature" stopped nobody. Found by the
  bestow batch's Emerge Unscathed test.
- **702.164b**: equal granted instances of toxic counted once.
- **704.5m, 702.16c; 704.5p, 303.4d; 608.2h**: an Aura stayed on a permanent with protection; an Aura
  that became a creature stayed attached; "enchanted" had no last known information. Reproduced in
  the bestow batch's ad hoc tests; no harness test was written for these three.
- **Hoisted abilities**: a prototyped card's face lacked the card's inline granted abilities, as the
  bestowed face did. Fixed for both; only bestow was tested.
- **State encoding**: prototyped wasn't part of the state's encoding. Found by reading; no test.
- In this session's own new code, found by the batches: a designation's value after the permanent
  left; inline grants of a bestowed Aura; "can't cast" and flash effects judging the creature card
  rather than the bestowed spell.

## Mistakes to learn from

- `cards/oracle` was checked by the gate while agents were writing to it. Commits were held until the
  batches had finished and the gate was run again.
- Shadowing `card` in `resolve.rs` broke Rooms; the full suite caught it.
- The batch's ad hoc tests are in `target/batch/bx`, which is git-ignored. They are worth turning into
  harness tests.

## Open

Recorded in `docs/ROADMAP.md`: four Aura defects, the unaudited rule sites, bestow under permissions,
and a session test near its time limit under load.

## Numbers

| Indicator | Start | End |
|---|---|---|
| Cards playable | 3,764 (11.6%) | 3,942 (12.1%) |
| Keywords supported | 85 | 89 |
| Missing pieces | 539 open, 121 built | 538 open, 126 built |

## Next

- Mentor (19 cards) and afterlife (11): the prelude bodies are in the bestow batch's report and were
  tried inlined. Cheap.
- The four Aura defects, starting with a copy of an Aura spell.
- Spending mana as though another color (44) and reductions that depend on targets (43), together.
