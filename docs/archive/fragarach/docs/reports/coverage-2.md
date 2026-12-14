# Coverage report 2

2026-12-10, after `references.md`. The held-out set was not used. Development set: 7,055 sentences. All numbers MEASURED unless tagged.

| | Genesis | References | Now |
| --- | --- | --- | --- |
| All sentences with a parse | 45.2% | 57.6% | 62.4% |
| Sentences without references | 67.8% | 70.1% | 73.2% |
| Sentences with references | 0.1% | 32.7% | 41.0% |
| Patterns never seen in the work set (without references) | 39.6% | 43.7% | 48.3% |
| Parsed, and every reference settled | – | 55.4% | 59.7% |
| Round trip, all sentences | – | 56.7% | 61.1% |

## Added

The phrases were chosen by how often they occur in unparsed work-set sentences and how rarely in parsed ones.

- **Results of actions:** "destroyed this way", "the exiled card", "of the chosen color".
- **Replacement:** "if it would die, exile it instead", "... instead if ...".
- **Permissions and spans:** "until the end of your next turn, you may play ...", "for as long as ...", "rather than pay".
- **Numbers:** counters on an object, greatest and total power or mana value.
- **Objects:** "any number of", "each of", "a Forest or a Plains", "attached to".
- **Other:** prevention, divided damage, "until you reveal", "in addition to its other types", entering as a copy.

There are now 442 hand-written functions and still 5 idioms.

## References

The binding pass now also handles results of actions. For "the chosen ..." and "the exiled ..." it searches the card's other abilities.

| Outcome on the development set | References |
| --- | --- |
| Bound, single candidate | 638 |
| Bound by the cause/effect rule | 65 |
| Ambiguous | 12 |
| Unbound | 12 |
| Blocked by an unparsed sentence | 212 |

I read 56 bindings from the work set, half of them of the new kinds and the other half with no repeated form. One was wrong: in "you may A. If you do, B. If you don't, C.", "if you don't" pointed at B. The rule was corrected, and the 18 bound "if you don't" cases listed afterwards all point at the offer.

## Findings

- **"Dies" has two wordings.** "Is put into a graveyard from the battlefield" now parses to the same function as "dies", but is rendered as "dies". This lowers the round trip among parsed sentences. The right wording depends on the card's type, which a sentence does not show.
- **One genuine ambiguity is new:** in "Aura attached to a creature you control", either the Aura or the creature may be the one you control. Both trees are kept.
- **The typed export caught a gap.** Two new functions had no case in the Haskell pass. Missing cases are now compile errors.

## Reading the results yourself

`docs/review-1.html` shows 24 random sentences with what the grammar understood. `harness/review_sheet.py N` makes another page with seed N in `build/review.html`. The explanation is made from the tree, not from the card text.

## Limits

- All correctness checks so far are by the grammar's author. The review page is meant to change that.
- The development set has now been measured several times. Its numbers guided no individual rule, but a final claim needs the held-out set.
