# Session report 8: towards a reversible English ↔ typed IR compiler

Exploration on branch `typed-ir`. The owner's goal is now a compiler from Oracle text to a typed IR and back, for use in
other software. The engine's IR may be read and borrowed from, but is not a model to copy; a better form may be proposed
so that the two can be compared. Nothing here is part of `run.sh`. Only `work` cards were read; no held-out number was taken.

## Where reversibility stands

| Step | Before | Now |
| --- | --- | --- |
| English → tree | yes (grammar) | yes |
| tree → English | yes (grammar) | yes |
| tree → program | yes (`Elab.hs`) | yes |
| program → tree | **no** | prototype, `passes/explore/Back.hs` |

The prototype lets the grammar's own type signatures drive a search for a tree that says the program. Every proposal is
compiled again by the unchanged forward compiler, and counts only if it gives the same program. So the law tested is
`compile (say p) = p`, and the search itself need not be trusted.

### Numbers (MEASURED)

One in five of the work set's abilities, without modal ones, chapters and frames: 7,932 sampled, 6,449 compile on their own.

| | All | Without keyword lines |
| --- | --- | --- |
| Abilities | 6,449 | 4,559 |
| Said, and compiles to the same program | 5,553 (86.1%) | 3,692 (81.0%) |
| of these, in the same words as the card | 4,333 | 2,473 |
| No sentence found | 839 | 810 |
| Only sentences with another meaning found | 57 | 57 |

- It takes 25 seconds. The search stops after 400 proposals per ability.
- The proposals are compiled as trees. That their English parses back to the same single tree was not tested; the grammar
  gives 99.8% of parsed sentences one tree (report 6).
- The work set was read while writing this, and it was not run on `dev`.
- Most of the failures read are constructions without a rule yet (joint subjects, "unless", costs after a dash, a choice from among
  cards), not programs that could not be said (INFERRED, from 32 read).

### What the program forgets

The law only checks what the program keeps. Comparing the words shows what it lost on the way:

- "Enchanted artifact" comes back as "enchanted creature": the program has only `host`. This must be fixed in the IR.
- "An additional loyalty counter", "the battlefield" in "entered the battlefield", "when" or "whenever": no change of meaning.
- "Its owner's hand" for "their owners' hands": wrong number. The program has it; the prototype does not use it.

## How far the core language is from typed

It is not typed: every phrase is `App String [Term]`. A sort was inferred for each word from its use in all 15,865
complete programs (`passes/explore/Census.hs`, `sorts.py`; 14 seconds). MEASURED:

- 99.4% of 264,430 uses agree with the majority, and 91.5% of programs have no disagreement. 15,214 of those uses are in groups
  that met no word of a known sort, and are counted as agreeing.
- The disagreements are mostly notation: damage to a player or an object, and a verb used both as an event and as an act. Those
  looked at were not wrong programs. Types would therefore cost little and catch future errors; no existing bug was found this way.
- 1,598 different words are used (names from the lexicon and mana costs included), 326 of them in one card only. Wording is still in many:
  `gets`, `getsForEach`, `getsMore`; `create`, `createEqual`, `createAttacking`, `createTappedCopy`.

## The engine's IR, judged for this purpose

There are two things. The **card language** is what is written in `.card` files; the **IR** (`tcg-ir`) is what it compiles to.

| | Good, to borrow | Not good here |
| --- | --- | --- |
| Card language | Types for player, object and sets; targets and choices named at the head; every name must be read; one form per rule, with its rule number | Types are checked by the compiler, then gone |
| IR | `Live`, `Moved`, `Result`: whether a name means the object before or after it moved. `Together`: things done at once. A normal form for comparison | See below |

Reasons not to target the IR itself:

1. **It cannot be said back directly.** "Scry 2" is `(scry you 2)` in the card language. In the IR it is look, choose, move, choose, move.
   Keyword actions defined in the prelude are expanded the same way (mill, surveil, fight, search, investigate).
2. **It is not typed as data.** One `Expr` covers numbers, players, objects and conditions; `Power(Player)` can be built.
3. **It holds presentation.** `Choose` has `purpose` and `onto`, and `ChooseNumber` has `options`, for the words shown to a player.
4. **It is shaped by running it**: numbered slots, and steps such as `DidOnce` that the compiler inserts.

Points 3 and 4 are right for an engine. They only mean that it is the wrong end for a reversible grammar.

## Proposal

```
English  ⇄  tree  ⇄  typed IR  →  engine card language  →  engine IR
                     (fragarach)   (Engine.hs, exists)     (tcgengine, as it is)
```

Keep the engine's IR for running cards, and make fragarach's core language the typed IR. Where the engine's card language already has
a fitting form (verbs, zones, steps, durations), use its name, so that the last step gets shorter and the two stay comparable.

This was the sketch; the first version is described below.

```haskell
data Number = Lit Int | X | Count Kind | Stat Stat Object | Times Number Number | AmountOf (Name Event)
data Object = This | Host Kind | The (Name Object) When          -- Host keeps what is enchanted; When: before or after it moved
data Player = You | Controller Object | Owner Object | ThePlayer (Name Player)
data Change = Gets Number Number | Has Keyword | Grants Ability | Cannot Act
data Act    = Draw Number | Mill Number | Scry Number | Move Objects Zone | Create Number Token Entering
```

- One function per meaning: `getsForEach` becomes `Gets (Times 1 (Count k)) …`, `createAttacking` becomes a field of `Create`.
- Keyword actions stay words. What they do is the engine's business.
- A wrong program cannot be built, and can be given to other software as data with a schema.
- The law `compile (say p) = p` becomes a test in `run.sh`, beside the parse rate.

## First version of the typed IR

Replaced by the second version below; its numbers are kept for comparison.

`passes/explore/IR.hs` defines it, `Typed.hs` translates a core program into it and back, `Types.hs` measures. 22 seconds for the
work set. An object's type says where it is (`Permanent`, `Card`, `Spell`), so `Destroy` takes only a permanent and `Discard` only a card.

Two things are tested. A program *fits* if it gets a typed form and the way back gives the same program, apart from a short list of
wordings in `norm` ("for each" or "where X is", "is" or "is a", "this turn" or "until end of turn", the order of limits).

MEASURED, on programs that the forward compiler completes:

| | work | dev (numbers only) |
| --- | --- | --- |
| Programs that fit | 11,792 of 15,865 (74.3%) | 2,069 of 2,749 (75.3%) |
| Abilities that fit | 23,942 of 28,402 (84.3%) | 4,179 of 4,925 (84.9%) |
| Refused: a word has no form yet | 4,460 | 746 |
| Refused: types | 0 | 0 |
| Typed, but not the same after the way back | 0 | 0 |

- What is missing is a long tail: the commonest missing word stops 84 abilities, and the 40 commonest together 1,375 of 4,460.
- Nine programs wrong on purpose (destroy a card in a graveyard, tap what was just destroyed, a creature draws) are all refused, eight
  of them as type errors and one for want of a form.
- Of the objects in programs that fit, 14,020 have a known place, 83 do not, and 10,736 are "this", whose place depends on the ability and is
  **not checked**. A description that names no place means a permanent (rule 109.2).
- Refused by types at first: 14 abilities. All were faults of the IR or the checker, not of the compiler. One kind was a real need: "if it was
  dealt damage this turn", after it was exiled, means the object as it last was. The IR now says so (`AsItWas`), as the engine's does.
- Fitting does not mean correct: a program that misreads its card can be well typed.

## Second version: the missing words, and the form `docs/theory.md` asks for

The owner asked to keep `docs/theory.md` as the target. Measured against its layers, the first version was wrong in three places, and was rebuilt:

| Layer of the theory | First version | Now |
| --- | --- | --- |
| 2. Concrete syntax, one relation read both ways | each word written twice, once per direction | each word declared once, as a partial isomorphism (`Invertible.hs`, `Prism.hs`): `word "draw" number _Draw` |
| 4. Partiality, typed holes | the checker stopped at the first unknown word | an unknown word is a hole with what was expected, what was said and the names in scope; the rest is checked, and it goes back |
| 5. Equivalence, canonical forms | merges inside the checker | `Wording.hs` alone: the equations, used from left to right. Tested: the canonical form of a canonical form is itself |

The missing words were added by family, not one by one: comparisons (life, level, total power, "eight or more" are one `Compare`), prevention, what is shared or chosen,
ways into a graveyard, what can block what, what was done this way.

MEASURED, on programs that the forward compiler completes (28 seconds for work):

| | work | dev (numbers only) |
| --- | --- | --- |
| Programs without a hole | 15,262 of 15,865 (96.2%) | 2,638 of 2,749 (96.0%) |
| Abilities without a hole | 27,789 of 28,402 (97.8%) | 4,807 of 4,925 (97.6%) |
| Abilities with one hole, with more | 568, 44 | 111, 6 |
| Refused by types | 1 | 0 |
| Not the same after the way back, holes included | 0 | 1 |

- 126 words are still missing. The commonest is in 43 abilities.
- The one refused is an **error of the forward compiler**, the first that the types found: in "Exile target creature. Then if there are three or more
  cards exiled with ~, transform it", "it" was bound to the creature just exiled. A card in exile cannot be transformed, so "it" is ~. This is
  the theory's second contribution (references resolved by what a statement does), and `Refs.hs` can use the same rule.
- The failure in dev was not looked into, because dev's text is not to be read.
- Of nine programs wrong on purpose, eight are type errors. The ninth (a number where a player belongs) becomes a hole: the checker knows that
  the word is unknown there, not that it is a word of another sort.
- Names from the lexicon (subtypes, counters, keywords) are plain strings in the IR: a misspelt one would be accepted.

**What the law cannot show.** A wrong equation in `Wording.hs` loses meaning on both sides alike. The less certain ones were compared with the
printed text of up to three random cards each, and held. Saturation (egg) is the theory's way to go further; not needed so far (INFERRED).

## The whole circle: English, IR, English, IR

`Back.hs` now gets only the IR's canonical form, so what the IR dropped cannot leak back in. Each sentence it makes is checked twice: its tree must compile to the
same IR (`Say.hs`), and then its **text** is parsed from nothing by the measurement's parser (`circle.py`), compiled and compared again.

The equations of `Wording.hs` are used in both directions: `norm` from left to right, and `wordings` from right to left, to find phrases for a canonical term.
`wordings` keeps only what normalizes to the term it started from, so a wrong line there cannot change a meaning.

MEASURED, single abilities (modal ones with their modes) that have an IR without holes. Work is 1 in 10, dev 1 in 2:

| | work, first run | work, now | dev (numbers only) |
| --- | --- | --- | --- |
| Abilities | 3,131 | 3,131 | 2,749 |
| Said, and the tree gives the same IR | 2,704 (86.4%) | 3,065 (97.9%) | 2,709 (98.5%) |
| **Said, and the text parsed anew gives the same IR** | 2,702 (86.3%) | **3,064 (97.9%)** | **2,707 (98.5%)** |
| in the same words as the card | 2,114 | 2,310 | 2,087 |
| No sentence found | 398 | 36 | 22 |
| Only sentences with another meaning | 29 | 30 | 18 |

- Of the different sentences made, 2,381 of 2,384 (work) and 2,101 of 2,104 (dev) have one parse.
- The generator was written while reading failures of this work sample. Dev was not read.
- These runs had an uncommitted change in `Invertible.hs` (abilities no longer count as being on the stack), undone since.

### What the law cannot see

"Same IR" does not mean "same meaning" where the forward compiler had already dropped something. `lost.py` compares the words that carry meaning (types, colors,
numbers, zones) in the 755 reworded abilities: 171 have a different set. Of one random example per word read, most are harmless ("for each" or "equal to the number of"). Two are real losses:

1. **What is enchanted.** "Enchanted land" comes back as "enchanted creature". 169 of the 1,449 parsed work sentences with "enchanted" or "equipped" name something else than a creature.
2. **Opponents together or one by one.** "Unless your opponents control eight or more lands" counts all of them together, but compiles like "each opponent".

**Both are fixed.** A host keeps its description, `host(Land)`, and "your opponents control eight or more lands" compiles to "there are eight or more lands that your
opponents control". After the fix: 3,064 of 3,132 on work and 2,708 of 2,750 on dev still go round; compile and typed-IR counts are unchanged; the old and the new converter
give the same output with the same engine. (The engine itself moved from `e73cabba` to `4c1d51ca` and rejects 43 more work cards with either converter.)

Minor: "their owners' hands" returns as "its owner's hand" for several creatures.

The circle also found a wrong binding: in "Return target creature card from your graveyard to your hand. ~ deals damage equal to that card's power to target
creature", "that card" was bound to the second target. No sentence gives that program back, so it was reported instead of passing.

### The tracker's possible bugs (later the same day)

The tracker listed 261 abilities on work that came back only with another meaning. `say why PGF CARDS K N` prints each beside the generator's nearest attempt.
MEASURED by cause: revealing a card "from among them" 75, "unless its controller pays" 53, searching for several cards 28, "instead" 24, "before attackers are declared" 15,
"other" said in another order 10, a player who chooses 10, the rest 46. **Nearly all were gaps of the generator; the IR was right.** Seven kinds were misread, and are fixed as classes:

| Misread | Now |
| --- | --- |
| "That card" was something near on the battlefield | Something called a card, however far back, comes first (`Refs.hs`) |
| "Choose two of those cards and put them ...": all of them were moved, or the card itself | Those two. What is picked from a group can be referred to |
| "Return target creature card and all other cards ... from your graveyard": the target lost its zone | The zone holds for both |
| "Its controller" was this card's own | Never, outside quotation marks: that is "you" |
| "It" after "counter that spell or ability" was what had been targeted | The spell or ability |
| "Creatures you control" held the condition twice under "sacrifice all" | Once (`Wording.hs`) |
| "On the battlefield" had two forms | One (`Wording.hs`) |

The programs of 46 work cards changed; all were read. Descriptions have one order now: "other" first, the zone last.

**A hole in the check.** Where the grammar has no words for a tree, GF returns an empty text and says nothing, and the tree still compiled to the same IR: it counted as said.
Four abilities in the earlier numbers were such. An empty text no longer counts.

MEASURED, with the fixes:

| | work, before | work | dev, before | dev (numbers only) |
| --- | --- | --- | --- | --- |
| Said, and the text parsed anew gives the same IR (sample) | 97.8% | 3,093 of 3,132 (**98.8%**) | 98.5% | 2,726 of 2,751 (**99.1%**) |
| Said back by tree, all of work | 30,981 of 31,632 | 31,231 of 31,644 (98.7%) | | |
| Only another meaning, all of work | 261 | 30 | | |
| Complete programs | 15,865 | 15,875 | 2,749 | 2,751 |
| ... without a hole | 15,262 | 15,272 | | 2,641 |

Known and open: "all other creatures" after "choose up to three Doctors" means other than this card, not than the chosen; so does "another card" in "all cards with the same name as another card".

### The IR as a file, and from there to the engine

The typed IR has a text form (`docs/ir-format.md`), written and read by `Sexp.hs`. MEASURED: every card with a full IR reads back as the same IR
(15,272 of 15,272 work, 2,641 of 2,641 dev). Files damaged on purpose (a lost bracket, an unknown word, an undefined or doubled name, a wrong type) are refused.
The check for doubled names found 5 work cards and 1 dev card where the compiler gave two things one name ("each player may"); fixed in `Elab.hs`.

The converter to the engine now reads the canonical form of the IR, not the compiler's first program. So a file is enough, and one case covers
all wordings that the IR holds to be equal. MEASURED:

| | work, before | work | dev, before | dev |
| --- | --- | --- | --- | --- |
| Converted | 11,430 | 11,732 | 1,974 | 2,020 |
| Accepted by the engine | 11,055 | 11,341 | 1,901 | 1,945 |
| Rejected | 375 | 391 | 73 | 75 |
| The engine has the card too | 4,680 | 4,767 | 804 | 815 |
| ... and its normal form is the same | 4,248 | 4,308 | 731 | 738 |

No work card that was accepted is refused now, and none that was the same is different. From the file and from the text: the same result for all 15,272.
Reading 12 random new cards that differ from the engine's showed one mistake of ours: "becomes a blue Serpent" added the creature type instead of replacing it
(205.1a, 205.1b). Fixed for the class.

To try it (work only):

```
bin/ir write < build/cards_work.tsv > build/work.ir
bin/ir check < build/work.ir
bin/ir engine build/engine/headers_work.tsv < build/work.ir
```

The tracker shows each card in three forms: the readable IR, the IR as S-expressions, and the engine card.

Still open, MEASURED on work:

| | Cards | Largest classes |
| --- | --- | --- |
| Full IR, but no case in the converter | 3,569 of 15,272 | 289 different reasons; the largest: "becomes" with other attributes 77, an amount 73, a choice in a cost 62, a choice as an action 58, a name for a result 51, alternative costs 50 |
| Converted, and the engine rejects it | 391 of 11,732 | an unknown keyword 309; the rest 82 in small classes |
| No full IR | 6,582 of 21,854 with text | not written to a file at all |

INFERRED: the 309 unknown keywords are one class, keywords the engine does not have yet or knows by another name; it is the cheapest to clear.

### Against `docs/theory.md`

| Layer | State |
| --- | --- |
| 1. Typed abstract syntax | In place (`IR.hs`) |
| 2. One relation read both ways | English and tree: one grammar. Program and IR: each word declared once. **Tree and program: still two pieces**, `Elab.hs` forwards and `Back.hs` backwards |
| 3. Discourse | Forwards only (`Refs.hs`), and without types |
| 4. Typed holes | In place. A program with a hole is not said yet |
| 5. Equivalence | Rewriting, now read both ways. Not saturation |
| Law: render, then parse | Holds for 98.8% (work) and 99.1% (dev) of abilities with a full IR |
| Law: parse, then render | Same words for 73.8% (work). The rest is correct wording of the same IR, except for the losses above |

Layer 2 is the one real distance from the theory. `Back.hs` is safe, because nothing it proposes is believed unchecked, but a construction must be taught twice.

## Next, in order

0. (2026-12-11) The engine: the 309 unknown keywords, then the largest classes the converter has no case for. Each card added must be read, not only accepted.
1. Use the types in `Refs.hs`: a reference cannot be to something the verb does not take. The wrong bindings found so far are fixed by rules about words; types would rule out the class.
2. Declare the sentence-level constructions once for `Elab.hs` and `Back.hs`, as `Typed.hs` does for words.
3. Compare with the engine on the same cards: size, refused constructions, and cards told apart by one form and not the other.

## Decided by the owner (2026-12-11)

1. The IR does not record wording without meaning ("when" or "whenever", the order of clauses). It returns correct English, not
   always the printed sentence.
2. The type of an object says where it is (a card, a permanent, a spell), from the first version.
