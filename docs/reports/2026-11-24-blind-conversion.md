# Session report: 2026-11-24 (seventh), blind second conversion and doubts turned into tests

From commit `5e4eb4ba`.

## Blind second conversion

100 cards drawn at random from the 3,947 card files (not from the 24 of the sanity check), converted again
by four Sonnet agents from a copy of the pool without them, compared by compiled IR (`tcg ir`), each
difference judged here against the rules and rulings. One agent saw the first lines of Ringsight's original
in `lang-ref.py`'s example; its version differs and means the same.

| Batch | Identical | Different | Ours wrong |
|---|---|---|---|
| 1 | 17 | 8 | 0 |
| 2 | 20 | 5 | 1, and 1 recorded approximation |
| 3 | 13 | 12 | 3 |
| 4 | 18 | 7 | 2 |
| All | 68 | 32 | 6, and 1 |

So 6 of 100 silently wrong (95% interval about 3 to 12%), a lower bound: a mistake both conversions make,
and a kernel defect behind a correct card, don't show. The other 25 differences are equivalent or ours is
right.

| Card | Mistake | Elsewhere in the pool |
|---|---|---|
| Altar of the Lost | `:times 2` is two mana of one color; the card says any combination | none |
| Spiteful Returned | `(defending-player)` of the Aura, none with several opponents (802.2a) | none |
| Shirei | `(new-object x)` read in a delayed trigger: lost at the turn's start | Flickerform |
| The Ur-Sphinx | a cast before every player had milled | Chancellor of the Spires, Imperious Mindbreaker: mills one at a time |
| The Emperor of Palamecia | `:only (not creature)` also pays for abilities | Geosurge |
| Arachnus Spinner | forced to find a named card in a hidden library (701.23b) | Ajani's Aid, Auditore Ambush |

Step Between Worlds, a recorded approximation, was withdrawn
(`prose/each-player-may-then-act-simultaneously`).

`blind_conversion_fixes` tests Shirei, Spiteful Returned and Geosurge. The other fixes compile and have no
test of their own.

## Doubts turned into tests

All pass, none found a defect: rules with bindings ("must attack", goad, "must block", "can't be countered
by"), a card exiled face down by another player (Ixhel's shape), a phased-out host whose owner leaves, a
commander cast as its back face. Living Lore was probed and works (the probe wasn't kept).
