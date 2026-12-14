# Report 4: composing instead of collecting

2026-12-10, after `coverage-3.md`. The held-out set was not used. Development set: 7,055 sentences. Numbers are MEASURED unless tagged.

## What the tail was

Before this round, 13,781 work-set sentences did not parse. They had 11,368 distinct patterns, so adding phrases one at a time could not finish the job. Sorted by cause:

| Cause | Share |
| --- | --- |
| Contains a word the grammar does not know | 42.5% |
| Every word known, but an unknown pair of neighbouring words | 46.2% |
| Every pair known | 11.3% |

57% were therefore failures to combine known words. Many earlier functions had frozen a combination, such as "you have N or more cards in hand".

## What changed

| Frozen before | Composed now |
| --- | --- |
| "you gained life this turn", "a creature died this turn" | past tense of any action or event, with a time window |
| "seven or more cards in hand", "three or more counters on it" | one condition over any quantity of anything |
| ten functions for power, toughness and mana value | rules over any stat |
| special functions for counters | counters are countable nouns |
| "other" in five fixed places | an ordinary attribute |
| "to its owner's hand", "on top of its owner's library" | "its owner" is a player, usable anywhere |
| "would die", "would be put into ..." | "would" with any event or action |
| "activate only as a sorcery" | a limit; two limits can be joined |

New combiners: "can't" with any player action, "A or B" events, "A and B" conditions, "you may have that player ...".

## Result

| | Genesis | Report 3 | Now |
| --- | --- | --- | --- |
| All sentences with a parse | 45.2% | 66.1% | 70.3% |
| Sentences without references | 67.8% | 76.0% | 79.5% |
| Sentences with references | 0.1% | 46.4% | 52.0% |
| **Patterns never seen in the work set** (without references) | 39.6% | 52.3% | **58.1%** |
| Parsed, and every reference settled | – | 63.4% | 67.6% |
| Round trip, all sentences | – | 64.6% | 67.8% |

- The net change was 40 functions (505 to 545). They won 1,561 work-set sentences and lost none: 39 per function. The round before won about 24 per function.
- Unseen patterns gained 5.8 points, against 4.0 the round before. This supports the claim that the language is compositional (INFERRED).
- Every parsed development sentence has one tree. Two full runs were identical.

## References

Development set: 1,134 settled (82 of them by the cause/effect rule), 11 ambiguous, 24 unbound, 209 blocked. References now include "its owner's", of which 113 are settled by the grammar itself.

Corrected:

- A condition about the past ("if a creature died this turn") no longer provides something to refer to.
- "If they do" can only mean something offered to them, and "if you do" something offered to you.

## Independent reading

Model agents read only newly covered material from the work set, without my conclusions.

| Sample | Right | Wrong |
| --- | --- | --- |
| Trees, 140 new patterns | 140 | 0 |
| References, 70 new or changed | 68 | 2 |

Both wrong references were offers to another player and are corrected as a class. The agents are the same kind of model as the author and may share its blind spots (INFERRED).

## What is left

12,220 work-set sentences in 10,130 patterns. 43% contain an unknown word: 940 words, of which 432 occur once. 57% still fail on known words.

## Limits

- Round trip among parsed sentences fell from 97.7% to 96.5%, because more wordings now lead to the same meaning ("you've cast" and "you cast").
- A pronoun-free development sentence of a known pattern still fails 10.6% of the time.
- The development set has been measured many times. A final claim needs the held-out set.
