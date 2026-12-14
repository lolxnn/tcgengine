# The IR and the compiler {#language.ir-and-compiler}

Status: **Built**. Files: `crates/tcg-ir/src/` (the IR), `crates/tcg-lang/src/` (reader and compiler). Written from the
code, 2026-12-14.

A card is a text file of S-expressions. `tcg-lang` reads it, expands the few card-level sugars, and compiles it to a
`CardDef` of `tcg-ir`, refusing every card in which any part could silently mean something other than its text. The kernel
(`engine.*`) interprets the `CardDef`; it knows the rules and no card. This file covers the format, the IR, and the
compiler with its checks. The prelude, macros, normal form, hashes, language server and formatter are in
`language/prelude-and-tools.md` (`language.prelude.*`, `language.normal.*`, `language.tools.*`). What each form means,
option by option, is `docs/language-reference.md` (generated; never restated here).

| Crate | Role | Constraint |
|---|---|---|
| `tcg-ir` | The data: `CardDef`, `Ability`, `Program`, `Stmt`, `Expr`, `Pred`, `Mod`, `Rule`, `EventPattern`, `Cost` | `no_std`, `forbid(unsafe_code)`: the kernel and the web build use it unchanged |
| `tcg-lang` | `read` (text to `Sx`), `compile_card`, `compile_source`, `Prelude`, the formatter | std; no game state, only forms to data |

## The card file {#language.ir.card-file}

Status: **Built**. `cards/oracle/*.card`; `crates/tcg-lang/src/compile/mod.rs` (`compile_card_inner`).

One file per Oracle card, named `<slug>--<oracle_id>.card`. The file holds one `(card "Name" FIELD… ABILITY…)` form
(a file may hold several; each compiles on its own). Everything after the name is a *field* or an *ability*, in any
order; the order of ability forms is the order of `CardDef.abilities`.

```
(card "Delver of Secrets"
  (oracle-id "edd531b9-f615-4399-8c8c-1c5e18c4acbf")
  (cost {U})  (types creature)  (subtypes human wizard)  (pt 1 1)
  ; At the beginning of your upkeep, look at the top card of your library. ...
  (triggered (step-begins upkeep :of you) (let top (top-of-library you 1)) ...)
  (back-face "Insectile Aberration" (types creature) (colors blue) (pt 3 2) (keyword flying)))
```

| Group | Forms | Becomes |
|---|---|---|
| Identity | `oracle-id` | `CardDef.oracle_id` (no rules meaning) |
| Characteristics | `cost`, `supertypes`, `types`, `subtypes`, `colors`, `pt`, `loyalty` | the scalar fields of `CardDef` |
| Abilities | `spell`, `activated`, `triggered`, `static`, `keyword`, `enchant`, `loyalty-ability`, `opening-hand`, `additional-cost`, `flashback`, `hidden` | `Vec<Ability>` |
| Other faces | `back-face` (+ `layout modal-dfc`), `half`, `adventure`, `prototype`, `bestow`, `prepare-spell` | the nested `CardDef`s of the same names |

Conventions the compiler enforces or the tools rely on:

- **The Oracle sentence leads its code.** Each ability is preceded by a `;` comment holding the Oracle sentence it says.
  The reader keeps comments and the formatter attaches each to the form after it (`Owner::Leads`). The compiler ignores
  them; the language server answers "how is this sentence said?" from them (`language.tools.*`).
- **No cost is not `{0}`.** A card without `(cost …)` has `mana_cost: None` (202.1b).
- **A face is written like a card.** `back-face`, `half`, `adventure`, `prepare-spell` are compiled by rewriting their
  head to `card` and recursing, so a face has every field and ability a card has.
- **A card has one `additional-cost`, one `opening-hand`, one `enchant`.** A second is refused (it would be read in
  place of the first or not at all). An instant or sorcery writes its additional cost in its `spell` header, a permanent
  as a field; writing both is refused.
- **`hidden NAME ABILITY`** is an ability the card does not have until one of its own effects grants it
  (`grant-own NAME`): copy exceptions, "it gains …". It is compiled as `Ability::Hidden`. An `enchant` is never hidden.
- **`prototype`, `bestow`** are whole abilities: they build the alternative `CardDef` (`CardDef.prototype`,
  `CardDef.bestow`) from the card as compiled, so the other abilities stay in the same places (719.5, 702.103b). No
  `(keyword prototype)` is written.
- **Split cards** (`half` twice) get the combined characteristics (709.4): name `A // B`, summed cost, every type and
  non-spell ability. Cast as one half (709.3).

## The IR: `CardDef` and its families {#language.ir.carddef}

Status: **Built**. `crates/tcg-ir/src/lib.rs`, `crates/tcg-ir/src/prog/`.

`CardDef` is plain data: name, oracle id, `Option<ManaCost>`, supertypes/types/subtypes (sorted, deduplicated,
subtypes lowercase by `normalize`), power/toughness/loyalty, colors (an indicator or a token's stated colors; the
pseudo-color `COLORLESS` means "stated colorless", used by devoid), `abilities`, and the optional alternative
definitions `back`, `adventure`, `prototype`, `bestow` (with its cost), `prepare`, `halves`, flag `modal`. `ManaCost`
keeps every symbol kind apart (generic, colored, X, Phyrexian, hybrid pairs, `{2/c}`, `{C}`, `{S}`) with the rules
for mana value, colors and reduction (118.7) on the type, since both the compiler and the kernel need them.

The IR is organized as **ten families**, the same ten in the IR, the compiler and the kernel's interpreter, and the
chapters of the language reference:

{#language.ir.families}

Status: **Built**. One file in `tcg-ir/src/prog/` per family (card fields are `lib.rs`); one compiler entry point each.

| # | Family | IR (`tcg-ir`) | Compiler entry (`tcg-lang/src/compile/`) | What it is |
|---|---|---|---|---|
| 1 | Card fields | `CardDef` (`lib.rs`) | `compile_card_inner` (`mod.rs`) | characteristics, faces |
| 2 | Abilities | `Ability`, `ActivationOpts`, `TriggerOpts`, `StaticOpts` (`prog/abilities.rs`) | `ability_body` (`abilities.rs`) | spell, activated, triggered, static, keyword, enchant, … |
| 3 | Rules | `Rule`, `ReplaceAction`, `Duration` (`prog/rules.rs`) | `rule` (`rules.rs`) | what a static ability or an `effect` makes: `affect`, `replace`, `prevent`, `forbid`, cost changes, trigger modifiers |
| 4 | Statements | `Stmt`, `Program`, `Header`, `Target` (`prog/statements.rs`) | `stmt`, `program_in` (`statements/`) | targets, choices, control flow, bindings, `effect`, `delayed`, `reflexive` |
| 5 | Verbs | `Verb` and its helpers (`prog/verbs.rs`) | `verb` (`verbs/`) | statements that change the game: move, damage, counters, tokens, mana |
| 6 | Costs | `Cost`, `CostPart` (`prog/costs.rs`) | `cost` (`costs.rs`) | mana plus other parts (tap, sacrifice, discard, pay life, …) |
| 7 | Expressions | `Expr` (`prog/expressions.rs`) | `expr` (`expressions/`) | values: numbers, players, object sets, counts, history |
| 8 | Predicates | `Pred`, `Cmp` (`prog/predicates.rs`) | `pred` (`predicates.rs`) | conditions on one object, with an implicit subject |
| 9 | Modifications | `Mod` (`prog/modifications.rs`) | `modification` (`modifications/`) | what an `affect` changes: characteristics, abilities, permissions |
| 10 | Event patterns | `EventPattern`, `EventKind`, `ZoneSet` (`prog/patterns.rs`) | `pattern` (`patterns.rs`) | what triggers, replacements and counts of events match |

Prelude definitions (verbs, selectors, keywords) are not a family of the IR: they expand to forms of these ten
before compiling (`language.prelude.*`).

How the families nest, which is the whole shape of the IR:

- A **card** holds **abilities**. An ability holds a **program** (spell, activated, triggered), **rules** (static), or a
  keyword name with arguments (`Ability::Keyword(name, Vec<Expr>)`: identity only; the behaviour is the prelude's
  definition or a kernel procedure for the intrinsic keywords).
- A **program** is a header plus a body of **statements**. A statement is control flow, a choice, or a **verb**.
  Verbs, choices and rules read **expressions**; expressions embed **predicates** (`Expr::Objects { pred }`).
- A **rule** (`Affect`, `Replace`, `Forbid`, …) holds **modifications**, **event patterns** and, for `Replace` and
  `Instead`, a nested program. A trigger holds a pattern; an activated ability holds a **cost**.
- `Arc<Program>` is used where the program is created by another (delayed, reflexive, replacement actions, `WhenSpent`):
  it shares the creator's bindings (see `language.ir.bindings`).

The IR is a closed set of enums with data, not a tree of strings: a card is "compiled" exactly when every form has
been matched to a variant. Nothing in the IR names a card.

## Programs, headers, bindings {#language.ir.program}

Status: **Built**. `prog/statements.rs`, `prog/mod.rs`.

`Program { header, body, binds }`.

- **Header**: what is chosen as the object goes on the stack (601.2): `targets: Vec<Target>` (count, divide, "another
  target", total mana value, `among` relations, per-mode), `additional_cost`, `extra_generic`, the mode machinery
  (`modes`, `mode` binding, `modes_any`, up-to, pawprints, spree costs, entwine, "unchosen"), `x_color`, `via` (the named
  alternative cost whose text this is, overload), and `cond` (a delayed trigger's intervening if). Targets live in the
  header, not in the body, because they are chosen before resolution and rechecked at resolution (608.2b).
- **Body**: `Vec<Stmt>`, executed in order at resolution.
- **binds**: the `BindKind` of each slot.

{#language.ir.bindings}

Status: **Built**. `Bind(u16)`, `BindKind` in `prog/mod.rs`.

Names do not exist in the IR. The compiler gives each binding the next slot (`Bind(n)`) in its ability's environment, and
the IR refers to slots only (`Expr::Var(Bind)`). Renaming a variable therefore changes nothing in the IR or its hash.
Each slot has a kind that follows from what produced it, and the kernel reads it to decide how to resolve it later:

| Kind | Produced by | Meaning |
|---|---|---|
| `Live` | targets, choices, selections | an object reference subject to zone-change identity (400.7), read through last-known information after it leaves (608.2h) |
| `Moved` | the objects a verb moved | them in their new zone (400.7j) |
| `Result` | `let`, counts, yes/no, players | a value |

Two reserved slots belong to no program: `Bind::NONE` (a cost part of another rule's alternative or optional cost, paid
as part of a spell's cost: it binds nothing) and `Bind::ALT` (a part of the alternative cost a spell is cast with:
recorded on the spell and read by `Expr::PaidWith`). Without `NONE`, such a part overwrote the spell's own slot (a
discarded Plains became a target; found by XMage).

A binding is visible only to the program that made it and its nested programs, with one deliberate widening: a delayed
or reflexive trigger, and `WhenSpent`, run in a program that shares its creator's bindings (`Arc<Program>`).

## The layers are derived, never authored {#language.ir.layers}

Status: **Built**. `prog/modifications.rs`; `tcg_ir::normal::Layer`.

A `Mod` variant determines its layer (613.1): `Mod::layer()`. The language has no way to write a layer or a timestamp;
the kernel's characteristics pipeline (`engine.*`) orders by the variant. This is why a card cannot get layers wrong, and
why the compiler can refuse a layer modification on a player (it has no characteristics): see
`language.compiler.context`.

## Stable encoding of the IR {#language.ir.canon}

Status: **Built**. `derive(Canon)` (`crates/tcg-derive`), `Debug` impls in `prog/`.

Every IR type derives `Canon`, a stable byte encoding (variants tagged by name, fixed widths) that the card hash and the
corpus version are computed over (`language.normal.*`). Rules for changing the IR:

- **Add a field** to an existing struct with `#[canon(added)]`: it is written only when not its type's `Default`, so
  every card that doesn't use it encodes as before, and its recorded hash stays valid. Never remove the mark.
- **Add a variant** by name; reordering or renaming the Rust items changes nothing (a rename needs
  `#[canon(name = "Old")]`).
- A hand-written `Debug` (`ManaCost`, `ActivationOpts`, `TriggerOpts`, `Header`, `Target`) prints a late field only when
  set, so `tcg ir` output of older cards is unchanged. This text is also read by one compile check
  (`language.compiler.unset-x`): the `Debug` text of IR is an interface, keep it stable.

## How the compiler is organized {#language.compiler.organization}

Status: **Built**. `crates/tcg-lang/src/compile/`.

```
text --read--> Sx tree --desugar--> Sx --compile_card--> CardDef --x_is_set, normalize--> CardDef
```

| Stage | Where | Does |
|---|---|---|
| Read | `reader.rs` | text to `Sx::{Atom, Str, List}` with byte spans; no knowledge of forms |
| Desugar | `compile/mod.rs` `desugar_*` | rewrites three card-level forms to others (`language.compiler.desugar`) |
| Compile | `compile_card` → `compile_card_inner` | fields, then each ability, by family |
| Whole-card checks | `x_is_set`, split/devoid/bestow/prototype assembly, `normalize` | what only the finished card can say |
| Batch | `compile_source` | every `(card …)` of a file; errors are collected per card |

**The reader** (`reader.rs`): atoms (symbols, `:keywords`, integers) and double-quoted strings; a run of `{…}` groups
(`{2}{G}{G}`) is one atom, so mana literals need no syntax of their own. `;` comments run to end of line; with
`read_with_comments` the forms' spans and the comments' spans cover every non-space byte, which is what lets `tcg fmt`
lose nothing. Nesting deeper than 128 is an error, not a stack overflow. `attach` decides each comment's `Owner`
(`Leads` the next form, `Trails` the list it ends, `End`).

**Dispatch by family and subfamily.** Each family has one entry function (the table in `language.ir.families`) that
reads a form's head and matches it. The three large families are split by subfamily into one file each, and the entry
function tries them in order (`const SUBFAMILIES: [fn; N]`, each returns `Ok(None)` for a head not its own):

| Family | Subfamilies, in order |
|---|---|
| Statements (`statements/`) | `bindings`, `choices`, `control`, `effects`; a head none of them knows is a verb |
| Verbs (`verbs/`) | `zones`, `mana`, `faces`, `counters`, `stack`, `tokens`, `damage`, `control`, `designations`, `turn` |
| Expressions (`expressions/`) | `values`, `players`, `objects`, `characteristics`, `history`, `casting`, `votes` (atoms in `mod.rs`) |
| Modifications (`modifications/`) | `copy`, `types`, `abilities`, `pt`, `combat`, `permissions`, `players` |

Abilities, rules, costs, predicates and patterns are one function each. A head nothing matches is `unknown statement
`X``, `unknown expression `X``, `unknown modification `X``: there is no fallback and no default. The order of
`SUBFAMILIES` is also the order of the language reference's sections. Each subfamily file's first `//!` line is
`what it is: Title.`; the text after the colon is the section title in the reference. Subfamily functions open with a
small macro (`verb_kit!`, `expr_kit!`, `mod_kit!`) that defines the argument readers every arm uses (the names are passed
in because a macro's own would be hidden from its arms).

**The compile context `Cx`** carries one ability's compilation: the `names` stack (name, slot, type), `kinds` (becomes
`Program.binds`), `reads` and `written` (for `unread`), the prelude, a counter `fresh` for generated names, a depth
guard (`expansion too deep` at 64), and a set of *position flags* that make context-dependent refusals possible
(`it`, `as_enters`, `together`, `one_of`, `alt_cost`, `target_set`, `yields`, the mode accumulators, …). A new
context-dependent rule is a flag on `Cx`, set around the compilation of the nested form and restored after.

{#language.compiler.types}

Status: **Built**. `enum Ty` in `compile/mod.rs`.

The compiler is typed. Every expression compiles to `(Expr, Ty)` and every use checks its type with `expect`, so
"expected a number, found Objects" is a compile error, not a runtime surprise. Types: `Int`, `Bool`, `Player`,
`Players`, `Object`, `Objects`, `Target`/`Targets` (an object or a player: "any target", 115.4), `Mana`, `Votes`
(701.38), and two used only for keyword parameters, `Pred` and `Cost` (a keyword's predicate or cost argument is compiled
as a value, `Expr::PredLit`/`CostLit`, and read when the keyword's abilities are instantiated). A predicate passed as a
keyword argument may not name `this`, `you` or a bound object or player, since it would be read later as the keyword's
own; a number it reads is fixed as the keyword is given.

Scope is lexical: `Cx::scoped` pushes a region, names bound inside vanish after it, and a later binding shadows an
earlier one (`x` shadows the atom `x`, the announced X). A name that is not bound is `` `a` is not bound``.

## The checks, and the principle behind them {#language.compiler.checks}

Status: **Built**. `compile/mod.rs`, `signature.rs`, `prelude.rs`, and the arms.

**Principle: a card that compiles says what its Oracle text says.** The compiler's job is not to accept as much as it
can. Any part of a card that could be silently dropped, defaulted, or read as something else must instead be refused.
The standing rule "never approximate a card" (`principles`) is enforced here by construction: when the language cannot
say exactly what a card does, the honest result is *no card*, and the gap is recorded, not a close card. The failure
modes this closes are all the same one: the card compiles, passes tests, and plays wrongly. Every check below was added
after such a case (a misspelled option ignored; an X read as 0; a named object never used). The error text usually says
which.

| Check | Refuses | Why it is a silent-meaning risk | Where |
|---|---|---|---|
| Shape | an unknown or misspelled option, an option given twice, too many or too few arguments; "did you mean :x" | the extra argument or option would be dropped and the card would say something else | `signature::check`, language.compiler.signatures |
| Unread option | an option the arm never read | an arm that forgot an option it was given | `Named::finish`: `unknown option :k here` |
| Unread binding | a name bound and never read | the text it stands for does nothing, or the code reads something else in its place | `Cx::unread`, language.compiler.unread |
| Unset X | an `X` nothing sets | the kernel reads an unannounced X as 0 | `x_is_set`, language.compiler.unset-x |
| Types | a value of the wrong type | a count where players are meant | `expect` |
| Context | a form with no effect where it stands | compiles, does nothing | language.compiler.context |
| Prelude parameter never read | a `defverb`/`defselector`/`defkeyword` whose body ignores a parameter | the card's argument is dropped ("each player" taken and ignored) | `prelude::unmentioned`, `language.prelude.*` |
| Totality | recursive prelude definitions; a definition twice | expansion that doesn't end | `Prelude::check_acyclic`, `language.prelude.*` |
| Hygiene leak | a prelude binder name that also appears as a word in a card (a subtype, a counter kind) | hygiene renamed it to `name%N` in the result | `compile_source` (any `%` in a string of the result) |
| Unsupported rule | a counter kind with rules the kernel doesn't implement; `+X/+Y` kinds not of the form sign-number/sign-number | the permanent would take the counter and nothing would happen | `counter_kind_supported` |
| Field multiplicity | a second `additional-cost`/`opening-hand`/`enchant` | one is read, the other ignored | `compile_card_inner` |

Checks run in the order: shape (before the arm), then the arm's own reads and types, then `unread` (end of the ability),
then `x_is_set` (end of the card). The first failure is the result; a card yields at most one error.

### Signatures: every use is checked against its documented shape {#language.compiler.signatures}

Status: **Built**. `signature.rs`; `signatures.rs` is generated.

Each form's `//:` shape line is parsed once into a signature (options with what each takes: a flag, one value, N values,
or "everything up to the next option"; minimum and maximum other arguments; whether its first argument is a name it
binds). Shape grammar, as the doc lines write it:

| Written | Means |
|---|---|
| `WORD` or `(…)` | one argument |
| `WORD…` | any number (no minimum is checked; a missing one is the arm's to catch, what nothing else catches is one too many) |
| `[…]` | optional |
| `a | b` (spaced) | either sequence |
| `top|bottom|N` (unspaced) | one argument, one of the values |
| `:key VALUE` / `:flag` | an option with a value / alone |
| `(cost …)` | a shape of only `…` says nothing yet: unchecked |

`signatures.rs` is a generated table `(family, head, shape)` produced from the doc lines by `scripts/lang-ref.py`, so the
documentation and the check are one text: a form cannot be documented one way and accepted another. Dispatchers call
`signature::check("<family>", form)` before matching; sub-forms an arm reads inline use `signature::shape(form, "...")`
with a shape written at the call. The same table gives `binds_name(head)`: a form whose shape begins with `NAME` binds
that name, which is how macro hygiene knows which names to rename (`language.prelude.*`) and how the formatter and
language server know a form's body (`body_after`, `option_takes_value`, `shape_options`). The parsed table is part of
the corpus version (`language.normal.*`): changing what a form takes changes it; rewording a doc line does not.

### Unread bindings and `_` {#language.compiler.unread}

Status: **Built**. `Cx::bind_name`, `Cx::unread`, `Blank` in `compile/mod.rs`.

Every name the source writes where a form binds one must be read before its ability ends. `Cx::lookup` marks a binding
read; `unread` fails on the first written name never read, with a message that says to write `_` where the form needs a
name or leave an optional name out. Where the name is meaningless to write, `_` binds nothing and is allowed
(`Blank::Allowed`: a pattern's object, a cost part's, `for-each`'s); where a name nobody reads would make the form do
nothing (`let`, `choose`, `target`, an event pattern's player), `_` is refused (`Blank::Refused`): leave the statement
out. Reading `_` is an error. Bindings the compiler makes itself (parameters, modes, shares, `%`-named helpers) are not
checked. A binding read only inside a granted ability counts as read in the scope that captured it
(`ability_captures`).

### X must be set {#language.compiler.unset-x}

Status: **Built**. `x_is_set`, `mentions_x` in `compile/mod.rs`.

The kernel reads an X that nothing announced as 0, so a card that says "X" without a source of X would compile and do
nothing. `x_is_set` computes, from the finished `CardDef`, whether each ability that mentions X (`Expr::X`, an `{X}` in
a mana cost, `ExileX`, `LoyaltyMinusX`) has something that sets it, per 107.3:

| Ability | X is set by |
|---|---|
| Spell | an X in the card's mana cost or other costs (header included), or in the named alternative cost it is cast `:via` |
| Activated | its own cost only (a permanent's X is 0) |
| Triggered | only the enters or cast trigger of the card itself, on a card with X in a cost |
| Static | only an enters replacement or the card's own alternative/optional cost, never a continuous rule |
| Delayed trigger, effect | the program that created it (they are inside its program) |
| Granted (hidden) | itself only |
| Keyword arguments | left to the keyword: the kernel announces its X (kicker, suspend) |

The error names the case ("a spell with no X in its costs") and the remedy (`let` the value the text defines, or put
the X in a cost).

Trap: `mentions_x` reads the `Debug` text of the IR (outside strings, `X` as a word, or a mana cost's `x: N`). It is
the same text the old card hash used; changing the `Debug` of `Expr::X` or `ManaCost` would break it silently.

### Forms with no effect in a context {#language.compiler.context}

Status: **Built**. The arms, with `Cx` position flags.

A form that parses but would do nothing where it stands is refused, with the rule that says why. Representative cases
(not a list to extend by hand: they live in the arms, each with its reason in the message):

| Refused | Because |
|---|---|
| `it` in an `affect` on players | nothing sets it to the player (611.3a) |
| a layer modification (types, colors, abilities, P/T, control, copy) in an `affect` on players | a player has no characteristics (613.1) |
| a players-only rule (`cant-cast`, `skip-step`, …, a fixed list) in an `affect` on objects | on objects it is never read |
| `(verb this …)` inside `as-enters` | `this` is still the card moving; the permanent is a new object (614.12a, 400.7): write `replace … (modify …)` or an `effect` |
| `optional-cost` outside `(static :zone stack (affect this …))` | it is read only from the spell on the stack (601.2b) |
| `copy-enters-with` outside `as-enters` | it happens as the copy enters (707.9e) |
| `:ignore` on rules that don't all affect players | a player pays to ignore an effect on them (116.2d) |
| an activated ability `:zone` library or stack; a static ability in a library | never offered or applied (113.6b) |
| a mana ability with `:sorcery` or `:castable` | its activation doesn't check them (the doc line says "refused at load": the card database, not this compiler; `engine.*`) |
| `tap`, `exert`, `remove-counters` in a spell's additional cost or flashback | it is a spell, not the permanent (107.5) |
| `:from` or `:to` on a pattern that isn't a zone change or cast | they would be ignored |
| `:when` on a replacement, prohibition or count | only triggers and trigger modifiers judge it |
| a hidden `enchant` | what an Aura can enchant is read from the card's own |
| a computed `:among`/`:distinct`/`:same` on a one-target slot | it relates several objects |
| an `each-may` whose body pays | a payment would be made before the others choose (101.4) |

When adding such a rule, set a flag on `Cx` around the nested compile, test it where the arm consumes the form, and put
the rule number and the reason in the message: the message is what the converting agent reads.

## Errors {#language.compiler.errors}

Status: **Built**. `Error { message, span }` in `compile/mod.rs`; `line_col` in `lib.rs`.

An `Error` is a message and a byte `Span` into the source; `line_col(src, offset)` makes it a line and column. The reader
returns `ReadError` (same shape). `compile_source` returns every card's first error (`Vec<Error>`); a good card in the
same file still compiles. Messages follow conventions the converting agent and the language server depend on:

- A usage error repeats the shape: `(target NAME SET [:up-to N | :count N | :any-number] …)`.
- A refusal says **what**, **why** (with a rule number) and **what to write instead**.
- A shape error says `unknown option :x of FORM (did you mean :y?)` or `FORM takes N arguments, found M: SHAPE`.
- An unknown head says `unknown statement|expression|modification X`; a card-level one `unknown card field or ability`.
- The span is the smallest form at fault, so an editor underlines the right place.

There is no warning level and no `--force`: a card either compiles or has an error.

## Card-level desugaring {#language.compiler.desugar}

Status: **Built**. `desugar_chapters`, `desugar_levels`, `desugar_backup` in `compile/mod.rs`.

Three card forms are not abilities of the IR but rewrites, expanded on the `Sx` tree before compiling, each into forms of
the ten families (so the kernel needs nothing new):

| Form | Expands to |
|---|---|
| `(chapter N… BODY…)` | one `triggered` per numeral, on lore counters put on this Saga with `:chapter N` (715.2b); plus, unless read ahead, the replacement "enters with a lore counter" (715.3a) |
| `(class-level N (cost …) ABILITY…)` | an `activated` ability, sorcery speed, to become level N (a designation, 717.2b), and for each ability a `hidden` ability granted `:if` level ≥ N |
| `(backup N ABILITY…)` | the enters trigger putting N counters and granting the abilities below it until end of turn, and each of those abilities as a `hidden` copy (702.165) |

Reason: these are keyword-like sugars that need to know the *card's other abilities* (their count and position), which a
prelude macro cannot see. The prelude (`language.prelude.*`) is where everything else expressible by composition belongs.

**Hoisting.** An inline quoted ability inside an effect ("it gains '{T}: add {G}'") is compiled to a separate ability of the
card and referred to by index (`Mod::Grant { index, args }`); `HOIST` (a thread-local stack, one frame per card being
compiled, since faces nest) collects them, and `compile_card` appends them after the card's own abilities as `Hidden`
(also into the prototype and bestow definitions, in the same places). The ability count is checked after.

## Adding a form {#language.compiler.new-form}

Status: **Built** (the process). Policy: composition first (`principles`).

1. **Compose first.** If existing forms or a prelude definition say it exactly, write that (`language.prelude.*`). A new
   form is a last resort and is general (a class of cards), never keyed to a card name or a gap id.
2. **IR, if needed.** Add a variant (or an `#[canon(added)]` field) in the family's file in `tcg-ir/src/prog/`, with its
   rule number in the doc comment. Expose nothing the kernel will not read: an IR variant the interpreter ignores is the
   same silent-meaning failure the compiler exists to prevent. The kernel's match is exhaustive (`engine.*`), so the
   compiler tells you where to implement it.
3. **The arm.** Add `"name" => …` to the family's function (or the right subfamily file: pick by the subfamily's title; a
   new subfamily is a file, a `mod`, an entry in `SUBFAMILIES` at the position its section should have, and a function
   named `<entry>_<subfamily>`). Read every argument and option the form takes (an option you do not read is refused by
   `Named::finish`); check types with `expect`; bind names with `cx.bind_name` (choose `Blank::Allowed` only if `_` is
   meaningful). Refuse contexts where it would do nothing.
4. **The `//:` doc lines**, directly above the arm: the shape first (a parenthesized template with its options; one block
   per form for an arm naming several), then the meaning with its rules in parentheses:

   ```
   //: (destroy OBJECTS [:no-regenerate])
   //: Destroy them (701.8a); `:no-regenerate` is "can't be regenerated" (701.19c).
   "destroy" => …
   ```

   Options every form of a family takes are documented once above the family function, shaped `(PATTERN … [:when COND])`.
   A rule number comes from `cargo cr`, not memory.
5. **Regenerate**: `python3 -I scripts/lang-ref.py`. It rewrites `docs/language-reference.md`,
   `compile/signatures.rs` (the shapes the compiler checks; `rustfmt::skip`) and the form table the language server reads
   (`crates/tcg-lsp/src/forms.rs`). Never edit these by hand.
6. **The gate** (`scripts/check.sh commit`, steps "language reference up to date" and "code map up to date") runs
   `lang-ref.py --check`: it fails if the reference is stale or if a form of any family has no doc line (every family is
   enforced; a new family starts unenforced until complete). `python3 -I scripts/lang-ref.py NAME` shows one form with
   how many cards use it and a real example; `--family F` lists a family; `--missing` lists undocumented forms.
7. **Tests and cards.** Add a unit test beside the arm for its refusals, and convert a card that uses it; changing
   what an existing form compiles to changes the card hashes of the cards using it, which the verification record
   (`verification.*`) then reports as stale.

Documentation lives only in these lines: the doc line is the reference, the signature check and the language server's
hover. A change to what a form means is a change to its doc line.

## Known limits {#language.compiler.limits}

Status: **Built**. Recorded, not to be hidden.

- Subtypes are accepted as any lowercase word, not checked against the CR's lists; the one place the language
  accepts a free word.
- `flashback` supports mana costs only; other flashback costs are refused ("later").
- Counter kinds beyond those the kernel implements are refused rather than accepted as inert (`counter_kind_supported`).
- Dungeons, venture and the initiative are quarantined by the owner and have no forms (`cards`).
- The language is n-player: sets such as `players`, `opponents` and `players-from` are used; no form assumes two players.
