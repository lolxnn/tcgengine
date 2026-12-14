# Session report 7: from programs to the engine's card language

The first version of the converter. `passes/app/Engine.hs` writes a compiled card in the engine's card language, or
refuses it and names the construct it has no rule for. `harness/convert.py` then has the engine's own tool check it, and
compares it with the engine's card where there is one. Nothing is written in the engine project.

## Numbers (MEASURED)

| | Work set | Development set (blind) |
| --- | --- | --- |
| Cards with text | 21,854 | 3,871 |
| with a complete program | 15,865 (72.6%) | 2,749 (71.0%) |
| converted | 11,424 (52.3%) | 1,973 (51.0%) |
| accepted by the engine's check | 11,093 (50.8%) | 1,906 (**49.2%**) |
| accepted, and the engine has the card | 4,778 | 829 |
| of those, the same normal form | 4,333 (90.7%) | 751 (**90.6%**) |

- Engine commit `e73cabba`, with uncommitted changes of its owner in the folder. The engine is not pinned here, so these
  numbers can move without a change on this side.
- The converter was written by reading work cards and the engine's cards for them. The development set was only counted.
  No held-out number was taken.
- Check of the comparison itself: 200 of 200 pairs it calls the same are equal, and 0 of 200 pairs shifted by one card.

## What the numbers do not say

- "Accepted" means the engine can load the card, not that the card is right.
- Agreement is known only where the engine has the card. Those cards are probably easier than the rest (INFERRED).
- "Different" is mostly the same meaning in another notation, in the random cards read (INFERRED): a name given to a
  number first, `(not (exists x))` for `(= (count x) 0)`, an ability given to a token afterwards.

## Cards without a counterpart

6,315 accepted work cards had no card to compare with. Three independent readers (language models, not people) checked
150 of them at random against the text, the language reference and the Comprehensive Rules.

| | Cards (MEASURED) |
| --- | --- |
| Judged correct | 137 |
| Judged wrong | 5 |
| Doubtful | 8 |

The 13 were then checked against the engine's source (INFERRED from reading it, not from playing the cards):

| Finding | Cards | Outcome |
| --- | --- | --- |
| Is a computed bonus fixed as the effect begins? | 3 | Yes: correct |
| Does "creatures … can't block" include later creatures? | 1 | Yes: correct |
| Is a sacrificed Aura's creature remembered? | 2 | Yes: correct |
| Trigger on cycling this card looked for it on the battlefield | 1 | Fixed as a class |
| Delayed "sacrifice it" when another player controls it by then | 1 | Fixed as a class |
| "Shuffle it into its owner's library" shuffled yours | 1 | Fixed as a class |
| "It" for the enchanted permanent, if the Aura moves first | 1 | Open |
| "The rest", if a revealed card could not be moved | 1 | Open |
| What "if you don't" refers to, after two conditions | 1 | Open, doubtful |
| "If you cast it from your hand", for another player's card | 1 | The engine's form does not ask whose hand |

So 143 of the 150 were right before the fixes, if the source was read correctly. The sample was not drawn again
afterwards. All the open ones are rare situations in a game, not wrong effects in ordinary play (INFERRED), except
perhaps "if you don't".

## What is missing

- 5,989 work cards have no complete program. The grammar is the largest gap, not the converter.
- 4,441 have a program and are refused by name. No reason covers more than 77 cards. The first are: a choice as a cost, some
  amounts, the name of a result, alternative costs, limits on an ability. The full list is in `results/convert_work.tsv`.
- 331 are rejected by the engine, 265 of them for a keyword it does not have.
