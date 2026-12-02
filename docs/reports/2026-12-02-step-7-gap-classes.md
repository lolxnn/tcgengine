# Step 7: the cost class of every open gap (2026-12-02)

Master plan, phase 1, step 7: "Fill the cost class of every open gap row (prelude / ir-form / kernel /
card-model). Report counts per class and the cards each class blocks." Done: all 597 open rows of
`cards/gaps.tsv` carry a class (before: 13 of 597, from batch 1; all 13 confirmed, none changed).

## What the classes mean here

- **prelude**: composable from existing forms as a definition in `cards/prelude.card` (`defkeyword`,
  `defverb`, a selector).
- **ir-form**: a new compiled form, with no new kernel procedure: the kernel already has the state and
  already decides the question; it only reads one more variant where it decides it (a pattern on an event
  the kernel already emits, a predicate on state it already keeps, a cost part doing an action it
  already performs, a check in a legality test that exists, a `Duration` variant).
- **kernel**: new state (a tracked history, a designation, a snapshot, hidden information, a zone outside
  the game) or a new rules procedure (a payment method, a combat or turn-structure step, a state-based
  action, a replacement on an action that emits no event, a cast-time timing rule).
- **card-model**: a change to what a card or object is (a layout, a card type, a kind of object).

The line between ir-form and kernel was drawn from `crates/tcg-kernel/src/event.rs` (the events the
kernel emits: `Transform`, `DieRoll`, `CoinFlip`, `Shuffle`, `ExcessDamage`, `KeywordAction` with an
object, `ManaSpentOn` with its source, …), `tcg_ir::Duration` (`crates/tcg-ir/src/prog.rs`), and the
forms in `docs/language-reference.md` (cost parts, modifications, patterns). A row whose description
names another open gap it needs gets that gap's class or a costlier one (sneak needs
`prose/flash-with-alternative-cost`: kernel).

## Method

1. The evident rows by rule: `layout/*` and `type/*` → card-model (all six layouts, battle and
   conspiracy: none composes); the 13 rows batch 1 had classed, confirmed. The keywords judged one by one
   from their rule (`cargo cr show`, e.g. 701.71, 702.179, 702.190) against the prelude's existing
   definitions (dash, blitz, warp, escape, bargain, offspring, suspend: alternative and optional costs,
   cast permissions from a zone, `cast-via`, delayed triggers, designations).
2. Every other row judged from its description, its rule and the language reference / kernel events. The
   reason for each is in the appendix below.
3. Written by a scratch script (`apply_classes.py` over a hand-written `id → class, reason` table; it
   asserts every open row is classed and no other row is touched), then `python3 -I scripts/gaps.py sync`
   (it re-sorted 8 batch-1 rows into place and recounted `sole` on 20 rows; ids, status, rule and cost
   unchanged). `awk -F'\t' 'NF!=9' cards/gaps.tsv` prints nothing.

## Counts per class

Counted over `cards/gaps.tsv` after the sync, open rows only (`apply_classes.py`, which sums the `cards`
and `sole` columns per class). `cards` counts a card once per row that matches it, so its sum counts a
card blocked by two gaps twice; `sole` counts cards for which the row is the only known gap, so its sum
counts each card once (3,185; the plan's corpus accounting of 2026-12-01 had 3,163 cards with one gap).

| Class | Rows | Sum of `cards` | Sum of `sole` |
|---|---|---|---|
| prelude | 70 | 889 | 837 |
| ir-form | 364 | 1,335 | 1,329 |
| kernel | 151 | 1,132 | 871 |
| card-model | 12 | 163 | 148 |
| total | 597 | 3,519 | 3,185 |

So 434 rows (prelude + ir-form) need no kernel work; building them would unblock 2,166 single-gap cards
(the sum of their `sole`), against 1,019 behind kernel or card-model rows.

## The 10 cheapest rows by cards unlocked (phase 2 builds these first)

Prelude and ir-form rows, by `sole` (cards it alone blocks), then `cards`:

| # | Gap | Class | sole | cards | Rule |
|---|---|---|---|---|---|
| 1 | `keyword/empower jace` | prelude | 30 | 35 | 701.71 |
| 2 | `prose/vote` | ir-form | 30 | 35 | 701.38 |
| 3 | `prose/excess-damage` | ir-form | 26 | 31 | 120.10 |
| 4 | `prose/targets-from-single-zone` | ir-form | 26 | 27 | 601.2c |
| 5 | `keyword/encore` | prelude | 25 | 26 | 702.141 |
| 6 | `prose/transforms-into-trigger` | ir-form | 24 | 28 | 701.27f |
| 7 | `keyword/populate` | prelude | 24 | 26 | 701.36 |
| 8 | `prose/chosen-objects-with-different-values` | ir-form | 24 | 24 | 601.2c, 701.23 |
| 9 | `prose/trigger-event-condition` | ir-form | 24 | 22 | 603.2, 603.4 |
| 10 | `prose/blocks-if-able` | ir-form | 23 | 25 | 509.1c |

The plan says phase 2 weights gap pieces by play rank, a weighting still to be proposed; this order is
by card count only.

## Rows to re-check (classed, but the row itself may be stale)

The class is given, but the language may already have the piece, so the row may be partly built:

- `prose/excess-damage`: `(excess-damage OBJECT)` and `Event::ExcessDamage` exist (since 2026-11-21);
  what its 4 registered cards still need isn't stated in the row.
- `prose/shield-counters`, `prose/finality-counters`, `prose/hone-counter`, `prose/rad-counters`: the
  language reference lists shield, finality, rad and hone as counter kinds with rules of their own
  (its "Names" section), and the kernel has `Event::ShieldUsed`.
- `prose/cast-during-resolution`: the verb `cast-paying` exists.
- `cost/hybrid`: most hybrid-cost cards play; the row's one sole card is a narrower case.

Judgement calls worth the owner's eye: `prose/your-team` as prelude (it equals `you` in every variant the
engine plays, 102.4, so a selector is exact today); `keyword/encore` as prelude assumes `must-attack` can
name the defender; `keyword/blight` as ir-form (the verb composes; as a cost it needs a cost part that
puts counters).

## Appendix: every open row, by class

Sorted by `sole`, then `cards`. An empty "Why" means the row's own description says what is missing.

### prelude (70 rows)

| Gap | sole | cards | Why |
|---|---|---|---|
| `keyword/empower jace` | 30 | 35 | create the Jace token if none, choose one, put loyalty counters |
| `keyword/encore` | 25 | 26 | exile-from-graveyard cost, token copies per opponent, haste, delayed sacrifice (assumes must-attack can name the defender) |
| `keyword/populate` | 24 | 26 | choose a creature token you control, create-token-copy |
| `keyword/devour` | 23 | 23 | as-enters: sacrifice any number, enters with that many counters |
| `keyword/exploit` | 23 | 23 | enters trigger with may-sacrifice and a keyword-action event |
| `keyword/modular` | 22 | 24 | enters with counters; dies: put its last-known counters on target artifact creature |
| `keyword/evolve` | 22 | 22 | enters trigger with an intervening-if comparing P/T |
| `keyword/renown` | 20 | 20 | combat-damage trigger, counters, designate renowned |
| `keyword/replicate` | 19 | 19 | optional cost paid any number of times (multikicker's shape) and a cast trigger copying |
| `keyword/suspect` | 19 | 19 | a designation with menace and can't block |
| `keyword/job select` | 18 | 19 | enters: create Hero token, attach |
| `keyword/support` | 18 | 19 | counters on up to N other targets |
| `keyword/mayhem` | 17 | 16 | may-cast from graveyard if discarded this turn |
| `keyword/extort` | 16 | 17 | cast trigger with pay and drain |
| `keyword/miracle` | 16 | 17 | first-draw trigger, reveal, cast-paying the miracle cost |
| `keyword/teamwork` | 16 | 17 | optional-cost with tap-power |
| `keyword/boast` | 15 | 18 | activated with :once-each-turn and an attacked-this-turn condition |
| `keyword/fabricate` | 15 | 16 | choice of counters or Servo tokens |
| `keyword/squad` | 15 | 16 | optional cost any number of times, enters trigger creating copies |
| `keyword/casualty` | 15 | 15 | optional-cost sacrifice with power filter, copy-spell |
| `keyword/umbra armor` | 15 | 15 | destruction replacement: remove damage, destroy the Aura |
| `keyword/dredge` | 14 | 14 | draw replacement from the graveyard: mill N, return this |
| `keyword/fading` | 14 | 14 | enters with counters, upkeep remove or sacrifice |
| `keyword/scavenge` | 14 | 14 | activated from graveyard, exile cost, counters equal to power |
| `keyword/unleash` | 14 | 14 | optional counter as it enters, can't block with counter |
| `keyword/mobilize` | 14 | 13 | attack trigger creating tokens tapped and attacking, delayed sacrifice |
| `keyword/riot` | 14 | 13 | as-enters choice of counter or haste |
| `keyword/hideaway` | 13 | 15 | look, exile face down linked, later play-free |
| `keyword/transmute` | 13 | 14 | activated from hand, discard cost, search same mana value |
| `prose/your-team` | 13 | 14 | equals `you` in every variant the engine plays (102.4): a prelude selector |
| `keyword/graft` | 13 | 13 | enters with counters, another-creature-enters trigger moving one |
| `keyword/airbend` | 12 | 13 | exile objects, may-cast for {2} while exiled, keyword-action event |
| `keyword/for mirrodin!` | 12 | 13 | enters: create Rebel token, attach |
| `keyword/champion` | 12 | 12 | enters: exile another or sacrifice; leaves: return linked |
| `keyword/detain` | 12 | 12 | effect until your next turn (Duration::UntilYourNextTurn exists) |
| `keyword/outlast` | 12 | 12 | sorcery-speed activated counter |
| `keyword/ravenous` | 12 | 12 | enters with X counters, draw if X >= 5 |
| `keyword/conspire` | 12 | 11 | optional-cost tapping two creatures sharing a color, copy-spell |
| `keyword/afflict` | 12 | 10 | becomes-blocked trigger, life loss |
| `keyword/forecast` | 11 | 11 | activated from hand in your upkeep, once each turn (reveal unmodelled like ninjutsu) |
| `keyword/spectacle` | 11 | 11 | alternative cost under a condition |
| `keyword/surge` | 11 | 11 | alternative cost under a condition |
| `keyword/tribute` | 11 | 11 | as-enters opponent's choice, remembered; trigger if not paid |
| `keyword/reinforce` | 10 | 11 | activated from hand, discard cost, counters |
| `keyword/training` | 10 | 11 | attack trigger with a power comparison |
| `keyword/beam me up` | 10 | 10 | may-cast from graveyard with a return-to-hand cost, named |
| `keyword/endure` | 10 | 10 | choice of counters or a Spirit token |
| `keyword/web-slinging` | 10 | 10 | alternative cost with a return-to-hand cost |
| `keyword/recruit` | 9 | 10 | draw, discard, token if nonland |
| `keyword/dethrone` | 9 | 9 | attack trigger with a max-over life condition |
| `keyword/ingest` | 9 | 9 | combat-damage trigger exiling the top card |
| `keyword/time travel` | 9 | 9 | for each permanent and suspended card with time counters, add or remove one |
| `keyword/amplify` | 8 | 9 | as-enters reveal from hand, counters |
| `keyword/increment` | 8 | 9 | cast trigger reading mana-spent |
| `keyword/assimilate` | 8 | 8 | gain control, counter, add types |
| `keyword/provoke` | 7 | 8 | attack trigger: untap target, must-block it |
| `keyword/forage` | 7 | 7 | a one-of cost (exile three from graveyard / sacrifice a Food) |
| `keyword/recover` | 7 | 7 | graveyard-zone trigger: pay or exile |
| `keyword/ripple` | 6 | 5 | cast trigger, reveal, play-free same name, rest bottom |
| `keyword/undaunted` | 6 | 5 | cost-reduction per opponent |
| `keyword/triple` | 4 | 5 | tripling (double-counters / modify-pt shape) |
| `keyword/gravestorm` | 3 | 3 | cast trigger, copy-spell per this-turn count |
| `keyword/fateseal` | 2 | 2 | scry's shape on an opponent's library |
| `keyword/flashback-nonmana-cost` | 2 | 1 | the keyword's parameter becomes a cost (as escape's) |
| `keyword/poisonous` | 1 | 1 | combat-damage trigger giving poison counters |
| `keyword/soulshift-computed` | 1 | 1 | soulshift with a computed argument |
| `keyword/transfigure` | 1 | 1 | sacrifice cost, search same mana value onto the battlefield |
| `keyword/unearth-nonmana-cost` | 1 | 1 | the keyword's parameter becomes a cost |
| `keyword/convert` | 0 | 15 | the transform verb under another name (701.28) |
| `keyword/living metal` | 0 | 13 | static :if your-turn add creature type |

### ir-form (364 rows)

| Gap | sole | cards | Why |
|---|---|---|---|
| `prose/vote` | 30 | 35 | a statement: each player in turn order chooses, tallies readable |
| `prose/excess-damage` | 26 | 31 | (excess-damage OBJECT) and Event::ExcessDamage exist: what remains is reading it as a trigger/result; re-check the row |
| `prose/targets-from-single-zone` | 26 | 27 |  |
| `prose/transforms-into-trigger` | 24 | 28 | Event::Transform exists: a pattern for it |
| `prose/chosen-objects-with-different-values` | 24 | 24 |  |
| `prose/trigger-event-condition` | 24 | 22 |  |
| `prose/blocks-if-able` | 23 | 25 | a requirement in the existing 509.1c maximization |
| `keyword/craft` | 23 | 24 | a cost exiling from battlefield and graveyard together, then return transformed |
| `keyword/blight` | 22 | 26 | the verb is a prelude definition; as a cost (most uses) it needs a cost part that puts counters |
| `prose/land-played-trigger` | 22 | 26 | the move has Cause::PlayLand: a pattern for it |
| `keyword/collect evidence` | 21 | 22 | a cost exiling cards with total mana value N or more (tap-power's counterpart) |
| `keyword/behold` | 19 | 23 | mostly a cost: needs a reveal-a-card cost part (prose/reveal-card-cost) |
| `prose/combat-damage-by-toughness` | 19 | 22 | the combat damage step reads a modification for the amount |
| `prose/event-cause-controller` | 19 | 20 | events carry a lineage to their cause |
| `prose/hexproof-from-quality` | 19 | 19 |  |
| `prose/blocking-or-blocked-by` | 19 | 10 |  |
| `keyword/retrace` | 18 | 17 | cast permission from the graveyard with an additional cost (discard a land) |
| `prose/repeat-action-n-times` | 18 | 14 |  |
| `prose/chosen-player` | 17 | 17 | remember a player value |
| `cost/untap` | 16 | 18 | the tap cost part's mirror (107.5) |
| `prose/room-door-unlocking` | 16 | 16 | Event::Unlock exists: the fully-unlocked case |
| `prose/cant-play-lands` | 16 | 15 |  |
| `prose/cast-from-zone-other-than` | 15 | 17 |  |
| `prose/ability-kind-cost-reduction` | 15 | 16 |  |
| `keyword/awaken` | 15 | 15 | an alternative cost adding a target (prose/kicker-dependent-target) |
| `prose/cast-during-resolution` | 15 | 9 | cast-paying exists: re-check what remains |
| `prose/cant-attack-alone` | 14 | 14 |  |
| `prose/attacking-a-given-player` | 14 | 13 |  |
| `prose/cant-block-attackers-matching` | 13 | 12 |  |
| `keyword/jump-start` | 12 | 12 | cast permission from the graveyard with an additional cost (discard a card) |
| `keyword/rampage` | 12 | 12 | the number of creatures blocking it (prose/becomes-blocked-by-n-creatures) |
| `prose/set-base-power` | 12 | 12 |  |
| `prose/target-chosen-by-another-player` | 12 | 11 |  |
| `prose/remove-all-counters` | 11 | 13 |  |
| `keyword/cleave` | 11 | 12 | alternative cost removing bracketed text: targets depend on how it was cast (prose/kicker-dependent-target) |
| `prose/counter-threshold-trigger` | 11 | 11 |  |
| `prose/seat-direction` | 11 | 11 | left is the next player in turn order (803.1a) |
| `prose/targets-a-player` | 11 | 11 |  |
| `prose/until-your-next-end-step` | 10 | 13 | a Duration variant |
| `prose/mill-trigger` | 10 | 12 | a mill cause on the move and a batched pattern |
| `keyword/haunt` | 10 | 10 | a link from the exiled card to the creature it haunts (702.55b) |
| `prose/put-counter-as-cost` | 10 | 10 | a cost part doing an existing action |
| `prose/maximum-hand-size` | 10 | 9 |  |
| `prose/token-creation-replacement-additional-tokens` | 9 | 11 |  |
| `prose/each-opponent-may-for-each-who-does` | 9 | 10 |  |
| `prose/remove-all-counters-as-cost` | 9 | 10 |  |
| `prose/first-card-drawn-in-draw-step` | 9 | 9 |  |
| `prose/opponents-attacked-this-turn` | 9 | 9 |  |
| `prose/tap-x-cost` | 9 | 9 |  |
| `prose/die-roll-trigger` | 8 | 10 | Event::DieRoll exists: a pattern for it |
| `prose/legend-rule-exemption` | 8 | 10 | the 704.5j check reads a modification |
| `prose/attacked-or-blocked-this-combat` | 8 | 9 |  |
| `prose/sacrifice-x-cost` | 8 | 9 |  |
| `prose/activation-limit-per-turn` | 8 | 8 |  |
| `prose/blockable-as-though-no-landwalk` | 8 | 8 |  |
| `prose/targets-constrained-by-each-other` | 8 | 7 |  |
| `prose/cast-permission-spell-filter` | 7 | 8 |  |
| `prose/any-opponent-may` | 7 | 7 |  |
| `prose/damage-amount-this-turn` | 7 | 7 | damage events carry the amount |
| `prose/legendary-spell-casting-restriction` | 7 | 7 |  |
| `prose/sacrifice-any-number-as-additional-cost` | 7 | 6 |  |
| `prose/put-onto-battlefield-face-down-with-characteristics` | 7 | 5 | manifest/cloak exist; listed characteristics |
| `prose/for-each-kind-of-counter` | 7 | 4 |  |
| `prose/batch-trigger-objects` | 7 | 1 |  |
| `prose/equipped-predicate` | 7 | 1 |  |
| `prose/starting-life-total` | 7 | 1 |  |
| `prose/attack-cost-any-defender` | 6 | 7 |  |
| `prose/player-becomes-target` | 6 | 7 |  |
| `prose/repeat-until-condition` | 6 | 5 |  |
| `prose/delayed-until-your-next-turn` | 6 | 3 |  |
| `prose/each-player-may-then-act-simultaneously` | 6 | 3 |  |
| `prose/spend-one-color-as-though` | 6 | 2 |  |
| `prose/times-ability-resolved-this-turn` | 6 | 1 |  |
| `prose/stack-ability-filter` | 5 | 12 |  |
| `prose/distribute-among-untargeted` | 5 | 7 |  |
| `prose/grant-protection-abilities-of-objects` | 5 | 7 |  |
| `prose/cost-reduction-for-casting-method` | 5 | 6 |  |
| `keyword/epic` | 5 | 5 | copying the spell as it last existed after it left the stack (702.50a) |
| `prose/enters-under-control-of-chosen-player` | 5 | 4 |  |
| `prose/same-name-as-any-of` | 5 | 4 |  |
| `prose/batch-trigger-players` | 5 | 2 |  |
| `prose/activates-keyword-ability` | 5 | 1 |  |
| `prose/delayed-trigger-in-players-next-turn` | 5 | 1 |  |
| `prose/manifest-by-player` | 5 | 1 |  |
| `prose/explore-trigger` | 4 | 9 | Event::KeywordAction carries an object: explore emits it |
| `prose/tapped-by-player` | 4 | 4 | events carry a lineage to their cause |
| `prose/activates-including-mana-abilities` | 4 | 2 | Event::ManaActivated exists |
| `prose/kicker-dependent-target` | 4 | 2 |  |
| `prose/attack-tax-player-only` | 4 | 1 |  |
| `prose/cant-have-ability` | 4 | 1 |  |
| `prose/mana-of-a-color-among-objects` | 4 | 1 |  |
| `prose/max-blockers` | 4 | 1 | min-blockers' counterpart |
| `prose/coin-flip-trigger` | 3 | 6 | Event::CoinFlip exists: a pattern for it |
| `prose/loyalty-ability-timing-permission` | 3 | 4 |  |
| `prose/most-common-color` | 3 | 4 |  |
| `prose/cant-draw` | 3 | 3 |  |
| `prose/cards-exiled-to-pay-cost` | 3 | 3 |  |
| `prose/choose-color-or-card-type` | 3 | 3 |  |
| `prose/cost-other-player-gains-life` | 3 | 3 |  |
| `prose/named-cost-kind-reduction` | 3 | 3 |  |
| `prose/tokens-created-this-turn` | 3 | 3 | CreateTokens events carry the count |
| `cost/choice-of-additional-costs` | 3 | 2 | one-of exists as a cost part |
| `prose/drawn-card-in-draw-pattern` | 3 | 2 |  |
| `prose/foretell-action-modifier` | 3 | 2 |  |
| `prose/shuffle-trigger` | 3 | 2 | Event::Shuffle exists |
| `prose/base-power-query` | 3 | 1 |  |
| `prose/cant-attack-player-only` | 3 | 1 |  |
| `prose/cast-limit-each-turn` | 3 | 1 |  |
| `prose/commits-a-crime` | 3 | 1 | from BecameTarget events (700.13) |
| `prose/copy-exception-name` | 3 | 1 |  |
| `prose/copy-spell-with-exceptions` | 3 | 1 |  |
| `prose/cost-per-additional-target` | 3 | 1 |  |
| `prose/enters-untapped-replacement` | 3 | 1 |  |
| `prose/loyalty-minus-x` | 3 | 1 |  |
| `prose/mana-added-trigger` | 3 | 1 | adds-mana exists |
| `prose/max-attackers-per-defender` | 3 | 1 |  |
| `prose/remove-counters-of-any-kind` | 3 | 1 |  |
| `prose/trigger-per-counter-removed` | 2 | 5 |  |
| `prose/granted-foretell-cost` | 2 | 3 |  |
| `cost/remove-x-counters` | 2 | 2 |  |
| `prose/alternative-cost-from-the-spell` | 2 | 2 |  |
| `prose/cant-attack-planeswalker` | 2 | 2 |  |
| `prose/clash-won-in-trigger` | 2 | 2 |  |
| `prose/commander-color-identity` | 2 | 2 |  |
| `prose/copy-exception-add-supertype` | 2 | 2 |  |
| `prose/cost-change-amount-of-the-spell` | 2 | 2 |  |
| `prose/damage-prevented-this-way-later` | 2 | 2 | Event::ShieldUsed carries the amount |
| `prose/effect-limited-to-added-combat` | 2 | 2 |  |
| `prose/energy-paid-or-lost-this-turn` | 2 | 2 |  |
| `prose/linked-noted-information` | 2 | 2 |  |
| `prose/mana-spent-from-predicate` | 2 | 2 | ManaSpentOn carries the source |
| `prose/no-abilities-predicate` | 2 | 2 |  |
| `prose/nth-spell-this-turn-by-controller` | 2 | 2 |  |
| `prose/pay-life-equal-to-mana-value-alt-cost` | 2 | 2 |  |
| `prose/rad-counters` | 2 | 2 | rad is already a counter kind with rules (Names): the damage replacement giving them |
| `prose/spell-casting-timing-restriction` | 2 | 2 |  |
| `prose/tapped-by-attack-declaration` | 2 | 2 |  |
| `prose/trigger-on-either-event` | 2 | 2 |  |
| `cost/untap-permanent` | 2 | 1 |  |
| `cost/x-minimum` | 2 | 1 |  |
| `prose/ability-resolutions-this-turn` | 2 | 1 |  |
| `prose/activate-abilities-as-though-haste` | 2 | 1 |  |
| `prose/activation-cost-has-tap-symbol` | 2 | 1 |  |
| `prose/add-supertype-modification` | 2 | 1 |  |
| `prose/attack-batch-total-power` | 2 | 1 |  |
| `prose/cant-activate-loyalty-abilities` | 2 | 1 |  |
| `prose/choose-card-type` | 2 | 1 |  |
| `prose/choose-new-targets-by-copy-controller` | 2 | 1 |  |
| `prose/colored-cost-reduction` | 2 | 1 |  |
| `prose/copy-exception-set-types-and-ability` | 2 | 1 |  |
| `prose/could-enchant-predicate` | 2 | 1 |  |
| `prose/filtered-player-targets` | 2 | 1 |  |
| `prose/has-attachment-predicate` | 2 | 1 |  |
| `prose/mana-value-parity` | 2 | 1 |  |
| `prose/modal-reflexive-trigger` | 2 | 1 |  |
| `prose/monarch-player-set` | 2 | 1 |  |
| `prose/next-main-phase-trigger` | 2 | 1 |  |
| `prose/play-permission-for-another-player` | 2 | 1 |  |
| `prose/set-name` | 2 | 1 |  |
| `prose/target-restriction-as-cast` | 2 | 1 |  |
| `prose/token-created-trigger-per-token` | 2 | 1 |  |
| `cost/hybrid` | 1 | 5 | the cost parser; most hybrid cards play, so a narrower case: re-check |
| `prose/becomes-blocked-by-n-creatures` | 1 | 2 |  |
| `prose/spend-mana-as-for-gained-abilities` | 1 | 2 |  |
| `cost/activation-mana-color-restriction` | 1 | 1 |  |
| `cost/discard-x-cards` | 1 | 1 |  |
| `cost/exile-any-number-as-additional-cost` | 1 | 1 |  |
| `cost/remove-kind-counters-from-among` | 1 | 1 | remove-counters-from exists |
| `cost/roll-die` | 1 | 1 |  |
| `cost/sacrifice-total-power` | 1 | 1 | tap-power's counterpart |
| `cost/unattach-equipment` | 1 | 1 |  |
| `cost/variable-x-in-cost-filter` | 1 | 1 |  |
| `cost/x-in-nonmana-activation-cost` | 1 | 1 |  |
| `cost/x-maximum` | 1 | 1 |  |
| `keyword/aura swap` | 1 | 1 | the Aura put onto the battlefield attached (prose/aura-enters-attached) |
| `keyword/kicker-nonmana-cost` | 1 | 1 | kicker's argument is read by the kernel as mana only |
| `keyword/kicker-two-costs` | 1 | 1 | two kicker costs and "kicked with its X kicker" |
| `keyword/suspend-x` | 1 | 1 | X announced in a special action's cost, time counters equal to X |
| `prose/activated-ability-cost-increase` | 1 | 1 |  |
| `prose/activates-ability-that-targets` | 1 | 1 |  |
| `prose/activates-life-paid` | 1 | 1 |  |
| `prose/activation-cost-sacrificed-permanents` | 1 | 1 |  |
| `prose/add-chosen-color` | 1 | 1 |  |
| `prose/additional-beginning-phase` | 1 | 1 | additional-phases exists |
| `prose/additional-cost-exile-linked` | 1 | 1 |  |
| `prose/additional-phases-after-a-named-phase` | 1 | 1 | additional-phases exists |
| `prose/alternative-activation-cost` | 1 | 1 |  |
| `prose/as-enters-result-decides-counters` | 1 | 1 |  |
| `prose/attack-batch-attacked-players` | 1 | 1 |  |
| `prose/attack-cost-computed` | 1 | 1 |  |
| `prose/attacking-or-blocking-alone` | 1 | 1 |  |
| `prose/batch-pattern-in-delayed` | 1 | 1 |  |
| `prose/batch-trigger-once-per-source` | 1 | 1 |  |
| `prose/battalion-batch` | 1 | 1 |  |
| `prose/becomes-monarch-trigger` | 1 | 1 | Event::BecameMonarch exists |
| `prose/block-as-though-untapped` | 1 | 1 |  |
| `prose/blocked-or-was-blocked-by-this-turn` | 1 | 1 |  |
| `prose/cant-be-attacked` | 1 | 1 |  |
| `prose/cant-search-own-library-by-own-effects` | 1 | 1 |  |
| `prose/cant-spend-mana-to-cast` | 1 | 1 |  |
| `prose/cast-before-filtered` | 1 | 1 |  |
| `prose/cast-limit-this-turn` | 1 | 1 |  |
| `prose/cast-one-per-card-type` | 1 | 1 |  |
| `prose/cast-restriction-of-caster` | 1 | 1 |  |
| `prose/cast-spells-with-total-mana-value` | 1 | 1 |  |
| `prose/cast-without-mana-cost-permission-for-player` | 1 | 1 |  |
| `prose/cda-every-creature-type` | 1 | 1 |  |
| `prose/cda-every-nonbasic-land-type` | 1 | 1 |  |
| `prose/choose-among-listed-colors` | 1 | 1 |  |
| `prose/choose-among-what-this-aura-can-enchant` | 1 | 1 |  |
| `prose/choose-basic-land-type` | 1 | 1 |  |
| `prose/choose-creature-type-from-list` | 1 | 1 | batch 1's class, confirmed |
| `prose/choose-number-at-random` | 1 | 1 |  |
| `prose/choose-planeswalker-type` | 1 | 1 |  |
| `prose/chosen-counter-kind` | 1 | 1 |  |
| `prose/computed-mode-count` | 1 | 1 |  |
| `prose/copy-exception-replaces-all-subtypes` | 1 | 1 |  |
| `prose/could-produce-predicate` | 1 | 1 |  |
| `prose/countered-spell-to-battlefield-under-control` | 1 | 1 |  |
| `prose/creature-types-among` | 1 | 1 |  |
| `prose/creature-types-of` | 1 | 1 | batch 1's class, confirmed |
| `prose/crew-power-as-though` | 1 | 1 |  |
| `prose/dealt-damage-trigger-once-per-recipient` | 1 | 1 |  |
| `prose/distinct-attackers-this-turn` | 1 | 1 |  |
| `prose/distinct-mana-costs-among` | 1 | 1 |  |
| `prose/divide-up-to` | 1 | 1 |  |
| `prose/double-player-counters` | 1 | 1 |  |
| `prose/draw-limit-each-turn` | 1 | 1 |  |
| `prose/draw-n-or-more-replacement` | 1 | 1 |  |
| `prose/duration-this-combat` | 1 | 1 | a Duration variant |
| `prose/each-players-last-turn-history` | 1 | 1 |  |
| `prose/echo-cost-paid-trigger` | 1 | 1 |  |
| `prose/entered-without-being-played` | 1 | 1 | Cause::PlayLand exists |
| `prose/enters-with-chosen-counter-kinds` | 1 | 1 |  |
| `prose/events-this-game` | 1 | 1 |  |
| `prose/every-land-type` | 1 | 1 |  |
| `prose/exhaust-mana-ability` | 1 | 1 |  |
| `prose/exhaust-reactivation-permission` | 1 | 1 |  |
| `prose/free-cast-limited-by-spell-mana-value` | 1 | 1 |  |
| `prose/gain-abilities-of-card-fixed` | 1 | 1 |  |
| `prose/gain-activated-abilities-except-mana` | 1 | 1 |  |
| `prose/goaded-predicate` | 1 | 1 |  |
| `prose/grant-keyword-to-top-card` | 1 | 1 |  |
| `prose/has-adventure-predicate` | 1 | 1 |  |
| `prose/has-mana-ability` | 1 | 1 |  |
| `prose/has-protection-predicate` | 1 | 1 |  |
| `prose/hone-counter` | 1 | 1 | hone is already a counter kind with rules (Names): re-check the row |
| `prose/ignore-effect-on-object-by-its-controller` | 1 | 1 | Event::Ignore exists |
| `prose/investigate-event-pattern` | 1 | 1 |  |
| `prose/kicked-spell-predicate` | 1 | 1 |  |
| `prose/kinds-of-counters-put` | 1 | 1 |  |
| `prose/leaves-without-dying` | 1 | 1 |  |
| `prose/lethal-damage-by-power` | 1 | 1 | the 704.5g check reads a modification |
| `prose/library-until-count` | 1 | 1 |  |
| `prose/lose-all-land-types` | 1 | 1 |  |
| `prose/loyalty-cost-modification` | 1 | 1 |  |
| `prose/mana-spent-from-object` | 1 | 1 | ManaSpentOn carries the source |
| `prose/mana-values-among` | 1 | 1 |  |
| `prose/manifest-dread-graveyard-cards` | 1 | 1 |  |
| `prose/minimum-total-cost` | 1 | 1 |  |
| `prose/modes-distinct-targets` | 1 | 1 |  |
| `prose/moves-from-any-of-zones` | 1 | 1 |  |
| `prose/must-be-blocked-by-exactly-one` | 1 | 1 |  |
| `prose/nth-turn-of-the-game` | 1 | 1 |  |
| `prose/object-aura-entered-attached-to` | 1 | 1 |  |
| `prose/objects-of-events-this-turn` | 1 | 1 |  |
| `prose/other-player-casts-during-resolution` | 1 | 1 |  |
| `prose/permanent-was-cast` | 1 | 1 |  |
| `prose/planeswalker-attacked-trigger` | 1 | 1 |  |
| `prose/play-from-top-of-another-library` | 1 | 1 |  |
| `prose/players-satisfying-condition` | 1 | 1 |  |
| `prose/power-up-additional-activation` | 1 | 1 |  |
| `prose/predicate-on-its-own-controller` | 1 | 1 |  |
| `prose/prohibit-power-up-activation` | 1 | 1 |  |
| `prose/protection-doesnt-remove-source-aura` | 1 | 1 |  |
| `prose/protection-from-values-among` | 1 | 1 |  |
| `prose/random-discard-cost` | 1 | 1 |  |
| `prose/replace-draw-from-cycling` | 1 | 1 |  |
| `prose/resolution-cost-paid-objects` | 1 | 1 |  |
| `prose/resolves-despite-illegal-targets` | 1 | 1 |  |
| `prose/reveal-card-cost` | 1 | 1 |  |
| `prose/reveal-face-down-permanent` | 1 | 1 |  |
| `prose/roll-again` | 1 | 1 |  |
| `prose/search-for-each-object` | 1 | 1 |  |
| `prose/source-of-stack-ability` | 1 | 1 |  |
| `prose/special-action-cost-reduction` | 1 | 1 |  |
| `prose/spell-cant-be-copied` | 1 | 1 |  |
| `prose/spell-cast-by-permission` | 1 | 1 |  |
| `prose/spend-only-on-cost-containing-colorless` | 1 | 1 |  |
| `prose/spend-only-on-turn-face-up-costs` | 1 | 1 |  |
| `prose/spend-only-to-gain-class-level` | 1 | 1 |  |
| `prose/surveilled-this-turn` | 1 | 1 |  |
| `prose/target-of-spell-predicate` | 1 | 1 |  |
| `prose/target-player-condition` | 1 | 1 |  |
| `prose/token-creation-replacement-other-tokens` | 1 | 1 |  |
| `prose/top-cards-excluding-tokens` | 1 | 1 |  |
| `prose/total-damage-dealt-by-together` | 1 | 1 |  |
| `prose/toughness-greater-than-own-power` | 1 | 1 | batch 1's class, confirmed |
| `prose/trigger-doubling-of-what-was-attached` | 1 | 1 |  |
| `prose/triggers-only-once` | 1 | 1 |  |
| `prose/zone-change-by-cycling` | 1 | 1 |  |
| `prose/zone-change-caused-by-this-ability` | 1 | 1 |  |
| `prose/zone-change-not-by-sacrifice` | 1 | 1 |  |
| `prose/explore-event-pattern` | 0 | 5 | as prose/explore-trigger |
| `cost/discard-hand` | 0 | 1 |  |
| `cost/exile-with-mana-symbol-total` | 0 | 1 |  |
| `cost/reveal-hand` | 0 | 1 |  |
| `keyword/cycling-x` | 0 | 1 | the cycle trigger reading X of the cycling cost |
| `prose/ability-triggered-trigger` | 0 | 1 | Event::AbilityTriggered exists |
| `prose/activate-only-as-an-instant` | 0 | 1 |  |
| `prose/add-mana-of-chosen-color` | 0 | 1 |  |
| `prose/attack-despite-defender-against-players` | 0 | 1 |  |
| `prose/attacked-player-this-turn-predicate` | 0 | 1 |  |
| `prose/cant-be-sacrificed` | 0 | 1 |  |
| `prose/cant-phase-out` | 0 | 1 |  |
| `prose/cards-exiled-by-cost-linked` | 0 | 1 |  |
| `prose/cast-count-this-game` | 0 | 1 |  |
| `prose/cast-only-after-combat` | 0 | 1 |  |
| `prose/cast-permission-using-keyword-cost` | 0 | 1 |  |
| `prose/change-the-target` | 0 | 1 | retarget exists |
| `prose/choose-card-able-to-enter-battlefield` | 0 | 1 |  |
| `prose/choose-subtype-of-object` | 0 | 1 |  |
| `prose/chosen-object` | 0 | 1 |  |
| `prose/coin-flip-heads-tails` | 0 | 1 |  |
| `prose/copy-exception-set-colors` | 0 | 1 |  |
| `prose/copy-exception-set-type-line` | 0 | 1 |  |
| `prose/counters-in-previous-zone` | 0 | 1 |  |
| `prose/counters-spell-trigger` | 0 | 1 |  |
| `prose/creatures-it-blocked` | 0 | 1 |  |
| `prose/cycle-trigger-x-of-cycling-cost` | 0 | 1 |  |
| `prose/dealt-damage-by-source-matching` | 0 | 1 |  |
| `prose/delayed-trigger-either-event` | 0 | 1 |  |
| `prose/double-x` | 0 | 1 |  |
| `prose/duration-until-a-players-next-turn` | 0 | 1 | a Duration variant |
| `prose/embalmed-token` | 0 | 1 |  |
| `prose/end-goad` | 0 | 1 |  |
| `prose/entered-from-zone-predicate` | 0 | 1 |  |
| `prose/equip-ability-timing-permission` | 0 | 1 |  |
| `prose/extra-turn-begun` | 0 | 1 |  |
| `prose/first-activation-each-turn` | 0 | 1 |  |
| `prose/foretell-trigger` | 0 | 1 | Event::Foretell exists |
| `prose/gain-activated-abilities-except-loyalty` | 0 | 1 |  |
| `prose/loyalty-ability-activated-this-turn` | 0 | 1 | Event::LoyaltyActivated exists |
| `prose/max-attackers-per-combat` | 0 | 1 |  |
| `prose/max-blockers-per-combat` | 0 | 1 |  |
| `prose/mentors-trigger` | 0 | 1 |  |
| `prose/move-last-known-counters` | 0 | 1 |  |
| `prose/moved-card-as-it-became` | 0 | 1 |  |
| `prose/must-be-blocked-by-n-if-able` | 0 | 1 |  |
| `prose/permission-grants-ability-to-played-object` | 0 | 1 |  |
| `prose/phases-out-trigger` | 0 | 1 | Event::PhaseOut exists |
| `prose/planeswalker-zero-loyalty-exemption` | 0 | 1 |  |
| `prose/play-permission-riders` | 0 | 1 |  |
| `prose/play-until-next-exile-by-source` | 0 | 1 |  |
| `prose/players-who-attacked-you-during-their-last-turn` | 0 | 1 |  |
| `prose/return-as-non-aura` | 0 | 1 |  |
| `prose/return-with-noted-counters` | 0 | 1 |  |
| `prose/single-target-spell-predicate` | 0 | 1 |  |
| `prose/tapped-for-mana-of-type` | 0 | 1 |  |
| `prose/target-as-though-no-hexproof` | 0 | 1 |  |
| `prose/token-creation-replacement-by-token-kind` | 0 | 1 |  |
| `prose/until-your-next-upkeep` | 0 | 1 | a Duration variant |
| `prose/ward-doesnt-trigger` | 0 | 1 |  |
| `prose/x-payable-with-two-colors` | 0 | 1 |  |

### kernel (151 rows)

| Gap | sole | cards | Why |
|---|---|---|---|
| `keyword/daybound and nightbound` | 32 | 35 | day/night: new game state and a turn-based check (726) |
| `keyword/splice` | 30 | 30 | adds another card's text to a spell as it is cast (702.47b) |
| `keyword/sneak` | 28 | 27 | alternative cost that grants its own timing (needs prose/flash-with-alternative-cost) |
| `keyword/firebending` | 28 | 26 | mana that stays until end of combat (prose/mana-doesnt-empty) |
| `prose/shield-counters` | 27 | 28 | a counter kind with replacement rules; note shield is already listed as a counter kind with rules (language-reference, Names; Event::ShieldUsed): re-check the row |
| `keyword/aftermath` | 27 | 27 | a cast zone restriction per split half and an exile rider for one half |
| `keyword/waterbend` | 26 | 28 | a payment method (tap for generic) limited to part of the total cost (701.67b) |
| `prose/mana-doesnt-empty` | 25 | 30 | mana pool emptying (500.5) |
| `keyword/disturb` | 25 | 25 | casting a double-faced card transformed from the graveyard (712.11) |
| `prose/cast-copy-of-card` | 25 | 25 | a copy of a card created and cast during resolution (707.12) |
| `keyword/banding` | 24 | 24 | combat damage assignment by the defending/attacking player (702.22j-k) |
| `prose/outside-the-game` | 21 | 53 | a sideboard: objects outside the game's zones |
| `prose/repeated-modes` | 20 | 22 | mode instances with their own targets in the casting procedure (700.2d) |
| `keyword/spree` | 20 | 21 | the total cost depends on the modes chosen (601.2f): per-mode added costs |
| `prose/skip-step` | 16 | 19 | turn structure |
| `keyword/fuse` | 16 | 17 | casting both halves of a split card as one spell (702.102) |
| `keyword/reconfigure` | 16 | 17 | an Equipment creature attaching (301.5c exception, 702.151b) |
| `prose/becomes-crewed` | 16 | 15 | what crewed a Vehicle: new state (saddlers' counterpart) and an event |
| `prose/spells-you-cast-have-cost-keyword` | 16 | 14 | castability and payment must see an ability granted to the card as it is cast |
| `prose/permanent-becomes-aura` | 15 | 16 | attach legality and the 704.5m check for an object that wasn't an Aura |
| `keyword/cipher` | 15 | 15 | casting a copy of an exiled card (prose/cast-copy-of-card) via an ability granted to the encoded creature |
| `keyword/emerge` | 15 | 15 | the cost is reduced by a value of an object chosen while paying it |
| `keyword/assist` | 14 | 16 | another player pays part of the generic cost (702.132a) |
| `prose/copy-ability` | 13 | 15 | a copied ability on the stack as an ability object (707.10) |
| `keyword/freerunning` | 13 | 12 | the damage event must record its source as it was (description) |
| `prose/flash-if-additional-cost` | 12 | 18 | timing that depends on a cost chosen later in casting (601.3c) |
| `prose/grant-ability-to-later-spells` | 12 | 13 | an effect applying to spells as they are cast (611.2c) |
| `keyword/enlist` | 12 | 12 | an optional cost during attack declaration (508.1g), like exert |
| `keyword/phasing` | 12 | 12 | a turn-based action in the untap step (502.1) |
| `prose/expend-mana-spent-on-spells` | 12 | 12 | cumulative mana spent on spells this turn: new tracked state |
| `prose/once-each-turn-cast-permission` | 12 | 6 | a permission used up each turn: new tracked state |
| `keyword/harmonize` | 11 | 11 | cost reduced by the power of a creature tapped while paying |
| `prose/choose-damage-source` | 10 | 65 | a choice among objects in any zone and referred-to objects (609.7a) |
| `keyword/prowl` | 10 | 10 | the damage event must record its source's types as it was (as freerunning) |
| `keyword/read ahead` | 10 | 10 | a Saga entering at a chosen chapter without the earlier chapter triggers (714.3) |
| `prose/mana-spent-trigger` | 10 | 10 | per-mana delayed triggers on spending (106.6a) |
| `prose/aura-enters-attached` | 10 | 7 | an attach choice as an Aura enters (303.4f) |
| `prose/enters-with-characteristics` | 9 | 39 | the effect must exist as the permanent enters (611.2e) |
| `prose/cast-timing-dependent-penalty` | 9 | 10 | the spell records whether it was cast at sorcery timing |
| `keyword/escalate` | 9 | 9 | the total cost depends on the number of modes chosen |
| `keyword/storied` | 9 | 9 | a player designation (enduring story) kept for the game: new player state |
| `prose/no-loss-at-zero-life` | 8 | 8 | damage dealt as though by infect (104.3b): the damage procedure |
| `prose/next-spell-cost-reduction` | 7 | 7 | a one-shot effect used up by the next matching spell |
| `keyword/start your engines!` | 6 | 40 | player speed: new player state, a state-based action and a once-a-turn increase |
| `keyword/tiered` | 6 | 7 | the total cost depends on the mode chosen |
| `keyword/offering` | 6 | 6 | flash by sacrificing, cost reduced by the sacrificed permanent's mana cost |
| `prose/finality-counters` | 6 | 3 | a counter kind with rules; note finality is already listed as one (language-reference, Names): re-check the row |
| `prose/mode-not-chosen-this-turn` | 6 | 1 | mode choice history |
| `prose/exiled-by-player` | 5 | 7 | who caused an exile isn't recorded |
| `prose/play-only-one-of-exiled-cards` | 5 | 5 | permissions that lapse together once one is used |
| `prose/skip-turn-replacement` | 5 | 5 | turn structure |
| `prose/play-land-adventurer-from-exile` | 5 | 4 | description: the kernel's adventure cast path |
| `prose/player-protection-from-quality` | 5 | 4 | protection for players: prevention, targeting, enchanting |
| `prose/value-as-spell-is-cast` | 4 | 5 | a value snapshotted at cast and stored on the spell |
| `prose/cast-time-condition-on-resolution` | 4 | 4 | a condition snapshotted at cast and stored on the spell |
| `prose/first-time-each-turn-replacement` | 4 | 4 | counts would-be events, replaced ones included |
| `prose/look-at-face-down-any-time` | 4 | 4 | hidden-information visibility |
| `prose/redirect-damage-any-target` | 4 | 1 | damage redirection (614.9) |
| `keyword/compleated` | 3 | 7 | how many Phyrexian symbols were paid with life (702.150a) |
| `prose/choice-before-targets` | 3 | 3 | a choice inside the casting procedure before 601.2c |
| `prose/pregame-choice-for-cda` | 3 | 3 | a pregame procedure (903.4) |
| `prose/noted-information` | 2 | 3 | a growing noted set on a permanent (607.2e) |
| `keyword/fortify` | 2 | 2 | attaching a Fortification to a land: attach legality and its state-based action (301.6, 704.5n) |
| `prose/explore-replacement` | 2 | 2 | replacing an action that has no event (explore is a prelude verb) |
| `prose/life-total-as-turn-began` | 2 | 2 | a per-player snapshot each turn |
| `prose/mana-rider-duration` | 2 | 2 | riders carried by mana units (106.6) |
| `prose/scry-replacement` | 2 | 2 | replacing an action that has no event (scry is a prelude verb) |
| `prose/additional-step` | 2 | 1 | an extra step inside a phase: turn structure |
| `prose/control-of-spell` | 2 | 1 | control change of a spell on the stack |
| `prose/delayed-triggered-mana-ability` | 2 | 1 | a delayed triggered mana ability (605.1b) |
| `prose/library-searched-trigger` | 2 | 1 | searching emits no event |
| `prose/mana-ability-outside-battlefield` | 2 | 1 | mana abilities activated from the hand |
| `prose/mode-not-previously-chosen` | 2 | 1 | mode choice history |
| `prose/next-spell-effect` | 2 | 1 | a one-shot effect on the next spell |
| `prose/replace-mill-amount` | 2 | 1 | replacing an action that has no event (mill is a prelude verb) |
| `prose/world-rule` | 2 | 1 | a state-based action (704.5k) |
| `prose/die-roll-replacement` | 1 | 3 | a replacement on die rolling (roll more, ignore some) |
| `prose/additional-loyalty-activations` | 1 | 2 | per-permanent loyalty activation state |
| `cost/pay-life-for-colored-mana` | 1 | 1 | a payment method (107.4f-like) |
| `prose/activate-by-opponents` | 1 | 1 | activation by a player other than the controller (602.2) |
| `prose/activation-by-non-controller` | 1 | 1 | activation by a player other than the controller (602.2) |
| `prose/adapt-ignoring-counters` | 1 | 1 | batch 1's class, confirmed |
| `prose/as-enters-choice-copiable` | 1 | 1 | a choice as a copiable value (707.2) |
| `prose/as-turned-face-up-replacement` | 1 | 1 | a replacement applied as a permanent is turned face up |
| `prose/aura-attached-to-player-on-transform` | 1 | 1 | attach legality on transform (303.4f) |
| `prose/block-cost` | 1 | 1 | a cost paid during block declaration (509.1d): no such payment yet |
| `prose/cast-from-among-linked` | 1 | 1 | exiling the spell as it is cast (601.2i) |
| `prose/cast-permission-once-per-permanent-type` | 1 | 1 | a permission used up per type: new tracked state |
| `prose/commander-tax-alternative-payment` | 1 | 1 | the commander tax's payment replaced (903.8) |
| `prose/connive-replacement` | 1 | 1 | replacing an action that has no event (connive is a prelude verb) |
| `prose/copy-enters-as-aura` | 1 | 1 | an object becoming an Aura as it enters (303.4f) |
| `prose/copy-spell-additional-time-replacement` | 1 | 1 | a replacement on copying a spell |
| `prose/counters-removed-by-player` | 1 | 1 | RemoveCounters events don't record who removed them |
| `prose/counters-retained-across-zones` | 1 | 1 | counters kept across zone changes (122.2 exception) |
| `prose/creatures-that-convoked` | 1 | 1 | convoke payment isn't recorded |
| `prose/damage-life-loss-replacement` | 1 | 1 | a replacement on the life-total result of damage |
| `prose/damage-prevented-trigger` | 1 | 1 | an event for prevented damage |
| `prose/emblem-linked-to-source` | 1 | 1 | an emblem's ability linked to its creator's exiled cards |
| `prose/enters-blocking` | 1 | 1 | batch 1's class, confirmed |
| `prose/equipment-attach-restriction` | 1 | 1 | attach legality and its state-based action |
| `prose/exchange-text-boxes` | 1 | 1 | text-changing (612) |
| `prose/extra-turn-after-controlled-turn` | 1 | 1 | batch 1's class, confirmed |
| `prose/face-down-exiled-card-characteristics` | 1 | 1 | face-down objects outside the battlefield |
| `prose/flash-with-alternative-cost` | 1 | 1 | timing that depends on a cost chosen later in casting (601.3c) |
| `prose/full-text-of-card` | 1 | 1 | text-changing (612.6) |
| `prose/granted-ability-functions-in-exile` | 1 | 1 | granted abilities functioning outside the battlefield (113.6) |
| `prose/granted-cast-ability-follows-spell` | 1 | 1 | a granted ability following the card onto the stack (400.7g) |
| `prose/granted-cast-cost-of-the-face-cast` | 1 | 1 | a granted cost computed from the face being cast |
| `prose/life-total-reduced-to-zero-replacement` | 1 | 1 | a replacement on a life-total result |
| `prose/mana-burn` | 1 | 1 | a turn-based loss as the pool empties (500.5) |
| `prose/mana-replacement-by-tapped-source` | 1 | 1 | batch 1's class, confirmed |
| `prose/mana-rider-enters-with-counters` | 1 | 1 | riders carried by mana units (106.6) |
| `prose/may-cast-from-graveyard-any-face` | 1 | 1 | casting any face from the graveyard (709.3, 712.8b) |
| `prose/next-cast-from-hand-to-hand` | 1 | 1 | a one-shot effect on the next spell |
| `prose/next-entering-enter-as-copies` | 1 | 1 | a one-shot copy effect on the next entering objects |
| `prose/prevention-amount-per-source-across-recipients` | 1 | 1 | a prevention shield shared across recipients per source |
| `prose/replace-type-of-mana-produced` | 1 | 1 | a replacement on mana production |
| `prose/reselect-attacked-player` | 1 | 1 | changing an attacker's defender (508.7) |
| `prose/role-token-uniqueness` | 1 | 1 | a state-based action (303.7a) |
| `prose/search-portion-of-library` | 1 | 1 | a replacement inside a search |
| `prose/spend-mana-as-for-one-spell` | 1 | 1 | a one-shot permission used up by one spell |
| `prose/text-changing-effect` | 1 | 1 | text-changing (612) |
| `prose/top-cast-permission-judged-with-chosen-x` | 1 | 1 | castability judged with an X chosen later (601.3e) |
| `prose/triggered-mana-ability-from-activation-cost` | 1 | 1 | a triggered mana ability (605.1b) |
| `prose/type-condition-ignoring-own-effect` | 1 | 1 | a layer dependency exception (613.8) |
| `prose/untap-step-limit` | 1 | 1 | batch 1's class, confirmed |
| `keyword/max speed` | 0 | 34 | reads player speed (start your engines!) |
| `keyword/learn` | 0 | 21 | cards outside the game (prose/outside-the-game) |
| `keyword/more than meets the eye` | 0 | 15 | casting a double-faced card converted (712.11) |
| `keyword/companion` | 0 | 10 | cards outside the game and a deck-building condition (702.139) |
| `prose/enchant-card-in-graveyard` | 0 | 2 | an Aura attached to a card outside the battlefield |
| `prose/flash-conditioned-on-proposal-choices` | 0 | 2 | timing judged from a choice made while proposing (601.3d) |
| `prose/play-with-hand-revealed` | 0 | 2 | hidden-information visibility |
| `cost/alternative-cost-computed-from-spell` | 0 | 1 | once during each of your turns: a permission used up each turn |
| `cost/cast-permission-additional-cost` | 0 | 1 | once during each of your turns: a permission used up each turn |
| `cost/mana-ability-additional-cost` | 0 | 1 | a cost added to mana abilities |
| `cost/reveal-secret-choice` | 0 | 1 | secret choice (hidden information) |
| `prose/amount-of-color-mana-spent-on-x` | 0 | 1 | mana spent tracked per part of the cost |
| `prose/as-transforms-replacement` | 0 | 1 | a replacement applied as a permanent transforms |
| `prose/choose-blocks-for-other-players` | 0 | 1 | another player declares blocks (509.1a) |
| `prose/control-player-while-searching` | 0 | 1 | controlling another player (724) during a search |
| `prose/damage-loyalty-removal-replacement` | 0 | 1 | a replacement on the loyalty result of damage |
| `prose/die-roll-result-modifier` | 0 | 1 | changing a die result after the roll (706.2) |
| `prose/enters-as-copiable-characteristics` | 0 | 1 | characteristics set as it enters as copiable values |
| `prose/once-each-turn-land-play-permission` | 0 | 1 | a permission used up each turn |
| `prose/pawprint-modes` | 0 | 1 | the modes' costs make up the choice (700.2i) |
| `prose/player-plays-chosen-card-if-able` | 0 | 1 | a player forced to play a card (724.8) |
| `prose/replace-found-cards` | 0 | 1 | a replacement inside a search |
| `prose/restrict-mana-abilities-and-mana-spending` | 0 | 1 | restrictions on mana abilities during a controlled search |
| `prose/secret-choice` | 0 | 1 | hidden information |
| `prose/unbounded-number-choice` | 0 | 1 | secret simultaneous choices |

### card-model (12 rows)

| Gap | sole | cards | Why |
|---|---|---|---|
| `layout/mutate` | 34 | 34 | merged permanents (721-like object made of several cards) |
| `type/battle` | 32 | 36 | a card type: defense, protector, attacking it (310) |
| `layout/leveler` | 25 | 25 | level-up layout: striated text boxes |
| `layout/meld` | 20 | 20 | two cards become one object |
| `layout/flip` | 19 | 20 | a second set of characteristics on one face |
| `layout/case` | 12 | 13 | solved designation with its own text region |
| `layout/omen` | 3 | 1 | a second spell half that shuffles into the library (adventure-like layout) |
| `prose/planeswalk-and-chaos` | 2 | 9 | planes and the planar deck (901) |
| `keyword/assemble` | 1 | 1 | Contraptions: a separate deck and sprockets |
| `type/conspiracy` | 0 | 2 | a card type played before the game (conspiracies) |
| `keyword/hidden-agenda` | 0 | 1 | conspiracy cards (type/conspiracy) and a secret name |
| `prose/mutates-trigger` | 0 | 1 | mutate (layout/mutate) |
