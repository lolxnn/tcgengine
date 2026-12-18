# fragarach: the Oracle-text compiler {#fragarach}

Status: **Designed**, 2026-12-14 (the owner's decisions D1-D9 in `docs/archive/opinions/2026-12-14-fragarach-merge.md`). Nothing
here is in this repository yet. It is written from fragarach's code at `7575e55` (branch `typed-ir` of
`~/Documents/projects/fragarach`; that repository's `HEAD` is `65e3bd0`, which adds only a reply document). "Today" in a
section means that code; "will" means the decided layout. Paths without a prefix are fragarach's own.

fragarach turns Oracle text into a typed program, and the program into tcgengine card files, and says the program back
in English. It is a *drafter*: it writes a card for an agent to review, and the committed `cards/oracle/*.card` stay hand
written (`authoring.*`). What a draft is worth is measured against the cards we already have (`fragarach.measure`).

Where other files pick up: the card language it writes (`language.*`); what a draft becomes (`authoring.*`); how the gate
checks it (`verification.*`); the command and the toolchain on a machine (`tools.*`).

## What it is {#fragarach.purpose}

Status: **Designed**, 2026-12-14.

```
Oracle text --normalize--> units --parse (GF)--> trees --bind references--> bound trees --elaborate--> core program
core program --type--> typed IR  --write--> IR file (S-expressions)
core program (canonical form) --engine backend--> tcgengine .card draft
typed IR --say--> English (and parsed again, to check it)
```

The claim it tests (its `docs/theory.md`, merged into this file): Oracle text is a controlled language, so one grammar
read in two directions can parse it into a typed program and render the program back. Two properties follow from it and
are what the code is built to keep:

- **Reversible.** A typed-IR word is declared once, for both directions (`fragarach.ir.words`); the English renderer
  searches the same grammar (`fragarach.say`).
- **Failure is explicit.** Text that cannot be read becomes an `unread` ability with its stage and reasons, never a
  guess (`fragarach.core.unread`). A marked guess is allowed by decision (invariant 2) but no code makes one today.

What it is not: not the card language's definition (the engine's IR, `language.ir.*`, is that), not a source of truth
for cards, and not a second rules engine. Its IR is its own, merged on meaning (`fragarach.ir`), and only the backend
knows tcgengine.

## Layout {#fragarach.layout}

Status: **Designed**, 2026-12-14 (D1, D2). Decided: `fragarach/` at the top level; the kept files are copied in one
commit naming `7575e55`; the old repository is archived read-only as the record. Built (merge steps 2-4): the files
were copied with their old layout (step 2), the inputs rewired (step 3), then restructured by pure moves into the layout
below (step 4); `bin/`, `run.sh`, `env.sh` and `bootstrap.sh` remain until the one entry replaces them
(`fragarach.entry`).

```
fragarach/
  grammar/        hand-written GF: Cats, CatsEng, Oracle, OracleEng, ResEng
  generated/      lexicon.json, keyword_shapes.json, Names.hs, gf/Lexicon*.gf: committed, checked up to date by the gate
  src/            Text/ Refs/ Core/ IR/ Say/, Engine.hs and Engine/   (the library, by layer)
  app/            one `fragarach` binary: `fragarach COMMAND ARGS`, a command per former executable
  test/           the laws (no card data)
  harness/        Python
  split.json  toolchain.json  fragarach.cabal  cabal.project  cabal.project.freeze  hie.yaml  tracker/
target/fragarach/ builds, drafts, measurements (git-ignored)
.toolchain/       GHC, cabal, GF, the venv (git-ignored; outside target/ so `cargo clean` keeps 6 GB)
```

Why one cabal package: `passes.cabal` listed eight executables that each re-listed the modules they used
(`other-modules`), which is how a module change reached seven build lines. One library and one binary remove that. The
restructure was a pure move: outputs identical (`fragarach.merge`).

The library's layers are source folders (`hs-source-dirs`), so its modules kept their names (`Tree`, `Refs`, `Core`,
`Elab`, `Face`, `IR`, `Typed`, ...): only the engine backend has dotted names, `Engine` and `Engine.*` under `src/`. The
commands are `passes`, `resolve`, `compile`, `convert`, `census`, `say`, `types` and `ir` (`app/Main.hs` runs the old
`main` of each with the arguments after the command). The typed syntax GF exports (`build/haskell/Oracle.hs`) is a
second, internal library built without optimisation, as the `passes` executable was; `passes` keeps `-O0` by a pragma.
The binary is threaded (`-N`), as `say` was.

`generated/` is committed, not rebuilt on demand, because the grammar's word lists decide what parses: a reviewer must
see a lexicon change in the diff. The gate step regenerates it and fails on a difference, as it does for
`docs/language-reference.md`.

## Invariants {#fragarach.invariants}

Status: **Designed**, 2026-12-14. From fragarach's `CLAUDE.md`, kept where they still hold under the merge.

1. **Generated files are never edited by hand.** Fix the generator or its input (`harness/lexicon.py`,
   `harness/gf_lexicon.py`).
2. **Failure is explicit.** An unreadable sentence is reported as such; a guess is marked and counted apart.
3. **Evaluation is blind** while the split lasts (`fragarach.measure.split`); after D4 the pipeline's findings replace it.
4. **Deterministic.** The same pinned input and grammar give the same bytes. (`PYTHONHASHSEED=0` in `env.sh`; the one
   known exception is the platform difference in `fragarach.grammar.parse`.)
5. **No whole-sentence function unless it is an idiom**: a GF function named `Idiom...`, counted (five today).
6. **Classes, never one card.** A fix is a grammar rule, a core rule or a backend case; examples illustrate a class.
7. **Independence** (the opinion, "How it fits"): a difference between a draft and the Oracle text, or between fragarach
   and a committed card, is settled by the Comprehensive Rules and rulings, never by making one side copy the other. The
   core (grammar, references, core language, IR) is never tuned on one card. The backend follows our conventions, because
   notation is not meaning (`fragarach.engine.independence`).
8. **A backend's needs never shape the core.** What a backend loses is fixed in the backend.
9. **Every claim has its command.** A number in a report cites the query or command that made it.

Invariant 7 is also a rule for the whole repository and goes into `CLAUDE.md` (decided in the opinion).

## The stages {#fragarach.stages}

Status: **Designed**, 2026-12-14.

Python prepares and parses; Haskell does everything after parsing. The seam is a tab-separated file of **unit rows**
(`build/cards_work.tsv` today), nine columns:

| # | Column | Meaning |
|---|---|---|
| 0 | `card` | oracle id |
| 1 | `title` | card name |
| 2 | `side` | face index |
| 3 | `types` | the face's type line (it decides "instant or sorcery" joining) |
| 4 | `number` | ability index (the Oracle line) |
| 5 | `sort_` | `sentence`, `keyword`, `mode`, `chapter`, `frame` |
| 6 | `label_` | an ability word, or the chapter numerals |
| 7 | `source` | the GF tree as text, or `-` when the sentence did not parse |
| 8 | `text_` | the normalized sentence |

Everything Haskell knows about English is in the tree; everything it knows about the card is in these columns. Haskell
reads trees as `PGF.Expr` and numbers each node by its place (`Tree.hs`: `Tree {path, name, args}`; two nodes are equal
when they say the same thing wherever they stand). A node's `path` (`[face, ability, unit, child...]`) is its identity as
a **name** (`Var`) in everything after, which is why references and the core need no gensym.

Only the `passes` command (`app/Passes.hs`) uses the generated typed Haskell abstract syntax (`build/haskell/Oracle.hs`, `GUnit`...),
as a proof that the exported types and the trees agree and as a census of which functions cards use; the rest read
untyped trees.

### Text and units {#fragarach.text}

Status: **Designed**, 2026-12-14. Today `harness/oracle_text.py`, `prepare.py`, `lexicon.py`.

Normalization turns the Oracle text of a face into **units**: a sentence, or one keyword of a keyword line. In order:
reminder text out (parentheses, nested); the card's own name and "this creature/spell/..." to `~` (a legend also by its
short name, unless that is a stop word or a subtype word); a line classified as a frame (`LEVEL`, P/T, level ranges),
a mode (`•`), a keyword line (`keyword_parts`), a chapter (`I, II — `) or an ability-word label; sentences split at `. `
before a capital, with a quoted ability kept inside the sentence that grants it; then **tokens**.

The token format is the interface to the grammar, one space between tokens: `~`; numbers as digits or `# 3` when written
as a word (so the grammar can keep both); `+ 1 / + 1`; `{ 2 }` for generic mana, `{W}` for symbols; `named "A_B"` for a
card name (open class); `“ ... ”` for a granted ability; `'s` split from its noun; words lower-case except subtypes.
The grammar's concrete syntax is written over these tokens (`grammar/OracleEng.gf` says `"{" ++ ...`), so the normalizer
and the grammar are one contract: a change to either re-parses every sentence.

Each unit also gets `back_reference`: a regex over pronouns, "that X", "this way", "otherwise", `then `... It only
**sets aside** sentences for measurement (`measure.py` reports them apart); it decides nothing in the compiler, which
asks `Refs.hs` for every sentence.

The **lexicon** (`generated/lexicon.json`) is read from the corpus, in two tiers on purpose: types, supertypes, subtypes
(including token-only ones) and keyword names come from the structured fields of every in-scope card (closed lists, not
rules text); keyword classes, counter kinds, plurals and symbols come from the *text of the work side only* (since
2026-12-14, merge step 3: before, work and dev; dev is seen as numbers only, so its text must not shape the grammar). `gf_lexicon.py` turns it into GF (`generated/gf/Lexicon.gf`, `LexiconEng.gf`: one function per type,
subtype, counter, symbol, keyword by argument shape, keyword action) and into `generated/Names.hs`, the set of names the
typed IR accepts (`fragarach.ir.names`). Keyword shapes (none, cost, number, number+cost, dash) are counted from units
and a shape needs three sightings.

### The grammar {#fragarach.grammar}

Status: **Designed**, 2026-12-14. Today `grammar/` (1,880 lines hand written).

Grammatical Framework, abstract plus one concrete (English): `Cats` (lexical classes), `Oracle` (the abstract syntax,
about 770 lines: units, abilities, statements, clauses, deeds and actions, events and triggers, conditions, objects,
kinds, amounts, players, zones, mana, keywords, tokens, costs, limits...), `OracleEng` (the wording, ~1,040 lines),
`ResEng` (English morphology: number, agreement, verb forms, the `Final` param for a sentence that ends in a quoted
ability). The start category is `Unit`.

Rules of the grammar:

- A function stands for a **meaning**; its wording is in the concrete syntax. Nothing is recursive through a name, a loop
  or a fixpoint: a tree is finite, which is why every later pass is total.
- Composition first: a rule that combines known words wins more than a new function. "Before adding a phrase, ask what it
  freezes."
- In a `variants` (`|`) the **first** wording is canonical (used to render); the others only parse, so they parse but do
  not round-trip. This is how Oracle's alternative phrasings are accepted while one is said back.
- Idioms (`Idiom...`) are whole-sentence functions, listed and counted (`app/Passes.hs` names them).

Traps, each learned the hard way (they are why these lines are in the file):

- **Never pass `-optimize-pgf`**: the C runtime then rejects most covered sentences, silently.
- **`variants {}` anywhere in a linearization kills the whole function**, silently. An alternative inside a table over
  verb forms multiplies once per form and makes parsing several times slower: put alternatives outside the table.
- A tree the grammar has no words for linearizes to an **empty text**, not an error: never count empty as said.
- An argument that contributes no words leaves a hole `?` in the tree: give it a field that may be empty. (`measure.py`
  counts `trees_with_holes`: a tree with `?` lost an argument.)
- A GF compile that suddenly gets slow means a linearization type grew too large: shrink it.

Build (`bin/build-grammar` today): `gf -make` with `--path=grammar:generated/gf` writes `build/gf/Oracle.pgf` (binary
grammar, loaded by the Python `pgf` runtime), then the Haskell abstract syntax (`build/haskell/Oracle.hs`), then the
*canonical* grammar (each function's rule with helpers expanded), used by `grammar_diff.py`.

### Parsing {#fragarach.grammar.parse}

Status: **Designed**, 2026-12-14. Today `harness/measure.py`, `parse_worker.py`, `grammar_diff.py`.

`measure.py` is both the parser driver and a measurement. For every distinct unit text it asks the `OracleEng`
linearization to parse (the `pgf` C runtime, at most `CAP = 200` distinct trees), linearizes each tree back, and records:
the number of parses, whether some / every parse renders the input, the chosen tree, its rendering, the seconds.

- **Which tree is used.** The first tree whose linearization equals the input; if none does, the first tree. So a tree
  can be used that does not round-trip (counts of "parsed" and "round trip" are separate), and an ambiguous sentence is
  resolved by parser order, not by meaning. fragarach's own architecture draft wanted round-trip acceptance and an
  ambiguity hole (its invariants 4 and 6); the code does neither. **Ambiguity outcome** (decided by the owner
  2026-12-14; recorded since merge step 3): `analyse` also returns the other trees that render the input; `measure_*.json`
  counts them (`ambiguous`, `ambiguous_share_of_round_trip` in every rate group) and the work side writes
  `build/ambiguous_work.tsv` (text, uses, the tree used, then the other readings). Not built yet: flagging the draft
  (the `flagged` tier, `fragarach.tiers`, merge step 6) with the readings named.
- **Cost.** Parsing runs in `WORKERS` processes (`parse_worker.py`), each limited to 2 GB of address space on Linux. A
  sentence that needs more makes the process die; it counts as **too costly** (and as not parsed) only if it was the
  process's first sentence, otherwise a fresh process takes it first. macOS refuses `RLIMIT_AS`, so there nothing is too
  costly and a few sentences that fail on Linux parse: counts differ by platform. The pinned machine is macOS arm64.
- **Cache.** `build/parsed.jsonl` keeps results keyed by the grammar's hash and the parsing code's hash. With
  `PARSE=changed`, `grammar_diff.py` compares the canonical grammars rule by rule and re-parses only sentences whose old
  tree uses a changed function or that contain a word a changed rule can write; a chain of changed wrappers up to the start
  category forces everything. `run.sh` (the full run) always parses everything. The held-out side never reads or writes it.

### References {#fragarach.refs}

Status: **Designed**, 2026-12-14. Today `src/Refs/Refs.hs` (423 lines).

"It", "that creature", "that much", "if you do" parse to unresolved leaves (the `leaves` and `actions` lists of
`Elab.hs`). `Refs.hs` binds them against the phrases said before, over the units of one face, **never guessing**:

1. Candidates are the phrases before the reference, first in its own sentence, then the earlier sentences of the ability
   (a mode also sees its head), nearest first. A quoted ability is a scope of its own.
2. A candidate fits if its **sort** (Object, Player, Offer, Number, Deed), number and kind agree. Rules look at what a
   phrase denotes, never at wording.
3. One fit: `Bound`. Several of which exactly one is from an effect and the rest from a cause (trigger, cost, condition):
   `ByRule`, the effect's. Several otherwise: `Ambiguous`. None: `Unbound`. A search that would cross a sentence that did
   not parse: `Blocked`, because a candidate may be hidden there.

Details that carry meaning: a mention has a role (`Cause`, `Effect`, `Aside`: "it" does not mean an aside; "that creature"
still can); an action named by its result ("destroyed this way", `deeds` table) is a candidate of sort `Deed` only if an
action that can have produced it came before (`ways`, `families`); what is done "instead" cannot use what the replaced
statement would have made (`notMade`); a counter is counted like an object but "it" does not mean it; `linked` names
(the exiled, the chosen type) are set up by *another ability of the card* (linked abilities) and are left to the
core's scope check.

Output: one `Result {outcome, place, reference, found}` per leaf. The `resolve` command (`app/Resolve.hs`) counts them, and with a file
argument writes every decision for reading samples. `Elab` uses only `Bound` and `ByRule`; anything else is a gap
`reference <Outcome>`.

### The core language and elaboration {#fragarach.core}

Status: **Designed**, 2026-12-14. Today `src/Core/`: `Core.hs` (329), `Elab.hs` (964), `Face.hs` (89).

The core is a small program per ability (`Core.hs`). It differs from the parsed tree in six ways: targets are declared
once at the head of the ability; whatever is referred to has a **name** (a `Var` = node path), so "it" is gone; a choice
is a statement saying who, how many, from what; "if you do", "otherwise", "instead", "unless they pay" are branches;
"where x is" comes before the first use of x; durations and times are stated. A program is a finite tree with no
recursion, loop or definition.

| Type | Constructors |
|---|---|
| `Term` | `App head [Term]`, `Num`, `Ref Var`, `Some Var Range Term` (there is one like this), `Every Var Term`, `As Var Term` (name a term), `Ability` (a granted ability) |
| `Form` | `Spell`, `Static`, `Triggered Term`, `Activated [Stmt]` (the cost), `Keyword`, `AsEnters`, `AdditionalCost`, `AlternativeCost`, `Chapter`, `Unread` |
| `Ability_` | `form`, `gate` (only if), `limits`, `targets`, `body`, `modes` |
| `Stmt` | `Act`, `Fact`, `Choose`, `May`, `If`, `EachPlayer`, `Times`, `Lasting`, `Later`, `Replace`, `Let`, `Block` |

`Act`/`Fact` carry a label (their own `Var`) so later statements can name "what was done" (`done`, `destroyedP`...).
`EachPlayer` is "they choose in turn order, then do it at the same time" (the code cites 101.4). Core's `outOfScope`
defines scope: a name is in scope after its definition; what is defined in a branch, a later event or a replacement stays
inside; what is defined under "may" or "each player" is visible after it; other abilities of the card are visible
(linked abilities). `impossible` catches "attached to itself / fights itself", the sign of a wrong reference.

**Faces (`Face.hs`).** `compileFace` joins the units of one face into abilities: the lines of an instant or sorcery are
one spell ability unless a line is not its effect (a static, a modal head, a "rather than" cost); a line of keywords is one
ability per keyword; modes attach to the head before them; what stands below a class level (`becomeLevel`) holds from that
level on (`levels`). Labels in `ruled` ("exhaust", "boast", ...) carry a rule the sentence does not repeat and become a
`rule` limit.

**Elaboration (`Elab.hs`).** A `State` monad over a `Env` (the references, which phrases are referred to, whether
"a creature" is a choice now or just says there is one, who acts, a modal flag, "other than" context). `term` wraps any
phrase something refers to in `As`; `raw` has one case per tree function. A function with no meaning here appends a **gap**
string (`reference Ambiguous`, `two names read as one`, ...) and yields the term `?`. Gaps are the compiler's reasons.

### Unread abilities {#fragarach.core.unread}

Status: **Designed**, 2026-12-14. Today `app/IrFile.hs` (`readOne`).

Every card has an IR. An ability a stage could not read stays in place as `Unread stage [reasons] text`; its neighbours are
read as usual. The **stage** is the first that refused it, and an ability counts once:

| Stage | When |
|---|---|
| `parse` | a sentence did not parse, or it is a frame (class level...) |
| `reference` | a reference is not `Bound`/`ByRule` |
| `compile` | any other gap, "acts on itself", or a name defined nowhere the ability can see |
| `type` | a hole in the typed IR, a type error, "no way back from the IR", or a name the IR does not keep |

Scope is checked after compiling and again after typing, on the abilities kept so far, until nothing changes: an ability
that uses a name defined by an unread one is unread too ("name out of scope"). An unread ability is never said and never
converted. Not built: a hole for one statement in an otherwise-read ability (an ability with one unparsed sentence is
unread whole), and holes that carry the parsed spans and names in scope.

### The typed IR {#fragarach.ir}

Status: **Designed**, 2026-12-14. Today `src/IR/`: `IR.hs` (276), `Typed.hs` (564), `Invertible.hs`, `Prism.hs`,
`Wording.hs`, `Wrongs.hs`; the `types` command (`app/Types.hs`).

A second language, stricter than the core. `IR.hs` is data with types: an `Object` is indexed by a `Place`
(`Permanent | Card | Spell | Anywhere`, a GADT), so "destroy" takes a permanent, "discard" a card, "counter" a spell, and a
player cannot stand where an object belongs. `Thing` is an object of any place, `Player`, `Recipient`, `Kind` (a predicate
over objects), `Number`, `Zone`, `Event`, `Condition`, `Act` (what a player does), `Fact`, `Change`, `Duration`,
`Limit`, `Keyword`, `Stmt`, `Ability`. It holds **meaning, not wording**: one constructor for "+1/+1 for each Elf" and
"+X/+X where X is ...", one comparison for "10 or less life", "power 4 or greater" and "eight or more cards".
Keyword actions stay words (scry, mill); what they do is the engine's business. Names follow the engine's card language
where both agree.

**Holes.** Each sort has a `Gap...` constructor carrying a `Hole {expected, said, lacking, scope}`. A word with no form
becomes a hole in the nearest enclosing sort that has one; the rest of the program is still checked. An ability with a
hole is not a full IR (it is `unread` at stage `type`).

#### Words declared once {#fragarach.ir.words}

Status: **Designed**, 2026-12-14. `Invertible.hs`, `Prism.hs`, `Typed.hs`.

`Args a` is a description that runs both ways: `{arity, fits, to :: [Term] -> Check a, from :: a -> Maybe [Term]}`.
`word "draw" number _Draw` declares the core word `draw`, its argument shapes, and the IR constructor; `to` is the type
checker, `from` the way back. `&` pairs arguments, `as` views through a `Prism`, `inside` descends into a named argument.
Prisms are generated by Template Haskell (`prisms ''Kind` makes `_And`, `_Or`...), after Rendel and Ostermann's invertible
syntax. `Check` is `StateT Env (Either Stop)`: `Env` holds the **sort of every name** (`AnObject (Maybe Place) | APlayer
| ObjectOrPlayer | Other`), place statistics and the list of hole texts; `Stop` is `NoForm` (becomes a hole in the next sort
that has one) or `Wrong` (a type error, stops everything).

Why: two directions declared separately drift apart. Here the law `plain (typed p) = norm p` (and `norm` idempotent) is
checked on every card (`types numbers`, `ir test`) and by `cabal test laws`.

#### Wording merged away {#fragarach.ir.wording}

Status: **Designed**, 2026-12-14. `Wording.hs` (260).

`norm` rewrites a core program so phrases with one meaning have one form (a `Let` of x used once folded into its use;
"gain control" with no end as `lasting noEnd`; "enters tapped with counters" as two facts; ...). **Every line claims two
phrases mean the same, and no test can see a wrong one**, so the file is the only place that merges phrases, and a line
that is not sure does not belong in it. `wordings` reads the same equations right to left for the way back to English,
keeping only those whose normal form is the term, so a wrong line there can miss a phrase but never change a meaning.
Compare with printed cards before adding a line.

#### Names of the game {#fragarach.ir.names}

Status: **Designed**, 2026-12-14. `generated/Names.hs`.

A subtype, counter, keyword, keyword action or mana symbol must be in the generated sets (or be a keyword the grammar
writes itself): a misspelt one is refused ("no such word"). The sets come from the same lexicon as the GF words, so the
grammar and the IR cannot disagree on a name.

### IR as text {#fragarach.irfile}

Status: **Designed**, 2026-12-14. Today `src/IR/Sexp.hs` (364), `src/IR/IrCheck.hs`, the `ir` command (`app/IrFile.hs`, 130).

S-expressions for other software; it looks like the engine's card language and is not it. `(card "name" (oracle-id "..")
ability...)`, faces as `(face N ...)`; abilities `spell static triggered activated keyword as-enters additional-cost
alternative-cost chapter unread`; inside an ability, in order: `only-if`, `limit`, `target`, statements, `modes`. Words are
lower-case kebab; names of the game keep their capital; `|so|` quotes a word with other signs; the grammar's disambiguating
suffixes (`powerS`, `destroyedP`) are plain in files (`aliases`).

What is written is the **canonical form** (`plain` of the typed IR), so a meaning has one text. What is read is only a
program in shape; `typed` then checks it, and `IrCheck` also requires every name defined once, before use. The law, tested
on every card: written then read is the same IR.

Commands (`fragarach ir`): `write` (cards with a full IR), `read` (every card, `unread`
for the rest, counts by stage on stderr), `check`, `test` (the round-trip law, numbers only), `engine HEADERS`
(`fragarach.engine`). `oracle read < CARDS` and `oracle say [TYPES] < IR` are the entries for other software: Scryfall
objects to an IR file, an IR file back to the grammar's words.

### Saying it back {#fragarach.say}

Status: **Designed**, 2026-12-14. Today `src/Say/`: `Back.hs` (685), `Mutate.hs` (127), `Par.hs`; the `say` command (`app/Say.hs`, 262);
`harness/circle.py`, `harness/lost.py`.

`Back.hs` goes from a core program to English by **searching the grammar**: to say a term as a phrase of a category,
try the functions of that category whose meaning has the term's head (`heads` keyed by category, head, argument count,
built from the PGF's function types), say the arguments in turn, and try the term's other wordings (`wordings`). Names
become phrases at first mention and references after it. The search may propose nonsense; the caller compiles every
proposal again and **keeps the first that gives back the same IR**. Nothing in Back needs to be trusted. This is
the "circle": English, IR, English, IR.

`fragarach say` modes: the circle on one ability in N; `again` (compile the sentences `circle.py` parsed
anew and compare the IR); `gen` (the generator, below); `cards` (everything known per card, for the tracker); `why`
(the nearest failed attempt); `ir` (an IR file back to English: an ability a line, `;` for what has no sentence).
Phase times print to stderr; the search runs on every core (`Par.forceAll`; lazy file reading is forced first because
threads would contend for the handle).

**The generator** (`Mutate.hs`, `say gen`): programs no card contains, made by moving a closed subterm (defines and uses
no name) from one slot to another of the same inferred sort; `typed` refuses what does not fit; each must be said and
read back. It tests whether words *combine* (a slot that takes "2" should take "the number of Elves"). A conjunction moves
whole; its parts are not entered. Judge a fold by the new cells of its sort against the control.

**Wording measure** (`wording.py`, work only): is what `say` renders the wording Oracle prints for that IR? Reports numbers
and 40 random unseen renderings to read.

For the tiers (`fragarach.tiers`) the saying-back is what makes a draft reviewable: the English the IR says, beside the
Oracle text, with differing meaning-carrying words marked (`lost.py` finds what the IR dropped).

### The engine backend {#fragarach.engine}

Status: **Designed**, 2026-12-14. Built 2026-12-14 (merge step 4): `Engine.hs` (1,543 lines) split by pure moves into
`src/Engine.hs` (the card) and `src/Engine/`; the `convert` command (`app/Convert.hs`). The design asked for a split by
the card language's ten families (`language.ir.families`); the file's recursion allows six modules without `.hs-boot`
files, below.

`convert oid layout [(Header, [Ability])] :: Either String Sx` writes one card. A `Header` is what is printed besides the
text (name, mana cost, supertypes, types, subtypes, P/T, loyalty, colour indicator): an 11-column TSV
(`harness/convert.py` makes it from the bulk file). Layouts written: normal, split, transform, modal_dfc, adventure,
prepare; anything else is refused (`layout X`). **One case per construct; what has no case is refused with its name
(`no "object" t`): nothing is approximated.**

State: `E` carries what the language needs to know while writing, not what the IR says: which names are used at all
(`names`, the `v1` numbering), names that stand for a sub-expression, names that are amounts, bindings that have changed
zones since they were named (`gone`: a moved object is written as its new self, the zone-change rule 400.7), where the
cards of a binding are (`zones`), what was chosen from among them (`taken`), x, whether a search is open, "was it done"
(`done_`), what the mana may be spent on (`only_`), what this card exiles (`linked`), and context flags (`resolving`,
`delayed_`, `together`).

The modules, each importing the ones before it:

| Module | Lines | Holds |
|---|---|---|
| `Engine.Base` | 103 | the headers file, `Sx` and `render`, the refusal `C` (`no`, `headOf`), the state `E` |
| `Engine.Term` | 525 | objects and players (`object`, `players`, `set`, `moving`), predicates (`pred1`), numbers and conditions, events (a trigger): one recursive group, since an object is described by predicates that count objects and name events |
| `Engine.Cost` | 103 | costs |
| `Engine.Keyword` | 53 | keywords, protection |
| `Engine.Statement` | 655 | granted abilities, lasting changes and durations, statements (`run`, `stmt_`, `act`: the largest case), abilities (`ability_`), static abilities: one recursive group, since an ability holds statements that grant abilities |
| `Engine` | 203 | `tidy` (inline simple forms), the card (`convert`, `convertTagged`, `printedFace`); exports `Header (..)`, `headers`, `convert`, `convertTagged`, `render` |

Finer modules along the families would need `.hs-boot` files to cut the two recursive groups. `printedFace` adds the mana cost, supertypes, types, subtypes, colours, `pt`
(a `*` is `0` because the engine applies the ability over a base of 0, the rule for characteristic-defining abilities),
loyalty, the additional cost into the spell, overload, and the `(paradigm)` / `(cipher)` / `:entwine` marks.

**Same card from the text and from a file.** `Convert.hs` (units to cards) converts `canonical a`: `plain` of the typed
IR when it has no hole, else `norm a` (a word the IR lacks may still have an engine form). `ir engine` converts the IR
file. The two must give the same card (measured at 15,272 of 15,272 work cards on 2026-12-11); the law lives in the
harness comparison.

**Output protocol.** For each card: a line `>> OID<TAB>ok` or `>> OID<TAB><reason of the refusal>`, then the card
(`render`: S-expression, flat when up to 100 characters (`Engine/Base.hs`, `render`), else broken). Refusal reasons are the backend's gap names.

#### Independence {#fragarach.engine.independence}

Status: **Designed**, 2026-12-14.

The core was designed from Oracle text without tcgengine; the backend was built by reading our language reference and our
work cards, with one case per construct, and its fixes were found by diffing against our work cards. So an agreement on
*meaning* is evidence (two independent readings) and an agreement on *notation* is not (copied). The merge keeps the
distinction: notation follows our conventions (`language.tools.fmt`, `tcg fmt` runs on drafts, which the old repository was
forbidden to do); a meaning difference is judged by the CR and the rulings.

### Drafts and tiers {#fragarach.tiers}

Status: **Designed**, 2026-12-14 (owner's decisions, "The authoring pipeline"). **Built** 2026-12-18 (below), but for the
fallback and guess markers.

A **draft** is `target/fragarach/drafts/<slug>--<oracle_id>.card`, formatted by `tcg fmt`, with: its tier, its IR, the IR
said back in English beside the Oracle text with differing meaning-carrying words marked, its holes with their sentences,
and any backend fallback or marked guess. Tiers:

- **clean**: accepted by `tcg check`, no fallback or marked guess, the English said back carries the same
  meaning-carrying words as the Oracle text.
- **flagged**: accepted, with a fallback, a guess or lost words; review on the flagged sentences.
- **refused**: a hole or a refusal; written as now, or a gap row. Refusal reasons map to rows of `cards/gaps.tsv`
  (fragarach reports 325 distinct reasons, the largest covering 64 cards; the table is deliverable 3 of its reply).

Not built: the "fallback" and "guess" markers (no backend case makes a guess today; an audit of `Engine` and `Engine.*` for defaults
is open), the English-with-marks page. The authoring side of all this is `authoring.*`.

**Built 2026-12-18** (merge step 6; the owner's decisions of that day, `docs/MASTER_PLAN.md`): `tcg fragarach draft OID...`
(`bin/draft`, `harness/draft.py`), from the build of the last `measure`. The draft is comments in the card, not a page:

    ;; drafted-by fragarach@COMMIT tier TIER        (COMMIT: the last commit of fragarach/, `+` if its sources differ)
    (card ...
      ; <the Oracle line of an ability>
      ;= <the English its IR says back, plain: numbers as words, symbols and P/T joined>
      ; TODO check: <said back with other meaning-carrying words | N sentences with more than one reading | nothing said back>
      (form ...))

- *Placing*: `convertTagged` (`Engine.hs`) is `convert` with, for each written form, its path in the card and the abilities
  it came from (`convert --tags` prints them as `;@ PATH FACE/ABILITY,...` lines); plain `convert` is unchanged
  (byte-identical on all 21,854 work cards of the pinned run). An additional cost written into the spell shares its form.
- *Tier*: refused when `say cards` reports a core gap (not parsed, a reference not resolved, ...), the backend refuses, or
  `tcg check` rejects the draft (no file is written: the template draft stays, `scripts/batch-packets.py`); flagged when an
  ability is said back with another set of meaning-carrying words (`lost.meaning`), a sentence has another reading
  (`ambiguous_work.tsv`), or an ability is said back by nothing; clean otherwise.
- *Gaps*: `fragarach/gap-map.tsv` maps each refusal reason to a row of `cards/gaps.tsv`, `NEW:kind/name`, `fragarach` (our
  language says it; fragarach lacks the case) or `mixed` (the note names each card's row); `draft` prints any reason
  without a row. Filled 2026-12-18 for the 114 backend reasons of the top 7,500 and the core reasons: 75 `fragarach`, 33 a
  row, 6 `mixed`, none new.
- *Output*: `drafts/index.tsv` (oid, name, tier, reasons or flags, gap rows, file).

## Measurement {#fragarach.measure}

Status: **Designed**, 2026-12-14. Today `harness/measure.py`, `convert.py`, `gates.py`, `inputs/manifest.json`.

### The split {#fragarach.measure.split}

Status: **Designed**, 2026-12-14 (D4, and "Keep the salts and rules"). **Retired** 2026-12-18 (below).

Cards are divided so grammar work cannot fit what it is measured on:

| Part | Rule | Who may read it |
|---|---|---|
| held-out | `int(sha256(salt + ":" + oracle_id)) mod 100 < 20` (salt `fragarach-genesis-...`) | nobody; numbers for finished versions only (`measure.py heldout`) |
| dev | of the rest, the same rule with the second salt and 15 | numbers only; every tool prints counts, no text |
| work | the remaining | grammar work reads it |

Built 2026-12-14 (merge step 3): `fragarach/split.json` holds the two salts and rules, and the pinned bulk file (path,
sha256, Scryfall `oracle_cards` of 2026-11-30, 32,495 cards, 6,469 held out). `common.side(oracle_id)` applies the rules;
the old table `inputs/split.tsv` matched it on all 32,495 rows and is dropped. The input is our corpus
(`common.bulk()` reads `scryfall_bulk.cached_path('oracle_cards')`, never fetching; `common.in_scope` is
`corpus.in_scope`, our scope, `cards.corpus`), or with `FRAGARACH_INPUT=pinned` the pinned file, checked by its sha256.
On the pinned file our scope and fragarach's old one (`legalities.vintage` legal or restricted) select the same 32,495
cards. Pending: a gate test that pins the counts on the pinned file (step 5).

**The split is not redrawn** (owner, 2026-12-14): the rule is the split, so a card new to the corpus falls on its side by
the same salts and no card ever changes side. The final held-out measurement (D4) is taken on the split as drawn, over the
pinned bulk file (`FRAGARACH_INPUT=pinned`), and the split is then retired; after that the scope change moves no blind
number.

Blindness is mechanical, not honour: the pinned input is checked by its sha256; every dev/held-out
script prints numbers; `harness/convert.py` deletes the dev drafts and headers after counting; `tracker/build.py` writes
work cards only. **Subtlety to keep in mind**: the lexicon is read from the text of work *and* dev (`train`), and from the
structured fields of all three; held-out text never enters it. **Decided** (owner, 2026-12-14): before the final
held-out measurement the lexicon is rebuilt from the work set's text only, so dev is blind as it claims. D4 retires the split after one final held-out measurement,
and from then fragarach is measured by what the pipeline finds wrong in its drafts, batch by batch (`authoring.*`).

**Retired 2026-12-18** (D4; the owner's choice of how, 2026-12-18). The final held-out measurement was taken on the
pinned input at f12dcad6 (`run.sh --final`): in-scope sentences parsed 86.1% held-out, 86.3% dev, 87.8% work; round trip
83.0%, 83.3%, 84.4% (`docs/reports/2026-12-18-fragarach-final-heldout.md`). Since then **every card is work**:
`prepare.py` writes `build/work.jsonl` only, `measure.py`, `convert.py`, `gates.py`, `bin/gates` and `run.sh` have one
side, the lexicon reads every card's text, and `common.side` is gone. `split.json` stays, marked `retired`, as the record
of the split the measurement ran on; the blindness rules above describe that record, not the code.

### What is measured, and how {#fragarach.measure.numbers}

Status: **Designed**, 2026-12-14.

Each step of the chain has a number, on work and dev (held-out: parse only): sentences parsed; round trip (a parse renders
the input); cards with every sentence parsed; cards compiled (no gap); abilities and cards with a full typed IR; the
IR file read back as the same IR (`ir test`); circle (said in English and parsed again to the same IR); the generator by
sort; the wording measure; written for the engine; accepted by `tcg check`. They are written to `results/*.tsv|json`
today and will go to `target/fragarach/`; **a number goes into a report with its command**, and the files are not
committed. This document restates none of them.

**Precision against us** (`convert.py`): for the draft cards `tcg check` accepts *and* for which we already have a card
that `tcg check` also accepts, compare `tcg ir --normal` of both (oracle id and the `hidden:` hint removed), string
equality. Precision is the share that agree. Anything else counts as different, equivalent forms included (a `let`
against the same value read in place, an extra `may`, abilities in another order), so precision is a lower bound on
meaning agreement. The disagreements are judged: equivalent, fragarach wrong, or ours wrong (`authoring.*`, and the
agreement ratchet, `verification.*`).

### The loop {#fragarach.measure.loop}

Status: **Designed**, 2026-12-14. Today `bin/gates`, `harness/gates.py`; `run.sh` is the full run.

A grammar or core change is a *step*: `save NAME` keeps the IR of every work and dev card, the results and the
generator's cells; `run` (about a minute: work only, only the sentences `grammar_diff.py` says the change can affect, only
their cards, or all if the Haskell changed since the snapshot; the generator on one cell in 25) then `check` prints PASS or
FAIL per gate: no card changes or loses its IR; counts that must not fall (cards compiled, same IR, abilities without a
hole...) and must not rise (another IR, types do not fit); the generator by sort on cells both runs sampled. Before a
commit: `run full` (every sentence, work and dev, circle and wording; writes results) then `check` again.
`PARSE=changed` makes results marked *derived* until a full run replaces them.

The laws (`cabal test laws`, `Laws.hs`) need no card data and run anywhere: programs wrong on purpose (`Wrongs.hs`) are
never accepted; fixture IR files read, checked, written and read again are identical; files damaged on purpose
(a lost bracket, an unknown word, a name defined twice, a permanent where a spell belongs, a misspelt subtype...) are
refused, each for its own reason. A law added must be seen to fail once.

## The toolchain {#fragarach.toolchain}

Status: **Designed**, 2026-12-14 (D3 and "bootstrap.sh, env.sh, toolchain.json: adapt").

Pinned in `toolchain.json` (will be `fragarach/toolchain.json`): GF 3.12.0 (binary package, sha256 per platform) plus the
`gf-core` release-3.12 source (for the Haskell `pgf` package 3.11.0); ghcup 0.2.7.1 with GHC 9.6.7 and cabal 3.16.1.0
(HLS 2.14.0.0, editor only, skippable); Hackage index state `2026-11-30T00:00:00Z`; Python 3.14.10 by `uv` 0.13.7 with
the `pgf` 1.1 package. Platforms: macOS arm64 (the committed results) and Linux x86_64 (same grammar file and results,
except `fragarach.grammar.parse`). `cabal.project.freeze` locks Haskell packages; `uv.lock` Python.

`env.sh` is the one place that says where things live, and everything is **inside the tree, nothing in `$HOME`**:
`GHCUP_INSTALL_BASE_PREFIX` and `CABAL_DIR` under `.toolchain/`, `UV_*` pointing there with `UV_PYTHON_PREFERENCE=only-managed`,
`PYTHONHASHSEED=0`, `PYTHONPYCACHEPREFIX` under the build directory, `GF_HOME` into the unpacked package (not installed:
`bin/gf` sets `DYLD_LIBRARY_PATH` / `LD_LIBRARY_PATH`), `WORKERS` (default 12). Every script sources it; to use `cabal` or
`uv` by hand, source it and pass `--builddir`. The bootstrap verifies each download's sha256, expands the GF package
(`pkgutil` on macOS, `ar` + `tar` on Linux), installs the compilers, runs `cabal update`, `uv sync --locked`, and checks
`import pgf`. It needs from the system `curl tar cc make` (and on Linux `ar zstd`, gmp, ncurses). The bulk card file is not
downloaded by it.

Built 2026-12-14 (merge step 2): `.toolchain/` is at the top of this repository, the venv inside it (`venv/`,
`UV_PROJECT_ENVIRONMENT`), and `tcg fragarach setup` runs the bootstrap (a fresh install without HLS: 3.8 GB, about
3 minutes, then about 6 minutes to build the Haskell dependencies on the first `build`). Will change: the build products
moved to `target/fragarach/build` and `target/fragarach/results` (step 3; `env.sh` sets `BUILD` and `RESULTS`,
`harness/common.py` the same for Python, `fragarach.cabal` reads the generated Haskell from there); the `duckdb` Python package is dropped (`tcg query` uses the DuckDB
binary, D8). Built 2026-12-18 (merge step 5): the new-machine setup (`tools.machine`) lists the toolchain as optional,
the way the XMage clone is, and the bulk files `measure` needs (`scripts/corpus.py`, once).

## The entry and the harness {#fragarach.entry}

Status: **Designed**, 2026-12-14 (D3, D7, D9). Built: `tcg fragarach setup | build | measure | draft`
(`crates/tcg-cli/src/fragarach.rs`), which run `bootstrap.sh`, `bin/build-grammar` and `bin/build-passes`, `run.sh`,
and `bin/draft` (`fragarach.tiers`);
`bin/laws` runs the laws alone, and the commit gate runs the two builds and it (`verification.gate`, merge step 5).
`bin/hls` is the Haskell Language Server of the agent's LSP tool (`tools.agent.lsp`).

One entry: `tcg fragarach setup | build | draft | measure | say`, which runs the Haskell binary and the Python harness. It
replaces `run.sh`, `bin/*`, `bin/gates`, `harness/gates.py` (the gate loop becomes `measure`; its checks move into the
gate step, D5). `tcg query` (D8) replaces `bin/q` and `harness/q.py`.

| Script (today) | Does | Fate |
|---|---|---|
| `oracle_text.py`, `lexicon.py`, `gf_lexicon.py`, `prepare.py`, `patterns.py` | normalization, lexicon, GF lexicon, unit records | keep, adapt |
| `measure.py`, `parse_worker.py`, `grammar_diff.py`, `grammar_stats.py`, `wording.py` | parsing and measurement | keep, adapt |
| `convert.py` | headers, run the backend, `tcg check`, `tcg ir --normal`, precision | keep, adapt (tcg path from the workspace, not `../tcgengine`) |
| `references.py`, `census.py` | sizing of reference classes, clause census | keep, adapt; census is a prototype |
| `common.py` | bulk reading and scope | **drop**: `scripts/corpus.py` |
| `split.py` | writes `split.tsv`, refuses to change it | **drop** the table, keep the rule |
| `review_sheet.py`, `tracker/` | a page per card: image, text, IR in each form, what is wrong | keep (D7) at `fragarach/tracker/` |
| `q.py`, `bin/q` | SQL over TSVs | **drop** (D7), `tcg query` |
| `vendor/tcgengine/`, `analysis/`, `results/` | copies of our scripts; one session's throwaways; committed numbers | **drop** (D9 for the copies: each of fragarach's scripts is compared with ours in step 3 and either replaces ours, is replaced by ours, or is kept because it does something ours does not; recorded in the step's report) |

The **tracker** reads the pinned bulk file, `say cards` facts, the backend's output and `tcg ir --normal` of each accepted
card, for work cards only, and writes a page whose rows load their programs lazily; it opens without a server. Images are loaded
by the viewer's browser from Scryfall's image URLs when it is open; the tool itself makes no request.

The **CI workflow** (`.github/workflows/build.yml`) installs the toolchain on a clean Ubuntu runner, builds the grammar,
checks that the committed measurement belongs to this grammar (the grammar's sha in `measure_dev.json`), builds the passes
and runs `cabal test laws`. It has no card data and measures nothing. It is kept (D7), adapted to this repository; the
"measurement belongs to this grammar" step goes with `results/`.

## What is dropped, and why {#fragarach.dropped}

Status: **Designed**, 2026-12-14.

| Dropped | Why |
|---|---|
| `bin/q`, `harness/q.py` | their job is `tcg query` over all the project's data, not only fragarach's TSVs (D7, D8) |
| `inputs/split.tsv` | 32,500 lines that restate a hash rule; the rule stays |
| `vendor/tcgengine/` | copies of our own scripts |
| `analysis/` (4,900 lines) | one session's throwaway scripts; what they found is in its reports |
| `results/` in git | regenerated into `target/fragarach/`; numbers go into reports with the command |
| `bin/gates`, `harness/gates.py`, `run.sh`, `bootstrap.sh`, `env.sh` | replaced by the one entry (`fragarach.entry`) |
| the `duckdb` Python package | `tcg query` uses the binary |
| its reports, `GENESIS.md`, `docs/design/plan.md`, the reply | records: `docs/archive/fragarach/`; open items go to `docs/MASTER_PLAN.md` and `docs/ROADMAP.md` |
| its prose docs (`theory`, `arch`, `overview`, `ir-format`, `design/algebra`) | merged into this folder; their research framing (claims C1-C5, the nine open questions, the phases) is history, since the typed IR and the engine backend replaced "the card language is the abstract syntax" |

An explicit decision recorded in fragarach's `CLAUDE.md`: the engine's card language is **not** the abstract syntax; the
typed IR is designed here ("where the documents call the engine's card language the abstract syntax, they are overridden").

## The merge {#fragarach.merge}

Status: **Designed**, 2026-12-14 ("Order of work", each a commit through the gate). The steps: baseline at the source
(run its full gates on `7575e55`, keep the hashes of its outputs on the pinned input); move unchanged; rewire the inputs
(identical on the pinned input, then switch to our corpus and report what moved); restructure by pure moves (identical
outputs); tooling and docs (hook, skills, `code-map.py`, the gate step skipped loudly without the toolchain, time target
under 30 s); into the pipeline (drafts in packets, `drafted-by` field on verification rows, D6; refusals mapped to gap
rows); judge the ≈490 disagreements; a trial batch; archive the old repository. fragarach is **frozen at one commit**
during steps 1-4. This file's job in that order is to be the contract the pure moves are checked against: a module split
may not change an output byte.

## Traps {#fragarach.traps}

Status: **Designed**, 2026-12-14. Collected from the code and its `CLAUDE.md`.

- Counts depend on platform (parse cost limit, `fragarach.grammar.parse`) and on the grammar build; compare only across
  the same pinned input and platform.
- `PARSE=changed` results are marked derived and are never a baseline; only a full run is.
- "Compiled" does not mean correct; "accepted" (by `tcg check`) does not mean correct; "different" does not mean wrong.
  Read random cards of each, and sample randomly when citing instances.
- A name (`Var`) is a node path: moving a phrase in the grammar changes names everywhere (`naming` numbers only what is
  used, in definition order, so printed `$1` forms are stable across such moves; paths are not).
- `Wording.hs` and the grammar's idioms are the two places a plausible-looking line can lose meaning unseen.
- `convert.py` runs `tcg` in batches of 400 and reads one line per file; a file that fails prints an error line instead,
  and a mismatch in line count aborts. Never run it with `tcg fmt`, `set`, `bundle`, `fired`, `xmage` or `verify` on the old
  layout: they write in the engine's folder (after the merge `tcg fmt` on drafts is allowed; writing into `cards/` is not).
- Held-out text must never reach a log: `measure.py heldout` writes numbers only.
