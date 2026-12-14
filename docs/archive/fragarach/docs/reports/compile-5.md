# Session report 5: whole cards as programs

The middle stage now exists. It joins the sentence trees of a card with the settled references and produces one
small program, or says what is missing. It was designed here; the engine project was not consulted.

`passes/app/Core.hs` is the language, `Elab.hs` the translation, `Compile.hs` the driver. Example:

```
whenever ~ attacks , you may sacrifice a Blood token .
if you do , it gets + 2 / + 2 until end of turn .

when attacks(this)
  $1 = may
    $2 = choose 1 of (token & Blood & controlledBy(you))
    sacrifice($2)
  if done($1)
    thisTurn: this gets(change(2, 2))
```

What is explicit in a program and not in the text: targets stand once at the head of the ability that has them;
everything referred to has a name; a choice says who chooses, how many and from what; "if you do", "otherwise",
"instead" and "unless" are branches; durations are stated; x has its value before it is used; "other" says other than what.
There is no recursion, no definition and no unbounded loop.

## Numbers (MEASURED)

| Cards | Development set (blind) | Work set |
| --- | --- | --- |
| With text | 3,871 | 21,854 |
| Every sentence parsed | 2,241 (57.9%) | 12,639 (57.8%) |
| Compiled to a whole program | 2,221 (57.4%) | 12,520 (57.3%) |
| Cards with more than keywords | 3,710 | 20,923 |
| of these, compiled | 2,067 (55.7%) | 11,620 (55.5%) |

99.1% of the fully parsed cards compile, so parsing is the bottleneck. Of the 1,630 development cards that are not
fully parsed, 1,203 (74%) lack exactly one sentence.

A program is refused, with the reason, if a sentence is unparsed, a reference is unsettled, a name is used outside its
scope, something would act on itself, or "other" has nothing to differ from. Two full runs gave identical output.

"Compiled" does not mean "correct". Correctness was only sampled, as follows.

## Independent reading

Model agents compared random compiled work-set programs with the card text: half of each sample drawn from all programs
with more than keywords, half from the longer ones.

| Round | Cards | Clear errors | Doubtful |
| --- | --- | --- | --- |
| First | 160 | 9 | 10 |
| Second, new sample after the fixes | 160 | 1 | 1 |

- The error found in the second round ("other creatures" without saying other than which) is fixed as a class. No sample was drawn
  after that fix.
- In the first round the two readers differed (2 and 7 clear errors on 80 cards each), so the count depends on the reader.
- The readers are the same kind of model as the author and may share its blind spots (INFERRED). The owner has not
  checked any of these programs.

## What compiling found in the earlier stages

Putting sentences together exposed wrong references that the sentence level had not shown. Corrected as classes:

- Nothing is attached to itself or fights itself: "you may attach ~ to it".
- What is changed is still there: after "sacrifice a Blood token", "it gets +2/+2" is not the token.
- "Create a token for each counter on it" does not mean the token.
- "If you control a Swamp" does not introduce a particular Swamp.
- References in "create that many", "the rest" and "the copy" were not recorded at all. The development set now has
  60 more recorded references, so the reference counts are not comparable with report 4.

## Limits

- Programs are checked for scope, not for types: nothing yet verifies that a player is never used where an object belongs.
- Keywords, and labels such as exhaust and boast, are named but not spelled out.
- A choice inside a keyword's cost ("kicker, return a creature you control") is shown as "some", not as a choice.
- `resolve` works line by line, while the compiler joins the lines of an instant or sorcery, so its reference counts are
  slightly more pessimistic than what the compiler uses.
- Level and station frames, modes inside a follow-up trigger, and "named A and B" are refused.
