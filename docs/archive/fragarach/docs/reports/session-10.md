# Session report 10: the grammar classified, and what a category algebra must cover

Analysis only. The grammar, the passes, the IR, `run.sh` and the result files were not changed. The scripts and their full
outputs are in `analysis/session-10/`. Only `work` outputs were opened; `dev` gave numbers from existing result files, and
nothing of the held-out side was read. The engine project was not consulted. The proposal that follows from this report
is `docs/design/algebra.md`.

Tags: MEASURED (counted by a script here), MEASURED (read) (judged by reading a random sample, sample size given),
INFERRED.

## 1. Inventory

`analysis/session-10/inventory.py` → `inventory.tsv`: one line per abstract function. Columns: signature; whether the forward passes
(`Elab.hs`, `Refs.hs`, `Face.hs`, `Core.hs`) name it, or handle it by the default rule (`low f`: the core head is the
function's name with a small first letter); how `Back.hs` proposes it; and how often it occurs in the trees of `work` units
(43,474 of 50,992 units have a tree; a function counts once per node).

MEASURED:

| | Grammar (`Oracle.gf`) | Generated lexicon |
| --- | --- | --- |
| Functions | **889** | 925 |
| Named in a forward pass | 468 | n/a |
| By the default rule `low f` | 421 | all |
| Backwards: proposed by signature (the generic search) | 834 | all |
| Backwards: transparent (a wrapper the search goes through) | 22 | |
| Backwards: named in `Back.hs` | 20 | |
| Backwards: an alias to another function's head | 13 | |
| Never used in `work` trees | 7: `CastOnlyBoth HasTwo DamageThisWay Connive BaseBecomes InsteadOfAnywhere UpToOfThose` | |

So "where it is proposed backwards" has one answer for almost every function: by the generic search over signatures
(`Back.hs`, `grammar`). The forward side is half named cases and half the naming rule.

## 2. Classification

`analysis/session-10/classify.py` → `classified.tsv`. The procedure, applied to every function in this order:

1. **lexical**: every function of the generated lexicon.
2. **idiom**: the name starts with `Idiom`, or the function has no argument and its result is a sentence category
   (`Unit`, `Ability`, `Statement`, `Clause`, `Restriction`).
3. **variant**: `Back.hs` says it back as another function's head (an alias), or its name is another function's name of the same
   result category with more words (`DrawEqual` extends `Draw`; a single letter that only tells names apart, as in `PowerS`, does not count).
4. **lexical**: any other function without arguments (a closed-class word such as a zone, a step or a color).
5. **unclear**: it shares its first word and its result category with another function, and neither extends the other
   (`PreventTo`, `PreventBy`, `PreventNext`, and so on: no `Prevent` exists).
6. **structural**: the rest. This is split into *combinators* (transparent, recursive, or one argument and no words of their
   own) and *frames* (a verb or predicate with slots).

MEASURED. Uses are the share of all 620,205 nodes in `work` trees, the lexicon included:

| Kind | Functions | Share of `work` node uses |
| --- | --- | --- |
| lexical (generated) | 925 | 7.7% |
| lexical (grammar) | 231 | 14.5% |
| structural | 291 (199 frames, 92 combinators) | 67.7% |
| variant | 199 | 2.2% |
| unclear | 157 | 7.7% |
| idiom | 11 | 0.04% |

- Of the parsed `work` units, **26.7% (11,604 of 43,474) contain at least one variant**, and 64.2% at least one variant or unclear
  function (MEASURED). Variants are 22% of the grammar's functions but few nodes, because each one stands in place of its base.
- The 11 idioms: the five `Idiom*` functions and `NoMaximumHandSize`, `PreventCombatDamage`, `ExtraCombat`, `DoOnceEachTurn`,
  `SameModeAgain`, `TwiceEachTurn`. 232 units use them (MEASURED).

How exact the procedure is, from reading 25 random functions of each kind (MEASURED (read)):

| Kind | Read | Judged |
| --- | --- | --- |
| variant | 25 | 24 are a base plus something a category could carry (a zone, a duration, an amount, a connective). One is doubtful: `PutOn`, "put counters on", is taken as a variant of `Put` |
| unclear | 25 | 13 are variants of an absent base (`PreventNext`, `PayEnergy`, `LifeAtLeast`, `QAtMost`, `TheExiled`, `LoyaltyUp`, `DuringYourTurn`, ...). 12 are structural (`ModalActivated`, `AndProp`, `IsA`, `AtStep`, ...) |
| structural | 25 | 5 are variants the names do not show: `PowerEqual`, `PTEqual`, `EntersTapped`, `PreventTo`, `EntersWith`. 20 are structural |

INFERRED from these rates: the true number of variants is about 199 + ½·157 + ⅕·199 ≈ **320**, about 36% of the grammar.
The 199 found by name are a lower bound. The families in report 9 (`…Equal`, `Create…`, `Prevent…`, `Gets…`) are 4 of the 102
families found here.

## 3. Duplicates

**Method.** Mechanical, from the source, by `analysis/session-10/duplicates.py` → `duplicates.tsv`. F and G are recorded together when:

- (1) a named case for F in `Elab.hs` emits the core head of G;
- (2) a rule in `Wording.hs` rewrites one function's head into another's;
- (3) `Back.hs` aliases F to G's head.

The relation is read as undirected, because `Wording.hs` holds rules in both directions. No program was elaborated for this:
the tools elaborate whole cards, not single functions.

MEASURED: **93 functions** elaborate to the head of another, used 30,613 times in `work`. Of 14 random ones read, 13 are true
duplicates of a function plus an argument or a composition of two. Examples: `ExileFrom` = `Exile` + `InZone`;
`MayHaveDeal` = `May` + `Deal`; `PutOnEqual` = `PutOn` with an amount; `OneAndOne` = `Both`; `PayCost` = `PayMana`;
`DidEver` = `Did` with the window "ever". One is a composition but not a duplicate (`ForEach` uses `NumberOf`)
(MEASURED (read)).

The largest groups (MEASURED): `Gets`/`GetsForEach`/`Change` (8,299 uses together); `Put`/`PutOn`/`PutOnEqual`; `Create`/`CreateEqual`/`CreateWithAbility`/`CreateCopy…`;
`StatAtMost`/`StatAtLeast`/`StatIs`/`Compared` (696); `Did`/`DidEver`/`DidNot`; `Activate`/`ActivateBoth`; `KwTwo`/`KwThree`/`And`.

## 4. Categories, matrices and fill rates

`analysis/session-10/matrices.py` → `matrices.md` (every row). Families are grouped under their base. A cell is filled if some function of
the family takes that form today, by its signature or by a variant.

MEASURED:

| Category | Families (rows) | Forms (columns) | Filled | Rate |
| --- | --- | --- | --- | --- |
| Amounts | 70 | literal or X; equal to (computed); for each | 111 / 210 | 53% |
| Comparisons | 20 | <, ≤, =, >, ≥ | 28 / 100 | 28% |
| Durations and times | 37 | now; this turn; next; until / as long as; during a span; always | 59 / 222 | 27% |
| How a thing enters | 14 | tapped; attacking; both; transformed; with counters; attached; under a player | 44 / 98 | 45% |
| Where from | 17 | no zone; from a zone; top of library; hand; until | 33 / 85 | 39% |
| Past actions | 2 | the 14 `Done` words | 18 / 28 | 64% |
| Coordination | 21 categories | and 2, and 3, or 2, or 3, n-ary | 31 / 105 | 30% |
| **All** | | | **324 / 848** | **38%** |

A cell is a slot and a form, not a sentence that Oracle prints. Some empty cells will never be printed, so 100% is not
the target (INFERRED). The rate measures how much is shared, and it is low.

What the data say about the owner's hypothesis (amounts, object descriptions, conditions, durations, trigger events, costs):

- **Amounts: confirmed, and the cause is visible.** The grammar has three number categories: `Amount` (5 forms: literal, X, "that much", ...),
  `Count` and `Quantity` (17 computed forms: "the number of", "its power", devotion, ...). `Value : Amount -> Quantity`
  exists, but nothing goes the other way. So a slot typed `Amount` cannot take a computed number, and each verb that
  needed one got an `…Equal` twin taking `Quantity` (MEASURED: 13 such twins; the signatures are in `inventory.tsv`). The
  general `WhereX : Clause -> Quantity -> Statement` exists, so the language can already say it ("X, where X is"), but
  Oracle prints "equal to" (INFERRED).
- **Durations: confirmed, but spread over four categories** (`Span`, `Window`, `Whose`, and words in names: `Now`, `Next`,
  `ThisTurn`, `Always`, `Until`). Merge them into one.
- **Conditions: split.** *Comparison* is its own sub-algebra. A `Comparison` category with all five forms exists, but only 3
  functions take it, while `LifeAtMost`, `LifeAtLeast`, `QAtLeast`, `QAtMost`, `StatAtMost`, `StatAtLeast`, `StatIs`, `AtLeast`, `AtMost`, `MoreThan` each
  fix one form.
- **Object descriptions: confirmed, and two parts should be named on their own:** *where from* (`ExileFrom`, `CastFrom`,
  `RevealFrom`, `ShuffleFrom`, `PlayFrom`, ...) and *past action* (`TheExiled`, `TheSacrificed`, `TheDiscarded`, `TheRevealed`
  duplicate 4 of the 14 words of the existing `Done` category).
- **New, not in the hypothesis: how a thing enters** (`Posture`): tapped, attacking, transformed, with counters, under a player.
  `Zone` already takes `Entering(Posture)`, so `Return` and `Put` have every form, while `Create…` and `Enters…` spell each one out.
- **New: coordination.** "And" and "or" are written per category and per arity: `KwTwo`/`KwThree`, `EitherType`/`AnyOfThree`, `OneOrOne`/`OneAndOne`,
  `HasBoth`, `PayBoth`, `SearchBoth`, `TargetBoth`, `OrDeed`, `AndTrigger`, ...
- **Trigger events: partly.** `Attacks` has 4 variants (alone, unblocked, saddled, that player). Most of the 44 `EventPred` words
  are distinct rules events, not variants (MEASURED (read): of the `Becomes…` group, `BecomesTapped`, `BecomesBlocked` and
  `BecomesTarget` are distinct events).
- **Costs: not as such.** The family is *payment of a resource*: `PayMana`, `PayLife`, `PayEnergy`, `PayAnyLife`, `PayAnyMana`, `PayAnyEnergy`,
  `PayBoth`, `LoyaltyUp`, `LoyaltyDown`, `LoyaltyZero`. That is a resource category (mana, life, energy, loyalty) times an amount,
  not a cost category (INFERRED).

## 5. The IR's vocabulary

`analysis/session-10/ir_audit.py` → `ir_audit.tsv`: every constructor of `passes/explore/IR.hs` (565, with every enumeration word), labelled by a uniform rule.

**No copy of the Comprehensive Rules is in this repository** (MEASURED: no file contains them; three documents mention them by name).
So no constructor is cited. Every one labelled a rules concept is marked "needs citation".

MEASURED, by the rule:

| Label | Constructors | Rule |
| --- | --- | --- |
| rules concept, needs citation | 422 | the default |
| rules concept with an untyped string payload | 10 | `CardType`, `Supertype`, `Subtype`, `Named`, `NamedCounter`, `Keyword`, `KeywordAction`, `Amass`, `Rule`, `Chapter` |
| wording-shaped | 50 | extends another constructor of its type by name, has "or" in the name, or ends in `Equal`, `Half`, `Now` or `Next` |
| idiom | 4 | `Standing`: `NoMaximumHandSize`, `MayStayTapped`, `AnyPlayerMayActivate`, `LookAtTopAnyTime` |
| structure | 79 | holes, names and references, and composition types |
| engine-shaped | not judged | the engine was not consulted this session, so this cannot be decided without guessing |

All 50 wording-shaped ones were read (MEASURED (read)):

- **31 compounds of two concepts that the IR already has apart.** A connective as one word: `AttackingOrBlocking`, `SpellOrAbility`, `TapOrUntap`,
  `CastOrCopy`, `CycleOrDiscard`, `CantAttackOrBlock`, `TopOrBottom`, `BlocksOrIsBlockedBy`. A time inside the word:
  `StaysTappedNext`, `DoesntUntapNext`, `SkipNext`, `AllMustBlockNow`, `ExileUntilLeaves`. A comparison inside the word:
  `ControlsMore`, `HasMoreCards`. An order inside a zone: `TopAnyOrder`, `BottomRandom`, `BottomAnyOrder`. And `EnterTappedAttacking`,
  `EntersUntapped`, `AttacksSaddled`, `DiscardHand`, `ShuffleInto`, `SizeEqual`, `PowerEqual`, `ToughnessEqual`,
  `PreventToAndBy`, `PreventThat`, `CostsMorePerTarget`, `HadControl`, `BeginsFor`.
- **11 rules concepts the rule caught by their names**: `AttacksAlone`, `AttacksUnblocked`, `CreateCopy`, `DealDivided`, `PreventNext`, `RedirectNext`,
  `BecomesCopyOf`, `BecomesChosen`, `HasCards`, `ForMana`, `PutCountersOf`.
- **7 structure** (a type split, not a word): `ObjectOrPlayer`, `OtherThanPlayer`, `IsObject`, `IsPlayer_`, `TargetsObject`, `AboutPlayer`, `AboutThisAbility`.

Read the other way, from 30 random "rules concepts": 3 are compounds (`NonToken` = `Non IsToken`, `WithoutKeyword` = `Non WithKeywords`,
`ForTurn` = a time on a fact) and 3 are structure (`And`, `Non`, `Every`). The rest are plausible rules concepts (MEASURED (read)).

INFERRED: the IR is closer to rules concepts than the grammar is: about 31 of 565 constructors are compounds, against
about 320 of 889 grammar functions. Report 8 had already merged most variants in the IR. The audit's four labels lack one
that a third of the non-concept constructors need: **structure** (binding, holes, composition).

## 6. Where cards drop out (totality)

MEASURED from `results/compile_work.tsv`, `results/measure_work.json` and report 8 (the grammar and passes have not changed since):

| Stage | `work` cards left | Lost at this stage | What the loss is |
| --- | --- | --- | --- |
| With rules text | 21,854 | | |
| Every sentence parsed | 16,192 | 5,662 | 4,262 cards with one unparsed sentence, 1,053 with two, 347 with more. 150 frame sentences (class levels, sagas, ...) parse 0 times |
| Compiled to one program | 15,875 | 317 | Mostly references: blocked 655, unbound 178, ambiguous 91 (these count cards before the parse filter, and a card can be counted twice). Then 25 small classes: "frame" 89, "a target for each" 34, "name out of scope" 21, ... |
| Typed IR without a hole | 15,272 | 603 | 568 abilities with one hole and 44 with more (report 8: 126 words still missing) |

What a hole would have to carry at each stage, so that the card still yields one IR (INFERRED):

| Stage | The hole carries |
| --- | --- |
| Parse | The unit's text and tokens. The category expected there (`Unit`; or `Ability`, `Statement` if a part parses). The longest parsed spans with their trees. The names in scope from the sentences before (needed by the next sentence's references). The face and ability it belongs to |
| Reference | The phrase, the sort it must have (object of a place, or player), the candidates (for an ambiguous one) and the reason (blocked, unbound) |
| Compile | The subtree, the core sort expected, and the reason string that `Elab.hs` already gives |
| Typed IR | What `IR.Hole` carries now: expected, said, lacking, scope |

The IR has holes for terms (`GapFact`, `GapAct`, `GapNumber`, ...), but none for a statement or an ability, which a whole
unparsed sentence needs. The S-expression format has no form for a hole either: "A card whose text has no full IR is not written"
(`docs/ir-format.md`) (MEASURED (read)).

## 7. The two measurements

**Coverage on `dev` beside `work`.** It existed already, so it was not missing: `results/measure_dev.json`, `results/compile_dev.tsv`,
report 8. MEASURED:

| | work | dev |
| --- | --- | --- |
| Cards with text | 21,854 | 3,871 |
| Every sentence parsed | 16,192 (74.1%) | 2,811 (72.6%) |
| Compiled | 15,875 (72.6%) | 2,751 (71.1%) |
| Typed IR without a hole | 15,272 (69.9%) | 2,641 (68.2%) |
| Sentences parsed (all sentences) | 32,666 of 39,879 (81.9%) | 5,717 of 7,055 (81.0%) |
| Keyword units parsed | 10,807 of 10,922 | 1,915 of 1,937 |
| Parsed sentences with one tree | 99.8% | 99.8% |

**The share of `work` abilities whose parses elaborate to more than one IR.** Measured with existing tools, unchanged
(`analysis/session-10/ambiguity.py`):

- the parser (`pgf`, `build/gf/Oracle.pgf`) gives every tree of each sentence with more than one;
- each tree is put in place of the measured one in a copy of the card lines;
- the built `ir write` (binary of 2026-12-11) is run on each copy, and the cards' IRs are compared.

MEASURED:

- 22 distinct `work` sentences have more than one tree (21 have 2, one has 5). They are 64 units in 64 abilities of 41,516.
- Of the 63 cards affected, 46 have an IR under some tree. For 15 of these, one tree gives an IR and another is refused.
- **21 cards (21 abilities, 0.05% of `work` abilities) get two different IRs.** Of the 3 read at random, all were one
  class: "draw a card at the beginning of the next turn's upkeep" is read either as part of the spell or as a second spell
  ability. The second reading is wrong (MEASURED (read)).
- Abilities without a full IR are not in this count.

## 8. Where the prompt was wrong

- **"Inventory: where it is proposed backwards."** There is no per-function place: 834 of 889 functions are proposed by the
  generic search over signatures. Likewise forwards, 421 functions have no case at all: the default rule names their core
  head. So "deleting its forward and backward cases" applies to the 468 named forward cases and the 33 named, aliased or
  transparent backward ones only.
- **The four IR labels** need a fifth, *structure* (binding, holes, composition): 79 constructors. And *engine-shaped* cannot be judged
  without consulting the engine, which this session excluded.
- **No Comprehensive Rules in the repository**, as the prompt foresaw: every rules concept needs a citation.
- **Measurement "coverage on dev"** was not missing: the numbers were in `results/`. The ambiguity measurement was possible with
  existing tools.
- **Report 9 was wrong on one count**: `Oracle.gf` has 889 functions, not 864. Its regex missed declarations that list several names.
- **The owner's category guess** holds for amounts and durations. It needs comparison, where from, past action, how a thing enters, and coordination
  added. "Costs" is better seen as payment of a resource (section 4).

## Not done

- Unclear functions were not read one by one. The estimate of ≈320 variants rests on three samples of 25.
- The matrices are by family, with columns chosen from the families' own names. A second reader might draw other columns.
- Duplicates were found from source text, not by elaborating each function alone, which the tools cannot do.
