---
name: convert-card
description: Convert a Magic card's raw description (cards/raw/<slug>--<oracle_id>.txt) into a .card S-expression source under cards/oracle/, exactly and never approximated. Use when writing, fixing or reviewing card definitions, or when a set needs cards converted after an engine wave.
---

# Converting cards to `.card` sources

The card language is S-expressions for the LLM and the interpreter. Human readability doesn't
matter. **The full grammar is `docs/card-authoring.md`. Read it before converting**, because it's
kept in sync with `crates/tcg-dsl/src/compile.rs` and grows every wave.

## Non-negotiables

1. **Never approximate (SPEC P1).** Write a card only if *every* sentence of its Oracle text maps
   exactly to constructs in `docs/card-authoring.md`. If one clause is missing ("can't be
   regenerated", "you may", "unless its controller pays"), do **not** write the card. Report it as
   blocked and name the missing construct. Incinerate is not "3 damage".
2. **Identity = Oracle ID.** Every real card has `(oracle-id "…")`. One file per Oracle card:
   `cards/oracle/<name-slug>--<oracle_id>.card`, using the same stem as `cards/raw/…txt`. Never
   duplicate a card for a reprint. Set membership lives in `cards/sets/<set>.tsv`.
3. Take names, IDs, costs and P/T from the raw file (or `cards/sets/<set>.tsv`), never from
   memory. When converting many cards, generate the files with a script that looks IDs up in the
   tsv, so a typo can't break identity.
4. Ignore reminder text in parentheses. Basic lands: type line only (305.6 gives their mana).

## Workflow

```sh
cat cards/raw/<slug>--<id>.txt                 # exact Oracle text, cost, type line, P/T
$EDITOR cards/oracle/<slug>--<id>.card         # one (card ...) form
./target/release/tcg check cards/oracle/<file> # compile + engine capability gate (CR rule if gated)
./target/release/tcg fmt cards/oracle/<file>   # canonical layout
./target/release/tcg set-status cards/sets/m12.tsv [--missing]   # progress per set
```

Build the CLI first if needed: `cargo build --release -p tcg-cli`. After a batch, run the
real-card gate (see the `engine-testing` skill): every converted card must get played in random
games with oracles on.

## Phrasing → construct cheat sheet (verify against docs/card-authoring.md)

- "target creature" → `creature-permanent`. Bare `creature` also matches creature *spells*;
  use it only inside `(and spell creature)`.
- "any target" → `any`. "target player or planeswalker" → `player-or-planeswalker`.
- "nonblack creature" → `(and creature-permanent (not black))`. "creature with flying" →
  `(and creature-permanent (has flying))`. "noncreature spell" → `(and spell (not creature))`.
- "X gets +A/+B and gains K until end of turn" → two actions on the same target.
- "Creatures you control get …" / "Destroy all creatures" → `(for-each SEL … it …)`.
- "This creature can't block and can't be blocked." → two statics.
- Keywords: `first-strike`, `double-strike` (hyphenated); landwalk is `islandwalk` etc.;
  `(protection red)`, `(protection creatures)`.
- Targets are declared before any action, in Oracle order.

- Activated abilities: `(activated {U}{T} (target p player) (mill 2 p))`; mana abilities:
  `(activated {T} (add {G}))`, "one mana of any color" → `(add-one-of {W}{U}{B}{R}{G})`.
- Token names follow 111.4: unnamed tokens are "<subtypes> Token" (`"Saproling Token"`).
- "Target creature you control" → `(you-control creature-permanent)`. An ability may target its
  own source (only a spell or ability *on the stack* can't target itself, 115.5).
- Check lands: `(static (enters-tapped-unless (you-control (or swamp mountain))))` plus
  `(activated {T} (add-one-of {B}{R}))`.
- Partial matches stay unwritten: Incinerate's "a creature dealt damage this way can't be
  regenerated" needs a "dealt damage this way" condition, not an unconditional
  `cant-be-regenerated`.

## Common mistakes seen so far

- Forgetting `(oracle-id …)` or copying the wrong one. Always use the tsv/raw file.
- Writing a card when only part of its text is supported (P1 violation). `tcg check` can't catch
  this. Only careful reading can.
- Using `creature` where a permanent is meant (it would also make creature spells targetable).
