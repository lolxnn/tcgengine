# Whiteboard facts: rules, legality, targets, costs, keyword lookups

Date: 2026-12-10. Commit: `ab37664d`.

**Method.** Everything here comes from reading the code and from text searches. Nothing was compiled, no test
was run and the `tcg` binary was not used, so no statement was checked by execution. "None found" means a search
found none. Points that are inferred rather than read directly are marked *(inferred)*, and the last section lists
the uncertainties.

**Paths.** Unless a path starts with `crates/` or `cards/`, it is under `crates/tcg-kernel/src/`. Rule numbers
are the ones written in the code's own comments.

**Short answers**

1. `Rule` has 8 variants. `Affect` carries a `Mod`, and most "can", "can't" and "must" rules are `Mod`s.
2. Legal actions are computed by kernel code. Static rules add or remove entries, but only through a fixed set of
   `Mod`s read at named places. `Forbid` stops events; it is not a general filter on the list of actions.
3. Target legality depends on four `Mod`s for objects and four for players, all read in one function. It reads no
   keyword name.
4. Cost changes are `Rule`s, alternative and optional costs are `Mod`s, and convoke, improvise and delve are kernel
   code selected by keyword name.
5. There are lookups by name outside the two lists: casting, face-down cards, changeling, rad counters, keyword
   counters and deck construction. See the table in section 5.
6. It depends on X. If X is already covered by a `Mod` or a forbiddable event, only card text changes. If not, the
   kernel changes, normally with a new `Mod` rather than a new `Rule` variant.

---

## 1. The variants of `Rule`, and who consults them

Defined in `crates/tcg-ir/src/prog.rs:1998-2024`.

**Common path.** Rules come from static abilities (`instantiate`, `chars.rs:680`) and from recorded effects
(`recorded`, around `chars.rs:803`). `instantiate` checks the zone the ability functions in (`chars.rs:695-708`) and
its condition (`:711`). The final pass sorts them into the `Projection` (`chars.rs:1011-1066`), and other code reads
the projection.

| Variant | Where the projection keeps it | Consulted by |
|---|---|---|
| `Affect { set, mods }` | Layered mods change characteristics; the others go to `legal` (`chars.rs:1024`) | See 1.1 |
| `CostChange { spells, generic }` | `cost_increases` (`chars.rs:1041`) | `cost_change` (`chars.rs:1613`), `cost_change_of` (`:1631`). Callers: `cast/check.rs:1025`, `:1162`, `:1238`; `cast/casting.rs:452`. Read straight from definitions at `cast/check.rs:968` and `:1159` |
| `CostAdd { spells, cost }` | `cost_additions` (`chars.rs:1044`) | `cost_additions` (`chars.rs:1620`), whose only caller is `cast/casting.rs:645` |
| `AsYouCascade { exiled, program }` | `as_you_cascade` (`chars.rs:1045`) | `interp/exec.rs:494` |
| `AbilityCostChange { sources, generic, min_one }` | `ability_cost_changes` (`chars.rs:1048`) | `ability_cost_change` (`chars.rs:1720`) and `ability_cost` (`:1664`). Callers: `cast/check.rs:1349`; `cast/casting.rs:193`, `:448`, `:756`; `cast/mana.rs:175`, `:244`, `:274` |
| `Forbid(EventPattern)` | `events`; also `cant_lose` / `cant_win` (`chars.rs:1051`) | See 1.2 |
| `Replace { .. }` | `events` (`chars.rs:1063`) | See 1.3 |
| `TriggerMod { .. }` | `events` (`chars.rs:1063`) | `triggers.rs:533-537` (state triggers), `:860` (batched triggers), `:1066` (`trigger_times`) |

When a card is loaded, `db.rs` also inspects rules: `CostChange` and `CostAdd` at `db.rs:854-855`, `TriggerMod` at
`:670`, and `Replace` at `:954` (to find nested programs).

### 1.1 `Affect`

- **Layered mods** (`Mod::layer`, `crates/tcg-ir/src/normal.rs:116`) are applied by the layer loop
  (`chars.rs:926-1008`, `apply_layer` at `:1231`).
- **Unlayered mods** are read through `legal_mods` (`chars.rs:1580`), `legal_mods_env` (`:1606`),
  `top_and_ascend` (`:1585`), `lands_from_top` (`:1601`) and `has_mod` (`frames/sba.rs:210`). Sections 2 to 4 list the
  readers for actions, targets and costs. The other readers are:

| Subject | Mods and sites |
|---|---|
| Life | `LifeCantChange` `replace.rs:303`, `interp/eval.rs:594`; `CantGainLife` `replace.rs:1216` |
| Counters | `CantHaveCounters` `frames/events.rs:21`, `interp/verbs.rs:389`; `Toxic` `replace.rs:1551` |
| Damage and destruction | `DamageCantBePrevented` `replace.rs:611`; `Protection` `replace.rs:633`; `Indestructible` `replace.rs:644`, `frames/sba.rs:183`; `CantBeRegenerated` `replace.rs:1396`; `AssignAsThoughUnblocked` `frames/attack.rs:383` |
| Countering and searching | `CantBeCountered`, `CantBeCounteredBy` `interp/verbs.rs:255-256`; `CantSearch` `interp/eval.rs:152` |
| Turn structure | `UntapsDuringOthersUntapSteps` `frames/turn.rs:136`; `KeepMana` `:300`; `NoMaxHandSize`, `MaxHandSize` `:320-324` |
| Other | `CopyEntersWith` `replace.rs:723`; `RepeatAction` `interp/eval.rs:76`; `Ascends`, `LookAtTop` `frames/events.rs:310-316`; library-top visibility `view.rs:148` |

- **Code that matches the variant itself**, rather than reading a collected mod: `chars.rs:693`, `:870`, `:1527`,
  `:1785`, `:1834`, `:1858`, `:1887`, `:1893`; `cast/check.rs:1199`; `cast/casting.rs:1169`;
  `interp/exec.rs:317`, `:328`, `:349`, `:371`, `:1199`; `replace.rs:227`, `:720`; `state/apply.rs:1337`;
  `db.rs:100`, `:379`, `:414`, `:621`, `:711`, `:825`, `:856`, `:961`.
- **Built by the kernel itself** at `cast/resolve.rs:338`, `cast/pay.rs:678` and `state/apply.rs:1059`.

### 1.2 `Forbid`

`forbidden` (`replace.rs:1201`) tests an event against every `Forbid` rule. Its callers are:

- `replace.rs:650`: the check made on proposed events.
- `replace.rs:315`: whether a player can pay life (`cant_pay_life`).
- `interp/verbs.rs:390` (counters) and `:467` (entering the battlefield).
- `interp/eval.rs:605`: the expression asking whether a life total can become a given number.
- `invariants.rs:307`: the checked mode.

The same function also enforces `Mod::LifeCantChange` and `Mod::CantGainLife`, and it never forbids a concession.

`cant_lose` is read at `interp/verbs.rs:320`, `frames/sba.rs:12` and `invariants.rs:342`; `cant_win` at
`interp/verbs.rs:310`. The kernel builds one `Forbid` itself, for exert (`frames/attack.rs:131`).

**Events it can match** (`pattern_env_in`, `replace.rs:1313-1477`): AddMana, Draw, LoseGame, LifeGain, LifeLoss,
Move, PutCounters, CreateTokens, PutPlayerCounters, Untap, Damage. WinGame is handled separately through `cant_win`.
The compiler refuses any other kind (`pattern_used`, `crates/tcg-lang/src/compile/abilities.rs:1008-1031`), and also
refuses a `sacrificed` pattern (`:945`).

### 1.3 `Replace`

- Collecting the rules that apply: `replacements` (`replace.rs:1229`), `matching_replacements` (`:1273`),
  `rule_applies` (`:1099`).
- Applying them: `replace.rs:826-1055`; prevention amounts from `:1059`; what happens after a prevention `:1181`.
- Classifying them: `replace.rs:217`, `:236`.
- Outside `replace.rs`: `cast/mana.rs:32` and `:505` (does anything replace mana being added), `game.rs:766`
  (counters a card enters with), `chars.rs:1530` (duplicate keyword grants).

---

## 2. Legal actions

`Game::legal` (`game.rs:303`) calls `legal_into` (`frames/mod.rs:528`). With priority (`:604-635`) the list is: pass,
playable lands, playable land back faces, cards that can be turned face up, doors to unlock, castable spells,
activatable abilities, mana abilities, and static effects a player may pay to ignore. `respond` (`game.rs:322`)
accepts only members of that list.

### 2.1 Castable spells

`castable` (`cast/check.rs:35`) picks candidates; `cast_check` (`:86`) and `way_check` (`:190`) judge them.

| Zone | When a card there is a candidate |
|---|---|
| Own hand | Always |
| Own graveyard, all of exile | `permissions` (`cast/check.rs:475`) returns something, or the card is on an Adventure, or it is a prepare copy |
| Command zone | It is the player's commander |
| Top of own library | `Mod::PlayFromTop` or `Mod::CastFromTop` (`castable_from_top`, `:68`) |

The compiler refuses a permission to cast or play set on cards in other zones, or on cards in another player's hand or
graveyard (`crates/tcg-lang/src/compile/abilities.rs:560-570`).

- **Permissions from static rules:** `MayCast`, `MayCastNamed`, `MayPlay`, `MayPlayFree` (`cast/check.rs:549-580`).
- **Permissions written in kernel code:** plot, warp and foretell (within `permissions`, `:475-548`).
- **Timing:** instant, flash, `Mod::FlashFor` (`:124`, `:231`).
- **Restrictions from static rules:** `CantCast` and `CantCastMore` (`cast_forbidden`, `:142`). The same function is
  used when an effect casts a card during resolution (`cast/announce.rs:189`).
- **Checks in kernel code:** card type, the legendary-spell rule, whether targets exist, and whether some way of
  casting is payable.

### 2.2 Playable lands

`playable_lands` (`frames/mod.rs:741`) and `playable_land_backs` (`:780`).

- **Zones:** own hand; also exile, every graveyard, and the top of the player's library, if an effect permits
  (`playable_elsewhere`, `:756`).
- **Permissions from static rules:** `MayPlay`, `MayPlayFree`, `MayPlayLand` (`may_play_land`, `cast/check.rs:421`),
  `LandsFromTop`, and `ExtraLandDrops` for the number of plays (`frames/mod.rs:803`).
- **Checks in kernel code** (`land_check`, `:810`): own turn, main phase, empty stack, a land play left.
- **Restrictions from static rules: none found.** No `Mod` says "can't play lands", and `land_check` reads none.

### 2.3 Activatable abilities

`activatable` (`cast/check.rs:1267`).

- **Zones:** battlefield, own graveyard, own hand, own face-up cards in exile, command zone. The ability must say it
  functions in that zone.
- **Restriction from static rules:** `CantActivate { non_mana }`, on the player or on the object
  (`activation_forbidden`, `:1258`). Special actions skip it (`:1316`).
- **Checks read from the ability's own options:** own turn, sorcery timing, once each turn, loyalty, exhaust,
  power-up, and its condition (`:1324`). Targets and payability are checked too.
- **Permissions from static rules: none found** that let a player activate something otherwise not allowed. An effect
  can instead grant the ability itself (layer 6).

**Mana abilities** are separate (`mana_abilities`, `cast/mana.rs:203`): battlefield only, controller only, and
`CantActivate` applies unless it is limited to non-mana abilities (`:217`). A mana ability in another zone is refused
at load (`db.rs:885-891`).

### 2.4 Combat

| Question | Mods and sites |
|---|---|
| May attack | `CantAttack`, `CantAttackDefender`, `AttacksDespiteDefender` `frames/attack.rs:32`; `CantAttackUnless` `:39`; haste and summoning sickness `:18` |
| Must attack | `MustAttack`, `Goaded`, `MustAttackOtherThan` `frames/mod.rs:663-674` |
| May block | `CantBlock`, `BlockRestriction`, `Protection`, `Unblockable`, `Landwalk`, `CanBlockOnly` `frames/attack.rs:246-272`; `BlockAdditional` `:290` |
| Whole declaration | `MustBlock`, `MustBeBlocked`, `MinBlockers`, `MustBeBlockedByAll` `combat.rs:50-77` |

### 2.5 Can a static rule add or remove entries?

Yes, both, within limits:

- **The vocabulary is fixed.** A `Mod` has an effect only where kernel code reads it. A static rule cannot describe
  an arbitrary action and allow or forbid it.
- **The candidate zones are fixed in code.**
- **`Forbid` acts on events.** It removes an entry from the list only where code asks `forbidden` beforehand, as it
  does for paying life. Playing a land, for example, is proposed as a `Move` event (`frames/mod.rs:449`), so a
  `Forbid` on that move would stop the land from entering, but `land_check` would still offer the play *(inferred)*.

---

## 3. Target candidates

All candidate lists come from `target_candidates` (`interp/mod.rs:396-482`). It evaluates the slot's set expression,
removes a spell or ability from its own candidates, then filters.

### 3.1 What the filter reads

| Target | `Mod` | Meaning | Line |
|---|---|---|---|
| Object | `Hexproof` | Only its controller may target it | `interp/mod.rs:448` |
| Object | `HexproofFrom(p)` | The same, for sources matching `p` | `:450` |
| Object | `Protection(p)` | Not by sources matching `p` | `:453` |
| Object | `CantBeTargetedBy(p)` | Not by sources matching `p`, whoever controls them | `:454` |
| Player | `ProtectionFromEverything` | Never | `:464`, through `protected` (`replace.rs:1194`) |
| Player | `CantBeTargetedBy(p)`, `HexproofFrom(p)`, `Hexproof` | As above | `:467`, `:468`, `:477` |

### 3.2 How each keyword gets there

This function contains no keyword name. The connection is made in `cards/prelude.card`:

| Keyword | Expressed as | Line |
|---|---|---|
| hexproof | a static giving the modification `(hexproof)` | `:135` |
| hexproof from | a static giving `(hexproof q)` | `:142` |
| shroud | a static giving `(cant-be-targeted-by any)` | `:157` |
| ward | a triggered ability on becoming a target; it does not change which targets are legal | `:222` |
| protection | no prelude keyword found; cards use the modification `(protection PRED)` directly | form in `crates/tcg-lang/src/compile/mods.rs:564` |

### 3.3 Who asks for candidates

- Can it be cast or activated: `cast/check.rs:321`, `:335`, `:342`, `:358`, `:398`; pricing by possible targets `:986`.
- Choosing targets: `cast/casting.rs:494`.
- Checking again on resolution: `cast/resolve.rs:51` (Auras), `:161` (everything else).
- Changing targets: `interp/exec.rs:1157`, `:1169`; `interp/verbs.rs:1040`.
- The predicate "could target": `interp/eval.rs:1149`.

Constraints between targets (different targets, one per player, totals, relations) belong to the slot, not to a
keyword: `cast/casting.rs:494-592`, and again on resolution at `cast/resolve.rs:171-211`.

### 3.4 Target sets that come from an ability

An Aura spell's slot is built from `Ability::Enchant` or `Ability::EnchantPlayer` (`aura_targets`,
`cast/announce.rs:279`). These are variants of `Ability`, not keyword names.

### 3.5 Nearby checks that are not targeting

They read some of the same mods: attaching (`attachment_legal`, `interp/eval.rs:831-855`, `Protection`); an Aura
entering without having been cast (`replace.rs:465-507`, `Protection` and `protected`); Auras on players in the
state-based actions (`frames/sba.rs:139`, `protected`).

---

## 4. Costs

A spell's total is built in stage 3 of casting (`cast/casting.rs:603-784`). Before that, `payable_modes_with`
(`cast/check.rs:1035`) decides whether to offer it.

| Kind | How it is expressed | Where it is read |
|---|---|---|
| Increase or reduction, spells | `Rule::CostChange`; generic mana only | `total_from` (`cast/check.rs:1226`) |
| A spell's own change, such as affinity | The same rule in a `:zone stack` static; affinity is a prelude definition (`cards/prelude.card:228`) | Before casting: `prospective_mana_cost` (`cast/check.rs:1140`). On the stack: the projection |
| Increase of another kind ("an additional 3 life") | `Rule::CostAdd` | `cast/casting.rs:645` only |
| Increase or reduction, abilities | `Rule::AbilityCostChange` | `ability_cost` (`chars.rs:1664`), mana abilities included |
| Commander tax | Kernel code | `cast/check.rs:1237` |
| Power-up reduction | Kernel code, from an ability option | `power_up_cost` (`chars.rs:1695`) |
| Attack cost | `Mod::AttackTax` | `frames/attack.rs:59` |

Kernel code fixes the order: base cost plus additions, then X, then tax, then changes; generic mana stops at zero.

**`CostAdd` and the offer.** No reader of `CostAdd` was found in the affordability check, only in the total. A spell
could therefore be offered when its added cost cannot be paid, and the payment would then fail *(inferred)*.

### 4.1 Alternative costs

- **From static rules:** `Mod::AltCost` and `AltCostNamed`, given to players (`cast/check.rs:720-723`). The prelude
  uses them for overload, evoke, dash, blitz, impending, spectacle and warp.
- **Attached to a permission:** `MayCast` and `MayCastNamed` (flashback, escape) and `MayPlayFree`.
- **Kernel code:** casting face down for {3} (`:731`), Adventure, modal back face, prototype, bestow, split halves,
  plot and foretell (`cast_modes`, `:713`, and `permissions`, `:475`).

### 4.2 Additional costs

- **Mandatory:** the spell program's `additional_cost`, or `Ability::AdditionalCost` on a permanent card
  (`cast/announce.rs:254`).
- **Optional:** `Mod::OptionalCost` (`cast/check.rs:1189`, `cast/casting.rs:1027-1054`). The prelude uses it for
  buyback, entwine, squad, offspring and gift, among others.
- **Kicker and multikicker:** kernel code that reads the keyword's argument (`cast/casting.rs:1098-1110`).

### 4.3 Convoke, improvise, delve

All three are kernel code selected by keyword name. The prelude definitions of convoke, improvise and delve are empty
(`cards/prelude.card:179`, `:183`, `:216`).

| Step | Site |
|---|---|
| Can it be paid | Delve `cast/check.rs:1069`; improvise and convoke `:1075-1076`, then `cast/mana.rs:1057`, `:1080`, `:1199`, `:1206` |
| Largest X | `cast/casting.rs:429-445` |
| Turning it on for the payment | `cast/casting.rs:760-762` |
| Offering it | `convokable` (`cast/pay.rs:125`), `delvable` (`:160`) |
| Paying with it | `cast/pay.rs:585-614` |

The compiler refuses granting any of the three, and some other casting keywords, to spells on the stack
(`crates/tcg-lang/src/compile/abilities.rs:582-610`). It refuses granting `buyback`, `entwine`, `bargain`,
`offspring`, `gift` and `foretell` to anything (`:613-625`).

### 4.4 Rules about how a cost may be paid

These are all `Mod`s: `CantPayLifeForCosts` and `LifeCantChange` (`replace.rs:314`), `CantSacrificeForCosts`
(`replace.rs:323`), `SpendOnlyFrom` (`cast/mana.rs:20`), `SpendManaAs` (`cast/mana.rs:627-652`).

---

## 5. Keyword and ability lookups by name

**The two lists**

- `INTRINSIC`: first-strike, double-strike, trample, deathtouch, lifelink, haste, infect, wither, vigilance, flash
  (`db.rs:583` and `crates/tcg-lang/src/compile/mod.rs:314`).
- `KERNEL_READS_ARGS`: kicker, multikicker, morph, megamorph, disguise, foretell, deck-up-to
  (`crates/tcg-lang/src/compile/mod.rs:310`).

### 5.1 Keywords looked up by name that are in neither list

| Keyword | Site | Purpose |
|---|---|---|
| `convoke` | `cast/check.rs:1076`; `cast/casting.rs:431`, `:760` | Payment |
| `improvise` | `cast/check.rs:1075`; `cast/casting.rs:443`, `:761` | Payment |
| `delve` | `cast/check.rs:1069`; `cast/casting.rs:444`, `:762` | Payment |
| `changeling` | `chars.rs:489`, `:1794`, `:1813` | Creature types |
| `hexproof`, `hexproof-from` | `chars.rs:103` | "Has hexproof" and "loses hexproof" also cover "hexproof from" |
| `ward` | `chars.rs:395` | Given to a face-down card that is disguised or cloaked (`state/mod.rs:200`) |
| `rad` | `triggers.rs:1026` (definition), `:320` (counter) | The rad counters' own trigger |
| names ending in `cycling` | `db.rs:524` | Marks the discard as cycling (`cast/pay.rs:889`) |
| `can-be-your-commander` | `db.rs:110` | Commander eligibility |
| `choose-a-background` | `game.rs:648`, `:690-691` | Deck construction |
| `partner`, `partner-with` | `game.rs:687`, `:677` | Deck construction |
| `partner-character-select`, `partner-father-and-son`, `partner-friends-forever`, `partner-survivors` | `game.rs:684` | Deck construction |
| `doctors-companion` | `game.rs:692-693` | Deck construction |
| `deck-any-number` | `game.rs:729` | Deck construction |

**Keyword counters** are a third hard-coded list of 15 names (`chars.rs:1170-1186`). Eight are in neither list above:
`flying`, `decayed`, `exalted`, `hexproof`, `indestructible`, `menace`, `reach`, `shadow`. The compiler has its own
copy (`crates/tcg-lang/src/compile/mod.rs:256`) and refuses `decayed` counters.

### 5.2 Cost labels compared or produced by name

They name a cost that was chosen, and are not a search for a keyword on an object:

- `entwine`, compared at `cast/casting.rs:220` and produced at `:1009`.
- `plot`, `foretell` and `bestow`, produced at `cast/check.rs:490`, `:523` and `:804`.

### 5.3 Lookups where the name comes from data

The kernel does not know the name here. They give prelude keywords their meaning:

- The definition of whatever keyword is present: `chars.rs:673`, `:1196`, `:1289`, `:1292`, `:1523`;
  `triggers.rs:450`, `:490`, `:671`; `cast/check.rs:1174`, `:1214`; `game.rs:757`; `keyword_holder` at `chars.rs:2008`.
- The card predicate "has KEYWORD": `interp/eval.rs:1102`. `Mod::LoseAbility`: `chars.rs:1554`.
- At load: `db.rs:429`, `:696`, `:708`, `:814`, `:904`. One of these searches debug text for keyword names
  (`db.rs:438-447`).

### 5.4 Other strings, not keywords

The kernel also compares these by name: counter kinds (`stun`, `poison`, `loyalty`, `lore`, `energy`), subtypes
(`aura`, `equipment`, `saga`, `room`, `background` and others), the designation `ring-bearer`
(`state/apply.rs:1144`), action names such as `mill`, `exert`, `resolve` and `resolve-ability`, and kinds of
activation (`loyalty`, `exhaust`, `power-up`, `triggers.rs:1522-1524`).

---

## 6. A new restriction: "players can't do X when Y"

X and Y are separate questions.

### 6.1 Y, the condition

| Case | What changes |
|---|---|
| Y can be written with existing expressions and predicates | Nothing. It is the static ability's condition (`chars.rs:711`) or part of the mod's or pattern's predicate |
| Y asks something the language cannot express | A new `Expr` or `Pred`: `crates/tcg-ir/src/prog.rs`, `crates/tcg-ir/src/normal.rs`, the compiler (`crates/tcg-lang/src/compile/`), and the evaluator (`interp/eval.rs`) |
| Y needs history the state does not record | Also the state or event log (`state/`, `event.rs`) |

### 6.2 X, the action

| Case | Prelude | New `Rule` variant | Kernel |
|---|---|---|---|
| **A.** An existing `Mod` restricts X: casting, casting more than N, activating, attacking, blocking, being targeted or countered, gaining life, searching, having counters, paying life or sacrificing for costs | No | No | No |
| **B.** X is an event `Forbid` can match (the list in 1.2) | No | No | No |
| **C.** X is an action with no `Mod` that restricts it (playing a land is one) | No | No | **Yes** |
| **D.** X is an event `Forbid` cannot match | No | No | **Yes** |

**A and B** need only card text: a static ability with the modification or with `(forbid PATTERN)`. The prelude would
change only to give the sentence a reusable name; a prelude definition cannot express more than a card can.

**C** touches:

1. `crates/tcg-ir/src/prog.rs`: a new `Mod` variant. `crates/tcg-ir/src/normal.rs`: the matches over `Mod` (existing
   restrictions appear at `:811` and `:857`). `Mod::layer` already returns `None` by default.
2. `crates/tcg-lang/src/compile/mods.rs`: the new form and its `//:` documentation. `signatures.rs` in the same folder
   lists every form, and `docs/language-reference.md` is generated.
3. The kernel, at **every** place that offers or performs X. An action can have more than one: casting is checked in
   `cast/check.rs` and also in `cast/announce.rs:189` for casts during resolution.

**D** touches the compiler's list of forbiddable kinds (`crates/tcg-lang/src/compile/abilities.rs:1010-1023`), a new
arm in `pattern_env_in` (`replace.rs:1313`), and a new `EventKind` or event if none describes X. The event must also
pass through the proposal step, where `forbidden` is asked.

### 6.3 When a new `Rule` variant would be needed

In none of these cases. Every player or object restriction found is a `Mod` inside `Rule::Affect`, or a `Forbid`. The
other variants exist for things with a different shape: cost changes, replacements, trigger changes and cascade actions.

### 6.4 In case B, the action may still be offered

`Forbid` stops the event, not the choice that leads to it. If the player must not even be offered X, that is case C,
unless the code that offers X already asks `forbidden`.

---

## Uncertainties

- **No execution.** The items marked *(inferred)* (the `Forbid` on a land play in 2.5, and `CostAdd` in section 4)
  follow from reading the call sites and were not reproduced.
- **Section 5 comes from text searches** for string literals that match a prelude or intrinsic keyword name, checked
  against a second search for keyword matches and calls to `has`. A name assembled at run time would be missed; the
  `cycling` suffix test is the only such case found.
- **`Ability` variants are not names.** Abilities recognised by their Rust variant (`Enchant`, `AdditionalCost` and
  others) are outside section 5.
- **Line numbers** are those of commit `ab37664d`. No tracked Rust file was modified in the working tree.
