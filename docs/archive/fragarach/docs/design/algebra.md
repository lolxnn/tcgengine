# Design proposal: a category algebra for the grammar and the IR

Status: **proposal for the owner to approve.** Nothing here is implemented. The evidence is in `docs/reports/session-10.md`, with its tags;
this document is design, so what it says about the future is INFERRED unless it cites a measurement from that report.

## Principle

A verb is declared once. Everything that varies around it (how much, when, from where, how it enters, which of several)
is an argument of a category that every verb with such a slot takes. A new wording is then a new form of a category, which every slot gains at once, and not a new
function. Each category form and each structural function is declared once for both directions, as `Typed.hs` already does
for IR words.

## 1. Categories

| Category | Replaces | Forms | Linearization fields |
| --- | --- | --- | --- |
| **Amount** | `Amount`, `Count`, `Quantity` and the `…Equal`, `…ForEach`, `…Half`, `…More`, `…AtLeast` twins | literal, X, that much, twice, a computed quantity (number of K, stat of O, life total, devotion, ...), for each K, half (rounded) | `pre` ("3", "X", "a number of", "half"), `post` ("", "equal to Q", "for each K"), `num` (singular or plural), `rounding` |
| **Comparison** | `StatAtMost/AtLeast/Is`, `LifeAt…`, `QAt…`, `AtLeast/AtMost` objects, `MoreThan`, `ControlsMore`, `HasMoreCards` | `< ≤ = > ≥` × Amount, and "or more" / "or less" postfix | `pre` ("at least"), `post` ("or more", "or greater") |
| **Time** | `Span`, `Window`, `Whose` and the words `Now`, `Next`, `ThisTurn`, `Always`, `Until` in names | now; this turn; until end of turn; until your next turn; next (turn, step, upkeep); during a span; as long as C; until O leaves; ever; last turn | `pre` ("during your turn,", "until end of turn,"), `post` (the same, put after) |
| **Origin** | `…From`, `…Top`, `…Hand`, `…Zone` variants | no zone, from zone Z, the top N of a library, a hand | `post` ("from your graveyard") between object and destination |
| **Entry** (how a thing enters) | `Posture`, and `CreateAttacking`, `CreateTappedCopy`, `EntersTapped…`, `EntersWith…`, `EntersUntapped`, `TokenSizedTapped` | a *set* of: tapped, untapped, attacking, transformed, with counters, attached to O, under P's control | `adj` ("tapped" before the noun of a token), `post` ("tapped and attacking", "with N counters on it") |
| **Past action** | `TheExiled`, `TheSacrificed`, `TheDiscarded`, `TheRevealed`, `DoneBy`, `ThatDid` | the 14 `Done` words × which (this way, this turn) | `adj` ("the exiled card") or `rel` ("that was exiled this way") |
| **Resource** (to pay, gain, lose) | `PayMana`, `PayLife`, `PayEnergy`, `PayAny…`, `PayBoth`, `Loyalty…`, `GainLife`, `LoseLife`, `GetEnergy` | mana symbols; N life; N energy; loyalty ±N; "any amount of" | per resource; its amount is an **Amount** |
| **List of C**, for each category C that is coordinated | `KwTwo/KwThree`, `EitherType/AnyOfThree`, `OneOrOne/OneAndOne`, `HasBoth`, `TargetBoth`, `SearchBoth`, `OrDeed`, `AndTrigger`, `AndProp`, ... | `and`/`or` over 2 or more members | the GF list idiom: `BaseC`, `ConsC`, with the comma and conjunction in the concrete syntax |

The object description (`Kind`, `Noun`, `Typed`, `Attribute`) stays as it is. It is already compositional: `KindOf`, `OfType`, `ControlledBy` and `With` carry
most of the 620,205 node uses (MEASURED, report 10). **Origin** and **Past action** become two more of its modifiers.

## 2. Structural functions

One per verb, with typed slots. For example:

```
Draw    : Amount -> Deed                         -- "draw a card", "draw cards equal to …", "draw two cards for each …"
Deal    : Objects -> Amount -> Damageable -> Clause
Create  : Amount -> Token -> Entry -> Deed       -- replaces Create, CreateEqual, CreateAttacking, CreateTappedCopy, CreateThose, …
Move    : Objects -> Origin -> Zone -> Entry -> Deed   -- Put, PutOnto, Return, ReturnTo, ExileFrom, ShuffleInto, …
Pay     : Resource -> Deed
During  : Time -> Clause -> Statement            -- one function for every time said before or after
Compare : Quantity -> Comparison -> Condition
ConjC   : ListC -> C                             -- per coordinated category
```

`ForEach : Deed -> Kind -> Deed` (already general) stays as a structural function. "for each" inside a number becomes the
**Amount** form, so the two meanings are told apart in the abstract syntax.

## 3. What each family folds into, and what that changes in the IR

In the order of section 7. The IR column is short where report 8 already merged the variants in the IR.

| Family (variants) | Folds into | IR change |
| --- | --- | --- |
| `Put`, `PutOn`, `PutOnto`, `PutWithRest`, `PutOnEqual`, `PutOnBoth`, `PutOntoRest`; `Return`/`ReturnTo`; `Exile…` (6) | `Move` with Origin, Zone and Entry; counters: `PutCounters` with Amount | `ExileZone`, `ExileUntilLeaves`, `ShuffleInto` → `Move` + Time; `DiscardHand` → `Discard` of every card in hand |
| `EitherType`, `AnyOfThree`, `KwTwo`, `KwThree`, `OrDeed`, `AndTrigger`, `OneOrOne`, `OneAndOne`, `*Both` | List of C | `TapOrUntap`, `CastOrCopy`, `CycleOrDiscard`, `AttackingOrBlocking`, `SpellOrAbility`, `SpellOrPermanent`, `CantAttackOrBlock`, `BlocksOrIsBlockedBy`, `TopOrBottom` → `Or` over the parts |
| `Deal…`, `Draw…`, `GainLife…`, `LoseLife…`, `Mill…`, `AddMana…`, `Discard…`, `Create…Equal`, `PowerEqual`, `PTEqual`, `ToughnessEqual` | the verb + Amount | none for amounts (`Number` is already one type). `SizeEqual`, `PowerEqual` and `ToughnessEqual` → `BaseSize` with the missing half absent |
| `Create…` (9) | `Create : Amount -> Token -> Entry` | `CreateCopy` stays (a copy is a rules concept); `EnterTappedAttacking` → the set `{EnterTapped, EnterAttacking}` |
| `Cast…` (6), `Play…` | verb + Origin + a cast manner (free, as though it had flash) | none: `Cast Thing (Maybe Zone)` already takes the origin |
| `May…` (7), `PlayerCant…`, `…Now`, `…Next`, `StaysTapped…`, `DoesntUntap…`, `GainControlThisTurn`, `MayDuring` | the base + Time | `StaysTappedNext`, `DoesntUntapNext`, `AllMustBlockNow`, `SkipNext` → the base word under `Lasting` with a Duration |
| `Stat…`, `Life…`, `Q…`, `AtLeast`/`AtMost` (objects), `ControlsMore`, `HasMoreCards` | `Compare` + Comparison | `ControlsMore`, `HasMoreCards` → `Compare (Count …) Greater (Count …)` |
| `TheExiled`, `TheSacrificed`, `TheDiscarded`, `TheRevealed` | Past action | none: `TheOne Done Name Kind` exists |
| `Pay…`, `Loyalty…` | `Pay : Resource -> Deed` | `PayMana`, `PayLife`, `PayEnergy`, `Loyalty` → `Pay Resource` (open decision 3) |
| `Attacks…` (4) | `Attacks` + an attack condition (alone, unblocked, saddled, the player attacked) | `AttacksSaddled` → `Attacks` with a condition. `AttacksAlone` and `AttacksUnblocked` stay concepts until cited |
| `Prevent…` (12 grammar, 4 IR) | `Prevent : Damage -> Maybe source -> Maybe recipient -> Time -> Amount?` | `PreventToAndBy`, `PreventThat` → `Prevent`; `PreventNext` stays (a shield of N, rules concept) |
| `Zone` order: `TopAnyOrder`, `BottomRandom`, `BottomAnyOrder` | position + order | `Top`/`Bottom` with an `Order` field |

## 4. Where a function needs a discontinuous linearization

GF records with several string fields (theory, layer 2) cover these. Each is a field the slot fills in two places:

- **Amount**: "draw **two** cards" vs "draw cards **equal to** …"; "**a number of** 1/1 tokens equal to …"; "gain 2 life **for each** …".
  One `Draw` must place `pre` before the noun and `post` after the whole noun phrase.
- **Time**: "**until end of turn**, …" or "… **until end of turn**"; "**during your turn**, …". Both are already printed; one field per position.
- **Origin**: "return target creature card **from your graveyard** to your hand": between the object and the destination.
- **Entry**: "create a **tapped** 1/1 token" (before the noun) vs "put it onto the battlefield **tapped and attacking**" (after the zone).
- **Comparison**: "**at least** three" (before) vs "three **or more**" (after).
- **Past action**: "the **exiled** card" (adjective) vs "the card **exiled this way**" (relative clause).

If a linearization type grows too large (CLAUDE.md, Lessons), split the record by the verb's frame rather than adding fields to every category.

## 5. What cannot fold: counted exceptions

Each will be listed in the grammar under one prefix and counted like idioms:

1. **The 11 idioms** (report 10, section 2). They are fixed rule sentences. Four have the IR word `Standing`.
2. **Rules concepts named by a compound word**, until a cited rule says otherwise: `CreateCopy`, `DealDivided`, `PreventNext`, `RedirectNext`,
   `BecomesCopyOf`, `AttacksAlone`, `AttacksUnblocked`. They are not wording: each is one rule with its own effect.
3. **Keyword lines.** A keyword with its argument is data: `generated/keyword_shapes.json` already types them by shape. They become lexical, not structural.
4. **Frames** (class levels, chapters, ...): 150 `work` sentences, 0 parsed (MEASURED, report 10). They are layout, not sentences.
   A grammar of the frame is a separate start category, not a fold.
5. **Agreement corners**: "each" vs plural subjects ("target creatures each get"), "its owner's hand" vs "their owners' hands" (report 8).
   These are fields, not functions, but they may need a few parameter tables per verb.

## 6. Expected size afterwards

From report 10's counts. The arithmetic is shown, and every number is INFERRED.

| Kind | Now | After | How |
| --- | --- | --- | --- |
| variant | 199 (≈320 with the hidden ones) | ≈ 0 | folded |
| unclear | 157 | ≈ 0 | about half fold, half become structural (sample of 25) |
| structural | 291 | ≈ 290 | +about 80 from unclear and hidden; −about 60 bases merged (`Put`/`Return`/`Exile` → `Move`, ...); +about 25 new: lists, `During`, `Compare`, `Pay`, the category forms |
| lexical (grammar) | 231 | ≈ 220 | compounds such as `CantAttackOrBlock` and `StaysTappedNext` go |
| idiom and counted exceptions | 11 | ≈ 20 | section 5 |
| **Grammar functions** | **889** | **≈ 530** | |

Matrix fill (report 10, 38%) should rise for every category with a single slot type. The target is not 100%, but "every
cell the IR can hold": a property test (section 8) checks exactly that.

## 7. Migration order

The order is by `work` uses of the variants and by the number of variants removed. The counts are MEASURED: the variant and unclear functions in `analysis/session-10/classified.tsv` whose names match the family. The families overlap (`PutOnEqual` is in both Amount and Move), so the rows do not add up. Each step does the
same for one family:

1. define the folded function once, for both directions;
2. delete the named forward cases (`Elab.hs`), the aliases and rules in `Back.hs` and `Wording.hs`, and the variant functions;
3. check that `bin/ir test` finds every card the same, and that the corpus counts do not fall.

| # | Family | Variant and unclear functions | Their `work` uses | Blocked by |
| --- | --- | --- | --- | --- |
| 1 | Amount (every `…Equal`, `…ForEach`, `…Half`, `…More`, `GainAtLeast`) | 29 | 1,988 | The `Amount`/`Count`/`Quantity` merge comes first: all 74 + 14 + 25 slot uses change type at once. It is the largest single grammar change |
| 2 | Coordination lists | 19 | 2,019 (`EitherType` alone 1,256) | Lists in GF need list categories per coordinated category. `Back.hs` aliases go |
| 3 | `Move` (`Put…`, `Return…`, `Exile…`, `Shuffle…`) | 17 | 3,942 | Origin category; `Entry` on `Zone`; the reference rules in `Elab.hs` for "from among" (`moved`, `picks`) are written per function |
| 4 | Time (`May…`, `…Now`, `…Next`, `…ThisTurn`, `During…`, `…Until…`) | 27 | 1,095 | One Time category in place of `Span`, `Window`, `Whose`; the IR change to `Flag` (section 3) |
| 5 | Comparison | 22 | 1,623 | The `Comparison` category exists; the object pickers `AtLeast`/`AtMost` mix count and comparison |
| 6 | `Create…`, Entry | 9 | 327 | Entry as a set; the IR change `EnterTappedAttacking` |
| 7 | `Cast…`, `Play…` | 16 | 531 | Origin (step 3) |
| 8 | Resource (`Pay…`, `Loyalty…`) | 8 | 1,176 (unclear today) | Open decision 3 |
| 9 | Past action (`The…ed`) | 5 | 168 | none |
| 10 | `Attacks…`, `Prevent…`, `Becomes…` (10), `Has…`, `Self…` | 37 | 1,321 | Needs reading. `Becomes…` mixes concepts (type, base size, copy). `Prevent…` mixes concept and description |

Before step 1, two things that cost little and lower every later step's risk: the property tests of section 8, and moving the
typed IR, `say` and the circle into `run.sh`.

## 8. Property tests (design only)

**Law.** For a generated IR term `t`: `parse (say t)` gives `t`, up to `Wording.norm`. Optionally also: `say t` contains no
form outside the printed wording of `work` (report 9, finding 3).

**The fragment a generator may draw from.** A term is drawn from the IR's types, recursively, but only through constructors
that the algebra can say:

- **Allowed:** every constructor that some grammar function covers. The matrices are the specification here: an Amount form goes in any
  slot whose cell is filled. After each migration step the family's whole row is filled, so the fragment grows by construction.
  Before it, the generator draws only filled cells, and the empty cells are the list of what the next step must make sayable.
- **Names and references** (`The`, `Called`, `AsItWas`, `ThisWay`, `AmountOf`, ...): drawn by a scoped generator that first introduces a target, choice
  or result and then refers to it, never a free name. A term with a dangling name is not in the fragment.
- **Places**: the GADT index already fixes them. The generator respects `Object 'Permanent` and the others.
- **Excluded:** `Gap…` holes (they are not said yet, report 8), and the 4 `Standing` idioms (fixed sentences: tested by a table).
  Also constructors with an untyped payload, until they are typed (below).

**What must be typed first** (MEASURED from `IR.hs`, report 10, section 5):

| Today | Needs |
| --- | --- |
| `CardType String`, `Supertype String`, `Subtype String` | a type per lexicon class, from `generated/lexicon.json`, so a generator draws real names and a checker refuses misspelt ones |
| `NamedCounter String` | the counter kinds of the lexicon |
| `Keyword String [KeywordArg]` | keywords typed by shape (`generated/keyword_shapes.json`: no argument, cost, number, both) |
| `KeywordAction String (Maybe Number)`, `Amass String Number` | the keyword actions of the lexicon (`Action0`, `ActionNum`) |
| `Mana [String]` | mana symbols as a type |
| `Rule String`, `Chapter String` | a closed set, or excluded |
| `Named String` (card names) | a name reference to the card itself (`~`) or an opaque name. Excluded from generation |

**Blindness.** Generated terms are not card text, so the rules about `dev` and held-out cards are not touched. The generator's seed and size are
fixed, so the output is deterministic (invariant 4).

## 9. Totality

Target: every card yields one IR; where a stage fails, a typed hole stands in (report 10, section 6). Needed:

- hole constructors for a **statement** and an **ability** (the IR has holes for terms only);
- a **hole form in the S-expression format** (`docs/ir-format.md` writes no card with a hole today);
- each stage's hole carries what report 10, section 6 lists. A hole for an unparsed sentence carries the names in scope, so later
  sentences can still bind "it";
- the measure becomes per card: "IR with no hole", "IR with holes", and a histogram of holes by stage and by expected category.

## Open decisions for the owner

1. **Approve the categories** of section 1, in particular the two not in the original guess (Entry, Coordination) and Resource in place of Costs.
2. **The number split.** Merge `Amount`, `Count` and `Quantity` into one category, or keep `Count` apart for agreement ("a card" vs "two cards").
   Recommendation: one category, with number as a field.
3. **Resource.** Should `PayMana`, `PayLife`, `PayEnergy`, `Loyalty` become one `Pay Resource` in the IR, or stay apart in the IR and merge in the grammar only?
4. **Rules concepts kept as words** (section 5, item 2). Which compounds are concepts? This needs the Comprehensive Rules in the repository
   to cite from: should a pinned copy be added to `inputs/`?
5. **Engine adapter.** Should `passes/app/Engine.hs` and `harness/convert.py` move out of this repository, since fragarach's only product is the IR?
   Listed only; nothing was done.
6. **Wording law.** Should rendering be held to "the most common printed wording of its IR" (report 9), and should that be part of the property test?
7. **Order.** The property tests and `run.sh` before step 1 (recommended), or step 1 first.
8. **The second reading of "draw a card at the beginning of the next turn's upkeep"** (report 10, section 7): should the grammar refuse it, or should a rule choose?
   It is the only class of ambiguity in the IR on `work`.
