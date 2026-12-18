# The prelude, the normal form, signatures and the language tools {#language.prelude-and-tools}

Status: **Built**, 2026-12-14. Files: `cards/prelude.card`, `crates/tcg-lang/src/compile/{prelude,signature,signatures}.rs`,
`crates/tcg-ir/src/{normal,stable}.rs`, `crates/tcg-derive/src/lib.rs`, `crates/tcg-lsp/src/`,
`crates/tcg-lang/src/format.rs`, `tools/tree-sitter-card/`, `scripts/lang-ref.py`.

This file covers what sits around the compiler: the library of definitions cards are written with (the prelude), the
canonical form and hashes that say when two cards mean the same, the shape checks on every form, and the tools that
read, print and search the language. The card format, the IR families and the compiler's own checks are in
`language.ir.*` and `language.compiler.*`. The form-by-form reference is generated (`docs/language-reference.md`) and
is never restated here.

| Part | Id prefix | One line |
|---|---|---|
| The prelude | `language.prelude.*` | Definitions in the language itself: verbs, selectors, keywords |
| The normal form and the hashes | `language.normal.*` | When two cards mean the same; the stable hash; the corpus version |
| Signatures and tools | `language.tools.*` | Shape checks, reference, formatter, grammar, language server, `tcg` subcommands |

---

## The prelude {#language.prelude}

Status: **Built**: `cards/prelude.card`, `crates/tcg-lang/src/compile/prelude.rs`.

### Composition over vocabulary {#language.prelude.composition}

Status: **Built**: `cards/prelude.card`; policy, enforced by review and by the gate checks below.

A card is written by composing forms the language already has, and then prelude definitions, before any new IR is
added. The order of preference when a card needs something the language cannot say:

1. Compose existing forms in the card.
2. A prelude definition (`defverb`, `defselector`, `defkeyword`): a name for a composition. No kernel change, no new IR.
3. New IR: only when the kernel must know something it cannot read off a composition. It is general (a mechanism a
   whole class of cards uses), never named for one card or keyed to a card name or a gap id.
4. If none of these says exactly what the card does, the card is not written (never approximate; see `principles`).

Why: the kernel knows the rules and no card (`engine.*`). Every IR variant is code the interpreter, the normal form, the
hash, the projection and the tests must all handle; a definition is one macro. Keyword rules are the sharpest case:
702.x is a rule about an *ability pattern*, so it is a definition, and the kernel has no `if keyword == "ward"`.

What the prelude buys, concretely:

- A new keyword or an action word ("amass", "endure", "recruit") is a few lines, with its rule number in the comment.
- A definition's meaning is read where it is written, in the same language as a card; the language server's hover
  shows its comment (`language.tools.lsp`).
- The corpus version covers it: change a definition and every card that uses it is stale (`language.normal.corpus-version`).

Trap: a definition is not a license to hide an approximation. Its comment says which rule it implements; where it
implements less than the rule ("one is asked", "recorded bound"), the comment says so in those words.

### The three kinds of definition {#language.prelude.forms}

Status: **Built**: `compile/prelude.rs` (`Prelude::parse`), `cards/prelude.card`.

| Form | Shape | Expands | Used as |
|---|---|---|---|
| `defverb` | `(defverb NAME (PARAMS…) BODY…)` | in statement position, into the body's statements | `(exile x)`, `(search …)` |
| `defselector` | `(defselector NAME (PARAMS…) EXPR)` | in expression position, into one expression | `(any-target)`, `creature-permanent` |
| `defkeyword` | `(defkeyword NAME ((P TYPE)…) ABILITY…)` | not at all in the card: see below | `(keyword ward {2})` |

A `defverb` and a `defselector` are macros on the parsed trees (`Sx`), expanded by the compiler where the name is met
(`expand`, called from `statements/mod.rs` and `expressions/mod.rs`). They are not functions: there is no evaluation,
no scope except the renaming in `language.prelude.hygiene`. The tables are separate, so a verb and a keyword may share a
name (`awaken` is both: the keyword is the cost, the verb is the resolution). A name defined twice in one table is an
error.

Parameters:

- A plain name takes one argument, spliced as written.
- A last parameter `&rest` (any name starting `&`) takes all remaining arguments and splices them where it appears.
  Convention: `&body` for statements.
- A definition with several `&` parameters takes one list per `&` parameter, and splices its items:
  `(verb p (A…) (B…))`. Each such argument must be a list.
- The argument count is checked (`expected N+ arguments, found M`).

Why macros and not typed functions: a card says "each player discards a card" with a statement list as argument, and the
statements must compile in the card's own bindings (`it`, the targets already chosen). A macro on trees gets that for
free, and the compiled IR holds no trace of the definition (`tcg ir` shows the same IR for the written-out card).

Doc convention: a group of definitions with no blank line between them is documented by the comment block above the
group; the generated reference shows that block (`language.tools.reference`). A comment cites the rule it implements
(from `cargo cr`, never from memory) and any recorded bound.

### Keywords {#language.prelude.keywords}

Status: **Built**: `compile/prelude.rs` (`keywords`, `keyword_params`), `compile/mod.rs` (`INTRINSIC`, `KERNEL_READS_ARGS`).

A card names a keyword, `(keyword ward {2})`, and the IR keeps `Ability::Keyword(name, args)`: the keyword is *identity*
in the card, its meaning is the prelude's. The abilities of the definition are instantiated when the kernel's
projection reads an object's abilities (see `engine.chars.projection`), never copied into the card.

Why identity and not expansion in the card:

- Rules refer to the keyword, not its text: "has flying", "loses all abilities", "ward", "equip abilities". Granting and
  removing a keyword, copying, and counting instances (702.x "each instance works separately") all need the name.
- A change to a definition applies to every card at once and shows in the corpus version and in the hash of every card
  that names it (`language.normal.card-hash`).

Kinds:

| Kind | Where defined | Example |
|---|---|---|
| Defined | a `defkeyword` with abilities | `flying`, `ward`, `devour`, `vanishing` |
| Marker | a `defkeyword` with no abilities: the kernel reads the name | `convoke`, `delve`, `daybound`, `spree` |
| Argument-only | a `defkeyword` with parameters and no body: a kernel procedure reads the arguments | `kicker`, `multikicker`, `morph`, `foretell`, `deck-up-to` (`KERNEL_READS_ARGS`) |
| Intrinsic | no definition: ten names the kernel reads directly | `first-strike`, `trample`, `haste`, `flash` (`INTRINSIC`) |

Parameters are `(NAME TYPE)` with TYPE one of `mana int object objects player pred cost`. The type decides how the
card's argument is compiled (a `cost` argument is a cost, a `pred` a predicate). In the body a parameter is used as the
compiled argument: `(cost (given c))` spells a cost argument into a cost. A `cost` parameter used only as the whole cost
of the keyword's activated abilities may take "pay A or B" (`one-of`, 601.2b); anywhere else (ward's "unless pays") it
may not (`keyword_cost_activated_only`).

A keyword's body holds abilities only (`static`, `triggered`, `activated`); a keyword may name another keyword, and
`stable::keywords_named` follows the chain.

Traps:

- A keyword that is neither defined nor intrinsic is an error at compile; adding a kernel-read keyword to `INTRINSIC` is a
  kernel change, not a prelude one.
- A keyword's parameter the body never mentions is an error unless the keyword is in `KERNEL_READS_ARGS`
  (`language.prelude.checks`): add to that list only when a kernel procedure really reads the arguments, and cite where.
- The comment at the head of the keyword section of `cards/prelude.card` lists seven intrinsic keywords; `INTRINSIC` has
  ten (it adds `wither`, `vigilance`, `flash`). The code wins; the comment is to be corrected.

### Expansion and hygiene {#language.prelude.hygiene}

Status: **Built**: `compile/prelude.rs` (`expand`), `compile/signature.rs` (`binds_name`), `crates/tcg-lang/src/lib.rs`.

A macro body binds names (`(choose both …)`, `(as paid …)`, `(let n …)`). Expanded naively, a body's name could capture
a name the card uses, or two expansions of the same macro in one card could share one. Hygiene:

1. Before substitution, find every name the body *binds*: the atom after a head that binds a name (`choose`, `let`, `as`,
   `for-each`, `target`, `search`, `some-player`, …), other than `_` and the macro's own parameters.
2. Give each a fresh name `name%N` (`N` a counter in the compile context, so each expansion differs).
3. Substitute: parameters by the arguments, binders by their fresh names, `&` parameters spliced.

Which heads bind is not a hand-kept list. It is derived: a documented form whose shape starts with `NAME`
(`signature::binds_name`), a prelude definition whose first parameter is called `name`, or `target`. (A hand-kept list of
24 once missed twenty forms; the test `binders_are_derived` pins the derivation, including that `(cast-via evoke)` is
not a binder, its argument being a word.) Consequence: **to make a form bind, write `NAME` first in its shape; to make a
form's first argument a word, write anything else.**

Known trap, checked: the rename applies to every atom of that name in the body, words included. A body with a binder
called `army` and the word `army` (a subtype) would rename the word. Compile of a card fails if a `%` appears inside any
string of its compiled IR ("a word in a prelude macro is also one of its binding names; rename the binding",
`lib.rs`: the strings are read through the card's stable encoding, `Sink::str`, which reaches every one). Rename the
binding in the definition.

Not hygienic: free names. A body's `it`, `this`, `you` and its references to the card's bindings mean the card's.
That is intended (`unless-pays` reads the card's `it`), and is why parameters are the only way in.

### Checks on definitions {#language.prelude.checks}

Status: **Built**: `compile/prelude.rs` (`parse`, `check_acyclic`, `unmentioned`); gate through the prelude loading in every compile.

The prelude is checked when it is loaded; a bad definition fails every compile, so each check is cheap to meet.

| Check | Rule | Why |
|---|---|---|
| Acyclic (R5) | No definition reaches itself through verbs (as list heads) or selectors (as atoms anywhere) | Expansion must terminate; there is no recursion by design, so no depth limit is needed |
| Parameters used | Every parameter of a `defverb`/`defselector`, and of a `defkeyword` not in `KERNEL_READS_ARGS`, appears in the body | An argument a card passes would be dropped silently: the card compiles and means less than it says |
| Name twice | One definition per name per table | A second would silently win or lose |
| Shape of the definition | `(defverb NAME (PARAMS) BODY…)` with a body; keyword types from the fixed list | Error at load, with the form's span |
| Keyword body | Abilities only | A keyword is an ability pattern |

The unused-parameter check is a syntactic one: "mentioned anywhere in the body, a nested definition's call included". A
body that passes the parameter on to another definition is held to the same rule there. The cycle check is
conservative: an atom equal to a selector's name counts as a call, so avoid giving a parameter a selector's name.

### The prelude version {#language.prelude.version}

Status: **Built**: `compile/prelude.rs` (`Prelude::version`).

`Prelude::version()` is a 64-bit hash that is the *corpus version* of the verification record
(`language.normal.corpus-version`). It covers the verbs and selectors as parsed trees (names, parameters, bodies, sorted
by name), the keywords' parameter types and bodies, the keywords' *compiled* abilities in normal form, and every
form's signature as parsed. Comments and layout are not in the parsed tree: `tcg fmt` and editing a comment change
nothing. It is derived, never a number someone bumps: a hand-kept version is forgotten.

---

## The normal form and the hashes {#language.normal}

Status: **Built**: `crates/tcg-ir/src/normal.rs`, `crates/tcg-ir/src/stable.rs`, `crates/tcg-derive/src/lib.rs`.

### Why a normal form {#language.normal.why}

Status: **Built**: `crates/tcg-ir/src/normal.rs` (`card`, `ability`).

Two uses, one function:

- **Comparing two translations of a card.** Two people (or a rewrite and the old file) write the same card with `and`
  operands in another order or bindings named differently; `tcg ir --normal` prints the normal form, and equal output
  means the same meaning. Without it every comparison is read by eye.
- **Detecting a change of meaning.** The verification record (`cards/verify/`, `cards.*`) stores a card's hash. If the
  hash is the hash of the *normal form*, a reformat, a reorder of commutative parts or a renaming leaves a verified
  card verified; any real change of the compiled meaning marks it stale.

The kernel never runs the normal form: it runs the IR as compiled. The normal form is for comparison only, so it may
throw order away without touching play.

The rule for what may be normalized: **only what the kernel provably reads order-free**, each case checked against the
kernel code that reads it (the report that approved the list is in `docs/reports`, a record). Everything else keeps the
written order. When the kernel starts reading a normalized list in order, the normalization must come out.

### What is sorted and what is not {#language.normal.erased}

Status: **Built**: `crates/tcg-ir/src/normal.rs` (`Sort`, `norm_mods`, `commutes`).

Normalized:

| What | How | Why it is order-free |
|---|---|---|
| `Pred::And/Or`, `Expr::And/Or` | operands sorted | pure all / any |
| `Expr::Add`, `Expr::Mul` | operands ordered | commutative |
| `Expr::Compare(op, a, b)` | `a` and `b` ordered; the operator flipped when swapped | `a < b` is `b > a` |
| Type, supertype, subtype and color lists in modifications; `CardDef.colors`; `ManaSpec::OneOf/Colors`; `Target.other_than` | sorted | sets and masks (105.1: a color indicator is a set) |
| `CostPart::OneOf` | sorted | the payer chooses (601.2b) |
| A list of modifications (an `affect`, copy and token-copy exceptions, a mana rider) | grouped by layer, then runs of commuting modifications sorted | see below |
| Binding numbers | renumbered by first use in each ability | see `language.normal.bindings` |

Kept as written: statements, rules, targets, abilities, unions, zones, cost parts, replacement changes. These are
observable in order (a statement sequence; the order choices are announced in) or not proven free.

The sort order is the IR's derived `Ord`, not its `Debug` text, with bindings compared *last*: a list is first sorted as if
every binding were the same (`erased`), then by the real value, so renaming bindings never reorders a list.

### Modifications and layers {#language.normal.layers}

Status: **Built**: `crates/tcg-ir/src/normal.rs` (`Layer`, `LAYERS`, `Mod::layer`, `commutes`).

A list of modifications is the one place where order partly matters, so it is treated in two steps:

1. A stable sort by layer (613.1 and its sublayers: copy, control, type, color, ability, power/toughness
   characteristic-defining, set, modify, switch). Each layer is its own pass in the kernel, so the written order
   *between* layers never mattered (613.6: the parts of one effect apply in their own layers). Modifications that are not
   layered (legality, costs and permissions, read after the layers) go last.
2. Inside a layer, only a run of modifications that *commute* is sorted: those that add to a set (types, supertypes,
   subtypes, colors, abilities, granted abilities) or add to power and toughness. Setting, removing, losing, copying,
   control and base power and toughness keep their written place, because a card relies on it ("loses all abilities, then
   gains one", both in the ability layer).

The kernel's projection must apply a layer's modifications in the written order for the second step to be sound. The
kernel's projection reads its layers from the same `Mod::layer` (`engine.chars.layers`); a new `Mod` variant must be
placed in `Mod::layer`, in `commutes` if it commutes, and in the `Walk` impl below, or the normal form silently treats
it as unlayered.

### Bindings and the walk {#language.normal.bindings}

Status: **Built**: `crates/tcg-ir/src/normal.rs` (`scope`, `renumber`), `crates/tcg-ir/src/walk.rs` (`Walk`, `Pass`,
`Visit`, `Visitor`, `visit_card`).

A binding is a small number indexing the ability's environment (`Program.binds`). The compiler numbers bindings in the
order its walk meets them, which depends on how the card was written. Normalization:

1. Sort the order-free lists (with bindings erased for comparison).
2. Renumber bindings by first use across the ability (its programs share one environment) and permute every
   `Program.binds` to match. A nested program (delayed, reflexive, a replacement's) holds a prefix of the environment:
   its list holds its own slots in the new order.
3. Repeat until nothing changes (at most 8 rounds; renumbering can reorder a list whose items differ only by binding,
   and it settles in one or two).

A token's or emblem's definition is a card of its own: it is normalized with its own environments.

Mechanism: every IR node implements `Walk`, visiting children in written order and then calling the pass's hook for the
node; passes (`Sort`, `Erase`, `Collect`, `Apply`, and the read-only helpers `keywords_named`, `with_values`,
`pred_reads`) implement only the hooks they need. Trap: **a new IR variant must be added to the matching `Walk` impl.**
The impls match without a wildcard, so the compiler refuses to build if one is missing, which is the point.

The same walk reads (2026-12-18): one macro in `walk.rs` defines it once and instantiates it twice, `Walk`/`Pass` over
`&mut` for the normal form and the public `Visit`/`Visitor` over `&`, so the two cannot differ. A question about what a
card says (the database's derived facts, `mentions_x`, the color identity, the casting checks, `together`'s refusal of
linked exiles) is a `Visitor`, never a search of its `Debug` text (`engine.state.designed`); `any_expr`, `any_verb` and
`reads_binding` are the common ones. Hooks beyond the normal form's: `verb`, `pattern`, `mana_cost` (every mana cost: a
cost's, a spec's, an expression's, a predicate's; `visit_card` adds the card's own), and `token` (the definition inside
`CreateTokens`, as `card` unless a visitor tells them apart: the color identity skips it, 903.4c). The walk doesn't
enter a carried definition by itself: a visitor that wants it calls `visit_card` from `card`.

### The card hash {#language.normal.card-hash}

Status: **Built**: `crates/tcg-ir/src/stable.rs` (`card_hash`, `hash64`, `hex`, `keywords_named`).

The hash of the verification record. 64 bits: the first 8 bytes (little endian) of SipHash-2-4-128 over the stable
encoding, written as 16 hex digits. It is computed over:

- the normal form of every card the file defines (faces, halves, adventure, prototype, bestow, prepare; the tokens and
  emblems it creates are inside the IR); and
- every keyword the card names, followed through the keywords those definitions name, each with the normal form of its
  prelude definition.

A keyword with no prelude definition (intrinsic, or argument-only) adds only its name: a change to the kernel procedure
behind it is a *kernel* change, which the record's `kernel` column and `tcg verify stale` follow (`verification.*`).

What changes the hash: the compiled meaning of the card, or of a keyword it names. A change in the compiler that changes
the IR changes it; that is the feature. What does not: layout, comments, naming of bindings, order of commutative parts,
prelude definitions the card does not use, the Rust layout of the IR.

A test pins the hash of an empty card (`pinned`): "a change here moves every card hash on record". Re-pin only with a reason
and regenerate the gate rows (`tcg verify gate --write`).

Trap: `stable.rs` builds an empty `CardDef` by hand (`empty()`), so a new `CardDef` field needs a line there.

### The stable encoding {#language.normal.canon}

Status: **Built**: `crates/tcg-derive/src/lib.rs`, `tcg_base::Canon`.

`#[derive(Canon)]` gives every IR type its stable encoding. It depends on what a value *means*, never on how Rust lays
it out:

- An enum variant is tagged by its **name** (length-prefixed string), not its position or `Debug` text: adding, removing or
  reordering other variants changes nothing. Renaming a variant changes its tag; `#[canon(name = "Old")]` keeps the old.
- A struct's fields are written in declaration order, each by its own `Canon`.
- A field marked `#[canon(added)]` is written only when it is not its type's `Default` (as `1u8`, its name, its value), so
  every value that does not use it encodes as before the field existed. Mark a field so when it is added; never remove the
  mark.
- Every struct and variant ends with `0u8`, which keeps the encoding prefix-free however many added fields appear.
- Fixed little-endian widths, lengths as `u32`.

Why: the IR grows daily. Hashing `Debug` text or enum positions would mark the whole record stale on every refactor, and
a record that always goes stale is a record nobody reads. The cost is discipline: reordering the *fields* of a struct
does change hashes, and adding a field that is meaningful in the default state needs `added` plus a deliberate re-pin.

### The corpus version {#language.normal.corpus-version}

Status: **Built**: `compile/prelude.rs` (`Prelude::version`), `compile/signature.rs` (`canon`).

The record holds two things per card, and they answer different questions:

| Value | Answers | Covers |
|---|---|---|
| Card hash | Did *this card's meaning* change? | The card's normal-form IR and the keyword definitions it names |
| Corpus version | Did *the language around every card* change? | The prelude's definitions, the keywords' compiled abilities, every form's signature |

Why both: a verb or selector is already expanded in the card's IR, so a change of a definition moves the hash of the
cards that use it, but a change of a *check* does not (a tightened signature can make a card that compiled before
invalid, or a changed `INTRINSIC` read). The corpus version covers the parts that do not appear in any card's IR. It
includes the signatures *as parsed* (what each form takes), not the words of the doc line, so rewording a doc line
changes nothing. `tcg fmt` changes none of them.

---

## Signatures {#language.tools.signatures}

Status: **Built**: `compile/signature.rs`, `compile/signatures.rs` (generated).

Every form with a `//:` shape line (`language.tools.reference`) has a *signature* parsed from the shape. Every use of the
form is checked against it before it is compiled. The reason is the standing rule that a misspelled option or an extra
argument must never be ignored: a card whose `:no-regeneratee` was silently dropped compiles and says something else.

Shape grammar (as the doc lines write it):

| Written | Means |
|---|---|
| `WORD` or `(…)` | one argument |
| `WORD…` | any number; **no minimum** is checked (it is written for "zero or more" as often as "one or more") |
| `[…]` | optional |
| `a | b` (spaced) | either sequence |
| `top|bottom|N` (unspaced) | one argument, one of those values |
| `:key VALUE` | an option with a value (`Takes::One`, `N(n)`, or `Many` up to the next option) |
| `:flag` | an option alone |
| `(:a … | :b …)` | parentheses grouping alternatives of options |
| `NAME` first | the form *binds* its first argument (`language.prelude.hygiene`) |
| `(cost …)`, `…` alone | unchecked: says nothing yet |

Checks: an unknown option, an option given twice (the last would silently win), too few or too many arguments. The error
quotes the shape and suggests the nearest option (edit distance at most 2, or a prefix: "did you mean :up-to?"), or lists
the options the form takes, or says it takes none.

Where the signatures come from: `signatures.rs` is generated by `scripts/lang-ref.py` from the `//:` lines in
`compile/*.rs`; the `table()` parses them once. A sub-form a parent reads inline (`(with-counters KIND Q)` inside
`modify`) is checked by `signature::shape` against a shape written at the point of reading. `option_takes_value` lets the
formatter know whether an option is a flag.

Limits worth knowing: options are checked *by name*, so a form that reads an option by position must still be probed
(`tests/strict_options.rs` inserts an unknown option at every position of every real use in the corpus and requires it to
be refused or to change the IR). A family's common options (`:when COND` on every pattern) are added to each shape of the
family by `lang-ref.py` from the `//:` block above the family's function.

Related gate tests in `crates/tcg-lang/tests/`: `unread_names.rs` (a name bound and never read does not compile; use `_`),
`x_defined.rs` (an X nothing sets does not compile: 107.3), `strict_options.rs`. They are probe cards written for the
check, never corpus cards. These checks belong to the compiler (`language.compiler.*`); they are listed here because they
are the same defence as signatures: the card must not compile into something it does not say.

---

## The tools around the language {#language.tools}

Status: **Built**.

| Tool | For | Where |
|---|---|---|
| Reference generator | One documented place per form; shape checks | `scripts/lang-ref.py` |
| Formatter | One canonical layout, so diffs show meaning only | `tcg fmt`, `crates/tcg-lang/src/format.rs` |
| Tree-sitter grammar | Structural search and editor parsing | `tools/tree-sitter-card/`, `scripts/card-grammar.sh` |
| Language server | Diagnostics, hover, definition, references, completion, sentence search | `crates/tcg-lsp` |
| Zed extension | The above in the editor | `tools/zed-card/` |
| IR printer | Compare two cards' meaning | `tcg ir [--normal]` |

Principle shared by all: they answer from the compiler's own data. The language server's forms, the signatures and the
reference are generated from the same `//:` lines, so a tool cannot say something the compiler does not do.

### The `//:` documentation convention and the reference {#language.tools.reference}

Status: **Built**: `scripts/lang-ref.py`; output `docs/language-reference.md` (generated), `compile/signatures.rs`,
`crates/tcg-lsp/src/forms.rs`.

A form is documented where it is compiled: `//:` lines directly above its match arm in `crates/tcg-lang/src/compile/`.
The first lines are the form's shape (a parenthesized template with its options); the rest is its meaning, with rule
numbers in parentheses. An arm naming several forms has one block per form, each starting with that form's shape.
Options common to a family are documented once above the family's function.

One source, four outputs: `docs/language-reference.md` (for readers), `signatures.rs` (the checks), `forms.rs` (hover and
completion), and the prelude's groups of definitions with their comment block. `lang-ref.py` also answers by name
(`scripts/lang-ref.py NAME`: shape, meaning, how many cards use it, a real card), by family, and lists forms without a
doc line (`--missing`).

The families are the string arms of one compiler function each (card fields, abilities, rules, statements, verbs, costs,
expressions, predicates, modifications, patterns), a directory family being split by subfamily file. Every family is
*enforced*: a form added without a doc line fails the gate (`--check`), and `--check` fails when the generated files are
out of date. Why generate rather than write: a hand-written reference diverges from the compiler within a week; this one
cannot, and the shape the check uses is the shape the reader sees.

Trap: the three generated files are never edited by hand. Change the `//:` line or the prelude comment and regenerate
(`python3 -I scripts/lang-ref.py`). A form matched by several arms needs one doc block only.

### The formatter {#language.tools.fmt}

Status: **Built**: `crates/tcg-lang/src/format.rs`, `crates/tcg-cli/src/main.rs` (`tcg fmt [--check] PATH…`), tests `crates/tcg-lang/tests/format.rs`.

One canonical layout for `.card`, `.sx` and the prelude, so a diff shows a change of meaning only and a rewrite can be
printed instead of patched. Rules, in short: a list stays on one line when it fits in 100 columns and holds no comment,
except forms with a body of two or more statements (one per line); otherwise the head line keeps the head, the atoms and the
first list, and every other argument starts its own line two columns in; an option keeps its value, short options share a
line; comments keep their owner (above the form they lead, before the `)` they trail); at most one blank line is kept.

What it never does: reorder anything (some forms read options by position, so a canonical option order would be a
separate change, checked by the compiled IR), or change atoms and strings.

Why it is safe: the gate test formats every file and checks that it reads back to the *same forms with the same comments
and blank lines*, and that formatting twice changes nothing. The IR hashes cannot see comments, so the comments are checked
there. `tcg fmt --check` lists the files that would change. The language server's formatting calls the same function.

### The grammar {#language.tools.grammar}

Status: **Built**: `tools/tree-sitter-card/grammar.js` (parser sources generated and committed), `scripts/card-grammar.sh`, test `crates/tcg-lang/tests/grammar.rs`.

A small tree-sitter grammar of the surface syntax: lists, strings with escapes, `;` comments, and atoms told apart as
keywords (`:up-to`), mana (`{2}{W}`), numbers and symbols. It reads exactly what `reader.rs` reads. It is what
`ast-grep` (`--custom-languages allow --lang card`) and editors parse `.card` and `.sx` files with, so a structural
search over cards (the way to find a form's uses) is a search over this grammar.

Why a second parser: structural search must see forms, not text, and the reader is Rust. The risk is that the two disagree
and a search misses or invents a form, so the gate test checks, over every card, scenario and the prelude, the same lists,
strings and comments at the same byte ranges and no syntax error. `tests/lossless.rs` checks the reader itself: spans of
forms and comments cover every non-whitespace byte, and every comment inside a form belongs to a form (the Oracle sentence
leads the code that says it), which is what lets tools print and index files and keep comments in place.

Regenerate after editing `grammar.js`: `scripts/card-grammar.sh` (needs the tree-sitter CLI and a C compiler); the generated
`src/` is committed, so only a grammar change needs it.

### The language server {#language.tools.lsp}

Status: **Built**: `crates/tcg-lsp/src/lib.rs` (the `Server`), `src/forms.rs` (generated), `src/main.rs` (stdio, JSON-RPC).

`tcg-lsp` is a server for `.card`, the prelude and `.sx`, built on the compiler itself:

| Request | Answers |
|---|---|
| diagnostics | The compiler's own errors, shape errors with "did you mean" included |
| hover | A form's shape and meaning (the `//:` lines, the prelude's comments) |
| go to definition | The compiler arm or prelude definition of a form; the binding of a name |
| references | Every use of a form in the corpus (the index of uses) |
| completion | Form names after `(`; a form's options after `:` |
| document symbols | Each card and its abilities, named by their Oracle sentence |
| workspace symbols | The Oracle sentences of every card; form names |
| formatting | `tcg fmt` |

Workspace symbols over sentences answer "how is this said?": the query and the indexed sentences are reduced to words
(lowercase, plural and possessive folded, filler dropped, reminder text removed), and a sentence matches when it holds
every query word (the last word may be a prefix). If fewer than five match, "near" matches (at least half the words) are
added, marked `(near)`; if none, a `(none)` entry says no converted card says it. This is the way to find a composition to
reuse before writing a new one, so it is the front door of `language.prelude.composition`. `tcg-lsp --nearest` is the batch
form (one sentence per line; `exact`, `near` or `none`, and up to three cards), used for the TODO lines of drafts.

Operational points: the server reloads the prelude when its file changes (a definition edited while it ran once gave cards
false errors); a rebuilt binary replaces the running one before the next message (`exec`, same pipes), because clients keep
the process they started and would otherwise run on an old build. Positions are LSP's (0-based lines, UTF-16 columns).

### The `tcg` commands for the language {#language.tools.cli}

Status: **Built**: `crates/tcg-cli/src/main.rs`.

| Command | Does |
|---|---|
| `tcg check FILE…` | Compile card files; errors or capability status |
| `tcg fmt [--check] PATH…` | The formatter |
| `tcg ir [--normal] FILE…` | The compiled IR; names of bindings and prelude definitions are gone, so two files with the same IR mean the same. `--normal`: the normal form: compare these |
| `tcg verify …` | The verification record: card hashes, the corpus version (`cards.*`, `verification.*`) |

The rest of `tcg` (play, bench, replay, xmage) belongs to `tools.*` and `verification.*`.

### What a change to the language touches {#language.tools.checklist}

Status: **Built** (a reading aid, not a mechanism).

| Change | Also |
|---|---|
| A new form | A `//:` shape and meaning line; regenerate the reference (`lang-ref.py`); if it binds a name, `NAME` first in its shape; the grammar needs nothing (it is syntax-free) |
| A new IR variant | `Walk` in `normal.rs`; `Mod::layer`/`commutes` for a modification; `Canon` derives with it; review whether the card hash of existing cards moved (`tcg verify`) |
| A new prelude definition | Rule number and recorded bounds in the comment; every parameter used; no cycle; the corpus version moves and the record's cards using it go stale on purpose |
| A new `INTRINSIC` or `KERNEL_READS_ARGS` entry | The kernel procedure that reads it, named in the comment |
| A new `CardDef` field | `stable::empty()`; `#[canon(added)]`; `norm_card` if it holds abilities |
