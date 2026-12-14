# References report

2026-12-10, after the genesis session. Tags as there: MEASURED or INFERRED. The held-out set was not used. Blind numbers come from a new development set.

## Result

Sentences with "it", "that creature" and the like are now parsed instead of set aside, and a Haskell pass binds most of those references.

Development set, 7,055 sentences. MEASURED

| | Genesis grammar | Now |
| --- | --- | --- |
| All sentences with a parse | 45.2% | 57.6% |
| Sentences without references | 67.8% | 70.1% |
| Sentences with references | 0.1% | 32.7% |
| Pattern never seen in the work set (without references) | 39.6% | 43.7% |

Counting a sentence only if it parses and every reference in it is settled, the rate is 55.4% (3,909 sentences). MEASURED

## Development set

Training is divided into `work` (22,113 cards) and `dev` (3,913 cards) with a salted hash recorded in the manifest. Grammar work reads `work` only. Two limits: the genesis session read samples from all of training, so `dev` is blind only for work done since; and the generated word lists still come from all of training.

## Where references point

`harness/references.py` sorts the 20,174 referring expressions of the work set by the nearest place with a fitting antecedent. MEASURED by a heuristic

| Place | Share |
| --- | --- |
| Same sentence | 53.2% |
| Earlier in the same ability | 35.7% |
| Outside the ability, or none found | 6.9% |
| Not a reference (ordinals, "instead" in replacement effects) | 4.3% |

I checked a random sample of 40 by hand and agreed with 36. One cause of error, "instead", was fixed afterwards. Some of "outside" is still misfiled.

This answers open question 3 of the genesis report: most references are local, so they should not stay out of scope. INFERRED

## How it works

- The grammar parses a reference to a typed leaf (`It`, `They`, `ThatOne`, `ThatPlayer`, `YouDo`, ...). It does not decide what the leaf means.
- `passes/app/Refs.hs` looks for candidates of the right sort, number and kind: first in the sentence, then in earlier sentences of the ability, nearest first.
- One candidate: bound. Several, with exactly one from the effect and the others from a trigger, cost or condition: the one from the effect, reported separately as `ByRule`. Anything else is reported as ambiguous, unbound, or blocked behind a sentence that did not parse.

References on the development set. MEASURED

| Outcome | References |
| --- | --- |
| Bound, single candidate | 504 |
| Bound by the cause/effect rule | 58 |
| Ambiguous | 6 |
| Unbound | 9 |
| Blocked by an unparsed sentence | 174 |

Are the bindings right? I read random samples from the work set: 60 of 60 single-candidate bindings and 50 of 50 rule bindings were correct. MEASURED on those samples. I also wrote the rules, so an independent reader should repeat this. With no errors in 60, an error rate up to about 5% is still possible. INFERRED

The samples lean towards frequent wordings, library searches above all, so rare wordings are less tested. INFERRED

## Grammar changes

362 hand-written functions (308 before), still 5 idioms. MEASURED

Besides the reference leaves, the additions are library search, action sequences ("reveal it, put it into your hand, then shuffle"), copies, fights, emblems, delayed actions, "for each" on actions, "~ or another ...", and counters as a property of an object.

Three work-set sentences have two parses, all of one class: "deals 1 damage to them", where "them" can be one player or several objects. The grammar cannot tell; the binding pass could.

## Limits

- "Blocked" is now the main obstacle to binding: 174 of 751 references. It shrinks only as more sentences parse.
- References inside quoted abilities are not bound.
- "This way", "the exiled card" and "the chosen color" have no leaf yet. The last two often point to another ability of the card, which the pass does not search.
- Counter placement on oneself ("enters with two counters on it") is one function, so that pronoun is bound by the grammar.

## Next

1. Add the missing leaves ("this way", "the exiled card", "the chosen ...") and search the card's other abilities for them.
2. Work down the largest unparsed classes in `work`: mana-spending restrictions, "until you reveal", divided damage, prevention.
3. Have someone other than the grammar's author judge a sample of trees and bindings.
