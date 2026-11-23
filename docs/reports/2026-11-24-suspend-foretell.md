# Session report: 2026-11-24, events, suspend, foretell

From commit `9ae1f6c` to `72aff8b`, plus this report. Each commit passed the gate (exit code read)
and was pushed.

## Correction

The 611.2c defect recorded on 2026-11-23 didn't exist. A batch agent said `effect` fixed its set
of objects even for a rules-changing effect, and it was recorded without a test. The kernel
already re-evaluates the set when all of an effect's mods are rule mods (`chars.rs`). The test
`rule_effect_applies_to_later_objects` shows it. The Motherlode is converted, and the gap row is
removed. From now on, an agent's claimed engine defect gets a failing test before it is acted
on.

## Pieces built

| Piece | Form | Cards |
|---|---|---|
| "Whenever you get {E}", 122.1 | pattern `player-counters-put` (triggers, replacements) | 5 |
| "Whenever … connives", 701.50f | `keyword-action` with an object; pattern `performs` | 2 |
| Suspend, 702.62 | prelude keyword; `:castable`, `:with-counters` into exile, `counters-removed … :last`, duration `:until-control-lost` | 54 of 70 |
| Foretell, 702.143 | prelude keyword; `move … :face-down`, verb `foretell`, predicate `foretold`, a kernel cast permission | 44 of 58 |
| Searching another player's library, 701.23 | prelude verb `search-of`, expression `(when COND SET)` | 2 fixed |

## Engine defects found and fixed

Each has a harness test in `k9_pieces.rs`.

- **106.6, 302.6: unpayable mana abilities.** A mana ability with a mana cost was offered when
  only restricted mana or a summoning-sick creature could pay it. The simulator's session test
  found the resulting loop.
- **701.23: the wrong player searched.** Grinning Totem and Praetor's Grasp had the opponent
  choose from their own library.
- **601.3e: face-down cards outside the battlefield.** They were judged by blank
  characteristics, so a foretold instant got sorcery timing.
- **601.2b: X in an alternative cost.** It was never announced (Starnheim Unleashed's foretell
  {X}{X}{W}).
- **115.3: one spell targeting an object twice.** The object "became the target" twice. Found
  by Battle Mammoth's XMage test, and settled by the Heroic and Unsettled Mariner rulings.

XMage runner:
- A keyword ability is now named by a start of its text.
- A face-down exiled card is now named by its card.

Magma Pummeler's test is disputed: under 615.5 and its ruling, it deals the damage prevented.

## Numbers

| Indicator | Start | End |
|---|---|---|
| Cards playable | 3,599 | 3,705 (11.4%) |
| XMage tests passing | 1,076 | 1,085 |

## Next

- Station (64 cards blocked only by it), then bestow and the Ring tempts you.
- Small rows that the batches showed to be general:
  - `cost/x-minimum`: suspend X, and "X can't be 0";
  - `prose/trigger-per-counter-removed`;
  - the foretell modifiers;
  - `prose/max-blockers`.
- One card file that doesn't compile still stops the whole pool from loading (`tcg xmage`,
  harness tests). It hit this session while agents were writing files.
