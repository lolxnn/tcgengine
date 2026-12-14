# Architecture facts

Dated 2026-12-10, at commit `ab37664d`. Answers are from the code and the repository's data; a design
document is cited only for a stated intent. Line numbers are as of that commit. "Not found" means I
looked and saw none, not that absence is proven. Open uncertainties are collected at the end.

## 1. Card IR structure

**Organized per ability, with most kinds explicit. Replacement abilities are not a kind of their own.**

- A card is a `CardDef` (`crates/tcg-ir/src/lib.rs:309`): printed characteristics, `abilities: Vec<Ability>`,
  and other faces or parts (`back`, `adventure`, `prototype`, `bestow`, `prepare`, `halves`).
- `enum Ability` (`crates/tcg-ir/src/prog.rs:1308`) has the variants `Spell`, `OpeningHand`, `Activated`,
  `Static`, `AdditionalCost`, `Hidden`, `Enchant`, `EnchantPlayer`, `Triggered` and `Keyword(name, args)`.

| Kind | In the IR |
|---|---|
| Spell, activated, triggered, static | Explicit variants |
| Replacement | A rule, `Rule::Replace { pattern, cond, optional, action, binds }` (`prog.rs:2019`), inside a `Static` ability's `rules`. On a card: `(static (replace …))`. An effect with a duration carries the same `Rule` type (`Stmt::Effect`) |
| Mana ability | Not marked. Derived from the program by `is_mana_ability` (`crates/tcg-kernel/src/cast/mod.rs:477`, rule 605.1a) |
| Loyalty ability | An option on `Activated` (`opts.loyalty`) |
| Saga chapters, Class levels | Surface forms rewritten into the variants above (`crates/tcg-lang/src/compile/mod.rs`, `desugar_chapters`, `desugar_levels`) |
| Keyword | Only the name and arguments (see 4) |

Spell, activated and triggered abilities hold a `Program` (`prog.rs:1247`): a `Header` (`:1178`: targets,
modes, additional cost), a statement list, and the list of binding kinds.

## 2. References and binding

**Named in card files, positional in the IR, plus a small set of implicit references.**

- **Source.** Names are introduced by `(target t …)`, `(choose c …)`, `(let NAME EXPR)`,
  `(as NAME STATEMENT)` (the result of an earlier step), event patterns, costs and loops.
- **IR.** A name becomes a numbered slot, `Bind(u16)` (`prog.rs:16`). Each slot has a
  `BindKind`: `Live`, `Moved` or `Result` (`prog.rs:63`). At runtime slots index an environment of values.
- **Implicit context.** `this`, `you`, `x`; `it`, the object currently being tested or modified
  (`Pred` has an implicit subject, `prog.rs:95`); `(linked)`, `(chosen)` and `(enchanted)`, read from
  the source object. Oracle "it" and "that object" are not represented as such: the author
  resolves them to a name (stated as rule R2 in `docs/architectures/ir-v2.md` §0).
- **Objects that changed zone.** `(new-object X)` follows an object through its last zone change;
  `(was X PRED)` reads its last known information (`crates/tcg-lang/src/compile/exprs.rs:641`, `:653`).
- **Delayed triggers.** They keep the whole environment of the creating program: `DelayedTrigger` has
  `env: Vec<Value>` (`crates/tcg-kernel/src/state/mod.rs:240`, filled at `state/apply.rs:573`). There is no
  list of which names are captured. Recorded continuous effects also store `env`, the affected sets and X
  (`RecordedEffect`, same file).
- **Scoping.** Lexical, innermost first (`lookup` at `compile/mod.rs:386`, `scoped` at `:420`). Errors:
  reading an unbound name, and binding a name that is never read (`unread`, `:403`; `_` is the blank).
- **Hygiene.** Names bound inside a prelude macro are renamed on expansion
  (`crates/tcg-lang/src/compile/prelude.rs`, about lines 234–294).
- When a value is fixed is not a field of the IR; it follows from the form used.

## 3. Prelude semantics

**Two mechanisms.** The prelude is `cards/prelude.card`: 126 `defkeyword`, 50 `defverb`, 5 `defselector`
(ast-grep counts).

| Definition | When it is applied |
|---|---|
| `defverb`, `defselector` | Macros, expanded at compile time (`expand` in `compile/prelude.rs`). The kernel never sees them. Recursion is refused |
| `defkeyword` | Compiled once to a list of abilities. The card keeps `Keyword(name, args)`, and the kernel looks the definition up when it instantiates an object's abilities (`CardDb::keyword`, `crates/tcg-kernel/src/db.rs`). Not expanded in the card |

**Inspecting it.** `tcg ir [--normal] FILE` prints the compiled IR, with verbs and selectors expanded and
names gone. For example, a probe card with `(scry you 2)` prints as `Let`, `LookAt`, `Choose`, `Move`….
The output is Rust debug text, not card syntax. I found no command that prints the expanded source form
or a keyword's compiled definition; `tcg ir cards/prelude.card` is an error.

## 4. Kernel vs prelude boundary

**A written policy, applied by judgement; not enforced by a tool as far as I found.**

- `docs/corpus/effects.md:3`: "a kernel verb only for a true outlier, and only if it can't be composed of
  simpler verbs". The order to try things is in `.claude/skills/card-conversion/SKILL.md` §1: existing forms,
  then a prelude definition, then a new general IR construct.
- For keywords, `docs/architectures/v0.5.md` §5.9: intrinsic only if a rule outside section 702 names the
  keyword in a kernel procedure, or it changes a kernel decision that has no rule hook.

**How keywords are represented.** All are a name on the card, `Ability::Keyword(String, args)`. The meaning
comes from one of three places:

1. **Prelude definition**: most of them.
2. **Kernel, "intrinsic"**: first strike, double strike, trample, deathtouch, lifelink, haste, infect,
   wither, vigilance, flash (`INTRINSIC`, `compile/mod.rs:314`, and a matching list in `db.rs`, about line 584).
3. **Mixed**: a prelude entry whose arguments or presence the kernel reads: kicker, multikicker, morph,
   megamorph, disguise, foretell, deck-up-to (`KERNEL_READS_ARGS`, `compile/mod.rs:310`). Convoke and delve
   have an empty definition and are read by the payment code (`docs/corpus/effects.md`).

The kernel also refers to some other keywords by string, for example hexproof (`crates/tcg-kernel/src/chars.rs`)
and rad (`triggers.rs`). I did not compile a complete list of these.

## 5. The gate

**There is no proc-macro gate.** The only proc macro is `#[derive(Canon)]` (`crates/tcg-derive/src/lib.rs:22`),
which generates stable encodings for hashing and validates nothing. Four separate things do the checking.

**a. The compiler** (`crates/tcg-lang/src/compile/`)
- Form shape: argument counts and unknown options, from signatures generated out of the `//:` doc lines
  (`signature.rs`, `signatures.rs`). A form documented only with `…` is not shape-checked.
- **Types: yes.** `enum Ty` (`mod.rs:139`): `Int, Bool, Player, Players, Object, Objects, Target, Targets,
  Mana, Pred, Cost`. `Target` means "an object or a player".
- Unbound names, unread names, and X read where nothing sets it (`mod.rs:850`).
- Refusals specific to some forms.

Checked with probe cards through `tcg check`:

| Probe | Result |
|---|---|
| `gain-life` on a target creature | Error: `expected [Player], found Object` |
| `destroy` on a target player | Error: `expected objects, found Player` |
| `destroy t`, `t` not bound | Error: `` `t` is not bound `` |
| `draw you x`, no X in the costs | Error: X is set by nothing |
| `destroy` on a target **card in a hand** | **Accepted: `playable`** |

So object, player and number are distinguished, but an object's zone or card type is not part of its
type. There are no static target-legality classes; legality is computed during the game
(`target_candidates`, `crates/tcg-kernel/src/interp/mod.rs`).

**b. The capability gate**, `gate()` (`crates/tcg-kernel/src/db.rs:601`). Marks a compiled card as unsupported
when the kernel can't run it faithfully: battles, trigger patterns that never trigger, unknown keywords,
unsupported copy exceptions, some costs on mana abilities, `exile-until` in a spell, and others. It also checks
delayed triggers and the tokens a card creates.

**c. `tcg check`** (`crates/tcg-cli/src/main.rs:48`, `:193`). Runs a and b, and compares the oracle id, mana cost,
power/toughness and loyalty of the front face with `cards/raw`.

**d. The commit gate**, `scripts/check.sh commit`. Generated docs up to date, card lint
(`scripts/card-lint.py`: 13 patterns of "compiles but can't mean its text"), formatting, the verification
record, clippy, all tests with 150 random games, rule citations, the XMage regression list, native and wasm
giving equal results, and a speed check. The XMage step is skipped if its translated test file is absent.

None of these proves that a card's code means its Oracle text. That is checked by tests and reviews (see 8).

## 6. Canonical form

**Yes, for both source and IR.**

- **Source:** `tcg fmt` (`crates/tcg-lang/src/format.rs`) writes one canonical layout; the commit gate checks it.
- **IR normal form:** `crates/tcg-ir/src/normal.rs`, printed by `tcg ir --normal`. Sorts lists whose order
  has no meaning, orders operands of commutative operations, groups modifications by layer, and renumbers
  bindings by first use. The kernel does not run it.
- **Equality:** the IR types derive `PartialEq`, `Eq`, `Ord` and `Hash`. `stable::card_hash`
  (`crates/tcg-ir/src/stable.rs`) gives a 64-bit hash that includes the prelude keyword definitions the card
  names. `scripts/census-blind.py --compare` uses the normal form to compare two independent conversions.
- **Limit:** this is structural equality after normalization, not equality of meaning. The verification
  record has 62 cards judged `equivalent` although their forms differed.

## 7. Provenance

**A convention in the source files, but no link in the IR.**

- Card files carry the Oracle text as `;` comments, each above the code it describes. 11,464 of 11,481 files
  have at least one comment line. The language server `crates/tcg-lsp` uses this to search by sentence.
- The parser keeps source spans and can attach comments to forms (`crates/tcg-lang/src/reader.rs`). Spans are
  used for errors and tooling; a search for `span` in `crates/tcg-ir/src` finds nothing. Compiled IR therefore
  can't be traced to a source line or an Oracle sentence.
- Per card: `oracle_id` only, which names the files in `cards/raw` and `cards/rulings`.
- I found no check that the comments match the text in `cards/raw`. `tcg check` compares fields, not text, and
  the card lint reads the comments as the Oracle text.
- **Logs:** check results per card in `cards/verify/*.tsv`, batch artifacts in `cards/census/`, batch
  lists in `cards/sets/`, session reports in `docs/reports/`, git history. I found no per-card record of the
  model or prompt that produced a card.

## 8. Card status

**No status field in card files.** Status is derived from three places.

**Corpus** (scope: 32,495 paper, Vintage-legal or restricted cards; `scripts/corpus.py`, `scripts/gaps.py`):

| Category | Cards |
|---|---:|
| Played | 11,829 |
| Not converted, with a known gap | 2,708 |
| Not converted, no known gap | 17,874 |
| Quarantined (by a row of `cards/gaps.tsv`) | 84 |

"Played" here is the script's definition: a `.card` file, or a vanilla or basic card in `cards/raw`
(354 have no `.card` file). "No known gap" does not mean the card is known to be convertible. Quarantine reasons
are in `docs/corpus/problematic-cards.md`.

**Verification record** (`cards/verify/`, explained in its `README.md`): append-only rows per card and check,
with the hash of the card checked. For the 11,481 `.card` files:

| Check | Cards with at least one row |
|---|---:|
| `gate` (compiles, supported) | 11,481, all passing |
| `scenario` (a test of ours) | 2,207 |
| `blind` (second independent conversion) | 1,695 |
| `xmage` (translated XMage test) | 1,138 |
| `audit` | 232 |
| Any check besides `gate` | 4,317 |
| **`gate` only** | **7,164** |

3,476 cards have a favourable row other than `gate` at their current hash; the rest of the 4,317 have an
unfavourable or undecided result, or were checked at an older or unrecorded hash.

**The categories you named:**

- **Quarantined:** 84, above.
- **Human-verified:** no such category exists. The record does not distinguish a person's check from an agent's.
- **LLM-generated:** not marked per card. The project's documents describe conversion as agent work, with some
  cards drafted by template (`scripts/template-cards.py`). I can't give a count by origin.
- **Known-broken:** no such category. Cards found wrong keep their `wrong` row after being fixed, so those
  rows don't count broken cards. The latest rows include 54 `blind` (`wrong` or `both-wrong`) and 75 `audit`
  `wrong`; most have no recoverable hash. Four are at the current hash (Radagast of Rhosgobel, Dion, Tevesh Szat,
  Vincent); at least two of their notes say "fixed". I did not re-check them. Separately, work earlier in this
  session noted about two dozen converted cards with suspected small errors, not yet fixed and not in the record.

## 9. Churn

**Mass rewrites forced by the language have been rare; medium ones are occasional.** 606 commits since
2026-11-16; 234 touch `cards/oracle`, of which 63 modify existing card files
(`git log --name-status -M -- cards/oracle`).

| Existing card files modified | Commits |
|---|---:|
| 10 or more | 17 |
| 20 or more | 9 |
| 50 or more | 3 |
| 1,000 or more | 2 |

The nine largest:

| Commit | Files | Cause |
|---|---:|---|
| `cc164f03` | 4,155 | **Language:** every bound name must be read |
| `209e50d5` | 2,945 | Formatter introduced; layout only |
| `eca757c4` | 80 | Corrections from blind conversion |
| `208bee81` | 48 | **Language semantics:** who controls a card moved onto the battlefield |
| `16e9b25f` | 43 | Batch 8 (also adds 353 cards); cause of the 43 edits not examined |
| `cfd489b0` | 34 | **Language:** choices offered in words |
| `80c02496` | 27 | **Language semantics:** default controller, `:under owner` |
| `eead3850` | 25 | Corrections from blind conversion |
| `92f1c54b` | 21 | Engine and form defects fixed |

So one language change touched thousands of files, and three touched 27 to 48. Classifications come from commit
messages. Commits that mainly add cards are separate: 25 added 100 or more.

Two limits on these numbers. The project is under a month old. And a prelude change can alter cards without
editing them: the last one changed the hashes of 124 cards, whose gate rows had to be rewritten.

For scale: 98 commits touch the prelude, 317 the kernel source, 216 the compiler.

## 10. Isolated testing

**Yes for a single card, inside a small scripted game. I found no way to run one ability without a game.**

- **Rust:** `scenario`, `scenario_n` and `scenario_with` (`crates/tcg-harness/src/lib.rs:609–689`) start from given
  battlefields, hands, graveyards and libraries, for any number of players. `scenario_with` also takes
  card definitions written in the test. The test drives the game through the public protocol and reads the
  resulting state. Tests: `crates/tcg-harness/tests/it/`.
- **Data:** `cards/scenarios/*.sx`, 98 files with 2,975 tests: starting zones, scripted actions, targets and
  choices, then assertions on life, power/toughness, counters, tapped state and so on (example:
  `cards/scenarios/backup.sx`). Run by `tcg xmage --file F` and `tcg verify scenarios`.
- **Outside tests:** translated XMage tests run by `tcg xmage`; 1,667 pass in the latest gate run.

These assert on chosen facts. `tcg replay FILE` prints a final state as JSON, but for a simulator replay file.
Scenarios start from zones; `Spec` has no field for a starting stack, counters or damage.

## 11. Oracle input

**Ingestion.** `scripts/scryfall_bulk.py` downloads Scryfall's bulk files; `scripts/scryfall-import.py` writes one
text file per card to `cards/raw/` (13,035 files) and rulings to `cards/rulings/` (7,952 tracked in git). Vanilla
cards and basic lands are read straight from the raw file (`parse_raw`, `crates/tcg-harness/src/lib.rs:39`).
Other cards are converted by an author or agent; no program parses Oracle text into behaviour. A template
drafter reuses code from cards with the same sentences (`scripts/template-cards.py`).

**Pinning: partial.**
- The imported text is committed, so it changes only when a card is imported again.
- The bulk snapshot is **not** pinned. It is in git-ignored `target/scryfall/`, its metadata is refetched when more
  than a day old, and a newer file replaces the older one. Raw files do not record which snapshot they came from.
- On this machine the cached files are dated 2026-11-30 (`oracle_cards`, `rulings`) and 2026-11-22
  (`default_cards`); the corpus store was built on 2026-11-23.
- The Comprehensive Rules are committed as `docs/cr/cr.txt` (effective 2026-11-06).

**Reminder text.** Kept in `cards/raw`. Converters are told to ignore it (card-conversion skill §2), sentence search
strips it (`without_reminder`, `crates/tcg-lsp/src/lib.rs:129`), and so does the drafter. One exception: a basic
land's reminder is recognized in order to read the land from its raw file.

**Self-reference.** Raw text is stored unchanged. In code it is `this`, or `(is this)` in a predicate. Only analysis
and drafting tools replace the name and "this creature" with `~` (`scripts/template-cards.py:124`,
`scripts/oracle-analysis.py`).

**Other cards by name.** `(name "Card Name")` compiles to `Pred::NameIs(String)` (`compile/exprs.rs:1047`) and is
compared with the object's name at runtime (`crates/tcg-kernel/src/interp/eval.rs:1107`). It is a string, not an
oracle id. I found no check that the named card exists. A name chosen during play uses `(named V)`
(`exprs.rs:1146`, 10 cards).

## What I am unsure of

- Whether the kernel has keyword lookups by string beyond those listed in 4.
- How many cards are broken now (8): the data does not answer it.
- How many cards were written by an LLM, by template or by hand (8).
- The cause of the 43 card edits in `16e9b25f` (9).
- Whether a misspelled name in `(name "…")` or a wrong Oracle comment would be caught somewhere I did not look (7, 11).
