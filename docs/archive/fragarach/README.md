# fragarach

A compiler that works in both directions, between the rules text of Magic: The Gathering cards and a typed intermediate
representation (IR), for use in other software such as a game engine.

```
Oracle text  ──parse──▶  typed IR  ──say──▶  Oracle text
                            │
                            └──convert──▶  tcgengine card
```

## The idea

Rules text is a *controlled* natural language: few words, fixed phrasings, exact meaning. So it can be treated like a
programming language. One grammar parses a sentence into a typed program and renders the program back into a sentence.
The target design is in [`docs/theory.md`](docs/theory.md), in five layers: a typed abstract syntax, one grammar read
both ways, references between sentences ("it", "that creature"), typed holes for what is not understood, and equivalence
between programs that mean the same.

Two rules hold throughout:

- **Failure is explicit.** Text that cannot be read becomes a typed hole or a stated reason, never a guess.
- **Evaluation is blind.** The cards are split into `work` (read while developing), `dev` (numbers only) and held-out
  (numbers for finished versions only).

## One card in every form

*Essence Backlash*: "Counter target creature spell. Essence Backlash deals damage equal to that spell's power to its controller."

The typed IR, as a file (`docs/ir-format.md`):

```lisp
(card "Essence Backlash"
  (oracle-id "f51ed0b4-c144-458e-b97c-618b9e1cf25d")
  (spell
    (target v1 1 (and spell Creature))
    (by you (counter-spell v1))
    (deal this (stat-of power v1) (controller-of v1))))
```

The same card written for the game engine (`../tcgengine`), from that IR:

```lisp
(card "Essence Backlash"
  (oracle-id "f51ed0b4-c144-458e-b97c-618b9e1cf25d")
  (cost {2}{U}{R})
  (types instant)
  (spell (target v1 (spells creature)) (counter v1) (damage this (power v1) (controller-of v1))))
```

Every word of the IR has a type. "Counter" takes a spell, so `(counter-spell you)` or a permanent in its place is refused,
like a wrong word or a name that is not defined.

## How it works

| Step | Where | What |
| --- | --- | --- |
| Words | `harness/` | Imports the card file, splits the cards, normalises the text into tokens |
| Grammar | `grammar/`, `generated/` | A [Grammatical Framework](https://www.grammaticalframework.org/) grammar: one description for parsing and for rendering |
| References | `passes/app/Refs.hs` | Binds "it", "that creature" and similar words, or reports them as ambiguous or unbound |
| Program | `passes/app/Elab.hs`, `Core.hs` | Turns a card into one program of the core language, or refuses it with a reason |
| Typed IR | `passes/explore/IR.hs`, `Typed.hs` | Checks the program's types. Each word is declared once, for both directions |
| Back to English | `passes/explore/Back.hs`, `Say.hs` | Renders the IR as sentences, which are parsed again to check the meaning |
| IR files | `passes/explore/Sexp.hs`, `bin/ir` | Writes and reads the IR as S-expressions |
| Engine | `passes/app/Engine.hs`, `harness/convert.py` | Writes tcgengine cards and checks them with the engine's own `tcg check` |

## Where it stands (2026-12-12, MEASURED)

| | work | dev |
| --- | --- | --- |
| Cards with rules text | 21,854 | 3,871 |
| Every sentence parsed | 16,192 | 2,811 |
| Compiled to one program | 15,875 | 2,751 |
| Full typed IR, no hole | 15,280 | 2,641 |
| IR file read back as the same IR | 15,280 of 15,280 | 2,641 of 2,641 |
| Said in English and parsed again to the same IR (abilities, sample) | 98.8% | 99.1% |
| Written for the engine | 11,732 | 2,020 |
| Accepted by the engine | 11,341 | 1,945 |

"Accepted" means the engine can read the card, not that it is right: cards are read at random after every change.
What is open, and in what order, is in [`docs/reports/typed-ir-8.md`](docs/reports/typed-ir-8.md).

## Use it

```sh
./bootstrap.sh      # installs the tools into .toolchain/ and .venv/ (Linux x86_64, macOS arm64); nothing goes to $HOME
./run.sh            # regenerates every result from the pinned inputs

bin/ir write < build/cards_work.tsv > build/work.ir        # the typed IR of every complete card
bin/ir check < build/work.ir                               # types, names and words; says what is wrong
bin/ir engine build/engine/headers_work.tsv < build/work.ir   # each card for the engine

tracker/run.sh && tracker/open.sh   # a page of all work cards: image, text, IR in each form, and what is wrong
```

The card data is not in the repository: `inputs/` holds its manifest and the split. The rules for working here are in
[`CLAUDE.md`](CLAUDE.md); the background in [`docs/arch.md`](docs/arch.md) and [`GENESIS.md`](GENESIS.md).
