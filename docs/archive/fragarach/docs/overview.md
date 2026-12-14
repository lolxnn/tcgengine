# fragarach: form and implementation

This is an overview of the idea, the architecture and the main implementation choices. It leaves out measurements and the current
state of the work: those are in `results/` and `docs/reports/`.

## 1. The idea

The rules text of Magic cards (Oracle text) is a **controlled natural language**. Its vocabulary is small, its phrasings are
fixed by convention, and each sentence has one intended meaning. So it can be handled like a formal language with an
English surface: a sentence has a typed abstract syntax, and one grammar maps between the two in both directions.

The project builds that mapping:

```
Oracle text  ⇄  typed IR  →  other software (a game engine's card language, files for other tools)
```

"Reversible" is meant literally. Every program can be said in English again, and what is said can be parsed back to the
same program. Each direction is checked by the other.

## 2. The form: five layers

The design follows `docs/theory.md`. Each layer is a known formal object:

| Layer | Formal object | In this project |
| --- | --- | --- |
| 1. Abstract syntax | Typed terms over function symbols, not Turing-complete | The typed IR (`IR.hs`): a card is a finite, well-typed tree |
| 2. Concrete syntax | A parallel multiple context-free grammar, read in two directions | A Grammatical Framework grammar (`grammar/`), and the descriptions between program and IR (`Typed.hs`) |
| 3. Discourse | Sentences as functions from context to context | `Refs.hs`: "it", "that creature", "the exiled card" are bound to what was said before |
| 4. Partiality | Typed holes | What has no form yet becomes a hole that keeps its expected type and its scope |
| 5. Equivalence | An equational theory with a canonical form for each class | `Wording.hs`: phrasings with one meaning are rewritten to one form |

Two laws tie the layers together:

- **Render, then parse:** saying a program and parsing the sentence gives back the same program, up to equivalence.
- **Parse, then render:** parsing a sentence and saying the result gives back the sentence, up to normalization.

## 3. Principles

- **Failure is explicit.** Text that cannot be read is reported with a reason, or becomes a typed hole. It is never guessed.
- **Classes, not cards.** A rule is written for a kind of phrase. Single cards serve as examples, never as targets.
- **No whole sentences.** A function that covers a whole sentence is an *idiom*. It must be marked (`Idiom…`) and is counted.
- **Meaning, not wording.** The IR does not record wording that changes nothing: "when" or "whenever", the order of
  clauses, "10 or less" or "at most 10". It gives back correct English, not always the same words.
- **Blind evaluation.** The cards are split by a fixed salt into `work` (read while developing), `dev` (numbers only)
  and held-out (numbers for finished versions only).
- **Determinism.** The same pinned inputs and the same grammar version give the same output. Generated files are never
  edited by hand.

## 4. Architecture

```
card file ─▶ harness/        tokens, one unit per sentence or keyword
          ─▶ grammar/ (GF)   parse tree, or "unparsed"
          ─▶ Refs.hs         references bound, or reported
          ─▶ Elab.hs         one core program per card, or a refusal with a reason
          ─▶ Typed.hs        the typed IR, with holes where there is no form
              ├─▶ Back.hs, Say.hs   English again, checked by parsing it anew
              ├─▶ Sexp.hs           the IR as a text file, written and read
              └─▶ Engine.hs         the engine's card language, checked by the engine
```

### 4.1 Text to tokens (`harness/`)

`oracle_text.py` turns a card's text into a **reversible token format**. Reminder text is removed, and the card's own
name becomes `~`. Numbers are marked as digits or words (`3`, `# 3`), and mana is written as symbols (`{ 2 } {W}`). Card
names are quoted, granted abilities keep their quotation marks, and `'s` is split from its noun. Words are lower-cased,
except subtypes, which Oracle text always capitalises. Text and tokens can be converted both ways.

The harness also does the parts that are not grammar. It imports the pinned card file, makes the split, and builds the
census of patterns and the lexicon. `generated/` holds the word lists that the grammar is built from.

### 4.2 Grammar (`grammar/`)

The grammar is written in [Grammatical Framework](https://www.grammaticalframework.org/), one description for parsing and for rendering:

- `Oracle.gf` and `Cats.gf` hold the **abstract syntax**. Each function stands for a meaning, over categories such as
  `Ability`, `Statement`, `Objects`, `Player`, `Amount`, `Condition`, `Event` and `Cost`. There is no recursion through
  names or loops: a term is a finite tree.
- `OracleEng.gf` and `ResEng.gf` hold the **English concrete syntax**. A linearization is a record over features such as
  number, verb form, subject and the end of the sentence. Within a set of alternatives, the first wording is the one used
  for rendering; the others are only parsed.
- The lexicon (`generated/gf/`) is generated from the card corpus: words, subtypes and keyword shapes.

Two rules keep the grammar fast and correct. Linearization types are kept small, and alternatives are kept out of tables
over word forms. The grammar is compiled to PGF without `-optimize-pgf`, which makes the C runtime reject sentences silently.

### 4.3 References (`passes/app/Refs.hs`)

A reference ("it", "they", "that player", "the exiled card") parses to an **unresolved leaf**. Refs binds it:

1. The candidates are the phrases said before it: first in its own sentence, then in the earlier sentences of the ability,
   nearest first.
2. A candidate fits if its sort (object, player, number, deed, or an offer: something that may be done, as in "if you do"), its number and its kind agree.
3. If exactly one fits, the leaf is bound. If several fit, a fixed rule may decide: the effect's phrase wins over the
   cause's. Otherwise the leaf is reported as *ambiguous*, *unbound*, or *blocked* (when an unparsed sentence lies in between).

Parsing and binding are reported separately.

### 4.4 Core programs (`passes/app/Elab.hs`, `Core.hs`)

`Elab.hs` turns a card's bound trees into **one program of the core language**, or refuses it with a reason. The core
language is small and untyped:

- **Terms:** applications `App name args`, numbers, references to names, and binders. `Some` means "there is one like
  this", `Every` means "each thing like this", and `As` names a term.
- **Abilities:** a form (spell, static, triggered, activated, keyword, as-enters, additional or alternative cost, chapter),
  then conditions, limits, targets, a body of statements, and optional modes.
- **Statements:** a player acts, a fact holds, a choice, `may`, `if`, `for each player`, repetition, lasting effects,
  delayed triggers, replacements, `let x`, and named blocks.

Names are paths in the parse tree, so a name is stable and says where it came from. A statement's name stands both for
doing it and for its result, so "if you do" and "the exiled card" refer to the same thing.

### 4.5 The typed IR (`passes/explore/IR.hs`, `Typed.hs`, `Invertible.hs`, `Prism.hs`)

The typed IR is a set of Haskell GADTs. **Each sort of thing has its own type**, so a player cannot stand where an object
belongs. An object's type also says **where it is**: a permanent, a card or a spell. "Destroy" takes a permanent, "discard"
takes a card, and "counter" takes a spell.

The IR is reached from the core language through **invertible syntax descriptions** (Rendel and Ostermann):

- `Prism.hs` generates, with Template Haskell, one partial isomorphism per constructor, which can build a value and match it.
- `Invertible.hs` combines prisms into descriptions that run in both directions. Forwards they check sorts and places;
  backwards they rebuild the core term.
- `Typed.hs` declares **each word once**, for example `word "draw" number _Draw`. This yields both `typed`, the type
  checker from core to IR, and `plain`, the way back. The two directions cannot drift apart.

A word without a form becomes a **typed hole**. The hole records what was expected, what was said, which word is missing,
and the names in scope with their sorts. The rest of the program is still checked. A type error, unlike a missing word,
stops the check.

### 4.6 Equivalence (`passes/explore/Wording.hs`)

`norm` rewrites a core program into its **canonical form**:

- one constructor for phrasings that mean the same, such as "+1/+1 for each Elf" and "+X/+X, where X is the number of Elves";
- one comparison for "10 or less", "4 or greater" and "eight or more";
- a fixed order inside conjunctions, with duplicates removed;
- the host named in a trigger replaced by a reference to it.

The law `plain (typed p) = norm p` holds for every program. Such a law cannot detect a wrong merge, though, because a
rule that equates two different meanings passes it. That is why every rule that merges phrasings is kept in this one file,
to be read and compared with printed cards.

`wordings` reads the same equations from right to left: the other phrasings of a term, used on the way back to English.
It keeps only phrasings whose normal form is the term itself. So a wrong line can miss a phrasing, but never change a meaning.

### 4.7 Back to English (`passes/explore/Back.hs`, `Say.hs`)

`Back.hs` searches for grammar trees that express a canonical program. The grammar's own type signatures drive the
search. To say a term as a phrase of some category, it tries the functions of that category whose meaning has the term's
head, then says their arguments in turn, then tries the term's other phrasings. A name becomes a phrase at its first
mention and a reference after that.

The search may propose nonsense, so **nothing it proposes is trusted**. Every proposal is linearized, then parsed,
bound and compiled again. The first one that gives back the same IR is kept. Linearizing to an empty text counts as a failure.

The check from English to IR, back to English and to IR again is called **the circle**. `say` makes the sentences,
`circle.py` parses them again, and `say again` compares. Two tools look at what this check cannot see: `lost.py` shows what
the IR has already dropped, and `say why` shows the nearest attempt when a sentence comes back with another meaning.

### 4.8 The IR as text (`passes/explore/Sexp.hs`, `bin/ir`, `docs/ir-format.md`)

For other software, the IR is written as **S-expressions**:

```lisp
(card "Essence Backlash"
  (oracle-id "f51ed0b4-c144-458e-b97c-618b9e1cf25d")
  (spell
    (target v1 1 (and spell Creature))
    (by you (counter-spell v1))
    (deal this (stat-of power v1) (controller-of v1))))
```

- IR words are written in kebab case, and names from the game keep their capitals (`Creature`, `Elf`).
- Names are `v1`, `v2` and so on. `(as v1 …)` names what was done, and `_` marks a name that nothing uses.
- `(by PLAYER act)` always says who acts. Ranges are written `2`, `(up-to 2)`, `(at-least 1)` and `(between 1 3)`.
- A card with several faces has one `(face N …)` per face that has text.

The reader is a full check, not only a parser. It refuses unknown words, names used but not defined, names defined
twice, and wrong types, and it says where each one is. `bin/ir test` checks that writing a card and reading it back gives
the same IR. A name that nothing uses gets a fresh name of its own when read, so that two such names are never taken for one.

### 4.9 To the engine (`passes/app/Engine.hs`, `harness/convert.py`)

`Engine.hs` writes a program in the card language of the game engine (`../tcgengine`), with one case per construct. A
construct it has no case for is refused by name. It reads the **canonical form** of the IR, not the compiler's first
program. So one case covers all phrasings that the IR holds to be equal, and converting from the text of a card or from
an IR file (`bin/ir engine`) gives the same card. The parts of a card that are not rules text (name, cost, types, power
and toughness, faces and layout) come from a separate file of headers.

`convert.py` checks each card with the engine's own tool, using only its two read-only commands: `tcg check` and
`tcg ir --normal`. Where the engine has its own version of a card, the two normal forms are compared. Neither direction
is assumed to be right: "accepted" does not mean correct, and "different" does not mean wrong.

The engine's IR was used for inspiration and comparison, not as a model. The typed IR is designed here, and its names follow
the engine's where the two agree.

## 5. Tooling

- `bootstrap.sh` installs the toolchain into `.toolchain/` and the Python packages into `.venv/`. Versions are locked in
  `uv.lock`, `passes/cabal.project.freeze` and `bootstrap.sh`. `env.sh` is the only place that says where tools, caches
  and build products live, and nothing goes to `$HOME`.
- `run.sh` regenerates every result from the pinned inputs. `run.sh --final` adds the held-out numbers, once per
  finished grammar version.
- `bin/` wraps the local tools: `gf`, `hls`, `ir`, `build-grammar` and `build-passes`.
- `tracker/` builds a local page of all `work` cards. It shows each card's image and text, its IR in each form (readable,
  S-expressions, the engine card made here, and that card as the engine compiles it), and the reasons for what is missing
  or possibly wrong.

## 6. Where the implementation differs from the form

- **Layer 2 is one relation in two places.** Between English and tree, the GF grammar is truly one description. Between
  program and IR, `Typed.hs` is one description too. But between tree and program there are two pieces: `Elab.hs` going
  forwards and `Back.hs` going backwards. `Back.hs` is safe, because every proposal is checked, but a construction has to
  be taught twice.
- **Discourse is untyped.** `Refs.hs` binds references by sort, number and kind, not yet by the types of the IR.
- **Equivalence is by rewriting.** Phrasings get one form through hand-written rewrite rules, not through saturation of an
  equational theory.
