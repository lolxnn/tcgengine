# IR v2: the card language

The design of the card language: its levels, syntax, types, programs, rules, triggers, costs and
static checks. It makes `docs/architectures/v0.5.md` §5.5–§5.7, §5.9 and §7 concrete, and code
comments cite it by section number, so sections are never renumbered. The stress catalog
(`docs/architectures/stress-catalog.md`) is written in it.

**What is authoritative.** The concepts and rules of §0–§13 hold. The vocabulary doesn't stop
here: forms have been added since 2026-11-17 and a few were renamed (`record` is `remember`,
`change-targets` is `choose-new-targets`). For the forms that exist today, the compiler
(`crates/tcg-lang/src/compile/`), the prelude (`cards/prelude.card`) and the card-conversion
skill are authoritative; the examples here show the shape of the language, not its full word list.

Rule numbers were checked with `cargo cr` against the CR effective Nov 6, 2026. Oracle text in the
examples is quoted from `cards/raw/`.

---

## 0. Design rules

| # | Rule | Consequence |
|---|---|---|
| R1 | **One form per CR concept.** The core language has no sugar. Convenience lives in the prelude as definitions written in the core language. | The kernel knows the core forms only; the prelude can grow without kernel changes. |
| R2 | **Names, not pronouns.** "It", "that creature", "the exiled card" are resolved by the author into binding names. Nothing is resolved at runtime. | Reference resolution is the LLM's job and is checked by type and scope (§13). |
| R3 | **Store only what the CR doesn't derive** (v0.5 B.12). | Not authored: color (202.2), mana value (202.3), whether an ability is a mana ability (605.1a), layers (613), look-back (603.10a), self-replacement (614.15). |
| R4 | **Typed.** Every expression has a type; ill-typed or out-of-scope references are rejected with spans. | |
| R5 | **Total** (P13, v0.5 §5.7.3). No recursion; loops range over sets fixed on entry or counts evaluated once. | Every program terminates. |
| R6 | **Canonical.** One IR per meaning, so two independent conversions can be compared (v0.5 §7). | Binding names are alpha-normalized; unordered lists are sorted; spans aren't hashed. |
| R7 | **Every core form has a CR anchor and a capability flag.** | The gate rejects a card naming the form and the rule it needs. |
| R8 | **Readability for humans is not a goal.** The surface is for the LLM and the compiler. | No parsing complexity for prettiness. |

---

## 1. Three levels

```
core language     forms the kernel understands (this document, §4–§11)
   ▲ expands to
prelude           definitions in the core language: keywords, 701 keyword actions, selectors,
                  predefined tokens, templates ("unless pays", "each player …")
   ▲ used by
cards             one file per Oracle card, cards/oracle/<slug>--<oracle_id>.card
```

- The prelude is loaded once per `CardDb`; its call graph must be acyclic (R5).
- Prelude **keywords are not expanded at compile time** (v0.5 §5.9). A card stores
  `(keyword flying)`; the expansion into rule templates happens when the projection instantiates
  the object's abilities. A prelude **verb or selector** is expanded at compile time.
- Every prelude definition carries its CR anchor; a definition is itself subject to the gate.

---

## 2. Surface syntax

```
file      = form*
form      = "(" head item* ")"
item      = form | atom | keyarg
keyarg    = ":" symbol item            ; named argument, order-insensitive
atom      = symbol | string | integer | mana
mana      = ("{" pip "}")+             ; {2}{G}{G}, {X}, {T} only inside (cost …)
comment   = ";" to end of line
```

- Symbols are lowercase with hyphens. Strings are only card names and Oracle IDs.
- Positional arguments come first, then named arguments (`:by p`, `:to hand`).
- The reader produces a generic tree with spans (v0.5 §9.1); the compiler does everything else.

---

## 3. Types

| Type | Values | Notes |
|---|---|---|
| `Bool` | `true`, `false` | |
| `Int` | checked integers | bounded by `max_magnitude` (v0.5 §5.12) |
| `Player` | one player | |
| `Players` | a set of players | iterated in APNAP order (101.4) |
| `Object` | one object (permanent, card, spell, ability on the stack) | a **Live** or **Moved** reference (§6.2) |
| `Objects` | a set of objects | iterated in canonical object order unless stated |
| `Mana` | a mana amount with types | `{2}{G}`; `(one-of W U)` for a choice |
| `Cost` | a cost program (§10) | |
| `Zone` | `library hand battlefield graveyard stack exile command` | |
| `Step` | `untap upkeep draw main1 beginning-of-combat declare-attackers declare-blockers combat-damage end-of-combat main2 end cleanup` | |
| `Color`, `CardType`, `Supertype`, `Subtype`, `CounterKind`, `CardName` | domain values | finite domains (§7.8) |
| `Event` | a matched event | only inside triggers and replacements |
| `Rule` | a rule template (§8) | only inside `static`, `effect`, `add-ability` |
| `Ability` | an ability (§5) | only inside `add-ability`, copy exceptions, tokens |

Sets of one element and single values are distinct types; `(the s)` asserts a singleton.

---

## 4. Card files

```lisp
(card "Primordial Hydra"
  (oracle-id "…")
  (cost {X}{G}{G})
  (types creature)
  (subtypes hydra)
  (pt 0 0)
  ABILITY…)
```

| Field | Form | Anchor |
|---|---|---|
| identity | `(oracle-id "uuid")`; invented test cards may omit it | |
| layout | `(layout normal | split | mdfc | transform | adventure | …)`; default `normal` | 709–712, 715 |
| faces | single face: fields inline; otherwise `(face "Name" FIELD… ABILITY…)` per face | 712 |
| mana cost | `(cost {…})`; absent means no mana cost, which is not `{0}` | 202.1b |
| color indicator | `(color-indicator red …)` | 204 |
| types | `(supertypes …)`, `(types …)`, `(subtypes …)` | 205 |
| P/T | `(pt P T)` with integers, or `(pt * *)` plus a characteristic-defining static (§8.2) | 208, 604.3 |
| loyalty, defense | `(loyalty N)`, `(defense N)` | 209, 310 |
| abilities | in printed order; the order defines ability indices (`AbilityPath`, v0.5 §5.5.2) | 113 |

Tokens are defined with `(token-def …)`, the same fields without `oracle-id` or `cost`, inline
in `create-token` or by name in the prelude (predefined tokens, 111.10). Unnamed tokens get their
name from 111.4.

---

## 5. Abilities

| Form | Meaning | Anchor |
|---|---|---|
| `(spell HEADER… BODY…)` | spell ability of an instant or sorcery | 113.3a |
| `(activated COST OPTS… HEADER… BODY…)` | activated ability | 602 |
| `(triggered PATTERN OPTS… HEADER… BODY…)` | triggered ability | 603 |
| `(static OPTS… RULE…)` | static ability: one or more rule templates | 604 |
| `(keyword NAME ARG…)` | keyword ability; behavior from the prelude, identity kept (§11) | 702 |

### 5.1 Header: what is chosen when the ability is put on the stack

| Form | Meaning | Anchor |
|---|---|---|
| `(target NAME SET)` | one target from SET; binds NAME (Live) | 115, 601.2c |
| `(target NAME SET :count N)` / `:up-to N` | N targets / up to N targets; binds an `Objects` | 115.1, 601.2c |
| `(target NAME SET :divide QTY)` | targets with a division of QTY announced on casting | 601.2d |
| `(modes :min A :max B (mode BODY…)…)` | modal; modes chosen on casting | 700.2, 601.2b |
| `(additional-cost COST)` | additional cost of a spell; its bindings are visible to the body | 601.2f, 118.8 |
| `(x :min A :max B)` | constraints on X when the cost contains `{X}` | 107.3 |

Target sets range over all zones the selector names; "any target" is the prelude selector
`any-target` (115.4).

### 5.2 Options

| Option | Meaning | Anchor |
|---|---|---|
| `:zone Z` | the ability functions from zone Z instead of the default | 113.6 |
| `:timing sorcery` | activate only as a sorcery | 602.5d |
| `:only-during your-turn` | activation restriction | 602.5b |
| `:if COND` | intervening-if condition of a trigger | 603.4 |
| `:once-per-turn` | activation or trigger limit | 602.5b |

Defaults (R3): abilities of permanents function on the battlefield; spell abilities on the
stack; 113.6 exceptions are stated with `:zone`.

---

## 6. Programs

A program is the body of a spell, activated or triggered ability, a cost, a replacement or a
delayed trigger. It runs on the interpreter of v0.5 §5.7 with an explicit continuation. Statements
run in order (608.2c); each verb proposes its events and they are applied before the next
statement, unless inside `together`.

### 6.1 Statements

| Form | Meaning | Anchor |
|---|---|---|
| `(do S…)` | sequence (bodies are implicit sequences) | 608.2c |
| `(as NAME S)` | bind the result of statement S (§6.2) | |
| `(let NAME EXPR)` | bind a value or set, evaluated now (Result) | 608.2h |
| `(choose NAME SET :by P [:count N | :up-to N] [:hidden])` | P chooses objects from SET; if fewer than N exist, all of them (609.3); `:hidden` means only P sees the choice | 609.3, 701.23 |
| `(choose-player NAME PLAYERS :by P)` | P chooses a player | |
| `(choose-number NAME :by P :min A :max B)` | P chooses a number | 107.1 |
| `(choose-value NAME DOMAIN :by P [:except SET])` | P chooses a color, type, name … (§7.8) | v0.5 §5.10 |
| `(may :by P S…)` | P chooses yes or no; result `Bool` ("if you do") | 608.2d |
| `(if COND S… [:else S…])` | conditional | |
| `(for-each NAME SET S…)` | SET fixed on entry; players in APNAP order (101.4), objects in canonical order | 101.4 |
| `(for-each NAME SET :collect ACC S… (yield EXPR))` | as above, gathering yielded values into ACC | |
| `(repeat N S…)` | N evaluated once, on entry | |
| `(together S…)` | **simultaneity**: the `Decide`s inside run in program order (APNAP when inside `for-each` over players); the events proposed inside are collected and proposed as **one batch** at the end. Expressions inside read the state as it was at entry. | 101.4, 608.2c |
| `(pay NAME COST :by P [:optional])` | P pays a cost during resolution; result `Bool` | 118.12 |
| `(effect DURATION RULE…)` | create a recorded continuous effect (§8.6) | 611.2 |
| `(delayed PATTERN [:once] [:until PATTERN] BODY…)` | create a delayed triggered ability | 603.7 |
| `(record KEY EXPR :on OBJ)` | add a value to a note on an object, for its linked abilities; notes are sets, so an ability that triggered twice records both (Panharmonicon ruling; S7) | 607 |
| verbs | §6.3 | |

Conditions and quantities are expressions (§7).

### 6.2 Bindings

| Kind | Produced by | Semantics |
|---|---|---|
| **Live** | targets, `choose`, `let` of an object set, trigger pattern names | An object reference subject to 400.7. If the object changed zones, characteristic reads use its last known information (608.2h) and actions on it do nothing. |
| **Moved** | a verb that moves objects (`move`, `destroy`, `sacrifice`, `discard`, `create-token`, …) under `as` | The object(s) in the new zone (400.7j). Stale if moved again. |
| **Result** | `let` of an `Int`/`Bool`/domain value; `as` on a verb returning a value (damage dealt, `pay`, `may`) | A value. |

- Quantities that mention a binding are **evaluated at use** (608.2h): "gets +2/+0, then deals
  damage equal to its power" reads the power after the pump.
- Scope is lexical: a binding is visible to the statements after it in the same body, and inside
  nested bodies. Header bindings (targets, additional costs, X) are visible to the whole body.
- Every name bound must be read; where a form requires a name nobody reads, it is `_` (§13, check 8).
- **Notes** (`record`) outlive the program: they live on the object until it changes zones
  (400.7) and are part of its last known information. That is what links Oblivion Ring's two
  abilities (607.2a) and stores "the chosen creature type".

### 6.3 Core verbs

Each verb proposes events of the kinds in v0.5 §5.3.1. Verbs on sets propose one event per
object, in one batch.

| Verb | Event kind | Returns | Anchor |
|---|---|---|---|
| `(move OBJS :to ZONE [:position top|bottom|N] [:tapped] [:face down] [:under P] [:attached-to O])` | `Move` | Moved | 400.7, 110.2a |
| `(destroy OBJS [:no-regenerate])` | `Destroy`; the flag makes regeneration shields not apply (701.19c) | Moved | 701.8 |
| `(sacrifice OBJS)` | `Sacrifice`; OBJS must be controlled by the sacrificer | Moved | 701.21 |
| `(discard OBJS)` | `Discard` | Moved | 701.9 |
| `(counter OBJ)` | `Counter` | Moved | 701.6 |
| `(draw P N)` | N `Draw` events, one at a time | Moved | 121.2 |
| `(damage SOURCE QTY TO)` | `Damage` (+ result events, v0.5 §5.3.1) | Int dealt | 120 |
| `(gain-life P QTY)`, `(lose-life P QTY)` | `LifeGain`, `LifeLoss` | Int | 119 |
| `(put-counters TO KIND QTY)`, `(remove-counters FROM KIND QTY)` | `PutCounters`, `RemoveCounters` | Int | 122 |
| `(create-token DEF QTY [:under P] [:tapped] [:attacking])` | `CreateTokens` | Moved | 111, 701.7 |
| `(tap OBJS)`, `(untap OBJS)` | `Tap`, `Untap` | | 701.26 |
| `(add-mana P MANA)` | `AddMana` | | 106 |
| `(attach OBJ TO)`, `(unattach OBJ)` | `Attach`, `Unattach` | | 701.3 |
| `(phase-out OBJS)`, `(phase-in OBJS)` | `PhaseOut`, `PhaseIn` | | 702.26 |
| `(turn-face OBJ up|down)`, `(transform OBJ)`, `(convert OBJ)` | `TurnFace`, `Transform`, `Convert` | | 708, 701.27, 701.28 |
| `(reveal OBJS :to PLAYERS)`, `(look-at OBJS :by P)` | `Reveal` / knowledge only | | 701.20 |
| `(shuffle P)` | `Shuffle` | | 701.24 |
| `(random NAME KIND)` | `Random` (coin, die); prelude `flip-coin` | Result | 705, 706 |
| `(become-copy OBJ OF [:except RULE…])` | a layer-1 recorded effect | | 707, 707.9b |
| `(copy-spell OBJ :by P [:new-targets])` | `CopySpell` | Moved | 707.10 |
| `(change-targets OBJ :by P [:optional])` | target changes | | 115.7 |
| `(set-designation P KIND)` | `SetDesignation` | | 726, 727, 732 |
| `(end-turn)` | the 725 procedure | | 725.1 |
| `(extra-turn P)` | a turn-structure edit | | 500.7 |
| `(lose-game P)`, `(win-game P)` | `LoseGame`, `WinGame` | | 104 |

Not in the core because they are compositions (prelude, §12): exile, return to hand, put onto the
battlefield, mill, scry, surveil, search, fight, proliferate, investigate, double, regenerate,
"unless pays", "each player …". A new 701 action becomes a core verb only if a CR replacement or
trigger pattern distinguishes it from its lowering (v0.5 §5.3.1).

---

## 7. Expressions

### 7.1 References

| Form | Meaning |
|---|---|
| `this` | the object the ability belongs to: the spell for a spell ability; the source permanent or card for other abilities (last known information if it's gone) |
| `you` | the controller of the ability (603.3a for triggers); for a static, the controller of its source |
| NAME | a binding |
| `(controller-of O)`, `(owner-of O)` | players |
| `(enchanted)`, `(equipped)` | the object `this` is attached to |
| `(event-source)`, `(event-amount)`, `(event-count)`, … | fields of the matched event, inside triggers and replacements; patterns can also bind names (§9) |
| `it` | inside `affect`: the object or player the mod is applied to |
| `(new-object O)` | the object O became after its last zone change; valid only where 400.7e or 400.7f lets the ability find it (checked from the trigger kind; S12) |
| `this-ability` | the ability itself, for "only once each turn" |

### 7.2 Players

`you`, `(players)`, `(opponents)` (of `you`), `(opponents-of P)`, `active-player`,
`(defending-player)` (combat), `(players :where PRED)`.

### 7.3 Object sets

`(objects :in ZONE… :where PRED)`. Defaults: zone `battlefield`. Prelude shorthands:
`(permanents PRED)`, `(spells PRED)`, `(cards-in P ZONE [PRED])`, `creature-permanent`,
`any-target`.

### 7.4 Object predicates

Predicates have an implicit subject.

| Predicate | Meaning | Anchor |
|---|---|---|
| `(type T)`, `(subtype S)`, `(supertype S)` | characteristics from the projection | 205 |
| `(color C)`, `colorless`, `multicolored` | | 105 |
| `(has K)` | has keyword ability K (keyword identity) | 702 |
| `(named N)`, `(same-name-as O)` | | 201 |
| `(controlled-by P)`, `(owned-by P)` | | 108.3, 110.2 |
| `tapped`, `untapped`, `attacking`, `blocking`, `token`, `nontoken` | statuses and designations | 110.5, 111 |
| `(power OP Q)`, `(toughness OP Q)`, `(mana-value OP Q)` | comparisons on projected values | 208, 202.3 |
| `(counters KIND OP Q)` | | 122 |
| `other` | not `this` | |
| `(is O)`, `(in OBJS)` | identity | |
| `(attached-to O)` | | 301.5, 303.4 |
| `(and P…)`, `(or P…)`, `(not P)` | | |

Predicates read the projection only (P5), never printed values. `(holds O PRED)` is the condition
that object O satisfies PRED (e.g. `(holds this tapped)`). `(sources PRED)` is the set of damage
sources (609.7a: permanents, spells, objects referred to on the stack).

### 7.5 Quantities

Integers; `x` (107.3; on a permanent, the X of the spell it was, 107.3m and 400.7d);
`(count SET)`; `(power O)`, `(toughness O)`, `(mana-value O)`, `(life P)`,
`(counters O KIND)`; `(+ A B)`, `(- A B)`, `(* A B)`, `(half-up Q)`, `(half-down Q)`,
`(max A B)`, `(min A B)`; `(recorded O KEY)`; a Result binding;
`(this-turn PATTERN)`, the number of events matching PATTERN this turn (§7.7).

### 7.6 Conditions

`(< A B)`, `(<= …)`, `(= …)`, `(>= …)`, `(> …)`; `(exists SET)`, `(none SET)`; `(and …)`,
`(or …)`, `(not …)`; a Bool binding (`may`, `pay`); `your-turn`; `(during STEP)`.

### 7.7 Turn history

"This turn" questions (bloodthirst, "if a creature died this turn", "the number of spells cast
this turn") are answered from a **per-turn event index** kept by the kernel in base state: the
events of the current turn, by kind. `(this-turn PATTERN)` counts matches with the same pattern
language as triggers (§9); `(this-turn-objects PATTERN NAME)` returns the objects bound to NAME in
the matching events (Sylvan Library's "cards drawn this turn"; S8). It is journaled like any state
and cleared when a turn begins.

### 7.8 Domains

| Domain | Values | Enumeration |
|---|---|---|
| `color` | W U B R G | listed |
| `card-type`, `supertype` | 205.2a, 205.4a | listed |
| `creature-type`, `land-type`, … | 205.3 lists | listed |
| `card-name` | every Oracle card name | descriptor (v0.5 §5.10) |
| `number` | `:min`..`:max` | range |

---

## 8. Rules: static abilities and recorded effects

A **rule** is a template instantiated as a rule object (v0.5 §5.5). Statics hold rules directly;
`effect` creates recorded ones with a duration.

### 8.1 Rules about objects: `affect`

`(affect SET MOD…)` applies each MOD to every object or player in SET (S9). For a static, SET is
re-evaluated on every projection; for a recorded effect it is fixed when the effect begins (611.2c).
Inside MOD, `it` is the affected object or player.

Player mods: `(protection QUALITY)` (702.16, incl. `everything`, 702.16j), `(life-cant-change)`
(a `forbid` on `LifeGain`/`LifeLoss` of that player), `(cant-cast PRED)`,
`(cant-activate :kind all|non-mana)`, `(max-hand-size Q)`, `(no-max-hand-size)`,
`(control-player P)` (724: P makes this player's decisions).

### 8.2 Characteristic mods (layer derived, never authored)

| Mod | Layer | Anchor |
|---|---|---|
| `(copy-of O [:except MOD…])` | 1 | 613.2a, 707.9b |
| `(control P)` | 2 | 613.1b |
| `(set-types T…)`, `(add-types T…)`, `(set-subtypes S…)`, `(add-subtypes S…)`, `(set-supertypes …)`, `(add-supertypes …)` | 4 | 205.1a, 205.1b |
| `(set-colors C…)`, `(add-colors C…)` | 5 | 105 |
| `(add-ability ABILITY)`, `(lose-ability K)`, `(lose-all-abilities)` | 6 | 613.1f |
| `(cda-pt QP QT)` (characteristic-defining) | 7a | 604.3 |
| `(set-base-pt P T)` | 7b | 613.4b |
| `(modify-pt P T)` | 7c | 613.4c |
| `(switch-pt)` | 7d | 613.4d |

Text-changing effects (layer 3) are gated until a catalog card needs them.

### 8.3 Rules about events

| Form | Meaning | Anchor |
|---|---|---|
| `(replace PATTERN (instead S…))` | replace the matched event with a program | 614.1a |
| `(replace PATTERN (modify FIELD VALUE…))` | rewrite fields of the matched event (zone, amount, tapped, controller, counters) | 614.1 |
| `(prevent PATTERN [:amount Q])` | prevention shield on damage events | 615 |
| `(forbid PATTERN)` | the event can't happen; checked before and after each replacement | 101.2 |
| `(replace PATTERN (may-modify :by P FIELD VALUE…))`, `(may-instead :by P S…)` | optional replacements ("you may …", "you may choose not to untap") | 614.1 |
| `(trigger-mod PATTERN :abilities-of SET (suppress))`, `(… (additional N))` | modify trigger matching: suppress, or trigger N additional times (S1) | 603.2d |

Entering-the-battlefield forms (614.1c–d), matched against the hypothetical projection
(614.12, v0.5 §5.4.5): `(as-enters S…)`, `(enters-with-counters KIND Q [:if COND])`,
`(enters-tapped [:unless COND])`. They are prelude templates over `replace` on `Move` to the
battlefield with `this` as the object.

### 8.4 Rules about player actions

| Form | Meaning | Anchor |
|---|---|---|
| `(cant-attack)`, `(cant-block)`, `(cant-be-blocked)` | mods inside `affect` | 508.1c, 509.1b |
| `(block-restriction PRED)` | can be blocked only by blockers matching PRED; e.g. flying | 509.1b |
| `(min-blockers N)` | menace | 509.1b |
| `(must-attack)`, `(must-block O)` | requirements, if able | 508.1d, 509.1c |
| `(cant-activate [:kind all|non-mana])` | on objects (Ice Cage, Pithing Needle) or players (split second) | 602.5 |
| `(cant-cast PRED)` on players, `(may-play-from ZONE PRED)`, `(extra-land-drops N)` | | 601.3, 305.2 |

### 8.5 Rules about costs, turns and the game

| Form | Anchor |
|---|---|
| `(cost-increase SPELLS MANA)`, `(cost-reduce SPELLS MANA)`, `(alternative-cost SPELLS COST)`, `(additional-cost-for SPELLS COST)` | 601.2f, 118.7–118.9 |
| `(skip STEP :of P)` | 500.11 |
| player mods under `affect` (§8.1): `(max-hand-size Q)`, `(no-max-hand-size)` | 402.2 |
| "can't lose / can't win": `forbid` on `LoseGame` / `WinGame` (concession excepted, 104.3a) | 104.3 |

### 8.6 Statics and recorded effects

```lisp
(static [:while COND] [:zone Z] RULE…)          ; 604, 611.3
(effect DURATION RULE…)                          ; 611.2, a statement
```

| Duration | Meaning | Anchor |
|---|---|---|
| `:end-of-turn` | "until end of turn", "this turn"; ends in cleanup with damage removal | 514.2 |
| `(:until PATTERN)` | until an event; ended by the kernel right after the event, never a trigger | 610.3, v0.5 §5.5.4 |
| `(:while COND)` | "for as long as": one-way; never starts if COND is false at the start | 611.2b |
| `:forever` | no stated duration | 611.2a |
| `(:next-time [:amount Q] [:this-turn])` | used up when it applies; an amount shield loses amount as it applies (S3) | 615.7, 615.8, 701.19a |
| `(:from PATTERN :until PATTERN)` | delayed start: inactive until the start pattern matches (S6) | 724.1 |

`(:until (turn-begins you))` is "until your next turn" (prelude `:until-your-next-turn`). A
`(:while COND)` duration of an ability's effect is watched from the moment the ability is put on
the stack (S4).

---

## 9. Triggers and event patterns

```lisp
(triggered PATTERN [:if COND] [:zone Z] HEADER… BODY…)
```

A pattern names an event kind, binds names to its participants and filters them with predicates.
Granularity defaults to once per matching event (603.2c); `(one-or-more PATTERN)` triggers once per
batch and binds sets (v0.5 §5.6). Look-back is derived from the event kind (603.10a), never
authored.

| Pattern | Event kind | Anchor |
|---|---|---|
| `(enters NAME PRED [:from ZONE])` | `Move` to the battlefield | 603.6a |
| `(leaves NAME PRED [:to ZONE])` | `Move` from the battlefield (look-back) | 603.6c, 603.10a |
| `(dies NAME PRED)` | `leaves` with `:to graveyard`, any permanent | 700.4 |
| `(moves NAME PRED :from Z :to Z)` | `Move` | 603.6 |
| `(cast NAME PRED [:by P])` | `Cast` | 601.2i |
| `(attacks NAME PRED)`, `(blocks NAME PRED)` | `AttackerDeclared`, `BlockerDeclared` | 508.3a, 509.3a |
| `(dealt-damage :source S PRED :to R PRED [:combat])` | `Damage`; binds S, R and `(event-amount)` | 120 |
| `(draws P)`, `(gains-life P)`, `(loses-life P)` | `Draw`, `LifeGain`, `LifeLoss` | |
| `(counters-put NAME PRED KIND)` | `PutCounters` | 122 |
| `(becomes-tapped NAME PRED)`, `(becomes-untapped …)` | `Tap`, `Untap` | |
| `(becomes-target NAME PRED [:by SOURCE PRED])` | `BecomeTarget` | 115 |
| `(step-begins STEP [:of P])`, `(turn-begins P)`, `(turn-ends P)` | `StepBegan`, `TurnBegan` | 503.1a |
| `(gains-control NAME PRED [:from-another])` | `ControlChanged` (synthetic, v0.5 §5.3.5) | 613.1b |
| `(adds-mana NAME :cause CAUSE)` | `AddMana`; CAUSE distinguishes tapping for mana and triggered mana abilities (S10) | 106, 605 |
| `(discards NAME P [:cause effect|cost])`, `(counters-put …)`, `(tokens-created [:under P])`, `(untaps …)` | `Discard`, `PutCounters`, `CreateTokens`, `Untap` | |
| `(ability-triggered A)` | `AbilityTriggered` (kernel-only; history only, S13) | 603.2 |
| `(state COND)` | state trigger, checked with SBAs | 603.8 |

Replacement patterns (§8.3) use the same language, matched against a proposed event instead of an
applied one.

---

## 10. Costs

```lisp
(cost COMPONENT…)
```

| Component | Meaning | Anchor |
|---|---|---|
| mana literal `{1}{R}`, `{X}` | | 118, 107.3 |
| `(tap)`, `(untap)` | `{T}`, `{Q}` | 107.5, 107.6 |
| `(sacrifice NAME SET [:count N])` | binds NAME (Live: "the sacrificed creature's power" is its last known information, 608.2h; Fling) | 701.21 |
| `(discard NAME SET [:count N])` | | 701.9 |
| `(exile-from NAME SET [:count N])` | e.g. "exile two cards from your graveyard" | 118 |
| `(remove-counters OBJ KIND N)` | | 122 |
| `(pay-life N)` | | 119.4 |
| `(tap-untapped NAME SET :count N)` | | 118 |

A cost program runs inside the casting journal scope (v0.5 §5.8). Its bindings are visible to the
ability's body. Whether an activated ability is a mana ability is derived (605.1a).

---

## 11. Keywords

`(keyword NAME ARG…)` stores the keyword's **identity**. Selectors (`(has flying)`), layer 6
(`(lose-ability flying)`) and protection queries see the identity, never the expansion.

| Class | Keywords | Mechanism |
|---|---|---|
| **Intrinsic**: named by a base-procedure rule | haste (508.1a, 602.5a), first strike and double strike (506.1, 510.4), deathtouch (120.4a, 704.5h), lifelink (120.3f), wither and infect (120.3), trample (changes the damage-assignment decision, 702.19b) | The kernel procedure reads the keyword identity. One ADR line each. |
| **Prelude** | flying, reach (block restriction), defender (`cant-attack`), vigilance (`forbid` the attack tap), menace (`min-blockers 2`), indestructible (`forbid` destroy, 702.12b), protection (four rules, 702.16), landwalk, intimidate, hexproof, shroud, ward, enchant, equip, prowess, bloodthirst, … | `(defkeyword NAME (PARAM…) ABILITY…)` in the prelude, expanded at instantiation. |

The criterion is mechanical: a keyword is intrinsic only if a rule outside 702 names it as part of
a kernel procedure, or it changes a kernel decision for which no rule hook exists. Banding and
other keywords no catalog card needs are gated.

---

## 12. Prelude (excerpt)

```lisp
; 701.13 Exile: a move with its own cause, so patterns can tell it apart.
(defverb exile (objs) (move objs :to exile :cause exile))

; 701.17a Mill: a plain move of the top cards (the `:cause mill` this excerpt once had was read by
; nothing, and was removed 2026-12-01).
(defverb mill (p n) (move (top-of-library p n) :to graveyard))

; "Each player …": APNAP choices, simultaneous actions (101.4).
(defverb each-player (p body) (together (for-each p (players) body)))

; "unless P pays COST"
(defverb unless-pays (p cost body)
  (as paid (pay paid cost :by p :optional))
  (if (not paid) body))

; 701.19a Regenerate: a used-up replacement of the next destruction this turn (S3).
; Destroy events flagged :no-regenerate don't match (701.19c).
(defverb regenerate (o)
  (effect (:next-time :this-turn)
    (replace (destroy d (is o) :regenerable)
      (instead (remove-damage d) (tap d) (remove-from-combat d)))))

(defkeyword flying ()
  (static (affect this (block-restriction (or (has flying) (has reach))))))

(defkeyword indestructible ()
  (static (forbid (destroy d (is this)))))

(defkeyword bloodthirst (n)
  (static (enters-with-counters +1/+1 n
            :if (> (this-turn (dealt-damage :source s any :to r (in (opponents)))) 0))))

(defselector any-target ()
  (or (players) (permanents (or (type creature) (type planeswalker) (type battle)))))
```

---

## 13. Static checks

1. **Types and scope**: every reference is bound, every argument has the expected type.
2. **Live after move**: a Live binding used after a statement that may move its object gets a
   warning; the author either means the moved object (bind the verb's result with `as`, Moved) or
   the last known information. Double conversion surfaces disagreements (v0.5 §7).
3. **Totality** (R5): no recursion in the prelude; loop bounds fixed on entry.
4. **Header discipline**: targets, modes, X and additional costs only in the header.
5. **Verb legality by type**: `sacrifice` requires permanents the actor controls; `counter`
   requires stack objects; `discard` requires cards in a hand.
6. **Capability gate**: every form and prelude definition has a capability flag and CR anchor.
7. **Derivations** (R3): mana-ability status, layers, look-back, self-replacement are computed and
   stored in the compiled form, never read from the source.
8. **Every name is read** (2026-12-01, `docs/MASTER_PLAN.md` step 1b): a name a card or a prelude
   definition binds and never reads is an error, since the text it stands for then does nothing or the
   code reads something else in its place. Where a form can't be written without a name (a pattern's
   object, a cost's, `for-each`, `some-player`, the name in a pair option such as `:source (_ PRED)`),
   an unread one is `_`: it binds nothing anyone can read, may appear any number of times, and is never
   renamed by prelude hygiene. Where the name is optional (a player pattern's NAME, `:amount N`,
   `:caster P` …) it is left out, and `_` is refused; so is `_` for `let`, `as`, `target` and the
   `choose` forms, which do nothing when their result isn't read. A name never changes what a form
   matches: `:each-player` gets a player of the compiler's when none is written (`Cx::unread`,
   `Blank`; tests `crates/tcg-lang/tests/unread_names.rs`).
9. **Every parameter is used** (2026-12-01, `docs/MASTER_PLAN.md` step 1c): a prelude definition's
   parameter its body never mentions is refused as the prelude loads, since a card's argument would be
   dropped without a word. The exceptions are the keywords whose arguments a kernel procedure reads from
   the keyword itself (`KERNEL_READS_ARGS`: kicker and morph costs, the deck limit), each listed with
   where it is read (`prelude::unmentioned`).
10. **X is set by something** (2026-12-01, `docs/MASTER_PLAN.md` step 1a): the kernel reads an X no cost
    announced as 0, so a card reading X refers to one of these, or is refused: for a spell, an X in its
    mana cost or other costs (107.3a; an additional cost "exile X cards", an alternative cost); for an
    activated ability, its own cost (107.3k); for the card's own enters trigger, an enters replacement
    or a "when you cast this spell" trigger, the spell's X (107.3m); a delayed trigger or an effect
    inherits the X of the program that created it (107.3n, 611.2d); a gained ability has only its own
    (107.3j). A value the text defines ("where X is …") is a `let` (`compile::x_is_set`; tests
    `crates/tcg-lang/tests/x_defined.rs`).

---

## 14. Rust sketch

The sketch written here at K0 was replaced by the code: the types are in
`crates/tcg-ir/src/prog/` (one file per family of the language) and `crates/tcg-ir/src/lib.rs`. Names that changed from the sketch:

| K0 sketch | Code |
|---|---|
| `RuleTemplate` | `Rule` (Affect, CostChange, AbilityCostChange, Forbid, Replace, TriggerMod; prevention is a `ReplaceAction`) |
| `Pattern` | `EventPattern` |
| `CostProg` | `Cost` with `CostPart`s |
| `Block` | `Program { header, body, binds }` |
| `BindId` | `Bind` |
| `CardDef { faces }` | `CardDef` with `back`, `adventure`, `prototype`, `prepare`, `halves` |

`Ability`, `Header`, `Stmt`, `Expr` and `Verb` kept their names.

## 15. Differences from v0.5 (resolved 2026-11-17: all accepted and folded into v0.5)

| # | v0.5 says | IR v2 says | Proposal |
|---|---|---|---|
| D1 | §5.9: lifelink is a prelude damage rule; intrinsic set is first/double strike, trample, deathtouch | intrinsic = named by a base-procedure rule: adds haste, lifelink, wither, infect (§11) | update v0.5 §5.9 |
| D2 | §5.5.1 rule hooks: Layer, Replace, Trigger, Cost, Legality, Turn, GameRule | adds `Forbid` (101.2 "can't" on events: indestructible, "can't gain life", vigilance's tap) | add a `Forbid` hook to v0.5 §5.5.1, checked in the Propose step before and after each replacement |
| D3 | not covered | per-turn event index for "this turn" questions (§7.7) | add to v0.5 §5.1 state and §5.3.2 step 5 |
| D4 | not covered | object notes (`record`) for linked abilities and chosen values (§6.2) | add to v0.5 §5.1 state; part of LKI |
| D5 | §5.7.1 lists `repeat`, `for-each` | adds `together` for 101.4 simultaneity | add to v0.5 §5.7.1 |

---

## Appendix A. Worked examples (M12)

Oracle text quoted from `cards/raw/`. Field lines (`oracle-id`, `cost`, types, P/T) are omitted
where they add nothing.

**Fling** — "As an additional cost to cast this spell, sacrifice a creature. Fling deals damage
equal to the sacrificed creature's power to any target."

```lisp
(spell
  (additional-cost (cost (sacrifice c (permanents (and (type creature) (controlled-by you))))))
  (target t any-target)
  (damage this (power c) t))        ; c was sacrificed: its power is read from LKI (608.2h)
```

**Mana Leak** — "Counter target spell unless its controller pays {3}."

```lisp
(spell (target s (spells))
  (unless-pays (controller-of s) (cost {3}) (counter s)))
```

**Smallpox** — "Each player loses 1 life, discards a card, sacrifices a creature of their choice,
then sacrifices a land of their choice."

```lisp
(spell
  (each-player p (lose-life p 1))
  (each-player p (choose d (cards-in p hand) :by p) (discard d))
  (each-player p (choose c (permanents (and (type creature) (controlled-by p))) :by p) (sacrifice c))
  (each-player p (choose l (permanents (and (type land) (controlled-by p))) :by p) (sacrifice l)))
```

**Merfolk Looter** — "{T}: Draw a card, then discard a card."

```lisp
(activated (cost (tap))
  (draw you 1)
  (choose d (cards-in you hand) :by you)
  (discard d))
```

**Gravedigger** — "When this creature enters, you may return target creature card from your
graveyard to your hand."

```lisp
(triggered (enters e (is this))
  (target t (cards-in you graveyard (type creature)))
  (may :by you (move t :to hand)))
```

**Overrun** — "Creatures you control get +3/+3 and gain trample until end of turn."

```lisp
(spell
  (effect :end-of-turn
    (affect (permanents (and (type creature) (controlled-by you)))   ; fixed on resolution (611.2c)
      (modify-pt 3 3)
      (add-ability (keyword trample)))))
```

**Act of Treason** — "Gain control of target creature until end of turn. Untap that creature. It
gains haste until end of turn."

```lisp
(spell (target t creature-permanent)
  (effect :end-of-turn (affect t (control you)))
  (untap t)
  (effect :end-of-turn (affect t (add-ability (keyword haste)))))
```

**Turn to Frog** — "Until end of turn, target creature loses all abilities and becomes a blue Frog
with base power and toughness 1/1."

```lisp
(spell (target t creature-permanent)
  (effect :end-of-turn
    (affect t (lose-all-abilities) (set-colors blue) (set-subtypes frog) (set-base-pt 1 1))))
```

`set-subtypes frog` replaces creature types only (205.1a); the card type stays creature.

**Glacial Fortress** — "This land enters tapped unless you control a Plains or an Island. {T}: Add
{W} or {U}."

```lisp
(static (enters-tapped
          :unless (exists (permanents (and (controlled-by you) (or (subtype plains) (subtype island)))))))
(activated (cost (tap)) (add-mana you (one-of W U)))     ; a mana ability: derived (605.1a)
```

**Primordial Hydra** — "This creature enters with X +1/+1 counters on it. At the beginning of your
upkeep, double the number of +1/+1 counters on this creature. This creature has trample as long as
it has ten or more +1/+1 counters on it."

```lisp
(static (enters-with-counters +1/+1 x))                    ; x of the spell (107.3m)
(triggered (step-begins upkeep :of you) (double-counters this +1/+1))   ; prelude, 701.10e
(static :while (>= (counters this +1/+1) 10) (affect this (add-ability (keyword trample))))
```

**Adaptive Automaton** — "As this creature enters, choose a creature type. This creature is the
chosen type in addition to its other types. Other creatures you control of the chosen type get
+1/+1."

```lisp
(static (as-enters (choose-value t creature-type :by you) (record chosen t :on this)))
(static (affect this (add-subtypes (recorded this chosen))))
(static (affect (permanents (and other (type creature) (controlled-by you)
                                 (subtype (recorded this chosen))))
          (modify-pt 1 1)))
```

**Oblivion Ring** — "When this enchantment enters, exile another target nonland permanent. When
this enchantment leaves the battlefield, return the exiled card to the battlefield under its
owner's control."

```lisp
(triggered (enters e (is this))
  (target t (permanents (and other (not (type land)))))
  (as x (exile t))
  (record exiled x :on this))                              ; linked abilities (607.2a)
(triggered (leaves l (is this))                            ; look-back: l carries its notes
  (move (recorded l exiled) :to battlefield :under (owner-of (recorded l exiled))))
```

**Ice Cage** — "Enchant creature. Enchanted creature can't attack or block, and its activated
abilities can't be activated. When enchanted creature becomes the target of a spell or ability,
destroy this Aura."

```lisp
(keyword enchant creature-permanent)
(static (affect (enchanted) (cant-attack) (cant-block) (cant-activate)))
(triggered (becomes-target b (is (enchanted))) (destroy this))
```

**Phantasmal Image** — "You may have this creature enter as a copy of any creature on the
battlefield, except it's an Illusion in addition to its other types and it has 'When this creature
becomes the target of a spell or ability, sacrifice it.'"

```lisp
(static (as-enters
  (may :by you
    (choose c (permanents (type creature)) :by you)
    (become-copy this c :except
      (add-subtypes illusion)
      (add-ability (triggered (becomes-target b (is this)) (sacrifice this)))))))
```

**Grim Lavamancer** — "{R}, {T}, Exile two cards from your graveyard: This creature deals 2 damage
to any target."

```lisp
(activated (cost {R} (tap) (exile-from g (cards-in you graveyard) :count 2))
  (target t any-target)
  (damage this 2 t))
```

**Reassembling Skeleton** — "{1}{B}: Return this card from your graveyard to the battlefield
tapped."

```lisp
(activated (cost {1}{B}) :zone graveyard (move this :to battlefield :tapped))
```

**Doubling Chant** — "For each creature you control, you may search your library for a creature
card with the same name as that creature. Put those cards onto the battlefield, then shuffle."

```lisp
(spell
  (for-each c (permanents (and (type creature) (controlled-by you))) :collect found
    (may :by you
      (search f you library (and (type creature) (same-name-as c)) :count 1)   ; prelude, 701.23
      (yield f)))
  (move found :to battlefield)          ; one batch
  (shuffle you))
```

**Sundial of the Infinite** — "{1}, {T}: End the turn. Activate only during your turn."

```lisp
(activated (cost {1} (tap)) :only-during your-turn (end-turn))
```

**Stormblood Berserker** — "Bloodthirst 2. Menace."

```lisp
(keyword bloodthirst 2)
(keyword menace)
```

**Chandra's Phoenix** — "Flying. Haste. Whenever an opponent is dealt damage by a red instant or
sorcery spell you control or by a red planeswalker you control, return this card from your
graveyard to your hand."

```lisp
(keyword flying)
(keyword haste)
(triggered (dealt-damage
             :source s (and (color red) (controlled-by you)
                            (or (and (in-zone stack) (or (type instant) (type sorcery)))
                                (type planeswalker)))
             :to r (in (opponents)))
  :zone graveyard
  (move this :to hand))
```

**Redirect** — "You may choose new targets for target spell."

```lisp
(spell (target s (spells)) (change-targets s :by you :optional))
```

## Appendix B. Open questions for review

| # | Question | Proposal |
|---|---|---|
| I1 | `together` reads the state at entry. Is there a card whose later choice inside one "each player" sentence must see an earlier simultaneous action? | Look for one in the stress catalog; if none, keep. |
| I2 | Should `this-turn` be a general pattern counter (§7.7), or a fixed set of facts? | General: one mechanism, same pattern language as triggers. |
| I3 | `record` notes vs. v0.5 `Link` (610.3): one mechanism? | Notes for 607 linked abilities and chosen values; `Link` only for 610.3 "until" returns. |
| I4 | Keyword arguments that are costs or selectors (`ward {2}`, `enchant creature`) are typed by the `defkeyword` signature. | Yes. |
