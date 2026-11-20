# Census slice t1: token copies that enter tapped or attacking (2026-11-21)

A targeted slice after building `(create-token-copy X :tapped :attacking)`: the 27 untried
corpus cards matching the two gaps' patterns. **12 of 27 accepted**: 10 by the agents, and Loki,
the Deceiver and Shaun, Father of Synths after the review built the gap they found. Most of the
blocked cards fall on keywords that aren't built (dash, myriad, backup, exert, saddle, blight) or
on a copy attacking a specified player. 280k tokens for the conversion.

## Review

- **Every file checked**; every doubt read or tested.
- **Blind second run on a sample:** the 10 cards the agents accepted, isolated: all 10
  identical (78k tokens).
- **A silent compiler bug, found by t1-02's agent:** `:attacking` wasn't in the verbs' flag
  list, so in `:tapped :attacking :except (…)` it took `:except` as its value and the exceptions
  were dropped without an error. No card in the pool had an option after `:attacking`; fixed,
  with a compiler test (`attacking_is_a_flag`).
- **A gap two agents found independently, built in review:** "except it isn't legendary" (41
  corpus cards): `(remove-supertypes legendary)`, a layer-4 modification usable as a copy
  exception; a test (`copy_except_not_legendary`). `prose/copy-with-exceptions` had been marked
  built with that wording in its description, though nothing could express it.
- **A data defect, found by t1-03's doubt:** the importer dropped Scryfall's color indicators,
  so a back face's colors were guessed (Furnace-Blessed Conqueror was written red; it is red and
  white). The raw format now has `color_indicator:`, backfilled in 35 raw files; auditing the
  converted ones found **Rograkh, Son of Rohgahh** colorless instead of red. Both fixed.
- **Recorded:** Kambal's agent reused `prose/batch-trigger-players` for "for each of them" over
  a batch of objects; it may deserve its own id.

## Gaps

New: creatures-that-saddled-this-turn (5), must-be-blocked-by-exactly-one (1), roll-again (1);
copy-except-not-legendary (41, built in review; also filed as remove-supertype-modification).
