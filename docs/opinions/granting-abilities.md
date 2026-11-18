# Granting and removing abilities: self-modifying programs

*Opinion, 2026-11-18. Status: proposal for review before any implementation.*

## The problem, named

Cards are programs. An effect that grants an ability ("target creature gains
'{T}: Draw a card'", "Snapcaster Mage: … gains flashback until end of turn. The flashback
cost is equal to its mana cost") is a running program that changes **which programs run**.
Granted abilities can grant abilities in turn, and layer 6 (613.1f) adds and removes them
while the abilities that do the adding and removing are themselves in layer 6. That is
self-modifying code, with three properties that make it tractable:

1. **The code is never written at run time.** Every ability that can ever be granted is
   text printed on some card (113.10: an effect "gains" or "has" an ability its text
   states). The set of definitions is finite and known when the card pool is loaded.
2. **What changes at run time is values, not code**: which object has a definition, the
   values its parameters were given, who granted it, and for how long.
3. **The circularity is the CR's, and the CR already resolves it**: layers, timestamps
   (613.7a) and dependencies (613.8), which the projection implements. Nothing new has to
   be invented for "a granted ability that grants an ability"; it's another rule in layer 6.

So the question is not *whether* to support self-modification but **where the line between
code and data is drawn**. My opinion: code is only what the compiler sees; the game state
holds references and values, never programs.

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
- Flashback is a special `Ability::Flashback(Cost)`, so it can't be granted or asked about
  (Snapcaster Mage, Past in Flames, Runic Repetition are blocked).
- Abilities are referenced as `AbilityRef::Card { card, index }`: a definition in the
  database plus an index. **This is already the right shape**; the proposal extends it.

## The options

**A. Programs as game data.** A granted ability carries its compiled program in the effect
(as some engines do by cloning ability objects). Simple to start; but every snapshot, the
undo journal, the canonical hash and replays then contain programs, identity of "the same
ability" becomes structural comparison of trees, and the cost grows with every grant.
Linked abilities (607), "once each turn" tracking and the stack's reference to its ability
all need an identity that a cloned tree doesn't give for free. I'd rule this out.

**B. Interned definitions with closures (recommended).** At load time, the compiler
registers every ability definition it finds, including every quoted ability nested inside
an effect, in the card database, exactly as token definitions, emblems and back faces are
registered today. A granted ability in the game state is a small value:

```
GrantedAbility { def: AbilityId, args: [Value], granted_by: ObjectId, effect: EffectId }
```

That is defunctionalization plus closure conversion, the textbook way to make higher-order
programs serializable.

**C. Per-keyword engine code.** Each parameterized keyword handled in Rust (a flashback
case in casting, a ward case in targeting, …). Fast to write one at a time; it is exactly
the per-card escape-hatch growth rejected for phase-rs. Ruled out except for the keywords
whose rules are procedures (combat damage, timing, targeting legality).

## Recommendation: B, with four rules

### 1. One shape for all abilities: a definition id plus arguments

Printed, keyword and granted abilities are all `(definition, arguments)`. Printed abilities
have no arguments; `(keyword protection (color red))` has one. Layer 6 adds and removes
instances; the rest of the engine (activation, triggers, statics, the stack) doesn't need
to know whether an instance was printed or granted.

### 2. The compiler closes quoted abilities over what they capture

A quoted ability may refer to its surroundings: "the exiled card", "its mana cost", the
creature the effect targeted. The compiler turns every such reference into an explicit
**parameter** of the interned definition, and the granting effect fills the parameters
**when the effect begins** (the same moment 611.2c fixes the affected set). Inside the
definition only three things are free:

- `this`: the object that has the ability (as for any ability);
- `granted-by`: the object whose effect granted it (Blazing Torch's "sacrifice Blazing
  Torch" on the equipped creature; today it's approximated by name);
- the parameters.

This is the part to get right once, in the compiler. If it's loose, granted abilities read
the wrong values in ways that only surface in rare interactions.

### 3. Keywords are named prelude definitions; names matter in few places

`(defkeyword NAME (PARAMS) ABILITY…)` already exists; parameters become real. The engine
reads a keyword's **name** only where a rule needs the name:

- "loses X" / "has X" / "with(out) X": by name;
- redundancy: one flag per keyword (702.9c: several flying are redundant; 702.16g: each
  protection applies separately);
- keyword counters (122.1b): a counter grants the named keyword;
- the procedural keywords the kernel reads (first strike, trample, deathtouch, flash, …).

Everything else about a keyword is its prelude expansion.

### 4. One new primitive instead of per-keyword engine code: casting permissions

Flashback is "you may cast this card from your graveyard [for this alternative cost]" plus
"if it would leave the stack, exile it instead" (702.34a). The second part is an existing
replacement. The first is a **casting permission** (601.3: a player can begin to cast a
spell only if a rule or effect allows it), optionally with an alternative cost (118.9).
That one primitive also expresses, with no further engine work:

| card | in this model |
|---|---|
| Snapcaster Mage, Past in Flames | grant `(keyword flashback (cost (mana-cost-of it)))` |
| Runic Repetition | `(has flashback)` |
| Skaab Ruinator | a permission to cast this card from the graveyard |
| Rooftop Storm | a permission with an alternative cost of {0} for Zombie spells |

Later sets bring escape, jump-start, retrace, disturb, foretell, plot, and "you may cast
… from exile": all permissions, none needing new engine code.

## What I'd leave out

- **Text-changing effects** (layer 3, "change the text of target card by replacing all
  instances of one color word"). Rare; they edit words, not abilities, and the design
  doesn't depend on them.
- **Abilities composed at run time from parts**, which no card does.

## Costs and risks

- Medium refactor: `AbilityRef` gains arguments and a granting source; layer 6 adds
  instances; `Ability::Flashback` moves to the prelude; casting reads permissions instead of
  a flashback special case. The golden hash changes; M12 and SOM (468 cards, 179 tests)
  are the regression net.
- Interning grows the database by the quoted abilities in the pool (hundreds, not
  thousands); the game state stays as small as today.
- Risk: closure conversion has edge cases (a quoted ability inside a quoted ability, a
  captured variable that is itself a set fixed by 611.2c). They should be covered by tests
  written from the corpus examples, before the conversion of further sets relies on them.

## Why now

Ward and protection-from appear in nearly every modern set; kicker, cycling, equip and the
permission keywords follow. Every set converted before this lands adds workarounds
(approximations by name, cards left blocked) that would be redone afterwards.
