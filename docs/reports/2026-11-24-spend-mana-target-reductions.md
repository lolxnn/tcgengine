# Session report: 2026-11-24 (fifth), spending mana as though, reductions by target

From commit `0f1f6bbf`.

## Pieces built

| Piece | Form | Cards |
|---|---|---|
| Spending mana as though of any color or type, 609.4b | `spend-mana-as` on players or objects | 46 of 81 |
| Reductions that read the spell's targets, 601.2c, 601.2f | `cost-reduction` with `targets`, priced before the cast | 43 of 43 |

Three agents converted the cards. One named color spent as another (Celestial Dawn, 6 cards) needs a
matching at payment: `prose/spend-one-color-as-though`.

## Engine defects fixed

- **601.2f**: reductions were applied before X, kicker, optional costs and Fireball's extra were added, so
  a reduction larger than the base generic was lost. The X offered ignored reductions. Reported by batch
  C from reading; test `reductions_apply_after_additions`, failing first.
- **716.3, 709.3, 712.8b, 719.3**: "you may play that card" never offered the Adventure, modal back face
  or prototype, and offered a split card whole. Reported by batches A and B; test `may_play_any_face`
  (Adventure and split; not run on the old kernel), XMage's testCastOpponentsHandTreatsToShare (failing first). The
  modal back face and prototype have no test of their own.
- `exile-linked` and `exile-until` inside `together` lost their links: a compile error now.

## Open

- Doubts not checked by a test: Not of This World (nested `targets`), Ixhel (does its controller see the
  face-down cards), Bury in Books (what is known of the old top card), Nita's, The Ruinous Powers' and
  Dire Fleet Daredevil's "that spell" when another permission also covers the card, Mycosynth Lattice's
  cost per projection.
- Recorded in `docs/ROADMAP.md`: permissions by kind of spell, targets that make a cast unpayable.

## Prelude proposals (batch B, tried in a scratch prelude, not adopted)

```
(defkeyword blitz ((c mana))            ; 702.152a
  (static :zone hand (affect you (alternative-cost (is this) (cost (mana c)) :as blitz)))
  (static
    (replace (enters h (is this)) :if (holds this (cast-via blitz))
      (instead
        (as e (move h :to battlefield :under you))
        (delayed (step-begins end) :once (sacrifice e)))))
  (static :if (holds this (cast-via blitz)) (affect this (add-ability (keyword haste))))
  (triggered (dies x (and (is this) (cast-via blitz))) (draw you 1)))
(defkeyword freerunning ((c mana))      ; 702.173a
  (static :zone hand
    :if (>= (this-turn (dealt-damage :source (s (and (controlled-by you) creature (or (subtype assassin) commander)))
          :to-player (p (players)) :combat)) 1)
    (affect you (alternative-cost (is this) (cost (mana c)) :as freerunning))))
```

Blitz's draw is written as a triggered ability of its own, where the rule grants a quoted ability: to review.
