# Card authoring guide (for LLMs and humans)

This is the reference for turning a raw card description into a `.card` source. The card
language is a set of S-expressions designed for exact, unambiguous translation, not for human
prose. **Keep this file in sync with `crates/tcg-dsl/src/compile.rs`**: every construct the
compiler accepts is listed here, and nothing else.

## Workflow

1. Input: `cards/raw/<name-slug>--<oracle_id>.txt` (made by `tcg scryfall extract`). It holds the
   Oracle text, mana cost, type line, P/T and a heuristic triage.
2. Output: `cards/oracle/<name-slug>--<oracle_id>.card`, with **exactly one card per file**, using
   the same stem as the raw file.
3. Check it: `tcg check cards/oracle/<file>.card`. The compiler reports syntax and type errors
   with line:column. The engine reports features it doesn't implement yet, with the CR rule.
4. Format it: `tcg fmt cards/oracle/<file>.card`.

## Absolute rules

- **Never approximate (P1).** Write a card only if *every* sentence of its Oracle text is
  expressed exactly by the constructs below. Otherwise don't write the file. Instead, report
  the card as blocked and name the missing construct (and its CR rule if you know it).
- **Identity is the Oracle ID.** Every real card has `(oracle-id "…")`, copied from the raw file.
  Names are display text only. One file per Oracle card: a reprint in another set uses the same
  file.
- Ignore reminder text (in parentheses). Rules come from the Oracle text, not the reminder.
- Basic land mana abilities are intrinsic (CR 305.6): write only the type line for basic lands.
- Use lowercase, hyphenated symbols. Strings use double quotes. `;` starts a comment.

## Card form

```
(card "NAME"
  (oracle-id "UUID")
  (cost {2}{G})                    ; omit for lands / cards without a mana cost
  (types SUPERTYPE... TYPE...)     ; e.g. (types creature), (types basic land), (types legendary creature)
  (subtypes elf druid)             ; lowercase, one symbol per subtype
  (pt 2 2)                         ; creatures only; required for creatures
  (keywords flying vigilance)      ; see Keywords
  ABILITY...)
```

Card types: `artifact battle creature enchantment instant kindred land planeswalker sorcery`.
Supertypes: `basic legendary snow world`. Mana symbols: `{0}`..`{N}`, `{W} {U} {B} {R} {G} {C}`,
and `{T}` (activation costs only).

## Abilities

| Form | Meaning |
|---|---|
| `(spell PART...)` | The spell ability of an instant or sorcery. |
| `(triggered (when enters) PART...)` | "When this enters, …" (603.6a) |
| `(triggered (when dies) PART...)` | "When this dies, …" (700.4, looks back in time 603.10a) |
| `(activated COST PART...)` | "COST: effect". COST is mana symbols, possibly with `{T}`. If the ability has no target and only adds mana, it's a mana ability (605.1a). |
| `(static (gets SELECTOR P T))` | "SELECTOR get +P/+T" (layer 7c; negative numbers allowed) |
| `(static (prevent-damage N RECIPIENTS))` | "Prevent N of each damage event dealt to RECIPIENTS" |

`PART` is a target declaration or an action. Declare all targets first, in Oracle order:

| Form | Meaning |
|---|---|
| `(target NAME SELECTOR)` | "target …". NAME is any symbol, used by the actions below. |
| `(deal N T)` | "deals N damage to T". T must be limited to players/permanents. |
| `(counter T)` | "Counter T". T must be limited to spells. |
| `(destroy T)` | "Destroy T". T must be limited to permanents. |
| `(draw N [P])` | "P draws N" (default: you). P is `you` or a player target. |
| `(gain-life N [P])` | "P gains N life" |
| `(lose-life N [P])` | "P loses N life" |
| `(add MANA)` | "Add MANA" |
| `(pump-until-eot T P T)` | "T gets +P/+T until end of turn" |

## Selectors

Built-in: `anything player permanent spell you`, every card type (`creature`, `land`, …).
Combinators: `(and S...)`, `(or S...)`, `(not S)`, `(you-control S)`.
Prelude (`cards/prelude.card`): `any` (115.4: creature, player, planeswalker or battle) and
`creature-permanent`.

"target creature" means a creature permanent: `creature-permanent`. Bare `creature` also matches
creature *spells* and is right only for things like "counter target creature spell"
(`(and spell creature)`).

## Keywords

Bare symbols: `flying reach haste vigilance defender trample deathtouch lifelink menace
indestructible first-strike double-strike prowess`; and `(ward COST)`. The compiler accepts all
of them, but the engine plays only those whose rules exist. `tcg check` says which.

## Examples

```
(card "Llanowar Elves" (oracle-id "68954295-54e3-4303-a6bc-fc4547a4e3a3")
  (cost {G}) (types creature) (subtypes elf druid) (pt 1 1)
  (activated {T} (add {G})))

(card "Shock" (oracle-id "…") (cost {R}) (types instant) (spell (target t any) (deal 2 t)))

(card "Divination" (oracle-id "…") (cost {2}{U}) (types sorcery) (spell (draw 2)))
```

A card that is **blocked**, like Incinerate ("…can't be regenerated this turn"), needs a
regeneration-prevention construct. Do not write it as plain 3 damage.
