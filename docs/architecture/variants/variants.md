# Variants and granted abilities {#variants}

Status: **Built**, written from the code on 2026-12-14. Covers, in `crates/tcg-kernel/src/`, `setup.rs`, the Commander
parts of `game.rs`, `state/`, `events/propose.rs`, `frames/`, `cast/`, `db.rs`, and `chars/` for granted abilities; the
tests that pin them in `crates/tcg-harness/tests/it/`.

Three things that sit on top of the core rules without being card constructs: the **Commander variant** (903), the
**multiplayer options** (800 to 811, of which some exist), and **granted abilities** (an effect that gives an object an
ability, 613.1f). Then what the **stress catalog** is today.

Where other files pick up: leaving a game, combat's attack options, the SBA step, setup and replay: `engine.turn.*`,
`engine.api.*`. Replacement and propose: `engine.events.*`. Projection and layers: `engine.chars.*`. The language forms
mentioned: `language.*` and `python3 -I scripts/lang-ref.py NAME`.

## The Commander variant {#variants.commander}

Status: **Built**: `setup.rs` (`CommanderOptions`), `game.rs` (`Game::new`, `commander_deck`, `CommanderInfo`),
`state/access.rs`, `state/apply/{zones,damage,designations}.rs`, `events/propose.rs`, `frames/{mod,sba}.rs`,
`cast/{ways,permissions}.rs`, `db.rs`.

Commander is **setup data**, not a code path. Off, every game, test and golden hash is what it was before the variant
existed. On, it adds: commanders in the command zone, casting from it with a tax, a choice to return a commander there,
a starting life, a loss to commander damage, and a deck check. Everything else (casting, combat, the stack) is the
ordinary engine; the variant is a handful of hooks, listed below, which is why it fits in a few files.

Why a variant and not a card construct: the rules (903) change how a game is set up and add three rules (903.8, 903.9,
903.10a). They name no card. Cards then need a small vocabulary on top (`variants.commander.vocabulary`).

### Setup {#variants.commander.setup}

Status: **Built**: `setup.rs`, `game.rs` (`Game::new`). See also `engine.api.setup`.

| Setting | Where | Meaning |
|---|---|---|
| `Options.commander: Option<CommanderOptions>` | `Setup.options` | `None`: a normal game |
| `starting_life` (default 40) | `CommanderOptions` | 903.7. Set for **every** player when the option is on (`setup_life`) |
| `commander_damage: Option<u32>` (default `Some(21)`) | `CommanderOptions` | 903.10a, 704.6c. `None`: no such loss (Brawl, 903.12h) |
| `check_decks` (default `true`) | `CommanderOptions` | run `commander_deck` per player at setup (`variants.commander.decks`). Scenarios and the random games turn it off |
| `PlayerSetup.commanders: Vec<CardId>` | per player | one or two (partners), besides the deck |

`Game::new` refuses (`SetupError::Commander(String)`): commanders without the option; more than two commanders (702.124g);
a failed deck check. With the option on and `check_decks` on, a player with no commander fails (`"no commander"`).
With the option on and `check_decks` off, a player may have none: the hook for hosts and scenarios (a mixed table).

903.6 and 903.7 in `Game::new`: each commander is created in `Zone::Command` (`setup_card`) and designated
(`setup_commander`); the deck is the other cards, shuffled at the start (103.3); life is set after the checks.

`Setup::canon` writes the option only when it is `Some` and each player's commanders only when non-empty, both under tag
`0x43` (`engine.state.encoding`: the compatibility convention).

### The designation {#variants.commander.designation}

Status: **Built**: `state/access.rs` (`commander_of`, `commanders_of`, `commander_cards`), `state/mod.rs`
(`Core.commanders`).

903.3: the designation is an attribute of the **card**, not of the object. `Core.commanders: Vec<(instance, owner)>`
is keyed by `Object::instance`, the physical card that survives zone changes (`engine.state.objects`). Never key anything
about a commander by `ObjectId`: the object is new after every move (400.7). Consequences, all by that key:

- A face-down commander, or one copying something, is still one (903.3's examples). A permanent that copies a commander
  is not: `commander_of` reads the object's own `instance`.
- `commanders_of(players)` collects the objects that are those players' commanders in **every** zone (903.3e), walking
  battlefield, stack, exile, command, hands, graveyards and libraries.
- `Pred::Commander` (`interp/predicates.rs`) is true of a commander in any zone and also of an object that has left:
  it follows `Why::CardIdentity` (`engine.state.follow`: "commander, a copy of the card") up to four hops, so "if the
  sacrificed permanent was a commander" reads the card it became.

State kept for the variant, all in `Core` (rolled back with scopes, hashed under tag `0x43` only when there are
commanders): `commander_casts: (instance, n)`, `commander_damage: (instance, player, total)`, `commander_stays`
(objects whose owner declined 903.9a, below).

### The command zone {#variants.commander.zone}

Status: **Built**: `chars/project.rs` (`instantiate`), `triggers/listen.rs` (`listeners`), `cast/activate.rs`.

Before the variant, only emblems lived in the command zone, so "everything there works" was true. Now it is not: in the
command zone only an **emblem's** abilities function (114.4) and those that say so with `:zone command` (113.6: eminence,
"if this card is in your command zone"). Three places apply it, and a new kind of ability that should work there must be
added to each:

| Where | Rule applied |
|---|---|
| static abilities: `instantiate` | `opts.zone` if written; else an emblem in the command zone counts as `Zone::Command`, anything else there as not functioning |
| triggered: `listeners` | an emblem is listened for always; another object in the command zone only for abilities naming `ZoneName::Command` |
| activated: `activate.rs` | every command-zone object is considered; its controller only; `functions_in` is `Command` for an emblem or the ability's own zone |

Command-zone objects are projected (`engine.chars.projection`), which is how a commander's characteristics are readable there.

### Casting from the command zone and the tax {#variants.commander.cast}

Status: **Built**: `cast/ways.rs` (`ways`, `total_from`), `cast/permissions.rs` (`commander_tax`),
`state/apply/zones.rs` (the `Move` arm).

903.8. Three pieces:

1. **Permission.** In `ways`, a commander in `Zone::Command` whose owner is the caster gets the normal way and the faces
   a card can be cast as (Adventure, back face, prototype, bestow). The timing is the card's: a creature at sorcery
   speed unless it has flash. No new cast path.
2. **Tax.** `commander_tax(o)` is `2 * casts` for a commander in the command zone, and `StackData.tax` for a spell on the
   stack. `total_from` adds it to the **generic** part of the total cost *before* reductions, as 601.2f orders it (an
   additional cost: it increases, and a reduction can't take generic below {0}).
3. **The count.** Applying the `Move` command -> stack with `Cause::Cast` bumps `commander_casts[instance]` and stores
   `tax = 2 * previous` on the new spell's `StackData`. It is counted when the spell is cast, not when it resolves, and a
   countered commander has still been cast. The spell carries its tax so that the cost is stable while it is on the stack
   (and `Game::commander_tax` of a spell reads the stack data, not the count that already moved on).

The count is **per commander** (702.124d: partners count separately): the key is the instance, never the player. The
language reads it as `(commander-casts P)` for all of a player's commanders, or of given commander objects.

Trap: tax is added for casts *from the command zone* only (`from == Command`, `to == Stack`, `Cause::Cast`). A commander
cast from hand, or put onto the battlefield by an effect, pays and counts nothing (a free cast from the command zone, by
an effect that casts "without paying", is pinned by the test `free_cast_pays_commander_tax`).

### Returning to the command zone {#variants.commander.return}

Status: **Built**: `events/propose.rs` (`Wait::Commander`, `commander_asked`), `frames/mod.rs` (`Frame::CommandReturn`),
`state/access.rs` (`commander_returns`), `state/apply/designations.rs` (`CommanderStays`), `protocol.rs`
(`Reason::CommandZone`).

903.9 has two parts, with two mechanisms, and the owner **decides** each time (a `YesNo` decision, `Reason::CommandZone(object)`).
A host that wants "always" answers it automatically; the engine does not keep a standing preference. Why: exact, and
the answer is sometimes "no" (a commander in the graveyard for a reanimation spell).

| Rule | Kind | Mechanism |
|---|---|---|
| 903.9b: would be put into its owner's hand or library | a replacement effect | built into `step_propose`, step 3 of `engine.events.propose`. A `Move` to hand or library of a commander not already in the command zone sets `commander_asked`, waits (`Wait::Commander`) for its owner; yes: the event's `to` becomes the command zone, position top |
| 903.9a, 704.6d: in a graveyard or exile | a state-based action with a choice | `Frame::Sba` first checks `commander_returns()`: commanders in a graveyard or exile not in `commander_stays`. It calls `Frame::CommandReturn`, which asks the owner; yes: proposes the `Move` (`Cause::Sba`); no: proposes `CommanderStays { object }`. Then `Sba` re-enters |

Details that matter when changing it:

- A "stays" answer is remembered **per object** in `commander_stays` and cleared when that object moves
  (`Move` arm), so a commander that stays in the graveyard is asked once and again only if it leaves and returns. 903.9a
  says "put into that zone since the last time state-based actions were checked"; the engine's set (everything not yet
  declined) is equal, because every arrival is asked before the check ends.
- The 903.9a question is tried **before** the pure SBA pass and the legend rule (`engine.turn.sba`), so a commander
  that is destroyed is asked once it is in the graveyard, after the destruction's replacements ran. (The test
  `commander_dies_trigger` pins that a "dies" trigger of a commander works; read it before changing this order.)
- The runtime invariant 2 (`engine.state.invariants`) says no commander return is left unoffered at priority.
- The 903.9b replacement is **not** a `Rule::Replace` from a card: it is not in the projection's event rules and is not
  counted in `applied`. It runs among the built-in rewrites (step 3 of `engine.events.propose`), before the first `Forbid`
  check, and the loop re-examines the rewritten event, so a `Forbid` on the command zone move still applies. **Designed**
  (owner, 2026-12-14): build 903.9b exactly, offering the choice again after each other replacement rewrites the event;
  until then the following holds. 903.9b says it "may apply more than once to the same event"; the code sets `commander_asked`
  once per queued event and never clears it, so after a "no" it is not offered again to the same event when another
  replacement redirects it from hand to library (an `instead` program makes a new event, which is offered again). Recorded
  bound; see the report note and `engine.events.replace`.

### Commander damage {#variants.commander.damage}

Status: **Built**: `state/apply/damage.rs`, `frames/sba.rs` (`sba_events`), `LossReason::CommanderDamage`.

903.10a, 704.6c. Applying a combat `Damage` event to a player whose source object is a commander (by instance) adds the
amount to `commander_damage[(instance, player)]`. It is accumulated in `apply` because it is a fact of the game that
survives the commander changing zones (per physical card, like the tax). `sba_events` makes a player `LoseGame` with
`LossReason::CommanderDamage` when any total reaches `commander_damage` (the option, not a constant: `None` disables).
It sits in the same `else if` chain as life, library and poison, so one player produces one loss event per pass.

Partners count separately (702.124d), by key. The damage is the amount **dealt**, after replacement and prevention
(it is read in `apply`, on the final event).

### Color identity {#variants.commander.identity}

Status: **Built**: `db.rs` (`color_identity`, computed at database build; `CardDb::color_identity`),
`cast/permissions.rs` (`commander_identity`).

903.4. A card's identity is a bit set (W U B R G) computed **once per card when the database is built**. It is the colors
of: every mana cost anywhere in the definition (mana cost, ability costs, keyword costs, mana it adds), hybrid
symbols (both colors; a Phyrexian or two-brid symbol gives its one color), "one of" mana choices of fewer than five colors, `(mana-spent X COLOR)` symbols printed in
its text, a color indicator or stated colors, and every other face (back face, Adventure, split halves: 903.4d-e).
Not counted: tokens the card creates (their text is reminder text, 903.4c) and "one mana of any color" (no symbol).
Recorded bound: a choice among fewer than five colors counts its colors.

Trap, and a decided change: it is computed by **parsing the `Debug` text** of the definition (`"ManaCost { generic:"`,
`"OneOf(["`, `"ManaSpent("`). A change to the IR's `Debug` shape changes identities silently; the test
`color_identity_is_the_printed_symbols` is what catches it. It is on the owner's list "no meaning read from `Debug` text"
(`engine.state.designed`): it becomes a walk over the IR.

`Game::commander_identity(players)` is the union of the identities of those players' commanders (`commanders_of`), read by
the mana spec `(one-of-identity P)` (Command Tower): a player with no commander produces none (903.4f).

### Deck checks and partners {#variants.commander.decks}

Status: **Built**: `game.rs` (`commander_deck`), `db.rs` (`can_be_commander`).

With `check_decks`, each player's setup must pass, in this order:

1. every commander **can be** one (903.3, 903.3a): a legendary creature, Vehicle, or Spacecraft with a P/T box (or a `SetBasePt`
   static: the station symbol, 722.2b), or has the prelude keyword `can-be-your-commander`; or a legendary Background
   when some commander has `choose-a-background` (702.124k);
2. one commander, or two that are **partners** (702.124): both `partner`; both the same "partner-" text keyword
   (`partner-character-select`, `-father-and-son`, `-friends-forever`, `-survivors`); each `partner-with` naming the other
   (a `NameIs` predicate); `choose-a-background` with a Background; `doctors-companion` with a Time Lord Doctor;
3. exactly 100 cards, commanders included (903.5a);
4. every deck card within the **union** of the commanders' identities (903.5c, 702.124c), and no basic land type whose
   mana is outside it (903.5d);
5. singleton by name (903.5b), except basic lands, `deck-any-number`, and `(deck-up-to N)`.

These keywords have no abilities in the game (113.6n: they act before it begins); only `commander_deck` reads them.
`partner-with` also has its enters trigger in the prelude. Deck checks are in the engine and not only in hosts so that any
host gets legal games; they are behind a flag so that scenarios stay small (the design of 2026-11-20 recommended this; it was built so).

Not checked: names compared as one string for a split card (709.4a); the banned list and any format (those are a host's).

### The card vocabulary {#variants.commander.vocabulary}

Status: **Built**: `crates/tcg-lang/src/compile/` (the forms), `cards/prelude.card` (the keywords). Forms: `lang-ref.py`.

| Form | Is |
|---|---|
| `(commander)` | predicate: is a commander, any zone (903.3) |
| `(commanders-of P)` | expression: those players' commanders, in any zone (903.3e) |
| `(commander-casts P-or-OBJECTS)` | number of casts from the command zone (903.8, 702.124d) |
| `(one-of-identity P)` | mana: one color of the identity of P's commanders (903.4) |
| `:zone command` on an ability | functions in the command zone (eminence, 113.6) |
| keywords `partner`, `partner-with`, `choose-a-background`, `doctors-companion`, `can-be-your-commander`, `deck-any-number`, `deck-up-to` | deck construction only (above) |

Lieutenant and similar ability words compose from `(commanders-of you)`. Commander ninjutsu is ninjutsu from the command
zone and needs nothing of its own. What is still blocked is in `cards/gaps.tsv`: the rows named `prose/commander-*`.

### Seen by hosts {#variants.commander.hosts}

Status: **Built**: `game.rs` (`CommanderInfo`, `Game::commanders`), `tcg-play` (`random_commander_deck`).

`Game::commanders()` gives, in seat order, `(owner, key, casts, damage per player)` for the view. `tcg-play` makes a game
a Commander game when any deck line names a commander (all decks must), with default options (checks on).
`random_commander_deck` there builds a legal singleton deck within the leader's identity. `tcg_harness::random_commander_setup`
(for the gate) is not legal: random decks of 99 cards repeated from the pool, checks off.

### Tests {#variants.commander.tests}

Status: **Built**: `crates/tcg-harness/tests/it/commander.rs`, `forms_4.rs`, `forms_5.rs`, `k9_pieces.rs`, `census_c1.rs`.

`commander.rs` covers each rule above: cast and tax, per-commander counts, returns (both 903.9 kinds), 21 damage over two
combats, identity, deck legality, partner pairs, vocabulary, eminence, and `random_commander_games`: 10 seeded games, two
or four players, 20 life so some end, checked mode on, cards conserved, replay reproducing the full hash. It is the one
test of the variant in the gate that exercises n players. Random games rarely kill a commander, so the 903.9 choices are
pinned by `commander_returns`, not by them.

Recorded bounds of the variant: random Commander games use non-singleton decks; Brawl (903.12 other than 903.12h) and
Commander Draft (903.13) are not built; the identity bound above.

## Multiplayer options {#variants.multiplayer}

Status: **Built** (attack options, leaving, n players); **Deferred** (801, 804, 805, 807 to 811).

The multiplayer rules (800 to 811) are options fixed before play (806.2). They are `Options` in the setup
(`engine.api.setup`), never branches on the player count.

| Option | Reads | Notes |
|---|---|---|
| `attack: AttackOption` (`Multiple`, `Left`, `Right`) | `defending_players` (`engine.turn.attack`) | 802, 803.1a, 803.1b. The default `Multiple` is also what Commander uses (903.2). With two players all three mean the same |
| `commander` | above | |
| `scenario` | `engine.turn.start` | not a variant: a rules scenario |

Free-for-all (806) is the default and needs no option. Where a rule depends on the count, the code reads the count and
cites it: 103.5c the free multiplayer mulligan, 103.8a the first draw skip (test `first_draw_is_skipped_only_with_two_players`).
Leaving the game when a player loses (800.4) is `engine.turn.leaving`; what it touches of Commander is only that
a leaving player's commander is one of their cards, so it leaves with them (`LeftGame`).

**Not implemented** (the doc comment of `Options` in `setup.rs` is the list): limited range of influence (801), deploy
creatures (804), shared team turns (805), and the variants Grand Melee (807), Team vs. Team (808), Emperor (809),
Two-Headed Giant (810) and Alternating Teams (811). No document records why they were left out; the team ones change
decisions the whole engine makes (who is "you", who shares life, who takes a turn), so each is a design for the owner,
not an option to add in passing. To add one: a new field of `Options`, written into `Setup::canon` under a new tag (only when set), read where the rule
decides, with a scenario in `tests/it/k8_multiplayer.rs`.

`k8_multiplayer.rs` pins the existing ones: each defending player blocks only their attackers; left and right; leaving
during combat; control effects of a player who left; myriad, melee and gift in n players.

## Granted abilities {#variants.grants}

Status: **Built**: `chars/mod.rs` (`AbilityInst`, `Provenance`), `chars/layers.rs` (`apply_layer`), `chars/abilities.rs`
(`grant_values`, `ability_instances`), `tcg-ir/src/prog/modifications.rs` (`Mod`), `tcg-lang/src/compile/modifications/abilities.rs`.
Characteristics and layers in general: `engine.chars.*`.

An effect that says an object "gains" an ability is a running program changing **which programs run**; a granted ability
can itself grant. The design makes that tractable with one rule: **code is only what the compiler sees; the game state
holds references and values, never programs.** Every ability that can ever be granted is a definition written before the game
(printed on a card, a prelude keyword, or an inline quoted ability the compiler hoists into a hidden definition of the
card); at run time what varies is *which object has which definition, with which arguments, from which source*. The
circularity of layer 6 (abilities adding abilities) is the CR's own and its answer is the layer loop: timestamps (613.7a)
and dependencies (613.8), `engine.chars.layers`.

Why not carry the program in the effect (rejected at design): snapshots, rollback, the hash and replays would then contain
trees; "the same ability" would be tree equality; and once-per-turn tracking, linked abilities (607) and the stack's
reference to its ability need an identity a cloned tree does not give.

### An ability instance {#variants.grants.instance}

Status: **Built**: `chars/mod.rs`.

`Chars.abilities: Vec<AbilityInst { def: AbilityRef, args, provenance }>`.

- `def` is `AbilityRef::Card { card, index }` (a definition in the database: printed, or a hoisted inline ability) or
  `AbilityRef::Keyword(name)` (the keyword's behaviour is the prelude's, `language.prelude.keywords`).
- `args` are the values of the definition's first bindings: a keyword's parameters (`ward {2}`), or the **captured
  referents** of an inline ability. They are the program's initial `env` for activation, triggers and statics (costs and
  targets read them too).
- `provenance` is `Printed`, `Granted { source, key }` (key: the stable identity of the effect that gave it) or
  `Query { source, key }` (a grant by query).

**Identity is (object, definition, provenance), never the arguments** (`AbilityInst::ident`, which also feeds rule keys:
`engine.chars.projection`). Why: a static grant whose argument changes ("have ward {X}") must be the same instance, so a
once-this-turn record, a waiting trigger or a linked exile is not lost when the number moves.

Two questions look alike and are answered separately. **Provenance** says which effect gave this instance (layer order, the
end of a duration, removal). The **captured referent** says which object the ability's text means: Blazing Torch's
granted "{T}, Sacrifice Blazing Torch" means the Torch. The compiler makes it a parameter filled when the grant is made.
They diverge when an ability is re-granted: a copy effect or a query grant gives another object the Torch's ability, with
the new provenance and the same referent. That is the test `captured_referent_per_instance` and `query_grant_keeps_referents`.

### The three ways to grant {#variants.grants.ways}

Status: **Built**: `chars/layers.rs` (`apply_layer`), compiler `modifications/abilities.rs`.

| Form | `Mod` | What `apply_layer` does |
|---|---|---|
| `(add-ability (keyword NAME ARG…))` | `AddAbility(Keyword)` | pushes `Keyword(name)` with the arguments evaluated for the object, unless redundant (below) |
| `(add-ability ABILITY)` inline, and `(grant-own NAME)` | `Grant { index, args }`, `GrantOwn(i)` | pushes `Card { card, index }` of the **effect source's card**, with args. `GrantOwn` is the same for an ability the card declared `hidden`; a hidden keyword is granted as that keyword |
| `(abilities-of OBJECTS :kind …)` (and `activated-abilities-of`) | `AbilitiesOf { from, kind }` | copies the instances the selected objects have **now**, of the kind (`activated`, `triggered`, `static`, `all`; a keyword stands for its abilities), each with its arguments and provenance `Query`; an identical `(def, args)` is added once; only cards the capability gate supports lend |

The compiler's side (`add-ability`): an inline ability is compiled to a hidden definition of this card, **closed over
`granter`** (the effect's source) **and every name in scope**, which become its parameters; `HOIST` collects them and
`compile_card` appends them after the card's own abilities (`language.compiler.desugar`). Capture takes every binding in
scope, not only the ones the ability reads: simple and correct, slightly larger argument lists (a binding actually read
inside is marked read, so the unused-binding check holds). Why this is the right place: the database registers each
definition as it does for tokens, emblems and back faces; no text exists at run time.

`AbilitiesOf` is why layer 6 checks 613.8a "what it does" before ordering: the query applies after the grants it reads.
It lends the basic land types' mana abilities too (`lent_mana`, 305.6), and `LoseAllAbilities` sets bit 7 of `lent_mana`.

A grant to a **spell on the stack** is its own mod, `SpellsHave` (`engine.chars.projection`: "spells that grant").

### When arguments are evaluated {#variants.grants.args}

Status: **Built**: `chars/abilities.rs` (`grant_values`), `interp/exec.rs` (`grant_args_now`), `RecordedEffect.grant_args`.

- A **resolving** effect (a spell or ability that grants for a duration) fixes its arguments for each affected object
  **when the effect begins** (611.2c): Snapcaster Mage's flashback cost is the card's mana cost at that moment. They are
  stored on the recorded effect as `grant_args: (rule, mod index, object, values)`; `grant_values` looks them up by the
  effect's key.
- A **static** ability's grants are not locked (611.3a): `grant_values` evaluates the argument expressions now, with the
  affected object as `it`, on **every** projection.
- A split card's "its mana cost" given as a cost parameter is the card itself until the half is chosen (`half_cost`, 709.3a).

Hash trap: `grant_args` is encoded as `format!("{:?}", ...)` (`state/encode.rs`), like the other values in
`engine.state.encoding`.

### Redundancy, losing, keyword counters {#variants.grants.rules}

Status: **Built**: `chars/layers.rs`.

- **Redundancy is by equality**, not by a flag per keyword: an identical keyword instance (same name, same arguments) is
  not added twice; the same keyword with other arguments is another instance. That is right for evasion and statics
  (702.9c) and for protection from different qualities (702.16g). A keyword whose definition has a **triggered** ability
  is never redundant (each instance triggers: cascade, annihilator, bushido, exalted), nor are toxic (702.164b), keywords
  that enter with counters (sunburst, 702.44d), and keywords with an "as it enters" choice (riot, devour, unleash).
- `LoseAbility(k)` and `CantHave(k)` remove every `Keyword(k)` instance by name (`hexproof-from` counts as hexproof,
  702.11e); `CantHave` runs after layer 6 so a later add loses (113.11). `LoseAllAbilities` clears the list. Both are by
  **keyword name**: a granted inline ability is lost only by `LoseAllAbilities`. The engine reads a keyword's name only
  where a rule needs it: has/loses/with(out), redundancy, keyword counters, and the procedural keywords the kernel reads
  (first strike, trample, deathtouch, flash).
- **Keyword counters** (122.1b) are applied as layer 6 begins (`apply_keyword_counters`): one instance per counter for a
  keyword of triggered abilities, else one in all. Their provenance is `Granted { source: self, key: (3, 0, 0, i) }`; counters
  keep no timestamp, so an earlier "loses all abilities" removes them too (recorded bound).

### Casting permissions and alternative costs {#variants.grants.casting}

Status: **Built**: `Mod::MayCast`, `Mod::MayPlay*`, `Mod::AltCost`, `cast/permissions.rs`, `cards/prelude.card`.

Two independent things an effect can give, kept apart because the cards use them apart: a **permission** (601.3: may begin to
cast this card from this zone) and an **alternative cost** (118.9). Skaab Ruinator is only a permission, Rooftop Storm
only a cost, flashback is both and **coupled** (the permission is only for casting with that cost). Riders that follow from
*how a spell was cast* (flashback's exile) belong to the spell's cast record (`StackData.flashback`, `cast_via`), not to the
ability, so a spell cast with a granted flashback still exiles if the granting ability disappears while it is on the stack.
Flashback is a prelude keyword (`defkeyword flashback`: a static `may-cast ... :exile`); there is no `Ability::Flashback`.
Escape, jump-start, retrace, disturb, plot, foretell and "cast from exile" are combinations of the two. Details: `engine.casting.permissions`.
A flashback cost with parts other than mana is not supported yet (the compiler refuses it).

### Checklist {#variants.grants.checklist}

Status: **Built** (guidance).

| You are... | Do |
|---|---|
| making a new thing grantable | write it as a prelude keyword or an inline ability; do not add a `Mod` per keyword |
| adding a grant `Mod` | add it to `Mod::layer` (layer 6), to `apply_layer`, to `language.normal.*` (the normal form), and to `grant_values` if it has arguments |
| changing what identifies an instance | read `AbilityInst::ident`: it feeds rule keys (614.5, 116.2d) and `once each turn` |
| changing keyword redundancy | remember the triggered, toxic, sunburst and as-enters exceptions above; each has a ruling |
| reading "has keyword X" | `Chars::has` (by name, with the hexproof alias), never the printed definition |

## The stress catalog {#variants.stress}

Status: **Built** (as tests); the document is a **frozen record**, `docs/archive/architectures/stress-catalog.md`.

What it is: 41 hard interaction cases (C1 to C41), written before the kernel as paper traces from rulings, each with a verdict
(needs only vocabulary, or a missing mechanism), and 15 findings (S1 to S15) that changed the design. It was the exit test of
the design phase: with the findings applied, no catalog card needed a new mechanism. Its Oracle cards are listed in
`cards/sets/stress.tsv` (oracle ids; C41's cards are invented and have no row).

What the code has of it: **the catalog's traces are tests.** `tests/it/k3.rs` (projection, legality, costs, `Forbid`) and
`k4.rs`, `k4_auras.rs`, `k4_counters.rs`, `k4_enters.rs`, `k4_lifetimes.rs`, `k4_rest.rs`, `k4_triggers.rs` (replacement,
triggers, lifetimes, counters, links) say in their module comments that their expected results are the catalog's traces
confirmed by rulings, and each test cites its ruling and, in the `k4_*` files, its entry (C5 to C38). They run in the gate
like any test. Not every entry has an id-cited test; the entries without one were not checked here.

What is **not** kept in step: the IR snippets in the catalog are as written on 2026-11-17 and do not follow the language
(the cards themselves are in `cards/oracle/`). Do not copy syntax from it. What stays true is the findings: they are the
reasons behind several mechanisms in `engine.*` (trigger modifiers `S1`, used-up shields `S3`, successor links `S12`,
concession outside replacement `S15`; code cites a few as "stress catalog S15").

How to use it: a new interaction that the rules settle by a ruling belongs as a test with the ruling quoted, in the
file of its area; the catalog is not extended (it is a record, `docs/archive/` when the folder is approved).
