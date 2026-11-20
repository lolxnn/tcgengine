# Census slice m1: the corpus cards that mention "modified" (2026-11-21)

A targeted slice after building the `modified` predicate (700.9): the 43 corpus cards matching
the gap's pattern that nobody had tried. **31 of 43 accepted (72%)**; the 12 blocked fall on
other gaps (adapt, outlast, backup, umbra armor, the Class layout, enters transformed, an
additional combat phase, doubling each kind of counter, affinity granted to spells) or on three
new ones. 240k tokens for the conversion (about 7,700 per accepted card), 84k for the sampled
second run.

Also built in the same round: `(one-or-more PATTERN :count N)`, the number of the batch's events
a "one or more" trigger matched (603.2c), which converts the three cards blocked only on it: The
Ur-Dragon, The Ur-Sphinx and Everett K. Ross.

## Review

- **Every file checked**; every doubt read or tested.
- **The main doubt, `modified` on a creature that died** (Guardian of the Forgotten, Akki
  Ember-Keeper, Ondu Knotmaster, One with the Kami): tested (`modified_creature_dies`). A
  departed creature's attachments are also read from its last known information, so the answer
  doesn't depend on whether state-based actions have unattached its Equipment yet.
- **Blind second run on a sample:** 15 cards, isolated. 10 identical; of the 5 differences, 4
  are equivalent readings (a bound player name, `other` on a creature that can't be the Aura, a
  verb on a set or per element, a creature predicate spelled two ways), and in one the second run
  is more literal: Signature Slam's "target creature you don't control" is `(not (controlled-by
  you))`, not `(controlled-by (opponents))`. Adopted.
- **Recorded bound:** The Ur-Sphinx offers each player's free cast right after that player's
  mill rather than after every mill; the spells don't resolve in between, so only the
  information at the choice differs.

## Gaps

New: token-copy-enters-attacking (19), value-as-spell-is-cast (4),
cast-time-condition-on-resolution (4); the last two are close (a value or a condition fixed as
the spell is cast, 601.2) and should be merged when built.
