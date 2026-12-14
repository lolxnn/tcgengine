# Coverage report 3

2026-12-10, after `coverage-2.md`. The held-out set was not used. Development set: 7,055 sentences. Numbers are MEASURED unless tagged.

| | Genesis | Report 2 | Now |
| --- | --- | --- | --- |
| All sentences with a parse | 45.2% | 62.4% | 66.1% |
| Sentences without references | 67.8% | 73.2% | 76.0% |
| Sentences with references | 0.1% | 41.0% | 46.4% |
| Patterns never seen in the work set (without references) | 39.6% | 48.3% | 52.3% |
| Parsed, and every reference settled | – | 59.7% | 63.4% |
| Round trip, all sentences | – | 61.1% | 64.6% |

The grammar has 505 hand-written functions (442 before) and still 5 idioms. Every parsed development sentence has exactly one tree. Two full runs gave identical output.

## Added

Comparisons ("mana value less than or equal to the number of ..."), "spell that targets", "otherwise", "if you cast it from your hand", tokens with a quoted ability, named cards and tokens, class levels, affinity, "choose a card from it", "doesn't untap during its controller's next untap step", and others. Chosen by frequency in unparsed work-set sentences.

## Modifiers

The first version gave 53 ambiguous work-set sentences, mostly of the form "a spell that targets a creature you control". A noun that ends in another noun phrase is now closed to further modifiers, so "you control" belongs to "creature". This cost no coverage. It is a choice (INFERRED): the other reading is grammatical but not what such text means. "Aura attached to a creature you control" is left ambiguous.

## References

| Outcome on the development set | References |
| --- | --- |
| Bound, single candidate | 801 |
| Bound by the cause/effect rule | 75 |
| Ambiguous | 6 |
| Unbound | 19 |
| Blocked by an unparsed sentence or an unsettled phrase | 208 |

Wrong bindings found and corrected. All of them had been reported as bound:

- "Toughness greater than its power" was bound to the card; it means the creature described.
- "Cards from among them" was bound to the phrase it stands in. Nothing inside a phrase can refer to that phrase now.
- "Each creature you control deals damage to that creature" was bound to the creatures dealing the damage. The recipient can no longer be the source.
- "That creature's controller sacrifices it" ignored "that creature". Such phrases now count as candidates.

The second and third errors were already present in report 2, so its "bound" figures were slightly too high.

## Independent reading

Four model agents each read a random work-set sample, with the trees but without my conclusions.

| Sample | Right | Wrong | Lossy |
| --- | --- | --- | --- |
| Trees, 100 distinct patterns | 98 | 1 | 1 |
| References, 120 distinct | 118 | 2 | – |

- The wrong tree was "target opponent chooses one", labelled as choosing a mode. The function is now neutral and reported as a reference.
- The lossy tree was "choose a card from it". The binding pass already resolves that "it", which the reader was not shown.
- Both wrong references are fixed, as classes. The samples were not redrawn afterwards.

The agents are the same kind of model as the author, so they may share its blind spots (INFERRED). A human reading is still wanted: `docs/review-1.html`.

## Limits

- "Choose one." before a list of modes is reported as unbound, because the sentence alone does not show that modes follow.
- The development set has been measured many times. A final claim needs the held-out set.
