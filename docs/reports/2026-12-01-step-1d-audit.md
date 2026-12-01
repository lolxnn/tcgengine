# Step 1d audit: forms that silently do nothing in some contexts (2026-12-01)

Master plan, phase 0, step 1d: "a form that has an effect in some contexts and silently none in others",
where the Comprehensive Rules say there should be one. Six agents audited the 423 compiled forms of
`docs/language-reference.md` by family, read-only, each with probe cards; their per-family reports are in
the session scratchpad (`1d/{A..F}/summary.md`, with the probes). This record merges them. Rule numbers
come from `cargo cr`. Claims marked ✔ were checked against the code by the session; the rest are the
agents' readings, to be checked when each is handled.

**Totals.** About 61 GAPs reported, 52 after merging overlaps. **Two affect converted cards today**; one
more crashes the engine; all the others are contexts the compiler accepts that no converted card uses
yet. Rules-defined no-ops found and kept: about 50, each with its rule (in the family reports).

Proposed action per item: **W** make it work (cards need it, or the fix is small and clear); **R** refuse
at compile or load time, with a message naming the rule; **O** the owner's decision.

## Affecting cards now

| # | gap | cards | rules | action |
|---|---|---|---|---|
| 1 ✔ | `modified` on a creature that left misses the Aura or Equipment that left with it: the check walks today's battlefield (kernel `interp/eval.rs:1059-1073`), not the recorded attachments `enchanted` reads (1051) | Lethal Throwdown's `(was c modified)`; the agent also counted 4 `dies … modified` triggers, but the Aura is still on the battlefield when the dies event is matched, so those were right | 700.9, 608.2h, 603.10a | W: **fixed 2026-12-01** (reads the recorded attachments as they last existed; test `modified_looks_back_at_an_aura_that_left_with_it` fails without the fix: 20 life, not 23) |
| 2 ✔ | A player with protection from everything can still be enchanted: an Aura entering attached keeps every player candidate (`replace.rs:418-424`), and no state-based action removes it | 3 (protection-from-everything cards) | 702.16j, 303.4i, 704.5m | W: **fixed 2026-12-01** (the state-based action and an Aura entering attached both refuse such a player; test `protection_from_everything_sheds_an_aura_on_a_player` fails without the fix) |

## Crash

| 3 ✔ | `mana-x`, `exile-from :count x` and `one-of` in a mana ability's cost (the first two also in a `static :ignore` cost) compile and pass the gate; paying them reaches `unreachable!` (`cast/pay.rs:454`): those paths never fold the part | 0 | 605.3a | R (gate): **refused 2026-12-01** (`db.rs` `unfolded`; test `unfolded_cost_parts_in_mana_abilities_are_refused`; 0 corpus cards gated) |

## Latent: no converted card uses the context (0 cards each)

**Patterns and their hosts**
- 4. 22 trigger-only pattern kinds compile under `replace`, `forbid` and `instead` and never match
  (`replace.rs:1380`): activates, acts, attacks, becomes-blocked/-plotted/-tapped/-target, blocked-by,
  blocks, casts, copies, counters-removed, door-unlocked, gains/loses-control, not-blocked, performs,
  state, step-begins, turned-face-up, unattached; wins-game under `replace`. 101.2, 614.1. **R**:
  **refused 2026-12-01** (compiler `pattern_used`: only the kinds the replacement step matches, and
  `wins-game` under `forbid`; test `step1d::patterns_their_hosts_dont_read_are_refused`, with the next
  items' probes)
- 5. A `modify` change that doesn't fit the event (`(amount 2)` on a draw; `tapped` on damage):
  `replace.rs:866-883`. 614.1. **R**: **refused 2026-12-01** (`tapped`, `attacking`, `prepared`,
  `with-counters` need a move onto the battlefield, `to` a move, `to-player` damage, `amount` an event with
  an amount)
- 6. In `delayed`, `trigger-mod` and turn counts, options checked only by `match_triggers` are dropped:
  `attacks :alone`, `untaps :untap-step(-of)`; `state` never matches there; `step-begins :in` never
  matches in a count; `activates` in a count or with `:nth` loses resolved abilities. 506.5, 502.3, 603.8,
  500.8, 602.2b. **R** for each context (or W where small). Checked: `:untap-step` is read by no trigger
  at all (its doc line said so), so it is refused in every trigger context. **Fixed 2026-12-01**: `:alone`
  in `delayed` (test `step1d::a_delayed_trigger_reads_attacks_alone`). **Refused 2026-12-01**: the rest
  (`:alone` in `trigger-mod` and counts, `state` outside a triggered ability, `:in` and `activates` in
  counts, `:nth` with `activates`)
- 7. State triggers ignore trigger options and `(trigger-mod any (suppress))`; one outside the
  battlefield is checked only after event batches (`triggers.rs:425-494`). 603.8, 603.2d. **R**:
  **refused 2026-12-01** (a state trigger with a trigger option or a `:zone` other than the battlefield);
  **fixed 2026-12-01**: `(trigger-mod any (suppress))` stops a state trigger (test
  `step1d::trigger_suppression_stops_a_state_trigger`)
- 8. `(one-or-more … :each-object)` on a pattern that binds no object (`triggers.rs:621`; 1b did
  `:each-player`). 603.2c. **R**: **refused 2026-12-01**
- 9. `:total` over `tokens-created` and `adds-mana` counts events, not amounts (`event_amount`). 603.2c. **W**:
  **fixed 2026-12-01** (test `step1d::total_sums_tokens_and_mana`; fails without the fix: 21 life, not 23)
- 10. `(forbid (destroyed …))` misses "can't be regenerated" destructions (`replace.rs:1300-1304`).
  101.2, 701.19c. **W**: **fixed 2026-12-01** (the regeneration exclusion is for `replace` only; the
  `destroyed` doc line corrected; test `step1d::forbid_destroyed_stops_a_no_regenerate_destruction`)

**Statements and abilities**
- 11. `(effect (:next-time) RULE)` with a rule other than a replacement or prevention is never used up.
  615.8. **R**: **refused 2026-12-01** (test `step1d::patterns_their_hosts_dont_read_are_refused`)
- 12. `(effect :until-control-lost …)` affecting no object ends at once. 611.2a. **R**: **refused
  2026-12-01** (no rule that is an `affect` on objects; same test)
- 13. `yield` outside a `for-each` bound by `as` does nothing. **R**: **refused 2026-12-01**, except in a
  `for-each` a prelude definition writes (proliferate's is bound where it is used) (test
  `step1d::statements_and_abilities_that_do_nothing_are_refused`, which also covers 14-17, 19, 21, 22, 24)
- 14. `(as NAME VERB)` inside `together` is never bound (`interp/verbs.rs:1278`). 101.4. **R**: checked,
  partly right: a cast verb (`play-free`, `cast-paying`) returns before the buffer and is bound, as is a
  `for-each` (2 corpus cards rely on these). **Refused 2026-12-01** for the other verbs
- 15. Object verbs on `this` inside `as-enters` act on the card before it moves and are lost (only
  `enter-tapped` and effects carry over). 614.1c, 614.12a, 400.7. **R**: **refused 2026-12-01** (a verb
  whose argument is `this`; a `delayed` body inside, which runs later on what the card became, is not)
- 16. A repeated option (`:if A :if B`, two `:zone`): the last wins. **R** (the signature check):
  **refused 2026-12-01** (the signature check, and `one-or-more`'s `:count`/`:total`)
- 17. A second `additional-cost`, `opening-hand` or `enchant` field; `(enchant PRED EXTRA)`'s EXTRA. **R**:
  **refused 2026-12-01** (also a second `additional-cost` in a `spell` header)
- 18. `hidden` after `opening-hand`: `grant-own` grants the wrong ability (numbering, compiler
  `mod.rs:858-862` vs 1029). 613.1f. **W**: **fixed 2026-12-01** (test
  `step1d::grant_own_counts_an_opening_hand_action`)
- 19. A hidden `enchant` is never read; a hidden mana ability with a `:zone` passes the gate. **R**:
  **refused 2026-12-01** (compiler; the gate's last checks now read hidden abilities too: test
  `step1d::abilities_the_gate_refuses`, which also covers 20, 23, 25)
- 20. `spell :via NAME` with no alternative cost of that name. 702.96a. **R**: **refused 2026-12-01** (gate:
  no `alternative-cost … :as NAME` among the card's or its keywords' statics)
- 21. `static :ignore` on a rule other than an `affect` on players is never offered. 116.2d. **R**:
  **refused 2026-12-01**
- 22. `{T}` and `remove-counters` in a spell's cost act on the spell object. 107.5. **R**: **refused
  2026-12-01** (`tap`, `exert`, `remove-counters` in an `additional-cost`, card field or `spell` header)
- 23. `:sorcery`/`:castable` on a mana ability; `:once-each-turn`/`:do-once-each-turn` on a triggered mana
  ability. 602.5d, 605.1b, 603.2h. **R**: **refused 2026-12-01** (gate)
- 24. `activated :zone library|stack`, `static :zone library` never function. 113.6b. **R**: **refused
  2026-12-01**
- 25. A self cost increase or reduction, or `cant-be-countered` on `this`, on a permanent card without
  `:zone stack` never applies (all corpus uses are written right). 601.2f, 113.6g. **R**: **refused
  2026-12-01** (gate)

**Verbs**
- 26. A set given to a verb that reads one object: `create-token-copy` (104 uses, all single), `copy-card`,
  `pair`'s second argument; `move :attached-to` (UNSURE: no 303.4f choice). 707.2, 707.12, 702.95a. **R**
  (type the argument as one object). **Refused 2026-12-01** for `copy-card` and `pair` (test
  `step1d::verbs_that_would_do_nothing_are_refused`, which also covers 27 and 28). **Not refused, for the
  owner**: typing `create-token-copy`'s argument and `move :attached-to` as one object makes 6 corpus cards
  unplayable (5 `create-token-copy e` and 1 `:attached-to r` on an `as` binding of a one-object move,
  typed as a set: Lazotep Quarry, Lorehold Archivist, Mordor on the March, Séance, The Scarab God,
  Flickerform). They need a way to say "the one object of this set" (a form, or `as` typing a one-object
  move as an object): a design choice
- 27. `exile-until` where `this` is never on the battlefield (a spell). 610.3. **R**: **refused 2026-12-01**
  (gate: `exile-until` in a `spell`)
- 28. `move` options that don't apply to the destination (`:tapped`, `:under`, `:transformed` off the
  battlefield; `:position` off a library). 110.5, 400.3. **R**: **refused 2026-12-01**

**Expressions**
- 29. `defending-player` with no attacker, when `this` isn't attacking (18 uses, all from an attacking
  `this`). 802.2a. **R**: **refused 2026-12-01** where `this` is never attacking: in a spell (gate; test
  `step1d::expressions_that_read_nothing_are_refused`, which also covers 31, 33, 35's `paired`, 36).
  Elsewhere whether `this` attacks is known only in play: left as is (2 players: the one defending
  player; several: none, 802.2a's choice not offered), for the owner
- 30. `counters-of-kind` reads no last known information (`counter-kinds` does). 608.2h. **W**: **fixed
  2026-12-01** (test `step1d::counters_of_kind_reads_a_departed_object`)
- 31. `it` in an `affect` over players is always none (the kernel's `it` is an object). 611.3a. **R** (or W):
  **refused 2026-12-01**
- 32. `it` in legality modifications (must-attack, attack tax, can-block-only, must-block, toxic …) is
  none: only `block-restriction` sets it. **W** (set it where they're read) or **R**: **fixed 2026-12-01**
  (the projection's legality rules carry `it` = the object they apply to; test
  `step1d::it_in_a_legality_modification_is_the_affected_creature`)
- 33. `players-or` used as a value drops the players. **R**: **refused 2026-12-01** (only in a `target` set)
- 34. `excess-damage` returns an earlier excess when this one is 0. 120.10. **W**: **fixed 2026-12-01**
  (test `step1d::excess_damage_is_zero_when_this_damage_has_none`)

**Predicates** (look-back contexts: `was`, leaves-the-battlefield patterns, turn history)
- 35. `transformed` (no last known information, no zone check: 701.27h); `paired`; `attached-to`;
  `targets`/`targets-only`/`spell` read after the spell left the stack. 608.2h, 603.10a, 702.95b,
  115.9b. **W** where the information is recorded (`attached-to`, targets), **R** otherwise. `attached-to`
  (an attachment that left), `targets`, `targets-only` and `spell` (a spell that left the stack, from its
  recorded stack data): **fixed 2026-12-01** (tests `step1d::attached_to_reads_a_departed_attachment`,
  `step1d::a_countered_spell_is_read_as_it_last_existed`). `transformed`: **fixed 2026-12-01** (last known
  information records it, and only a permanent on the battlefield is transformed; test
  `step1d::transformed_reads_a_departed_permanent`). `paired`: **refused 2026-12-01** in `was`, in a
  leaves-the-battlefield pattern and in a count (a pair is read on the battlefield now)
- 36. `dealt-damage-by` and `subtype-value` take any argument type; `subtype`, `designated`, `cast-via`
  and `landwalk` take any word. 205.3. **R** (needs the subtype lists at compile time): **refused
  2026-12-01**: `dealt-damage-by` takes one object, `subtype-value` a number, `landwalk` a land type
  (205.3i, `tcg_ir::LAND_TYPES`). **Not refused, for the owner**: checking `subtype` words against CR
  205.3 makes Temple of Khonshu unplayable (`(subtype dimension)`: no card and no CR list has Dimension);
  `designated` and `cast-via` names are open sets (any card's `designate`, alternative or optional cost),
  so checking them needs a decision on where the names are declared

**Modifications**
- 37. `may-cast`/`may-play` from another player's graveyard or hand, a library below the top, a
  non-commander in the command zone; lands from a hand or library. 601.3, 305.1. **R**: checked (`castable`
  offers the caster's hand and graveyard, exile, the library's top and commanders). **Refused 2026-12-01**:
  `may-cast :from` other than hand, graveyard, exile; a permission whose set (`cards-in`, `objects`) is in a
  library, the command zone, a battlefield or stack, or another player's hand or graveyard. A set given by
  a binding can't be judged when compiled: left (test `step1d::modifications_that_are_never_read_are_refused`,
  which covers 37-39, 41, 42)
- 38. `optional-cost` from another object or a non-stack static; buyback, entwine, bargain, offspring,
  gift and foretell granted by `add-ability` (the casting code reads the printed card). 118.8, 702.143a. **R**
  (extend the existing casting-keyword refusal): **refused 2026-12-01** (`optional-cost` other than in
  `(static :zone stack (affect this …))`, or in an effect; granting those six keywords to anything)
- 39. `control` of a spell (resolution reads the base controller). 112.2, 608.2c. **R**: checked
  (`step_resolve` reads the object's controller). **Refused 2026-12-01** on a set of spells (`Objects` on the
  stack); a spell given by a binding can't be judged when compiled
- 40. `(protection any)` and `cant-be-targeted-by` on a player. 702.16b, 702.18a. **R** (or W): **fixed
  2026-12-01**: `(protection any)` on players is protection from everything (702.16j), and a player's
  `cant-be-targeted-by` is read when targets are chosen (test
  `step1d::protection_and_cant_be_targeted_by_on_players`; fails without the fix)
- 41. `create-token-copy :except` with modifications the copy code doesn't apply; `copy-enters-with` in
  a static; `spend-only-from` in an effect or granted static; `no-mana-cost` in an `affect`. 707.9b,
  707.9e, 106.3. **R**: **refused 2026-12-01** (a token copy's exceptions at load: types, colors, abilities,
  base power and toughness, no mana cost, as `apply_exceptions` applies them; a granted static is already
  refused by the gate)
- 42. Subject misfits: a layer modification on players, a player rule on objects, an object rule on
  players (`damage-cant-be-prevented` on objects). **R**: **refused 2026-12-01**: layer modifications on
  players, and the 19 rules only about players on objects (`spend-mana-as` is about both: 43 corpus cards
  use it on a card). **Left, for the owner**: object-only rules on players: many doc lines say "Objects:"
  and players too ("Objects: …; players: …"); each needs its subjects written down to be checked

## For the owner

- O1. `choose :hidden` is recorded and never read (about 178 uses, most through `search`): hidden
  information is the page's job (`multiplayer.md`). Keep it as a note for hosts, or drop it?
  **Decided 2026-12-01: kept**, its doc line says it is a hint for hosts, not read by the engine.
- O2. `delayed` with no lifetime flag lasts the rest of the game; 603.7b's default is "once". Its one use
  (paradigm) means "rest of the game". Make the lifetime a required flag?
  **Decided 2026-12-01: required.** Every `delayed` states `:once`, `:this-turn`, `:next-turn` or the new
  `:forever` (the old default); none is a compile error naming 603.7b, and `:forever` takes no other.
  Paradigm says `:forever`; every card's IR is unchanged (test
  `step1d::a_delayed_ability_states_its_lifetime`).
- O3. `targets` never matches a player target; "a spell that targets a player" has no form (a card needing
  it would be blocked). Refuse `(targets any)`/negations, or leave as is? **Decided 2026-12-01: left as is.**
- O4. `move :cause mill` is never read (5 cards; same as a plain move). Remove the option, or keep it for
  the event's cause? **Decided 2026-12-01: removed** (with `MoveCause::Mill`, which the kernel mapped to
  the plain move's cause, `Cause::Effect`). It was on 9 cards (10 uses), not 5; any other `:cause` than
  `exile` is now refused. Their IR changed only in that field (`cause: Mill` to `cause: Effect`).
- The five other items the audit left are deferred until a card needs them: `docs/ROADMAP.md`, "Left by
  step 1d".

## Refuted items of the roadmap's latent-defect list

Dropped trailing arguments and pattern options (now refused by strict options, except item 17);
`destroyed` as a trigger missing can't-be-regenerated destructions (it matches both; its doc line is
wrong and needs fixing); `loses-control` not looking back (it does); `damage-cant-be-prevented` being
global (615.12; `:source` narrows it); `play-from-top` being cast-only (305.9; `lands-from-top` exists).
