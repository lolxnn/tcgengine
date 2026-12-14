# Granting and removing abilities: self-modifying programs

*The design of granted abilities, as built. Written as an opinion on 2026-11-18 (it was
`docs/opinions/granting-abilities.md`); option B was accepted in review with four corrections
(see the end) and implemented the same day (commits b5c2f69, 44de37c, 5141233, 9c6e0d6); see
"Implementation notes" at the end. Code and the card-conversion skill cite it.*

## The problem, named

Cards are programs. An effect that grants an ability ("target creature gains
'{T}: Draw a card'", "Snapcaster Mage: … gains flashback until end of turn. The flashback
cost is equal to its mana cost") is a running program that changes **which programs run**.
Granted abilities can grant abilities in turn, and layer 6 (613.1f) adds and removes them
while the abilities that do the adding and removing are themselves in layer 6. That is
self-modifying code, with three properties that make it tractable:

1. **Every definition is written before the game.** An ability that can be granted is text
   printed on some card (113.10: an effect "gains" or "has" an ability its text states), or
   an ability of another object chosen by a query (below). Either way the definitions come
   from the loaded card pool; no ability *text* is composed at run time.
2. **What changes at run time is values and selections, not definitions**: which object has
   a definition, its arguments, where the grant came from, for how long, and which existing
   definitions a query currently selects.
3. **The circularity is the CR's, and the CR already resolves it**: layers, timestamps
   (613.7a) and dependencies (613.8), which the projection implements.

So the question is not *whether* to support self-modification but **where the line between
code and data is drawn**: code is only what the compiler sees; the game state holds
references and values, never programs.

## How common (corpus, 2026-11-18)

32,659 Oracle cards in scope (`legal:commander OR restricted:vintage`), regex estimates over
the cached bulk file, reminder text removed, precision spot-checked:

| what the card does | cards |
|---|---|
| grants a simple keyword ("gains flying", "have haste") | 3,749 (11.5%) |
| grants a quoted ability (gains "{T}: …") | 793 (2.4%) |
| asks for a keyword ("creature without flying") | ~526 (1.6%) |
| grants a keyword with a parameter (protection from X 149, ward 53, flashback 18, …) | 443 (1.4%) |
| keyword counters (122.1b) | 115 (0.4%) |
| loses a named ability / loses all abilities | 87 / 86 |
| **any grant / any removal** | **4,759 (14.6%) / 168 (0.5%)** |

Simple keyword grants already work. The gap is the **1,236 cards that grant an ability
with content**: a parameterized keyword or an inline quoted ability.

## Where we are

- A keyword is a bare name in layer 6; `lose-ability`, `lose-all-abilities` exist.
- A card can grant only abilities it declares itself (`hidden` + `grant-own`, as with copy
  exceptions, 707.9b).
- **Grant by query already exists** for one case: `activated-abilities-of` (Necrotic Ooze)
  gives an object the activated abilities of the objects a query selects, re-evaluated on
  every projection.
- Flashback is a special `Ability::Flashback(Cost)`, so it can't be granted or asked about
  (Snapcaster Mage, Past in Flames, Runic Repetition are blocked). Its exile rider is
  already recorded on the spell's stack data (`StackData.flashback`), not on the ability.
- Abilities are referenced as `AbilityRef::Card { card, index }`: a definition in the
  database plus an index. **This is already the right shape**; the design extends it.

## The options

**A. Programs as game data.** A granted ability carries its compiled program in the effect.
Every snapshot, the undo journal, the canonical hash and replays then contain programs,
identity of "the same ability" becomes structural comparison of trees, and linked
abilities (607), "once each turn" tracking and the stack's reference to its ability need an
identity a cloned tree doesn't give. Ruled out.

**B. Interned definitions with closures (accepted).** The compiler registers every ability
definition it finds, including every quoted ability nested inside an effect, in the card
database, as token definitions, emblems and back faces are registered today. A granted
ability in the game state is a small value (defunctionalization plus closure conversion).

**C. Per-keyword engine code.** One Rust case per keyword. It is the per-card escape-hatch
growth rejected for phase-rs. Ruled out, except for keywords whose rules are procedures
(combat damage, timing, targeting legality).

## The design (B)

### 1. An ability instance: definition, arguments, provenance

```
AbilityInstance {
    def: AbilityId,            // interned definition (printed, keyword, or quoted)
    args: [Value],             // closure parameters, captured referents included
    provenance: Provenance,    // where this instance came from (metadata)
}
Provenance = Printed | Granted { effect: EffectKey, source: ObjectId } | Counter | Query { … }
```

Printed, keyword and granted abilities all have this shape; activation, triggers, statics
and the stack don't care which kind an instance is.

**Identity** (what "once each turn", linked abilities (607) and the stack's reference to
its ability key on) is **(object, definition, provenance)**, **never the arguments**.

### 2. Provenance and captured referents are different things

Two questions that look alike:

- **Provenance** (instance metadata): *which effect gave this object this instance?* It
  serves layer ordering (613.7a timestamps, 613.8 dependencies), the end of a duration,
  removal of the grant, and identity.
- **A captured referent** (an ordinary closure parameter): *which object does the
  ability's text mean?* Blazing Torch's granted "{T}, Sacrifice Blazing Torch: …" means the
  Torch. The compiler makes that reference a parameter, filled when the grant is made.

They diverge when an ability is **re-granted**: if Necrotic Ooze (or a copy effect) gives
another object the ability the Torch granted, the new instance's provenance is the Ooze's
effect, while its parameter still names the Torch. Keeping them separate keeps both
answers right. (Today Blazing Torch is approximated by name.)

### 3. When arguments are evaluated

- **Resolving effects** (a spell or ability that grants for a duration) fix their arguments
  **when the effect begins**, as 611.2c fixes the affected set: Snapcaster's flashback cost
  is the card's mana cost at that moment.
- **Static abilities** (611.3a: not "locked in") don't lock anything: their grants, and the arguments
  of those grants, are **re-evaluated on every projection** ("creatures you control have
  ward {X}, where X is …" changes as X changes).

Because arguments aren't part of identity, a static grant whose argument changes is still
the same instance: an activated-this-turn record, a pending trigger or a linked exile isn't
lost when the value moves.

### 4. Three ways to grant, one representation

| form | definitions | when evaluated |
|---|---|---|
| **literal** (`gains flying`, a quoted ability) | interned from the granting card's text | arguments: 611.2c for effects, every projection for statics |
| **keyword with arguments** (`protection (color red)`, `ward (cost {2})`) | prelude `defkeyword`, interned | same |
| **by query** ("has all activated abilities of creature cards in graveyards": Necrotic Ooze, Experiment Kraj, Mairsil) | the definitions of the objects the query selects, already interned | the query, every projection |

A query grant composes the *set* of abilities at run time but never their text: each
selected instance is an existing definition (with its own arguments, and provenance
`Query`). `activated-abilities-of` becomes the first instance of a general
`(abilities-of QUERY :kind activated|triggered|all)` grant.

### 5. Keywords are named prelude definitions; names matter in few places

`(defkeyword NAME (PARAMS) ABILITY…)` already exists; parameters become real. The engine
reads a keyword's **name** only where a rule needs it:

- "loses X" / "has X" / "with(out) X": by name;
- redundancy: one flag per keyword (702.9c: several flying are redundant; 702.16g: each
  protection applies separately);
- keyword counters (122.1b): a counter grants the named keyword;
- the procedural keywords the kernel reads (first strike, trample, deathtouch, flash, …).

### 6. Casting permissions and alternative costs are separate primitives

Two independent things a rule or effect can provide:

- a **casting permission** (601.3): this player may begin to cast this card from this zone
  (and when);
- an **alternative cost** (118.9): a cost they may pay rather than the mana cost.

| card | permission | alternative cost |
|---|---|---|
| Skaab Ruinator ("you may cast this card from your graveyard") | yes | no |
| Rooftop Storm ("pay {0} rather than … for Zombie creature spells") | no (the normal permission from hand applies) | yes |
| flashback (702.34a) | yes (from the graveyard) | yes (the flashback cost), coupled: the permission is only for casting with that cost |

Riders that follow from **how a spell was cast** ("if it would leave the stack, exile it
instead" for flashback) belong to the **spell's cast record** (which permission and which
cost were used), as `StackData.flashback` already does, not to the ability that allowed
it. Then a granted flashback, a printed one and a permission from another card all
produce the same record, and the rider can't be lost if the granting ability disappears
while the spell is on the stack.

With these: Snapcaster Mage and Past in Flames grant `(keyword flashback (cost
(mana-cost-of it)))`; Runic Repetition asks `(has flashback)`; Skaab Ruinator is a
permission; Rooftop Storm is an alternative cost. Later sets (escape, jump-start, retrace,
disturb, foretell, plot, "cast … from exile") are combinations of the two.

## What I'd leave out

- **Text-changing effects** (layer 3, replacing color or type words in an object's text).
  Rare; they edit words, not abilities, and nothing here depends on them.

## Costs and risks

- Medium refactor: `AbilityRef` becomes an instance with arguments and provenance; layer 6
  adds instances; `activated-abilities-of` generalizes to `abilities-of`;
  `Ability::Flashback` moves to the prelude; casting reads permissions and alternative costs
  instead of a flashback special case. The golden hash changes; M12 and SOM (468 cards,
  179 tests) are the regression net.
- Interning grows the database by the quoted abilities in the pool (hundreds, not
  thousands); the game state stays as small as today.
- Risk: closure conversion has edge cases (a quoted ability inside a quoted ability; a
  captured set fixed by 611.2c; a re-granted ability whose referent left the battlefield).
  Tests written from corpus examples should cover them before further sets rely on them.

## Why now

Ward and protection-from appear in nearly every modern set; kicker, cycling, equip and the
permission keywords follow. Every set converted before this lands adds workarounds that
would be redone afterwards.

## Review (2026-11-18)

Option B accepted, with four corrections, all applied above:

1. `granted-by` was one concept; it is two: **provenance** (instance metadata) and the
   **captured referent** (a closure parameter). They diverge when an ability is re-granted.
2. **Static grants don't lock arguments**: re-evaluated on every projection; arguments are
   not part of instance identity.
3. **Grant by query** ("has all activated abilities of …": Necrotic Ooze, Experiment Kraj,
   Mairsil) is a form of its own. The original claim that no card composes abilities at run
   time was false as stated: queries compose the set at run time; only definitions are
   fixed.
4. **Casting permissions and alternative costs are separate**: Rooftop Storm is only a
   cost, Skaab Ruinator only a permission, flashback one of each; the exile rider lives on
   the spell's cast record, not on the ability.

## Implementation notes (2026-11-18)

What was built, in four stages, each with the M12, SOM and ISD suites green and the golden
hash unchanged:

1. **Instances.** `Chars.abilities` are `AbilityInst { def, args, provenance }`
   (`Printed | Granted | Query`). Arguments are a program's first bindings for statics,
   triggers and activations; costs and targets read them (`PayFrame.env`, `afford_env`).
   `Response::Activate` gains `nth` to tell two instances of one definition apart.
2. **Inline abilities and keyword arguments.** `(add-ability ABILITY)` hoists the ability
   into a hidden definition of the card, closed over `granter` and the bindings in scope
   (`Mod::Grant { index, args }`). `(keyword NAME ARG…)`, `(defkeyword NAME ((P TYPE)…) …)`.
   Mana is a value (`{2}{U}`, `(mana-cost-of O)`, cost component `(mana E)`). Resolving
   effects record their grants' arguments per object when they begin
   (`RecordedEffect.grant_args`); statics re-evaluate them on every projection.
3. **Permissions and alternative costs.** `(may-cast :from Z [:cost C] [:exile])`,
   `(alternative-cost SPELLS C)`; casting computes cast modes (permission × cost) and asks
   when several are payable (`Reason::CastingCost`); the exile rider is recorded on the
   spell. Flashback is a prelude keyword; `Ability::Flashback` is gone.
4. **Grant by query.** `(abilities-of OBJECTS :kind …)` copies the selected objects' current
   instances with their arguments; 613.8a's "what it does" is checked in layer 6 so the query
   applies after the grants it reads.

Deviations and limits, to revisit:

- **Redundancy** is decided by equality, not by a per-keyword flag: an identical keyword
  instance (same name, same arguments) is redundant; one with other arguments is another.
  That is right for evasion and static keywords (702.9c) and for protection from different
  qualities (702.16g). **Two grants of a triggered keyword** (exalted, cascade, annihilator)
  each trigger: a keyword whose definition has a triggered ability is never redundant (since
  2026-11-21, commit b9e946a).
- **Keyword parameter types**: mana, int, object, objects, player, and since then `pred`
  (`affinity for artifacts`) and `cost` (ward, escape, buyback, plot). Protection stays a
  modification with a literal predicate.
- **Printed keyword arguments** must be constants (a compile-time literal).
- **Closure capture** takes every binding in scope, not only those the ability uses (simple
  and correct; slightly larger arguments).
- **Flashback costs** other than mana (sacrifice, tap creatures) are rejected for now.

(This list was last checked against the code on 2026-11-22.)
