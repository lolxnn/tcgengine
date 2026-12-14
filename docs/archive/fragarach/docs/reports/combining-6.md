# Session report 6: rules that combine

Most unparsed sentences contained only known words, so this round added rules that combine them instead of phrases.
Whole-card programs were then read by independent readers, and what they found was fixed by class.

## Numbers (MEASURED)

| | Development set (blind), before | now | Work set, before | now |
| --- | --- | --- | --- | --- |
| Sentences parsed | 70.3% | **81.0%** | 70.4% | 81.9% |
| Sentences that come back word for word | 67.8% | 76.9% | 67.7% | 77.2% |
| Parsed sentences with exactly one parse | 100.0% | 99.8% | 100.0% | 99.8% |
| Cards with every sentence parsed | 57.9% | 72.6% | 57.8% | 74.1% |
| Cards compiled to a whole program | 57.4% | **71.0%** | 57.3% | 72.6% |

Development sentences without a set-aside reference, by whether the work set contains their like:

| | Sentences | Parsed before | now |
| --- | --- | --- | --- |
| Same text in the work set | 2,276 | 92.2% | 95.8% |
| Same pattern | 734 | 89.4% | 94.0% |
| Pattern not seen | 1,687 | 58.1% | **73.3%** |

- The grammar has 889 hand-written functions (545 before) and still 5 idioms. No tree has a hole.
- 98% of the fully parsed development cards compile (2,749 of 2,811). The most common reasons for refusing the others are a
  reference with no candidate (33 cards) or with several (15).
- Of the 1,060 development cards not fully parsed, 799 (75%) lack exactly one sentence.
- The development set has been measured after every batch, so it has steered when to stop, though never what to write.
  The held-out test below is the number to trust.

## The held-out test (MEASURED)

Run once, on the frozen version (tag `grammar-6`, grammar `0a5f5e43b62b961c`). The only earlier held-out run was on the
first grammar. The target set beforehand was 60% on unseen patterns.

| Held-out sentences without a set-aside reference | Sentences | First grammar | This grammar |
| --- | --- | --- | --- |
| All | 7,671 | 67.2% | **86.1%** |
| Same text in training | 3,790 | 85.9% | 96.0% |
| Same pattern in training | 1,209 | 77.9% | 93.9% |
| Pattern not in training | 2,672 | 35.8% | **68.5%** |

- Of all 11,622 held-out sentences, 79.9% parse and 75.4% come back word for word. 99.7% of the parsed ones have
  exactly one parse, and no tree has a hole.
- The development set said 81.0% and 73.3%. Looking at it repeatedly made it optimistic by about 1 and 5 points.
- This measures parsing only. How many held-out cards compile, and how many programs are right, was not measured.
- Sentence counts differ by one or two from the first run because the text normalization changed in between.

## Independent reading

Model agents compared random work-set programs with the card text. Only cards that did not compile before this round
were drawn, half of them from the longer ones. Each sample is new and was read before the fixes it led to.

| Round | Cards | Judged correct | Clearly wrong | Doubtful |
| --- | --- | --- | --- | --- |
| First | 160 | 141 | 11 | 8 |
| Second | 160 | 145 | 8 | 7 |
| Third | 160 | 149 | 5 | 6 |

- Counts are MEASURED; the verdicts behind them are judgements by the same kind of model as the author, which may share
  its blind spots. The difference between rounds is within what samples of this size can vary.
- No sample was drawn after the last fixes. The error rate of this version is therefore not measured; about 3% clearly
  wrong among newly compiled cards is the last known value.
- Report 5 found 1 clear error in 160 in its last round. These cards are harder, and the readers may be stricter, so the
  two numbers are not comparable (INFERRED).

## What the readings corrected, as classes

- **What "it" is.** In "if it shares a type with a creature you control, cast it", the second "it" is the first one. "It deals damage
  equal to its power to target creature" means the power of what deals it. This last one had also made 40-odd ordinary
  cards ambiguous.
- **"This way"** looks for the action it names ("if you put a card into your hand this way"), not for the nearest step.
- **"Other"** leaves out what the sentence speaks of, not always the card itself.
- **"That card"** is never a token; "that spell or ability" is what does the targeting.
- **Durations** are shared by both halves of "A gets this and B gets that until end of turn".
- **"Instead"** replaces the condition too, when the action is the same: "exile it if A. Exile it instead if B".
- **Permissions last**: "you may play that card for as long as ..." is not an offer made once.
- **Casting is not an effect**: "you may cast ~ without paying its mana cost" and cost reductions stand outside the spell.
- **A replacement keeps its consequences**: "prevent that damage. Remove a counter from ~."

## Speed

A full run parsed each sentence about twice, because the training set is the work set plus the development set. Parses
are now kept in `build/parsed.jsonl` for one exact grammar and measuring script. The held-out side never uses that file.

## Limits

- "Compiled" still does not mean "correct"; see the readings above.
- An effect that needs a target for each player, "a lesser X", and a choice between two kinds of target are refused.
- A target under "if ~ was kicked" is marked `onlyIf`. Other conditions fixed at casting time are not treated so yet.
- "If that spell is countered this way, exile it instead" is kept in the order of the text: whoever runs the program must
  take it as a change of the countering.
