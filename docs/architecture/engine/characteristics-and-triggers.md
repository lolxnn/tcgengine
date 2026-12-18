# Characteristics, triggers and the card database {#engine.characteristics-and-triggers}

Status: **Built**, written from the code on 2026-12-14. Files: `crates/tcg-kernel/src/chars/`,
`crates/tcg-kernel/src/triggers/`, `crates/tcg-kernel/src/patterns.rs`, `crates/tcg-kernel/src/db.rs`,
`crates/tcg-kernel/src/subtypes.rs`.

Three things the kernel needs before it can say "what is this object" and "what just triggered": the **projection**
(every object's characteristics with every continuous effect applied), the **trigger pipeline** (an applied batch of
events turned into abilities waiting for the stack), and the **database** (the compiled cards, and the gate that
decides which of them the kernel will run). The event batch itself is in `engine.events.*`; the stack, frames and
priority in `engine.turn.*`; how a program runs in `engine.interp.*`.

| Concern | Prefix | Section |
|---|---|---|
| What the projection is, its cache | `engine.chars.projection` | [below](#engine.chars.projection) |
| Layers, dependencies, timestamps | `engine.chars.layers` | [below](#engine.chars.layers) |
| Printed characteristics, face-down, tokens | `engine.chars.base` | [below](#engine.chars.base) |
| Copy effects | `engine.chars.copy` | [below](#engine.chars.copy) |
| Rules read from the projection | `engine.chars.rules` | [below](#engine.chars.rules) |
| Triggers | `engine.triggers.*` | [below](#engine.triggers.model) |
| One pattern matcher | `engine.triggers.patterns` | [below](#engine.triggers.patterns) |
| Card database and gate | `engine.db.*` | [below](#engine.db.model) |

## The projection {#engine.chars.projection}

Status: **Built**: `chars/mod.rs`, `chars/project.rs`.

**What it is.** `Game::chars(id)` is the only way the kernel reads an object's characteristics. It returns
`Arc<Chars>`: name, mana cost, colors (bits W U B R G), supertypes, types, subtypes, P/T, mana value, **controller**,
and `abilities`, a list of `AbilityInst`. Controller is a characteristic here because layer 2 changes it (613.1b).
The state (`engine.state.*`) stores only what is printed or recorded (zone, counters, timestamps, recorded effects);
nothing stored is ever "the power of this creature".

**Ability instances.** An `AbilityInst` is `(def, args, provenance)`. `def` is either `Card {card, index}` (the
printed ability by index, so a copy points at the copied card) or `Keyword(name)` (behaviour lives in the prelude).
`provenance` is `Printed`, `Granted {source, key}` or `Query {source, key}` (a "has all activated abilities of ..."
grant). Identity is (object, definition, provenance), never the arguments; `AbilityInst::ident` makes a stable
number from it. Why: two copies of one keyword from different sources are different rule objects (616.1e), and
"once each turn" counts per instance (granted by two sources, it fires twice). `ident` runs on every pass and
hashes bytes rather than formatting (formatting was 5% of the bench).

**Contents of one `Projection`:**

| Field | What | Read by |
|---|---|---|
| `chars` | every projected object's `Arc<Chars>` | everything |
| `legal` | legality modifications (`Mod`s with no layer: can't attack, can't be blocked, ...) with context, per subject (object or player) | `legal_mods`, `has_mod` |
| `cost_increases`, `cost_additions` | spell cost changes (601.2f) and additional costs | casting |
| `ability_cost_changes` | activated-ability cost changes (602.2b) | `ability_cost` |
| `as_you_cascade` | actions taken "as you cascade" (702.85b) | cascade |
| `cant_lose`, `cant_win` | players who can't (101.2) | state-based actions |
| `events` | `Forbid`, `Replace`, `TriggerMod` rule objects, sorted by key | replacement engine, triggers |

**Which objects are projected.** Battlefield, stack, exile, command zone, hands and graveyards. A library only while
some permanent's static ability can change cards there (`has_library_rule`, flagged at database build, including a
permanent that copies such a card) or for a card whose ability works from anywhere (113.6b). Why: libraries are
large and nearly always irrelevant; projecting them every time costs more than any other part of the pass.

**Cache and epoch.** `with_projection` / `projection_now` key the cache on `state.log().len()`: the number of events
logged so far. Any applied event changes the epoch, so the projection is recomputed at most once per applied batch,
lazily at the first read (the coarse rule: nothing tries to know what an event changed). `projecting` guards
re-entry: a read while computing returns an empty projection, never a recursive computation. The projection is an
`Arc`; trigger collection keeps the pre-batch one alive while the batch applies, which is exactly what look-back
needs (see [`engine.triggers.lookback`](#engine.triggers.lookback)). `checked` builds compare the cache with a fresh
computation, so a stale-cache bug is a test failure, not a rules bug in play.

**Fast path.** If no recorded effect exists, no counter gives a static ability, and no object has a static ability
that functions where it is, the projection is the base characteristics plus counters. Most turns of a quiet board
take it. (`Pass::Exists` stops at the first static found.)

**Special reads in `chars()`.**
- A phased-out permanent reads as it last existed (702.26b): it is "treated as though it doesn't exist", but its
  stored power is still asked about (a phased-out Equipment's infect).
- While a spell is being cast (`casting_probe`), its characteristics are those of the spell it would be: face down
  (708.4), as a prototype, a bestowed Aura, an Adventure, a back face, a half (`chars_as_cast`), plus keywords that
  "spells you cast have" (`spells_have`). Why: cost reductions and "can't cast" rules must judge the spell before it
  is on the stack. Recorded bound: effects on the card where it sits aren't applied to the cast-as face.
- `chars_or_lki` falls back to last known information for an object that left (608.2h).

**Hypothetical projection (614.12).** `project_hypothetical(object, controller)` computes a projection with `object`
on the battlefield under `controller`, never cached, never applied. A replacement that asks "what would this
permanent look like as it enters" (enters tapped unless, "enters as a copy", a pattern on creatures entering) reads
it. A face-down object entering is a 2/2 unless the effect lists characteristics.

**Deferred** (the owner, 2026-12-14, as an early optimization). A footprint-based reuse (keep the previous
projection when what a batch wrote cannot change anything the projection read) was designed and decided on
2026-12-13, after measuring that about 85% of recomputes give an unchanged projection, and is not built. Its design:
`docs/archive/opinions/2026-12-13-projection.md` (to be carried into this section if it is taken up).

## Layers, dependencies and timestamps {#engine.chars.layers}

Status: **Built**: `chars/project.rs` (`project_now`, `instantiate`, `depends`), `chars/layers.rs` (`apply_layer`).
The layer of each `Mod` is `Mod::layer()` in `tcg-ir`, shared with the IR's normal form.

**Continuous effects come from two sources.**
1. *Static abilities*, instantiated from the abilities of the **partial** projection (`instantiate`): a static ability
   that has been removed by an earlier layer-6 effect is no longer there to be instantiated (613.8a, 305.7 in layer 4).
2. *Recorded effects* (`state.effects()`, 611.2): created by resolved spells and abilities, with their affected set
   fixed when they were created (611.2c), their bindings captured (611.2d), their duration, and a `follows` link
   (611.2e: what begins as an object enters isn't true of the card in the zone it leaves).

Both become an `Inst`: a stable key `(0 static | 1 recorded, source object or effect id, ability, rule)`, a timestamp,
a context (`this`, `you`, `it`), bindings, the set it applies to, and its mods. The key is the effect's identity across
re-instantiation within one pass, and the ordering tie-breaker.

**The loop** (per layer in `LAYERS`: Copy, Control, Text, Type, Color, Ability, then the layer-7 sublayers):

1. Layer-specific preamble. Layer 6: keyword counters apply (122.1b; they carry no timestamp, a recorded bound).
   Layer 7c: `+X/+Y` counters apply first, since they depend on nothing and effects that read power depend on them
   (613.4c, 613.8a).
2. Candidates: *fixed* ones (those already applying, 613.6, and recorded effects, 611.2c), taken once per layer, plus
   static effects **re-instantiated at every pick** from the current partial projection.
3. Sort candidates by `(timestamp, key)` (613.7).
4. Pick the first candidate that depends on no other candidate (613.8b); if every one depends on another, pick the first
   by timestamp (a loop falls back to timestamps, 613.8b). Apply it, mark it applied, latch it.
5. Repeat until no candidates remain.

**Latching (613.6).** An effect that starts applying keeps applying to the same set in later layers (it is stored in
`latched` with its set). So Humility older than Opalescence and the reverse both give the CR's answers. Why: otherwise
an effect that changes types in layer 4 would be re-instantiated in layer 7b with a set that no longer matches.

**Dependency by trial (613.8a).** `a` depends on `b` if, applying `b` to a copy of the partial projection, `a` no
longer exists, applies to a different set, or (layer 6) adds different abilities, (layer 2) gives control to a
different player, or (layer 7, for effects whose amounts read power or toughness) computes different amounts. No
dependency graph is built from syntax: the engine applies and compares. Why: the CR defines dependency by what
applying one does to the other, and trial application is exact where a syntactic read-set would approximate (and
approximating a rule is not allowed). Cost: O(candidates squared) trials per layer; it is cheap because most layers
have one or two candidates and the fast path skips quiet boards. A fixed effect (already applying) can only depend
through its amounts (layer 7), never through existence or set.

**Timestamp of a granted ability (613.7a).** An ability instance granted by an effect has the later of its object's
timestamp and the granting effect's, read from the applied effects. A printed ability has the object's.

**After a layer.**
- After layer 6: `CantHave` (113.11) strips what an object can't have, so a later layer-6 effect that adds it loses.
- After layer 4: a subtype gained that corresponds to none of the object's types goes (205.3d); it waits until types
  are settled, because an effect adding a subtype depends on the one giving the type.

**What each mod does** (`apply_layer`) is a long match; the traps worth knowing:
- Face-down objects on the stack or battlefield skip layer 1 (613.2b): their characteristics are 708.2's.
- `SetTypes` keeps instant/sorcery and drops subtypes whose type went (205.1a); `SetSubtypes` replaces only the
  subtypes of the same set (`subtypes.rs`: creature, land, artifact, ... a Spirit Equipment made a Zombie stays
  Equipment). Setting a basic land type clears the land's abilities (305.7).
- `AddAbility` of a keyword is deduplicated, except keywords made of triggered abilities or whose instances add up
  (cascade, annihilator, bushido, exalted, toxic, sunburst, riot, devour): each instance counts (702.85c, 702.86b, ...).
- `LoseAllAbilities` sets bit 7 of `lent_mana`: the object's own basic-land-type mana abilities are lost with them
  (305.6, 613.1f).
- `AbilitiesOf` (grant by query) copies the instances the chosen objects have *now*, with arguments, only from cards the
  capability gate supports. Provenance becomes the granting effect.
- Layer 7 evaluates its amounts through `eval_in` against the **partial** view (`it` is the object), so "gets +X/+X
  where X is its power" reads the power as already modified by earlier effects.

**Final pass (`Pass::Final`).** After all layers, the rules with no layer (legality mods, cost changes, forbid,
replacements, trigger modifiers) are instantiated from the *final* abilities. A recorded effect's set is fixed in
the layer it applies; a pure-rule recorded effect ("creatures without flying can't block this turn") re-evaluates its
set here so it applies to whatever matches as the game goes on (611.2c).

## Printed characteristics {#engine.chars.base}

Status: **Built**: `chars/base.rs`.

`base_chars(id)` is the starting point of the loop: the copiable values (613.1) before any effect.
- **Which definition.** `face_of` picks the card definition whose characteristics the object has: the back face if
  transformed (712.6), the prototype's on the stack or battlefield if prototyped (719.3b), the bestowed Aura's if
  bestowed (702.103b), an Adventure while it is a spell cast as one (716.3b), the cast half of a split card (709.3b).
  These are separate `CardDef`s made by the database (see [`engine.db.model`](#engine.db.model)).
- **Rooms** (709.5): on the battlefield, name, cost and rules text of the unlocked halves only; shared types always.
- **Face-down** (708.2): a 2/2 creature with no name, text, subtypes or cost; with `ward {2}` for disguise and cloak.
  A card manifested or cloaked is such a creature as soon as it is turned down, even in a library (701.40a, 701.58a).
  If an effect put it there "as a creature with these characteristics", those are used instead.
- **Tokens.** A token's definition is a registered `CardDef` (see the database); the creating effect's P/T overrides
  (`base_pt`, 111.3).
- **On the stack**, each `{X}` counts as the chosen value in mana value (202.3e).
- **Changeling** is applied here, not in layer 4: it is a characteristic-defining ability applied first (613.3), and
  as part of the base it survives "loses all abilities" and a copy has it through the keyword.
- **Colors** come from the mana cost unless stated (202.2e); "colorless" has no bit (105.2c).

`token_def_matches` judges the tokens an event would create (614.1a "if one or more artifact tokens would be created")
as an object of that definition under that controller that doesn't exist yet. Bound: a token copy's exceptions
(707.9) are not applied there.

## Copy effects {#engine.chars.copy}

Status: **Built**: `chars/copy.rs` (applied in layer 1 by `apply_layer`, `Mod::CopyOf`).

- **Copiable values (707.2)** are the printed values of the face shown, modified by copy effects and their
  exceptions; they exclude controller, status, counters, and what bestow added (`unbestowed`, 707.2 and 702.103b).
  `copiable_values(o)` computes them by applying only the copy effects recorded on `o`, oldest first.
- **A recorded copy effect uses the values it got when it began** (707.2b): they are stored in the effect
  (`copied`). A static copy effect (a permanent that is a copy as long as...) evaluates its source live.
- **Exceptions (707.9b)** are part of the copiable values: types, colors, abilities, base P/T, "no mana cost". They are
  applied in the layer order Type, Color, Ability, PtSet (`apply_exceptions`); `copiable_exception` names which `Mod`s
  qualify, and the capability gate refuses a token copy whose exception isn't one. Two more traps: a CDA that
  defines something the exceptions provide isn't copied (707.9d), and a copy with an exception setting creature
  subtypes drops changeling.
- **Copy of a copy** (707.9e): a copied card's ability keeps the *copied card's* identity in its rule key
  (`0x4000_0000 | card | ability`), so each copy effect's replacement applies in turn.
- **`copy_source(o)`** says what a *token copy* of `o` is created from. A plain object: its definition, with the face
  that is up (707.8a), prototype if prototyped (719.3d), and the token copy's own exceptions. An object whose values
  were changed by another copy effect, or that is face down: those values (face down: nothing of the card follows,
  built on the `blank` definition). An object that has left: from last known information.
- Rooms: a copy of a Room has both halves as copiable values; which half's text it has is its own unlocked designations
  (709.5b, 709.5d).

## Rules read from the projection {#engine.chars.rules}

Status: **Built**: `chars/rules.rs`, `chars/abilities.rs`.

The projection's non-characteristic outputs, and the readers the other subsystems use.

| Reader | Answers | Why it is here |
|---|---|---|
| `legal_mods`, `legal_mods_env`, `has_mod` | which legality mods apply to an object or player | "can't attack/block/be targeted" are layerless rules instantiated from final abilities |
| `event_rules` | `Forbid`, `Replace`, `TriggerMod` objects | the replacement engine (`engine.events.*`) and trigger modifiers read them |
| `cost_change`, `cost_additions`, `cost_change_of` | spell cost changes | 601.2f; a reduction is compiled as `0 - N` and a negative N counts as 0 (107.1b); while pricing for "best targets", a target-dependent reduction applies if it could, an increase only if it does |
| `ability_cost`, `ability_cost_change` | activated-ability costs | 602.2b; changes touch only the generic part, never `{S}` (107.4h), not below `{0}`, or `{1}` for a min-one change |
| `power_up_cost`, `powered_up`, `exhausted` | power-up and exhaust (702.193, 702.177) | the "only once" is a designation on the object, so a new object after a zone change (400.7) may activate again |
| `ability_instances`, `card_abilities` | the card-defined abilities of an object as `(card, index, nth, args)` | activation addresses abilities by this; a keyword's activated abilities live in its generated holder definition |
| `cant_lose`, `cant_win` | 101.2 | from `Forbid` of `LoseGame`/`WinGame` |

**Counter rules are the rules', not abilities.** Shield (122.1c) and finality (122.1h) counters create `Replace` rule
objects in the projection (`counter_rules`), one of each kind per permanent however many counters, keyed past any
card ability index (`COUNTER_RULE`). So a permanent that lost all abilities is still protected, and the replacement
engine needs no special case: they are `EventRule`s like any other.

**Rule keys.** `RuleKey = (0 static | 1 recorded, source or effect, ability, rule)` is the identity of a rule object
across passes. The replacement engine uses it for "each replacement applies once to an event" (614.5, 616.1e);
`events` is sorted by key so the order is canonical and reproducible.

**Spells that grant.** `spells_have` evaluates "[pred] spells you cast have [keyword]" for a card being cast; a
re-entrancy guard (`spells_have_guard`) answers none if the predicate itself reads the same grant.

## Trigger model {#engine.triggers.model}

Status: **Built**: `triggers/mod.rs`, `triggers/listen.rs`, `triggers/collect.rs`, `triggers/stack.rs`.

Triggered abilities (603) are not a loop over permanents asking "did anything happen". The kernel records events
(`engine.events.*`); after a batch is applied, each event of the batch is matched against the **listeners**, and each
match becomes an `AbilityTriggered` event in the log. That event puts the instance in the pending list; the list is put
on the stack the next time a player would receive priority (603.3).

```
batch applied
   |  before_batch: for look-back, keep the pre-batch projection and listeners      (engine.triggers.lookback)
   v
match_triggers: per applied event, per listener (old or new), per delayed trigger
   |  pattern (engine.triggers.patterns) -> options (once, nth, count, cond) -> trigger modifiers (603.2d)
   v
AbilityTriggered events applied as a new batch (Cause::Procedure)  -> pending list in state
   v
priority: step_triggers -> APNAP order, controller orders their own (603.3b) -> targets chosen -> on the stack
```

**Why an event, not a side effect.** `AbilityTriggered` is logged like everything else: the turn history can answer
"did it trigger this turn" (once each turn), replays are exact, and the new batch can itself be matched (a trigger that
triggers off triggering is a trigger modifier, see below). Kernel-only events (`AbilityTriggered`, `TriggerStacked`,
`ManaActivated`, `EndEffect`, `Link`, ...) never cause triggers (`kernel_only`).

**Listeners** (`listen.rs`): the triggered abilities in the *projected* abilities of objects, so a removed ability does
not listen and a granted one does. A listener is `(source, card, ability index, controller, args, keyword?, instance)`.
Which zones are scanned: the battlefield; the command zone (emblems, and a commander's abilities that say
`:zone command`); graveyards (abilities that say so); exile only for cards flagged `exile_triggers` (madness); the
stack for spells' "when you cast this" (113.6k). A card just drawn is added for abilities that function as it is
drawn (miracle, 702.94a). A keyword's trigger (battle cry, ...) is a listener with `ability = u16::MAX`, carrying its
program like a delayed trigger. The controller of an ability in a graveyard or command zone is the owner.

**Per-event processing**, in the order the code applies the checks:

| Step | Rule | What |
|---|---|---|
| pattern match | 603.2 | `trigger_matches`: the shared matcher plus `:when`, judged now with the pattern's names bound |
| "one or more" / per batch | 603.2c | once per batch; with `:each-player` or `:each-object`, once per bound player or object |
| damage grouping | 603.2c, 510.2 | "is dealt damage" by several sources at once is one event for the recipient, amount the total (owner decision 2026-11-23, per rulings) unless the pattern binds the source |
| `:nth` | 603.2c | "your second spell each turn": counted from the log, per acting player (`nth_of_turn`) |
| `:as-it-happens` | 603.11 | not a triggered ability: the linked static one is run immediately (`immediate` queue) |
| `:count`/`:total`/`:objects`/`:players` | 603.2c | bind how many/what the batch's matching events were, for the intervening "if" and the effect |
| attacks alone | 506.5 | exactly one `AttackerDeclared` in the batch |
| chapter | 715.2b | lore counters in this batch took the count from below N to at least N |
| intervening "if" | 603.4 | must hold at trigger time; an entering permanent's `X` is its spell's X (107.3m) |
| trigger modifiers | 603.2d | suppression first, then `1 + sum(additional)` instances; `:each-counter` multiplies |
| once each turn / do-once | 603.2h | per ability **instance** (a granted copy from each source is its own) |
| mana ability | 605.1b, 605.4a | a triggered mana ability resolves at once, without the stack (`immediate`) |

**Trigger modifiers (603.2d)** are `TriggerMod` rules in the projection (Panharmonicon-like doublers and
Torpor-Orb-like suppressors). `trigger_times` counts them for a given pattern and event; a modifier may itself have a
pattern, a source set, and (for look-back) is judged on the source as it was. A rule from the trigger-modifier side is
looked up in the *pre-batch* projection for look-back abilities, so a modifier that died in the same batch still applies
to what it saw die (Teysa Karlov). Sacrifice/destroy-caused triggers match the cause, not the dying (Teysa's 2019
ruling).

**Delayed triggers (603.7)** live in `state.delayed()`; they are matched in the same loop with the same pattern
matcher, with their own program and bindings, and are not abilities of the permanent that made them. A `once` delayed
trigger fires for *one* of several simultaneous events, chosen by its controller (603.7b); the extra environments ride
in `among` and `put_trigger` asks (`TriggerEvent` decision).

**Inherent triggers with no card**: the monarch's two abilities (726.2) and rad counters (729.1) are generated as
`AbilityTriggered` events with `source = NO_SOURCE` (an id no object has) and a program built in the kernel or taken
from the prelude's `rad`.

**State triggers (603.8)** (`listen.rs: state_triggers`): the kernel checks a `State` pattern's condition itself after
every batch and between actions. It fires if the condition holds and the same ability isn't already waiting or on the
stack ("doesn't trigger again until it has left the stack"). Nothing is checked while the game is being set up
(turn 0). Trigger modifiers apply (`state_trigger_times`; only modifiers with no pattern).

**Onto the stack (603.3b)** (`stack.rs`): `next_triggers` takes the pending abilities of the first player in APNAP order
(from the active player) who has any. If that player has several, they choose the order (`TriggerOrder` decision, a
number); the first chosen goes on the stack first. A controller who has left the game has theirs dropped (800.4a).
Targets are chosen as the ability goes on the stack, and one with no legal target is removed (603.3d, in
`begin_trigger`, `engine.casting.*`). The loop repeats because putting one on the stack can trigger more. n players:
APNAP is `turn_order_from(active)`; nothing assumes two.

**`triggerable`** (`triggers/mod.rs`) is an exhaustive match over `EventKind`: a kind either has a case in
`trigger_matches` or is refused by the gate. A unit test builds a sample event for every kind and checks the pattern
matches it. Why exhaustive: a kind that compiled but never matched (`PutCounters`, once) is a card that silently never
triggers, which is the worst failure the gate exists to prevent.

## Look-back and turn history {#engine.triggers.lookback}

Status: **Built**: `triggers/collect.rs` (`looks_back`, `before_batch`, `Seen`), `triggers/history.rs`.

603.10: some events are matched against the game as it was just *before* the event: the abilities that existed, their
controllers, the characteristics of the objects, and the continuous effects (trigger modifiers) at that time.

**Which events.** (603.10a-f; `looks_back`, `looked_back_at`)
- A permanent leaving the battlefield (not an ability that triggers on a card put into a zone "from anywhere", 603.6c),
  including a player leaving the game (`LeftGame`).
- A card leaving a graveyard (not into the battlefield, 603.6a), and an object all players can see leaving
  exile/stack/command for a hand or library.
- An object becoming unattached (603.10c), a control change as the *loss* of control (603.10d), a player losing
  (603.10f).

**How.** Before a batch applies, `before_batch` checks whether any event is one of those (the proposed `Move` does not
yet name the zone it leaves, so it reads the object's zone). If so, it keeps `Before { listeners, projection }`: the
listeners computed from the pre-batch projection and the `Arc` of that projection itself. Because the projection is
immutable and cached by epoch, "keep the old one" costs a reference count. If no event looks back, `Before` carries
no listeners and matching uses only the new ones.

**Matching.** For an event classed as looked-back-at, old listeners are tried when the *pattern* looks back at it
(`looks_back(p, e)`), new listeners otherwise; some events (`LoseGame`) use only old ones. `Seen::Back` makes the pattern
read characteristics from the pre-batch projection; `Seen::Live` reads the game now, falling back to pre-batch for
objects the batch removed. This split is why "when a creature you control dies" sees its controller and a lord's
bonus, and "when this enters" sees the permanent as it now is.

**Turn history (608.2i).** Cards that ask "was a creature put into your graveyard this turn" read `this-turn`
queries. For these, `remember_history` stores a `Witness` per object of a matching event: the object's characteristics
*as they were then*, plus owner and token-ness. The set of event kinds that need it comes from the database (`looks_back`
set, computed at build from the cards that use `this-turn`, `last-turn`, `this-game` and `:nth`, wherever they are: an
`:nth` trigger an ability grants adds its own pattern's kind too). **If no card in the
game reads history, nothing is recorded** (`looks_back().is_empty()`): game hashes and event counts of games without
such cards are unchanged, so the cost and the golden hashes are paid only where the feature exists. `history_kind` (the
`EventKind` of the patterns that look back at an event, if any) and `history_objects` name the kind and the objects of
an event; the matcher reads them as `Seen::History`. The set holds `EventKind`s; whether resolutions are recorded (next
paragraph) are two flags beside it (`LooksBack`).

A related recording: a spell's resolution is logged as a keyword action only when some card asks (`resolution_recorded`,
`ability_resolution_recorded`), for the same reason.

## The pattern matcher {#engine.triggers.patterns}

Status: **Built**: `crates/tcg-kernel/src/patterns.rs`; `triggers/matching.rs` for the trigger-only reads.

One function, `pattern_matches(pattern, ctx, env, cause, event, view)`, decides whether an `EventPattern` matches an
`Event`, and binds the pattern's names into `env`. It serves **both sides**: a trigger's pattern against an event that
happened (603.2) and a replacement's or prohibition's against one *about to happen* (614.1). Why one matcher: "a
creature you control dies" must mean the same thing in a trigger and in a replacement ("if a creature you control would
die"); two matchers drift. What cannot be said on one side is refused by the *compiler*, not here (`:untap-step`,
`:regeneration` only in replace/forbid; `sacrificed`, `:under` and the forms marked "Triggers only" the other way).

**`View`** is what objects are read through:

| View | Used for | Reads |
|---|---|---|
| `Proposed(hyp)` | replacements, forbids (event not yet applied) | objects as they are, or, if a hypothetical projection is supplied, as they would be entering (614.12) |
| `Applied(Seen::Back)` | look-back (603.10) | the pre-batch projection first |
| `Applied(Seen::Live)` | ordinary triggers | the game now, pre-batch for objects the batch removed |
| `Applied(Seen::History)` | turn history (608.2i) | the witnessed characteristics |

The matcher derives four readers from the view: `pre` (before the event), `now` (after: as it is, or as witnessed in
history), `last` (pre, else last known information, 608.2h), and `proposed`. Which one a clause uses encodes a rule:
the *source* of damage uses `last` (113.7a, it may have left), a dying creature uses `pre`, an entering one `now`.

**Per kind**, the matcher handles: moves (zones, zone sets with "none of", `:cause` discard/cycle/resolve/sacrifice/
destroy/..., the object as it last existed when leaving, the new object when entering, "that player" fixed to who
controlled it), counters (kind, putter 122.6, follow an entering object to what it became), tokens (by definition,
614.1a; per token by the staging move, 111.1), damage (combat/noncombat, source and target predicates), draws
(`NotFirstInDrawStep`, 504.1), life, untap/tap (untap-step cause, tap-for-mana 106.12), casting (zone cast from,
601.2a, "your own hand"), activation (loyalty/exhaust/power-up by the ability's definition; source must be a
permanent, 109.2), combat declarations (attacked player, `:or-planeswalkers` 508.3b), becoming a target (once per
object however many targets, 115.3), control changes, day/night (732.1a), step beginnings (500.8 "that combat"), and
`KeywordAction`.

**`KeywordAction` is the generic action.** `action_event` reads an event as a named keyword or special action
("play", "transform", "attach", "foretell", "roll-die", "win-flip", "become-monarch", plus whatever the prelude raises
as a `KeywordAction`). "Play" is cast *or* land play (glossary); its `from` zone and whether it is the player's own
hand are carried so "from anywhere other than your hand" works. An action's object that moved in the same batch is
followed to what it became (400.7).

**Rules for adding a kind**: give it a case here (or in `action_event`), add it to `triggerable` with a sample event in
the unit test, and, if its history needs witnessing, to `history_kind`/`history_objects`. Skipping any is caught by the
gate or the test, not by a card that quietly never fires.

## The card database {#engine.db.model}

Status: **Built**: `crates/tcg-kernel/src/db.rs`, `subtypes.rs`.

`CardDb` holds the compiled cards (`Vec<CardDef>` from `tcg-ir`), the prelude's keyword definitions, and everything the
kernel would otherwise recompute per read. It is built once (`CardDb::with_keywords`), immutable, shared by `Arc`, and
**hashed** (`hash()`, a stable `Canon` encoding of cards and keywords, never `Debug` text): the game's golden hashes
cover the database, so a changed card changes the hash and a test says so.

**Derived definitions.** Building the database turns each alternative face or generated object into a `CardDef` of its
own, because the abilities that refer to it need an index into something:

| Definition | From | Rule |
|---|---|---|
| back face | `CardDef.back` | 712 |
| Adventure | `adventure` | 716.2 |
| bestowed Aura | `bestow` | 702.103b |
| prototype | `prototype` | 719.2 |
| prepare spell | `prepare` | 723.2 |
| split/Room halves | `halves` | 709.1 |
| tokens and emblems | every `CreateTokens`/`CreateEmblem`/`down_as` in any program, including those nested in static rules and granted abilities | 111.1, 114.1 |
| keyword holder | a prelude keyword with activated abilities (cycling, equip) gets a generated `keyword X` definition so an activation addresses `(card, ability)` like any card's | 702.29 |
| `blank` | a definition with no characteristics: what a copy of a face-down permanent is created from | 708.2 |

Cards before `generated` are real cards a deck may hold; the rest (`is_generated`) are not.

**Precomputed per-card facts** (so the hot paths don't scan abilities or format text): color identity (903.4);
`spend_rules` (106.3 "spend only mana produced by", and any `{S}`); `library_rules` (613.1, Maskwood Nexus);
`exile_triggers` (113.6, madness); `draw_abilities` (603.11, miracle); `day_night` (702.145); `mana_growth` per ability
(a mana/tap trigger whose effect can make more mana available: used by the offer check); `creature_types`
(205.3m, the rules' list, not subtypes found on cards); and the `looks_back` set of event kinds (above).
They are read from the typed IR, anywhere in the definition (granted and hidden abilities, the tokens and emblems it
makes), by one visitor (`Says`, over `tcg_ir::Visit`: `language.normal.bindings`), run once at build; never from its
`Debug` text. They err toward "yes" (what they cannot rule out counts).

**Subtype sets** (`subtypes.rs`): the lists of artifact, enchantment, land, planeswalker, spell, battle and creature
types (205.3), generated from the CR; a test (`subtype_sets_match_the_cr`) checks them. A subtype in none of the sets is
a creature type (205.3m). `set_of(subtype)` and `correlated(card_type)` drive 205.1a (a removed type takes its
subtypes), 205.3d, and `SetSubtypes` replacing only its own set.

## The capability gate {#engine.db.gate}

Status: **Built**: `db.rs` (`gate`, `CardDb::support`), `triggers/mod.rs` (`triggerable`), `chars/copy.rs`
(`copiable_exception`).

**The rule.** The compiler can accept a card that the kernel cannot run exactly. `gate(card)` returns `Ok` or `Err(reason)`
for every definition at database build; `support(id)` exposes it. A refused card is **not playable**: deck building and
setup report the reason, and an effect that lends abilities (`AbilitiesOf`) lends only from supported cards. Why refuse
at load rather than at play: the standing rule is *never approximate a card*. A card the engine can only run
approximately would play wrongly and nobody would know which game it spoiled; a refusal is visible, countable and listed
(`cards/gaps.tsv`). A game that starts is a game in which every card does what it says.

**What the gate checks** (each a place where the language can say something the kernel does not implement; the reason
names the rule):
- Card types and symbols the kernel does not build (Battle; Phyrexian and hybrid symbols in one cost, 107.4e-f).
- Shape: a creature needs printed P/T or a CDA (604.3); an instant or sorcery has exactly one spell ability; a permanent
  has none; a split permanent must be a Room (709.5).
- **Triggers**: every pattern a card can use (its triggered abilities, trigger modifiers, and delayed triggers its
  effects create) names a kind that `triggerable` accepts.
- **Grants**: a granted ability must be a known keyword (an intrinsic, or one the prelude defines); an unknown keyword
  anywhere is refused by name.
- **Copy exceptions**: only the exceptions the projection applies (`copiable_exception`, 707.9b), also for token copies.
- **Mana abilities** (605): no `:sorcery`/`:castable`, no once-each-turn trigger, no X or choice of cost, none outside the
  battlefield, no exhaust or power-up (their "only once" lives on the stack path that a mana ability skips).
- **Costs**: a given cost only inside a resolving payment; an X or a choice of cost in an ignore-rule cost (116.2d).
- **Zone-sensitive statics**: a permanent's own cost change or "can't be countered" only works `:zone stack`
  (601.2f, 113.6g); `exile-until` in a spell is refused because a spell is never on the battlefield (610.3);
  `defending-player` in a spell is refused (802.2a); a spell text for a named alternative cost needs the card to have
  that cost (118.9).
- **Composite cards**: a double-faced card, split card, preparation card or adventurer is supported only if **every
  face is** (the reason is prefixed `back face:`, `split half:`, ...). Tokens it creates are gated recursively
  (`token X: ...`).

**Policy.** A gate check is added when a construct compiles but the kernel has no exact behaviour for it, together with
a row in `cards/gaps.tsv`. It is lifted when the kernel gains the behaviour. It is never loosened to make a card
pass, and a card is never special-cased in the gate: the checks are about forms and rules. (The gate is the kernel's
side of the same discipline as the compiler's checks: the compiler refuses what the language can't say; the gate
refuses what the language can say and the kernel can't do.)

**Known bounds recorded in code** (documented approximations of *engine* behaviour, not of cards): the projection
applies keyword counters at the start of layer 6 with no timestamp; a cast-as face doesn't take effects from where the
card sits; a token copy's exceptions aren't applied when judging "would be created".
