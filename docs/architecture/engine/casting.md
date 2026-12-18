# Casting, activating, paying and mana {#engine.casting}

Status: **Built**, `crates/tcg-kernel/src/cast/` (`mod.rs`, `check.rs`, `announce.rs`, `casting.rs`, `ways.rs`,
`permissions.rs`, `activate.rs`, `pay.rs`, `abilities.rs`, `resolve.rs`, `mana/`). Written from the code, 2026-12-14.

The kernel knows no card. Everything here reads a card's `Program` / `Cost` / `Mod` data and the rules of
601, 602, 605, 106, 118 and 608. State changes are events (see `engine.events.*`); questions to players are
`DecisionKind`s answered by `Response`s (see `engine.api.*`); the frames are the stack machine of
`engine.turn.*`. The cast machinery is two frames, `Frame::Cast` and `Frame::Pay`, plus `Frame::ManaAbility`,
`Frame::Ignore` and `Frame::Resolve`.

## Map {#engine.casting.map}

Status: **Built**, `cast/mod.rs`.

| File | Owns |
|---|---|
| `mod.rs` | `Unplayable`, `CastFrame`, `CastMode`, `CastFace`, `PayFrame`, `Afford`; the hybrid matching `flexible_fit`; `is_mana_ability`; `source_from` |
| `check.rs` | `castable`, `cast_check`, `way_check`, target and mode possibility |
| `announce.rs` | `begin_cast`, `begin_activate`, `begin_trigger`, `begin_cast_free/paying`, `judged_as` |
| `casting.rs` | `step_cast` (601.2a-i by stage), `handle_cast`, kicker and optional costs |
| `ways.rs` | `cast_modes`, `payable_modes`, `mode_mana`, `total_from`, `fix_cost` |
| `permissions.rs` | where a card may be cast or played from; face-down; doors; commander tax |
| `activate.rs` | `activatable`, X-dependent cost filters |
| `pay.rs` | `step_pay`, `handle_pay`, `legal_pay`, `spendable` |
| `abilities.rs` | `step_mana_ability`, `ignorable` / `step_ignore` (116.2d) |
| `resolve.rs` | `step_resolve` (608) |
| `mana/` | `afford.rs` (affordability), `sources.rs` (what mana can be made) |

## What `legal()` offers at priority {#engine.casting.legal}

Status: **Built**, `frames/mod.rs` (the `DecisionKind::Priority` arm), `cast/check.rs`, `cast/activate.rs`,
`cast/abilities.rs`, `cast/permissions.rs`.

At priority (117.1a) the legal responses are `Pass` plus, in this order: `PlayLand`, `PlayLandBack`, `TurnFaceUp`,
`UnlockDoor`, `Cast(card)`, `Activate{source,card,ability,nth}`, `ActivateMana`, `Ignore`. The casting side:

| Offer | Function | Looks at |
|---|---|---|
| `Cast` | `castable(p)` | hand, graveyard + exile (permissions), command zone (own commander, 903.8), top of library (permission), prepare copies, adventure exile, aftermath halves |
| `Activate` | `activatable(p)` | battlefield, own graveyard, own hand (cycling), own exile (face-up), command zone |
| `ActivateMana` | `mana_abilities(p)` | battlefield only |
| `TurnFaceUp` / `UnlockDoor` | `turnable_face_up`, `unlockable_doors` | special actions (116.2b, 116.2m), `afford` with `spell_or_ability = false` |
| `Ignore` | `ignorable(p)` | static abilities with an `ignore` cost (116.2d) |

**Offering is conservative-in-the-player's-favour.** `legal()` offers an action unless it is *provably* impossible:
`Afford::Unknown` is offered (see `engine.mana.afford`). A started cast that cannot finish is rolled back
(`engine.casting.frame`), so an over-offer costs a cancelled attempt, never an illegal state. The targets of a
spell, its modes and its X are checked the same way, one level down (below).

### Why not: `Unplayable` {#engine.casting.why-not}

Status: **Built**, `cast/mod.rs` (`Unplayable`), `cast/check.rs`.

`cast_check(p, o) -> Result<(), Unplayable>` is the one function `castable` filters by, and the one a host uses to
grey a card out with the rule that stops it (`Unplayable::rule()`; numbers come from the code and `cargo cr`).
The reasons, in the order they are tested:

| Reason | Rule | Meaning |
|---|---|---|
| `Unsupported` | none | the card database says the card could not be compiled |
| `Land` | 305.1 | a land is played, not cast (but a morph/disguise land may be cast face down: `land_face_down_check`) |
| `SorceryTiming` / `StackNotEmpty` | 307.1, 117.1a | not an instant, no flash, no `FlashFor`, and not the active player's main phase / stack not empty |
| `CantCast` | 101.2 | a `Mod::CantCast` or `CantCastMore` (split second, "no more than N spells each turn"), or 205.4e legendary sorcery/instant without a legendary creature or planeswalker |
| `NoTargets` | 601.2c, 115.1 | some target slot needing a target has no candidate |
| `CantPay` | 601.2h | no way of casting it is `Afford`-payable |
| `LandPlayed`, `NotYourTurn`, `NotMainPhase`, `LandStackNotEmpty`, `CantPlayLand` | 305.1, 305.2, 101.2 | the land-play side (`playable_lands`, outside this folder's files) |

`way_check(p, o, face)` is the real body. A card is judged **once per face** it can be cast as (`Front`,
`Adventure`, `Back`, `Half(n)`, `Prototype`, `Bestow`); castable if any face passes (716.3a, 712.8c). Judging as a
face uses `judged_as` (below). A way flagged `instant` (702.190a) is judged with its own timing through
`mode_check`.

### Judging a card as the spell it would become {#engine.casting.probes}

Status: **Built**, `cast/announce.rs` (`judged_as`), `Game` probe cells set in `check.rs`, `ways.rs`.

A card in hand has no spell characteristics and a card cast face down has none outside the battlefield (601.3e,
708.4). Rules that read "spells" (protection from spells, "red spells cost {1} less", "creature spells from your
graveyard") must see the card *as the spell it would become*. The mechanism is a set of interior-mutable probe
cells on `Game` that characteristic reads consult:

| Probe | Set by | Effect |
|---|---|---|
| `casting_probe: Option<ObjectId>` | `judged_as`, `way_check`, `payable_modes_with` | that object reads as a spell on the stack |
| `probe_face: Option<(CastFace, PlayerId)>` | `judged_as`, `payable_modes_with` | read as that face (adventure, back, prototype...) |
| `probe_down` | `land_face_down_check`, `way_is`, `payable_modes_with` | read as the face-down 2/2 |
| `x_probe: Option<(ObjectId, u32)>` | `least_x`, `x_targets_possible`, `filter_x_payable` | "X" reads as this value |
| `optional_probe` | `payable_modes_with` | optional costs assumed paid (bargain: "costs {2} less if bargained") |
| `target_pricing` | `payable_modes`, X announcement | a cost that reads the spell's targets is priced with the best targets |
| `instant_way`, `convoking`, `improvising` | `mode_check`, `payable_modes_with` | timing and tap-for-mana alternatives |

Trap: every probe is set and restored by hand (`replace` / `set`). A new early `return` between a `set` and its
restore leaves a probe set for the next caller. `judged_as` restores for you; prefer it.

### Target, mode and X possibility {#engine.casting.possible}

Status: **Built**, `cast/check.rs`.

"Offered" must mean "can finish". Checking every choice by running the cast is too slow, so possibility is
computed from the slots:

- `targets_possible(ctx, env, slots)`: each slot with `min > 0` and no `mode` needs a candidate. A slot that reads an
  *earlier* target (Goblin Welder pattern) is checked per choice of that target. A slot reading names not yet bound
  (an X, a cost's choice) is judged later, when chosen (the check is by the debug text of the expression: a
  conservative shortcut).
- `some_mode_possible`: a modal spell needs as many modes with candidates as it must choose (700.2a).
- X in the cost: targets may depend on X, so `least_x` searches the least X with targets; the spell must be payable
  with that X (601.2b, 602.2b).
- During the cast, the mode/X questions offer only the answers whose targets exist (`mode_set_legal`,
  `mode_targets_possible`, `x_targets_possible`); when none do, all are offered (the rules allow the illegal
  choice, and 734 undoes it).

## The cast as a frame {#engine.casting.frame}

Status: **Built**, `cast/casting.rs` (`step_cast`, `handle_cast`), `cast/mod.rs` (`CastFrame`),
`cast/announce.rs`.

One `Frame::Cast(Box<CastFrame>)` is a spell being cast (601), an activated ability being activated (602) or a
triggered ability being put on the stack (603.3). `step_cast` is a state machine on `stage`; each call returns a
`Next` (`Ask` a player, `Call` a child frame or event batch, `Keep`, `Pop`, `Then`). Questions are
`ChooseNumber { reason }` (mode, way, kicker, optional cost, cost choice, X, division) and `ChooseTarget`.

| Stage | CR | What happens |
|---|---|---|
| 10 (triggers only) | 603.3 | the pending trigger leaves the pending list *outside* the scope (an ability that cannot be put on the stack is removed, 603.3d) |
| 11 (triggers only) | 603.3 | `Event::Bound` for the bindings the trigger's pattern made |
| 0 | 601.2a, 602.2a | if several faces/face-down ways exist, ask which first (the card must be turned face down or be the Adventure *before* it moves). Open the journal scope. Use up one-spell permissions. Move the card to the stack (`Event::Move`) or `AbilityOnStack`, preceded by transform / bestow / prototype / face-down events |
| 1 | 601.2b | the announcements, in this order, each re-entering stage 1: way (alternative cost); kicker / multikicker; `OneOf` activation cost; `OneOf` additional cost; each optional additional cost (buyback, replicate, gift...); half / adventure / via / under / permission-limit / exile-rider records on the stack object; ability arguments; **mode(s)**; **X** |
| 2 | 601.2c-d | targets one slot at a time; multi-target slots until `can_stop`; divisions (601.2d) one target at a time, the last takes the rest |
| 3 | 601.2f-h | total cost (below), then `Frame::Pay` |
| 4+ | 601.2i | if the payment failed, roll back; else commit the scope, commit-crime check (700.13), emit `Event::Cast` or `Event::Activated`; a special action (116) skips the stack and resolves at once |

**Rollback is the model of illegality.** `open_scope()` at stage 0 starts a journal scope; `abandon_cast()` is
`rollback_scope()` (734): the whole announcement is reversed, including the card's move. Everything between 601.2a
and 601.2i must therefore be an event in the journal (never a direct mutation of kernel fields that the scope does
not cover; `CastFrame` fields are frame-local and die with the frame). Cancel is offered to the player except for
triggers (603.3d: a triggered ability cannot be declined; it is removed if it has no legal mode or target).

**The spell is on the stack while its costs are paid** (601.2a, 601.2h). Anything evaluated during payment that
could see the card in hand sees it on the stack. Cost-candidate filters exclude the card being cast
(`cost_candidates` uses `casting_probe`).

**Mode (700.2).** Modes are a number, or a bitmask for "one or more" / entwine / "choose two". `mode_set_legal`
enforces: count (`modes_count`), "choose one; if COND, choose all", up-to-N, repeated modes in order, pawprints
total (700.2i), "not chosen before" (`unchosen`, remembered by `Event::ModesChosen` and kept even if the ability is
countered), and that the chosen modes' costs (spree, 700.2h) are affordable. The chosen set is bound in the
header's `mode` slot; a target slot tagged with a mode exists only if that mode is chosen (`mode_applies`, shared
with resolution).

**X.** The X question is asked when any of: an activation cost's mana has X, a non-mana part has X (energy, life,
counters, loyalty, "mana value X" filters: `most_x_of_parts`), kicker has X, the alternative cost has X, or an
additional cost has X. `max` is a bound (pool + abilities, grown by convoke/delve/waterbend, plus reductions); the
legal answers are filtered by target possibility. 107.3b: a spell cast without paying its mana cost has X = 0 and is
not asked. 107.3a-b: an alternative cost with X announces X for that cost.

**Triggers use the same frame.** `begin_trigger` builds a `CastFrame` with `trigger: Some((index, bindings))`,
stage 10, no cost (stage 3 sets `last_pay = true`). `rule: Some(program)` is for delayed triggers (603.7), whose
program is not a card's ability.

### Entry points {#engine.casting.begin}

Status: **Built**, `cast/announce.rs`.

| Function | For | Differences |
|---|---|---|
| `begin_cast` | `Response::Cast` | `modes = payable_modes ∩ mode_check`; exactly one way means it is chosen without asking |
| `begin_activate` | `Response::Activate` | takes the ability instance's arguments (keyword parameters) as the program's first bindings |
| `begin_trigger` | a pending trigger | stage 10, no cost |
| `begin_cast_free`, `begin_cast_paying` | an *effect* that casts (cascade, madness, "cast it without paying") | `free = true` or an `alt` cost on a `free_mode(face)`; faces from `free_faces` / `castable_faces` |

Trap (second code path): the effect-driven casts bypass `castable`/`cast_check`. They re-apply only what
`castable_faces` re-applies: the 101.2 "can't cast" rules, 205.4e legendary spells, and the effect's own predicate,
each judged as the face's spell. A new casting restriction must be added in `cast_forbidden` (used by both),
not in `cast_check` alone.

## Ways of casting and total cost {#engine.casting.ways}

Status: **Built**, `cast/ways.rs`, `cast/permissions.rs`, `cast/mod.rs` (`CastMode`).

A **way** (`CastMode`) is one *permission x cost x face*. `cast_modes(p, o)` enumerates every way `p` could cast
`o` from where it is; `payable_modes` keeps the ones affordable.

| Field | Meaning (rule) |
|---|---|
| `alt: Option<Cost>` | alternative cost; `None` = the mana cost (118.9) |
| `extra: Option<Cost>` | additional cost the *permission* imposes (retrace, 118.8) |
| `exile` | the spell is exiled as it leaves the stack (flashback, 702.34a; aftermath, 702.127a) |
| `coupled` | the permission requires this cost |
| `face`, `face_down`, `down_as` | which face (716.3, 712.8b, 709.3, 719.3, 702.103a) or the face-down 2/2 (702.37c; disguise has ward) |
| `label`, `under` | a named alternative cost / a named permission that sets no cost; recorded on the spell (`Event::CastVia`, `CastUnder`) so later text can read "cast via blitz" and a `via` text can replace the spell's own (702.96a) |
| `limit` | once-each-turn permissions or costs used by this way, `(source, rule hash)`; used up by `Event::PermissionUsed` |
| `instant` | usable any time an instant could be cast (702.190a) |

Where ways come from (`cast_modes`): the hand (normal cost, named alternative costs from `AltCost`/`AltCostNamed`
mods, morph for {3} face down, Adventure, MDFC back, prototype, bestow); the command zone (commander); the top of
the library (`top_permissions`: `PlayFromTop`, `CastFromTop` judged as the spell it would become); effects
(`MayCast`, `MayCastNamed`, `MayPlay`, `MayPlayFree`, `:as-spell` judged way by way with `way_is`); the card's own
permissions (plot, foretell, warp: `permissions`); aftermath and split halves (each way becomes one per half).

Why ways are data and not code: every one of these is a card's text compiled to a `Mod`; the kernel only unions
them. Two permissions that give the same way are deduplicated, except a once-each-turn permission, which yields to
an unlimited one (601.3: the player may use the other).

**Total cost** (601.2f) is assembled at stage 3 (`casting.rs`) in a fixed order, then reductions apply to the whole:

1. base: the alternative cost's mana, or the mana cost, or `{0}` if `free`;
2. plus every *additional* cost: the spell's own, kicker (times kicked), optional costs paid, the way's `extra`,
   chosen mode costs, `extra_generic` (Fireball), costs other effects add (`cost_additions`, paid by the caster 119.4);
3. X: each {X} becomes the announced value (generic, or colored if `x_color`); computed generic amounts and
   expression-valued mana (`CostPart::GenericMana`, `Mana(expr)`) are evaluated now (`fix_computed_mana`);
4. commander tax (903.8, `commander_tax`: {2} per earlier cast from the command zone; on the stack, the tax it was cast with);
5. `cost_change` (increases then reductions; generic part never below {0}; a reduction past the generic part
   consumes monocolored hybrid symbols as two generic, 107.4e);
6. for an activated ability: `power_up_cost`, then `ability_cost` (changes to the source's activated abilities).

`total_from` is the shared tail for 1-5. `fix_cost` resolves keyword cost parameters (`CostPart::Given`) with the
instance's arguments *before* the generic-mana changes, so a reduction applies to equip/cycling costs. The
`HALF_COST` marker (`CostPart::Mana(This)`) stands for "its mana cost" of a card that has several (split,
adventure, prototype), filled in per face by `cast_modes`.

`payable_modes_with` asks, for each way: the way's price (`mode_mana`, which re-reads cost changes with the probes
set), minus delve's graveyard, plus convoke/improvise probes, then `afford(.., None, true) != Unpayable`. Two extra
passes widen the set: with targets-priced costs (`target_priced`), and with optional costs assumed paid (bargain).
X is zeroed for the check (the least X comes from `way_check`).

Traps:
- The *same* total-cost logic exists twice: `payable_modes_with` / `mode_mana` (an estimate before the card is on
  the stack, for offering) and stage 3 (the real cost on the stack object). A new cost component must be added to
  both, or the card is offered when it cannot be paid, or hidden when it can.
- `CastFrame.one_of` (a chosen `OneOf` cost alternative) is applied at stage 3 with `one_of_ways`; `afford` takes the
  best of the alternatives.

## Permissions and special positions {#engine.casting.permissions}

Status: **Built**, `cast/permissions.rs`.

- `mod_permissions(p, o, zone)`: `MayCast`/`MayCastNamed` with `from` = the object's zone and `ctx.you == p`
  (a permission is the player's it was given to, whoever owns the card: 601.3); `MayPlay`, `MayPlayFree`.
- `permissions`: adds the card's own: plot (after the turn it was plotted, sorcery timing via `plot_timing`),
  warp, foretell (the printed foretell cost).
- Face-down: `morph()` reads morph / megamorph / disguise; `face_up_cost` is the turn-face-up special action's cost
  (morph cost, else a manifested/cloaked creature's mana cost, 701.40b). `land_face_down_check` judges a
  morph land as the 2/2 creature it would become.
- Doors (Rooms): `unlockable_doors` offers the locked halves at sorcery timing, paid by `afford` as a special
  action (709.5e, 116.2m).
- Commander: `castable` adds the command zone for the owner; the tax is `commander_tax`. `commander_identity`
  feeds color-identity mana (903.4).
- `play_from`: for hosts, the zone and the source objects of the permissions that let a player play a card.

## Activation {#engine.casting.activate}

Status: **Built**, `cast/activate.rs`.

`activatable(p)` lists `(object, card, ability, nth)` over the zones above, from `ability_instances` (an instance
= a card's ability, possibly granted, with its arguments). It filters, in order: once per turn (606.3 loyalty,
"only once each turn", power-up, exhaust), the zone the ability functions in (113.6), mana abilities (a loyalty
ability is never one, 605.1a), `CantActivate` (not for special actions, 116.1), "only your turn", the condition,
`castable` (suspend), sorcery speed, targets (with X: some X must have them), then `afford_env` on the cost after
`fix_cost` and `ability_cost`.

A special action (`opts.special`: plot, foretell, suspend) goes through the same `CastFrame` but skips the stack and
the activation-cost changes, and does not trigger "whenever you activate".

## Paying a cost {#engine.casting.pay}

Status: **Built**, `cast/pay.rs`, `cast/mod.rs` (`PayFrame`).

`Frame::Pay(PayFrame)` pays a `Cost`: mana (generic, `colored[5]`, `colorless`, hybrid masks, `spent` units) and
`parts: Vec<(index, CostPart)>`. It is used by spells, abilities, mana abilities (`for_mana`), the 116.2d ignore
cost, and costs paid while something resolves (`own_scope`: opens and settles its own journal scope).

**Order (601.2g-h).** `abilities_phase` first: the player may activate mana abilities (`DecisionKind::ManaAbilities`,
ended by `Response::Done`), skipped when there is no mana to pay or no ability. Then any order of: `Spend(color or
6+unit)`, `PayPart(i)`, `Convoke`, `Delve`, `Cancel`. No partial payment: a failed or cancelled payment sets
`last_pay = Some(false)` and the caller rolls back.

**What `legal_pay` offers.** `spendable` returns colors the pool can pay with (one per color, or one per
*source kind* and per mana with `until`, when `sources_matter()`: a card in the game looks at mana's source, 106.3);
restricted mana is offered per unit only if its restriction accepts the payment's `subject` (`restriction_met`,
106.6; costs are paid in any order so a sacrificed source is read by last-known information, 608.2h).
`part_payable` asks `afford_env` for the part alone. `part_keeps_payment_possible` stops a part that would
sacrifice/exile the source being offered while another part still needs the source (`{T}, Sacrifice this`: tap first).
The mana ability of a source whose own {T} is still owed is not offered (a filter land paying its own {1}).

**Spending.** `Response::Spend` removes a unit; the debt it pays is chosen by a fixed priority: its own color's
symbol, colorless for {C} (107.4c: only colorless pays it), then a symbol of "as though" colour (609.4b `wild`),
a Phyrexian symbol of its color, then hybrid/generic. Mana spent on a *spell* is recorded (`ManaSpentOn`, by color
and source) and may create the rider effect ("that spell can't be countered") or trigger a "when that mana is
spent" ability (603.7a).

**Hybrid and {S}.** When hybrid, {2/c}, or {S} symbols are owed, units spent on generic/hybrid are committed to
`spent` (not to a particular symbol) and `flexible_fit` decides, by Hall's condition over subsets of the unit
*kinds* (color + snow bit), whether the committed units can still be matched; a {2/c} is tried both ways. Why not
greedy: paying {G} first with a snow Forest's green can leave an {S} no remaining unit pays (107.4h).
`flexible_takes` is the gate `spendable` uses.

**Non-mana parts** are one-at-a-time choices: `Sacrifice`/`Discard`/`ExileFrom`/`ReturnToHand`/`TapUntapped`/
`Behold`/`Blight` choose objects until `count`; `TapPower` (crew), `CollectEvidence`, `Materials` (craft) gather
until enough and may stop (`gather`); `RemoveFrom` chooses a permanent then a counter kind per counter.
Bindings a part makes ("the sacrificed creature") go on the stack object with `Event::Bound`, or, with no object
(a payment during resolution, a mana ability), into the frame's `bound` and then `last_bound`. Cards a cost moved to
a public zone are *re-bound* to the objects they became (400.7j, `rebind`) and exiled ones *linked* to the
paying object (607.2a, `linking`). A sacrificed permanent is bound as it was (608.2h).
`Cause::DiscardCost` makes a cost discard still a discard; a discard paying cycling is `Cause::Cycle`.

Substitutes for mana: convoke (702.51a), improvise (702.126a), delve (702.66a), waterbend (701.67). They are
`Response`s, not `Spend`s; `afford` models them as extra tap supply (below).

Traps:
- `PayFrame::spell_or_ability` is what makes life-payment bans (119.8) and sacrifice bans apply. Special actions
  and payments during resolution (118.12) set it false. Every new construct of a `PayFrame` must set it.
- `PayFrame.subject` (the spell, or an ability's source) is what mana restrictions are tested against; a mana
  ability's cost has a subject but no stack object; a resolution payment has neither.

## Mana abilities {#engine.casting.mana-abilities}

Status: **Built**, `cast/abilities.rs`, `cast/mana/sources.rs` (`mana_abilities`), `cast/mod.rs`
(`is_mana_ability`).

A mana ability (605.1a) has no targets, could add mana, and does not move cards to or from a library (that last
condition is a rules text exception, by the shape of the program). A loyalty ability is never one. Mana abilities
do not use the stack (605.3b): `Frame::ManaAbility` runs the cost and the program inline.

- `ManaAbility::Intrinsic(color)`: a basic land type's {T}: {C}. One `Tap` + `AddMana` batch under `Cause::TapForMana`.
- `ManaAbility::Printed{card, ability}`: staged. 0: count the activation, record "once each turn" before paying
  (it cannot pay for itself), a pure `{T}` cost is one batch; any other cost opens its own scope and pays through
  `PayFrame` (stage 3 then 2); 4: run the program (the sacrificed object's bindings are copied in); then the
  triggered mana abilities it caused resolve immediately (605.4a: only after the *outermost* mana ability,
  `mana_activations == 1`). `Cause::TapForMana` is set when `{T}` was paid, so "whenever you tap for mana" sees it
  (106.12). The ability exists independently of its source (113.7a): a Treasure sacrificed to pay still adds mana.
- `mana_abilities(p)` is also the supply the affordability model reads, so it includes a bounded check that an
  ability's own cost is payable (no recursion: `mana_on_hand`, `colors_on_hand`).

**Ignoring a static ability (116.2d).** `ignorable` lists static abilities that affect `p` and carry an `ignore`
cost the player can afford; `step_ignore` pays it in its own scope and emits `Event::Ignore`. It is a special
action, so no "activated" trigger.

## The mana model {#engine.mana.model}

Status: **Built**, `cast/mana/sources.rs`; the pool and `ManaUnit` live in `state` (see `engine.state.*`).

- **Unit.** `ManaUnit { color: 0..5 (W U B R G C), source: Option<ManaSource>, only: Option<Restriction>, until }`.
  The pool is a vector of units, not counts, because a unit carries where it came from and what it may pay for.
  `Player::pool()` counts the unrestricted ones per color.
- **Source (106.3).** `ManaSource` records what the producing permanent *was* (types, supertypes, subtypes,
  `permanent`), copied when the mana is made. `source_from(source, pred)` answers "produced by [description]";
  `same_kind` merges units whose sources look the same for every rule. `sources_matter()` is a cheap flag
  (`has_spend_rule` on any card in the game): only then does `spendable` split units by source, so ordinary games
  pay the ordinary price.
- **Restriction (106.6).** `only` is a predicate on the *thing paid for* (spell or ability source) evaluated with the
  restriction's own `this`/`you`; it may also carry a rider or a when-spent ability. Restricted mana is
  never in `pool()`; it is offered per unit.
- **Spending rules.** `Mod::SpendOnlyFrom` (a subject can only be paid with mana from matching sources, 106.3);
  `Mod::SpendManaAs` (609.4b): `wild_mana(p, subject)` is 0 as is, 1 as though any color, 2 any type; on the player
  or on the card itself (`wild_for`, applied to the casting frame's `wild`).
- **Mana that lasts.** A unit with `until` is not interchangeable with others; `spendable` offers it separately.
- **Production bounds.** Four functions answer "what can this ability make?" at different precision:

| Function | Answer | Used for |
|---|---|---|
| `produces(o, a)` | `(color mask, units)` of one activation as it is now | the exact count in `afford` |
| `exact_units(a)` | the fixed units, only when the ability adds fixed mana ({U}{R} is one blue *and* one red) | exactness for mixed mana |
| `mana_bound(o, a)` | `(mask, Option<max units>)`, an upper bound; `None` = unknown amount | `bound_pays` |
| `could_produce(of, colors)` | the types others could produce, a fixed point (a circle of such permanents has no type, 106.7) | "any type a land could produce" |
| `mana_potential(p)` | pool + one activation of each ability | the X bound |

`mana_bound_of` reads conditions and amounts *as they are now* only when the statements do nothing but add mana
(`only_adds_mana`: choose-a-value included); otherwise anything that reads a binding or may be changed by an earlier
statement is "any colour, any amount" (`ANY_MANA`). Reading it now when an earlier statement changes it (a charge
counter added then counted) made a spell unoffered; a condition on a mutually exclusive chosen value
(Nykthos's five branches) takes the maximum of one branch, not the sum.

- **Growth.** `mana_can_grow` is true when a replacement of mana-adding exists (Mana Reflection, Contamination) or
  a card has a trigger on tapping/adding mana whose effect can add mana or untap (`trigger_grows_mana` is a
  database flag). `mana_growth()` is the bounded form for `afford`: `None` when replacement changes the amount or
  type, else the colors those triggers could add. A trigger that does neither (City of Brass's damage) does not
  count: counting it made every spell "unknown" and so offered.

## Affordability is three-valued {#engine.mana.afford}

Status: **Built**, `cast/mana/afford.rs` (`afford`, `afford_env`, `pays`, `hall`, `hall_with_filters`,
`bound_pays`), `cast/mod.rs` (`Afford`).

`afford(p, ctx, cost, source, spell_or_ability) -> Payable | Unpayable | Unknown`. It decides whether a player *can*
pay, without paying and without running any ability; the actual payment is made by the player (or a host's
auto-payer, `crates/tcg-play/src/auto.rs`, outside this folder) by `Spend` / `ActivateMana` / `PayPart` responses.

Why three values: whether a payment exists depends on things that cannot be known without running the game
(a sacrificed creature's counters, a trigger that adds mana, a filter that must be paid from mana made earlier, a
chosen colour). Exactness where it is cheap, sound bounds where not:

| Result | Means | `legal()` does |
|---|---|---|
| `Payable` | an exact count says yes, with nothing uncertain | offers |
| `Unpayable` | even an *upper bound* on supply cannot pay | does not offer |
| `Unknown` | supply or cost depends on something not modelled exactly | **offers**, trusting rollback (734) |

Invariant: **the model is never wrong toward "no".** Every approximation is an over-estimate of supply, so
`Unpayable` is sound; the error is an over-offer, found by the auto-pay audit (`tcg-play/src/auto_audit.rs`) and
the bound tests (`crates/tcg-harness/tests/it/afford_bound.rs`). Each over-offer found became a more precise
branch (named in the comments: Izzet Boilerworks, Nykthos, Thriving lands, Urza's Mine, Mossfire Valley).

**Algorithm** (`afford_env`):
1. `Given` alone: afford the given cost. `OneOf`: best of the alternatives (`Payable` wins, then `Unknown`).
2. Walk the non-mana `parts`; a part that cannot be paid returns `Unpayable` at once (life, energy, counters, enough
   candidates for sacrifice/discard/exile, tappable creatures, collect evidence, materials, `Tap` of the source).
   Objects such parts may take are *reserved*: a mana source that is also a candidate makes the answer `Unknown`.
   X not yet announced counts as 0. `GenericMana` and `Mana(expr)` that cannot be read yet, `Given` with other parts:
   `unknown`.
3. Fold computed and Phyrexian mana in (life for some but not all of the symbols: `Unknown`; not enough life: colored
   mana instead).
4. Build supply as a list of unit masks: the pool (widened by `wild`; split by source when a snow or spend-from
   rule needs it), restricted units that may pay *this* (`ctx.this`), then every mana ability: `produces` plus
   `mana_bound` refinements, minus abilities whose mana may only pay something else (their mana may still pay a
   *filter's* cost: `elsewhere`).
5. A source's `{T}` abilities share one tap: they are **one supply, not several**. `Tapped = (source, free colors,
   free units, filters, exact units)`; per-ability alternatives that cost mana are *filters*. Convoke and improvise
   add one use per untapped creature / artifact.
6. `pays` tries each combination of "which use of each tap" (at most 64; more is `None` = unsure) and calls
   `hall` or `hall_with_filters`.
7. Combine: `(any_ok, unknown, over)`: unknown wins; `over` (an upper bound was used for supply) makes a "yes"
   `Unknown`; a "no" with nothing unknown is `Unpayable`. If `unknown` and no exact fit, `bound_pays` runs the pure
   upper-bound check and may turn it into `Unpayable` (it is built only then: building it for every cost cost the
   bench 17%).

### Hall's condition {#engine.mana.hall}

Status: **Built**, `cast/mana/afford.rs` (`hall`), `cast/mod.rs` (`flexible_fit`).

Units are sets of colors (a bit mask: bits 0..4 colours, 5 colourless, 6 snow). A cost is a demand. Paying is a
bipartite matching of units to symbols; by Hall's theorem a matching that covers all symbols exists iff for every
subset of the symbol *classes* the demand of that subset is at most the number of units that can pay at least one
class in it (plus total units >= total cost). With 5 colours + {C} + {S} that is at most 127 subsets: exact and
cheap, no search over assignments. Hybrid {a/b} is a demand for either (counted in a subset only when both are in
it); {2/c} is tried both ways (one of its colour or two generic: `1 << twobrids` ways); {C} is a sixth colour; {S}
a seventh class.

`hall_with_filters` is the harder case: a filter ability ("{1}, {T}: Add {W}{B}") needs its cost paid *from mana made
before it, never its own* (605.3a). It tries every order of the filters (at most 4: 24 orders; more is `None`) and
solves a layered matching (Kuhn's augmenting paths): level 0 the free units, filter `n` makes level `n+1` and its
cost is demanded from lower levels, the spell's own cost from all. Without the order, Desolate Mire paid its own {1}.

The same shape appears twice, with different units: `hall` / `hall_with_filters` match *supply* masks to a cost
(affordability), and `flexible_fit` (`mod.rs`) matches *units already spent* to the generic+hybrid remainder
during a live payment. Keep their semantics in step.

## Resolution {#engine.casting.resolve}

Status: **Built**, `cast/resolve.rs` (`step_resolve`, `inherited_grants`).

`Frame::Resolve { object, stage, began }` (608). Stage 0 checks, then calls the program; stage 1 puts the spell in
its owner's graveyard (an Adventure's goes to exile, 716.3d; an ability ceases to exist); stage `ENTERED` (3)
handles a permanent spell still on the stack after its entry (608.3e: to the graveyard).

Order of checks:
1. A permanent spell: an Aura (`Enchant` / `EnchantPlayer`) rechecks its target is still legal *and* still
   enchantable; if not it does not resolve (608.3b; a bestowed Aura ceases to be bestowed first, 702.103e) and
   `Cause::Fizzle`; if legal it enters attached (608.3c). Other permanents enter under the controller's control,
   after `inherited_grants` (abilities static abilities granted the spell keep applying to the permanent, 400.7b).
2. An intervening "if" (603.4) of a triggered or delayed ability is evaluated again; if false the ability is removed.
3. Targets (608.2b): per slot, a single-target slot keeps its target only if it is still in `target_candidates`;
   a multi-target slot drops the illegal ones; related targets ("different names") and "for each player" targets are
   judged again (a target whose controller changed is illegal). If it has targets and *none* of the slots has a
   legal one, it does not resolve (`Cause::Fizzle`, "all targets illegal"). A slot with "up to" and no target
   chosen does not count.
4. Resolution records ("resolved this turn") are emitted only if some card reads them (`resolution_recorded`).
5. The program runs as a `ProgFrame` with `stack = Some(object)`; for a delayed or granted ability, the stored
   program, not the card's. A "watch" condition that failed on the stack and holds again counts as having began
   before resolution (611.2b).

Checked mode: after the target pass, no binding refers to a target that left (`check_targets_dropped`).

## Traps {#engine.casting.traps}

Status: **Built** (a list of invariants the code relies on).

1. **Two cost totals.** `payable_modes_with`/`mode_mana` (pre-stack estimate) and stage 3 (real). Change both.
2. **Two casting paths.** `begin_cast` (the player) and `begin_cast_free/paying` (effects). A restriction goes in
   `cast_forbidden`, which both read.
3. **Cost in casting vs cost in an ability.** Spells: `additional_cost` + kicker + optional + `extra` + mode costs
   + `cost_additions`, then `cost_change`. Abilities: the printed cost, `fix_cost`, `power_up_cost`, `ability_cost`
   (and not for special actions). They are different functions with the same shape; `frame_cost_parts` is where
   "which parts does this frame pay" is answered for X and filters.
4. **Probes.** A probe left set distorts later reads (`engine.casting.probes`).
5. **Scope.** Between stage 0 and stage 4 everything must go through events or be frame-local, or rollback leaves
   state behind. Payment during resolution and mana abilities with a non-`{T}` cost open their own scope
   (`own_scope`), and settle it in `finish_pay`.
6. **Never `Unpayable` wrongly.** Any change to supply modelling must be an over-estimate or `Unknown`; run the
   `afford_bound` tests and the auto-pay audit.
7. **`spell_or_ability`** decides whether 119.8 and sacrifice bans apply; special actions and resolution payments
   are false.
8. **What is known before the program runs.** `targets_possible`, `some_mode_possible`, `mode_targets_possible`,
   `mana_bound_in`, `types_added` and `amount_reads_cost` decide "reads a binding / an earlier target" by the
   expressions of the IR (`tcg_ir::reads_binding`: an `Expr::Var` anywhere in it, the definitions it carries aside);
   `part_filter_reads_x` by an `Expr::X` (`tcg_ir::any_expr`); `is_mana_ability` by a library named in what it moves
   (an `Objects` over a library, the top or bottom of one, `LibraryUntil`, or `InZone`/`CastFrom`/`ArrivedThisTurn` of
   one). A new way of reading a binding must be an `Expr::Var`, or these miss it. (Until 2026-12-18 they searched the
   `Debug` text; `engine.state.designed`.)
9. **Summoning sickness / {T}.** A creature's `{T}` cost needs it untapped and not summoning sick (302.6) unless it
   has haste, checked in `mana_abilities`, `afford_env` and `mana_on_hand` separately.
10. **Slot sets.** `frame_targets` filters slots by the chosen mode; resolution and cast must use the same
    `mode_applies` or targets are bound in one place and read in another.
