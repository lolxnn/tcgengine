# The typed IR as text

S-expressions, for other software. Written and read by `passes/explore/Sexp.hs`; `bin/ir check < FILE` reads a file, checks the types and
names what is wrong. It looks like the engine's card language but is not it: that one is written by `passes/app/Engine.hs`.

```
(card "Essence Backlash"
  (oracle-id "f51ed0b4-c144-458e-b97c-618b9e1cf25d")
  (spell
    (target v1 1 (and spell Creature))
    (by you (counter-spell v1))
    (deal this (stat-of power v1) (controller-of v1))))
```

| Part | Form |
| --- | --- |
| Card | `(card "name" (oracle-id "...") ability ...)`; with two faces, `(face 1 ability ...)` and `(face 2 ability ...)`; a face without text is left out |
| Ability | `(spell ...)`, `(static ...)`, `(triggered event ...)`, `(activated (cost statement ...) ...)`, `(keyword k)`, `(as-enters ...)`, `(additional-cost ...)`, `(alternative-cost ...)`, `(chapter "I" ...)`; one that could not be read: `(unread stage ("reason" ...) "text")` |
| In an ability, in this order | `(only-if condition)`, `(limit l)`, `(target name number description)`, statements, `(modes number (mode ...) ...)` |
| Number of things | `2`, `(up-to 2)`, `(at-least 1)`, `(between 1 3)` |
| Statements | `(by player act)`, `(choose name player number description)`, `(may player ...)`, `(if condition (then ...) (else ...))`, `(for-each name player ...)`, `(repeat n ...)`, `(lasting duration subject change ...)`, `(later event ...)`, `(replace event ...)`, `(let-x n)`, `(block ...)`; anything else is a fact: `(deal this 2 v1)` |
| Names | `v1`, `v2`, ...; `(as v1 statement)` names what was done. `_` is a name that nothing uses |
| Things | `this`, `v1`, `(some name number description)`, `(every name description)`, `(granted ability)` |
| Words | Small letters: words of the IR. A capital: names of the game (`Elf`). `\|so\|`: a word with other signs. `;` starts a comment |

The words themselves are declared in `passes/explore/Typed.hs`. A word that is not there, a name that is not defined or defined twice, and a
type that does not fit are errors.

MEASURED (2026-12-12): every card with a full IR, written and read again, is the same IR: 15,280 of 15,280 on work, 2,641 of 2,641 on dev.
`run.sh` writes these numbers to `results/ir_*.tsv`.

Names of the game are checked: a subtype, counter, keyword, keyword action or mana symbol must be one of the lexicon
(`generated/Names.hs`, generated with the GF lexicon), or a keyword the grammar writes itself. A misspelt one is refused.
`bin/ir write` writes only cards whose text has a full IR. `bin/ir read` writes every card (below).

## Every card: `unread`

Every card has an IR (plan, phase 5). An ability that a stage could not read stays in its place in the card as
`(unread stage ("reason" ...) "text")`, and the card's other abilities are read as usual:

```
(card "Impetuous Devils"
  (oracle-id "01add64a-205d-4c0e-a393-89e7a1a0ea44")
  (keyword trample)
  (keyword haste)
  (unread parse
    ("not parsed: when ~ attacks , up to # 1 target creature defending player controls blocks it this combat if able .")
    "when ~ attacks , up to # 1 target creature defending player controls blocks it this combat if able .")
  (triggered (at-beginning (step-of the end-step)) (by you (sacrifice this))))
```

| Stage | When | Reasons |
| --- | --- | --- |
| `parse` | a sentence of the ability did not parse, or it is a frame (class level, ...) | `not parsed: <sentence>` for each, and what else the compiler found |
| `reference` | a reference could not be bound | `reference Unbound`, `reference Ambiguous`, `reference Blocked` |
| `compile` | the compiler refused it, it acts on itself, or it uses a name that no ability kept defines | the compiler's reason, `acts on itself`, `name out of scope` |
| `type` | the typed IR has a hole, a type error, or no way back | `hole: <sort> <word>/<arguments>`, the type error, `no way back from the IR`, `name out of scope` (a name the IR does not keep) |

The stage is the first that refused the ability; an ability counts once. The text is the ability's sentences as the grammar
normalizes them. Names are checked on what is kept: when an ability is unread, an ability that used a name it defined is
unread too. An unread ability is never said (`bin/oracle say` writes a `;` line for it) and never converted to the engine.

MEASURED (2026-12-14, `results/total_*.tsv`, written by `run.sh`): every card has an IR that reads back, 21,854 of 21,854 on
work and 3,871 of 3,871 on dev. Cards with a full IR are unchanged (15,285 and 2,641; on work each is the same text as
`bin/ir write`). Unread abilities, work: 7,728 of 40,894 (parse 6,592, reference 280, compile 92, type 764); dev: 1,451 of
7,279 (parse 1,242, reference 57, compile 15, type 137).

Not yet: a hole for one statement in an ability that is otherwise read (an ability with one unparsed sentence is unread
whole), and holes that carry what report 10, section 6 lists (the parsed spans, the names in scope).

## From and to Oracle text: `bin/oracle`

For other software that has cards, not this repository's tables. Both directions need the compiled grammar (`bin/build-grammar`).

- `bin/oracle read < CARDS`: Scryfall card objects (a JSON list or one object a line; the fields used are `name`, `oracle_id`,
  `type_line`, `oracle_text`, `card_faces`) to an IR file. Each card is split, normalized and parsed as the measured cards are,
  then compiled and typed (`ir read`). Every card is written; an ability that could not be read is `unread` (above).
  Nothing is guessed.
- `bin/oracle say [TYPES] < FILE`: an IR file back to English, an ability a line: the first sentence the grammar proposes
  that compiles to the same IR. The words are the grammar's normalized tokens (`# 1`, `{ 2 }`, `~` for the card's name), not
  printed typography. An ability with no such sentence is a `;` line that says why. TYPES (oracle id, face from 1, type line;
  tab-separated) gives the type lines; only "Equipment" changes what is said ("equipped creature").

MEASURED (2026-12-13, 300 random work cards, seed 13): `read` gave 220 cards a full IR, each the same as
`bin/ir write` on the batch rows; 7 s on 10 cores. (Then the other 80 were `;` lines; since 2026-12-14 they are cards with
`unread` abilities.) `read` then `say` gives the same output as `say` on the batch rows. Of the 385 abilities of the
220 cards, 379 are said and 6 have no sentence. Every sentence that the batch circle says for these cards, `say` says too. It
also says some that the circle cannot, because the circle reads a row alone: a line of several keywords, and two sentences
the compiler joins into one ability.

## To the engine's card language

`bin/ir engine HEADERS < FILE` writes each card for the engine, or says which word it has no case for. The file holds only what the text says;
name, cost, types and size come from HEADERS (`build/engine/headers_work.tsv`, made by `harness/convert.py`).

MEASURED (2026-12-11): from the file and from the text the result is the same for all 15,272 work cards, refusals included.
