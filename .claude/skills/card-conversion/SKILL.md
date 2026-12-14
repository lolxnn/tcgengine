---
name: card-conversion
description: CORE skill for converting Magic cards (Oracle text in cards/raw) into the card language (cards/oracle/*.card), and for deciding how to express a card the language can't yet. Its central rule is composition over IR vocabulary. Use when converting cards (alone or as a batch agent), adding prelude definitions or IR constructs for cards, or reviewing conversions.
---

# Card conversion

A card's behaviour is **data**: a `.card` file in the card language (S-expressions), compiled
with `cards/prelude.card` into IR that the kernel interprets. There is **no per-card code**:
never a card name, Oracle id or special case in Rust (arch: principles.composition).

This skill is organized by topic. Sections 1–3 are the rules and the procedure; sections 4–12 are
the forms of the language, by what they express; sections 13–15 are for blocked cards and batches.

## 1. Principles

### Composition over IR vocabulary

Express a card by **composing what exists**. New vocabulary is the last resort, and when it is
needed it is **general**, never shaped after one card. Work down this ladder and stop at the
first rung that works:

1. **Existing constructs.** Almost every sentence of Oracle text is a template already used by
   a converted card. Find it (section 3) and compose.
2. **A prelude definition** (`defverb`, `defselector`, `defkeyword` in `cards/prelude.card`),
   built only from existing constructs, when a phrase is a named game concept or recurs
   across cards ("any target", "exile", "regenerate", "unless P pays", a keyword). Cite its CR
   rule in a comment. Prelude definitions cost nothing at runtime and keep the IR small.
   Keyword actions (scry, surveil, mill, fight, investigate, proliferate, …) are prelude
   definitions unless they need a missing primitive.
3. **A new IR construct** (verb, selector, predicate, expression, modifier, event pattern) only
   when the meaning can't be composed: it needs a kernel procedure, a new kind of state or a
   rule the kernel must enforce. Then:
   - name it after the **rules concept** (the CR term), not the card; give it parameters so
     every card with that concept can use it;
   - one implementation in the kernel, cited with its CR rule and annotated with `cargo cr`;
   - a one-off verb only for an effect that is truly one of a kind (coin flip, ending the
     turn): judgement, but the default answer is "compose".

   The rule is stated at length in `arch: language.prelude.composition` and
   `arch: principles.composition`. Read them before proposing any verb.
4. **Never approximate (P1).** If a card can't be expressed exactly, don't write it: report it
   as blocked with the missing construct (section 13).

Warning sign: a construct used by exactly one card. If that share grows, the language is turning
into escape hatches.

### Quarantined cards

Dungeon cards are quarantined (venture into the dungeon, the initiative, completing a dungeon):
block such a card with the gap id `quarantine/dungeons`, and don't write the rest of it. The
other quarantined cards are in `docs/corpus/problematic-cards.md`.

## 2. Workflow for one card

1. **Input** `cards/raw/<slug>--<oracle_id>.txt`: Oracle text, cost, type line, P/T, loyalty.
   If the raw file doesn't exist yet, import it from the local Scryfall bulk file:
   `python3 -I scripts/scryfall-import.py --cards "Card Name" … --list LISTNAME`. A double-faced
   card is filed as "Front // Back". Token and art-series printings (`layout: token`,
   `layout: art_series`) aren't cards: don't import or convert them.
2. **Rulings** are in `cards/rulings/` (same file name) when there are any: read them, they
   settle interactions the text leaves implicit.
   **Start from a draft** when the card has lines converted cards already say:
   `python3 -I scripts/template-cards.py --draft "Card Name" …` (or `--draft --file NAMES`) writes
   `target/drafts/<stem>.card`: the fields, each ability's Oracle text, and under it the code when two
   converted cards or more say that text the same way (or its shape's template does, from three), else
   `; TODO: write this ability (said so by: CARDS)`: the converted cards that say it, or `(nearest:
   CARDS)`, or that none does (the language server's search, done for you: start from those cards,
   but nothing is filled in from a single example). Copy it to `cards/oracle/`, write every TODO, and read the filled-in
   lines against the card's own text and rulings like any other: a draft is not always right. Never leave a TODO in a card: it would compile as a smaller
   card.
3. **Output** `cards/oracle/<same stem>.card`, one card per file, header first, then the Oracle
   text as comments, each followed by its code (as in the examples of section 4). Reminder text
   (in parentheses) is ignored; rules come from the Oracle text. A card with no rules text (a vanilla
   creature, a basic land) needs no `.card` file (it is read from `cards/raw`); any card with rules
   text does (`arch: cards.files`).
4. **Check**: `./target/release/tcg check cards/oracle/<file>.card` (build first with
   `cargo build --release -p tcg-cli`). It compiles the file, checks the oracle id and the
   printed fields against the raw file, and reports `playable` or the capability gap
   (`gated: …`).
   Then run `python3 -I scripts/card-lint.py FILE…`: mistakes that compile (the gate runs it too),
   and `./target/release/tcg fmt FILE…`: the canonical layout (the gate checks it; don't lay out
   by hand).
5. **Check against XMage's tests** when the card appears in them:
   `rg -n '"Card Name"' target/xmage/tests.sx` gives the test names (on the `(test "…"` line
   above), then `./target/release/tcg xmage --only 'TEST NAME' --show`. XMage is a strong
   outside check, not the specification. If a test fails, decide with the Comprehensive Rules
   and the rulings which of these it is, and say so:
   - the card is wrong: fix it;
   - the engine is wrong: report a kernel bug;
   - the test runner mistranslated: report it;
   - XMage is wrong: report it with the rule.

   Never bend a card to pass a test against the rules. The test-loop skill has the details.
6. **Rules questions**: the `cr-lookup` skill (`cargo cr`). Never cite a rule number from memory.

## 3. Finding how to say it

- **Converted cards are the reference, searched through the language server.** Every `.card` file
  carries its Oracle text as comments, and the LSP tool (`tcg-lsp`) indexes it.
  - On any `.card` file, `workspaceSymbol` with a sentence returns the converted cards that say it and
    where their code is. Paste the whole Oracle line: reminder text, punctuation, filler words ("the",
    "you") and plurals don't count, and the last word may be cut short. Exact matches come first, then
    the nearest ones marked `(near)` (half the words or more); `(none)` means no converted card says
    anything like it, not a broken index.
  - `hover` on a form's name gives its shape and rule; `findReferences` every card using it;
    `goToDefinition` its compiler arm or prelude definition.
  - A shape with parts:
    `ast-grep run --custom-languages allow --lang card -p '(dies $X (is this))' cards/oracle`.
  - **Never `rg` or `grep` over the card files, Oracle text included** (the owner's rule; the hook
    refuses it). `cards/raw`, `cards/rulings` and `cards/gaps.tsv` are text: `rg` is fine there.
- **The language reference**: `python3 -I scripts/lang-ref.py NAME` prints a form's shape with
  its options, what it means, its rules, how many cards use it and a real card that does;
  `--family verbs` lists a family. It is generated from doc lines in the compiler, so it can't
  be out of date. It covers every form compiled as a match arm, in ten families (card fields,
  abilities, rules, statements, verbs, costs, expressions, predicates, modifications,
  patterns); the whole reference is `docs/language-reference.md`. When this skill and the
  reference disagree about a form's shape, the reference is right.
- **The construct inventory** (`scripts/constructs.py`): every form, option and prelude
  definition the language has, by family (`target/corpus/constructs.tsv`), and
  `scripts/constructs.py --find NAME` for the cards that use one.
- **The prelude** (`cards/prelude.card`) holds the definitions (selectors, verbs, keywords), each
  with its rule quoted in a comment.
- **The compiler** (`crates/tcg-lang/src/compile/`) is the authoritative list of forms, one file
  per family, named as in the language reference: `mod.rs` (card fields), `abilities.rs`, `rules.rs`,
  `statements/` (bindings, choices, control flow, effects), `verbs/` (one file per subfamily: zones, mana, counters, …), `costs.rs`, `expressions/` (one file per subfamily), `predicates.rs`, `modifications/` (by layer, then rules),
  `patterns.rs` (event patterns). Search
  with `rg -n '"form-name"' crates/tcg-lang/src/compile/` (not every form is a `=>` arm).
- `docs/architecture/language/` describes the design of the language and its semantics (`arch: language.compiler.checks`, `arch: language.prelude`);
  `docs/code-map.md` says where everything else is (the kernel procedure behind a verb,
  castability, the mana math).

## 4. The card file

```
(card "Goblin Arsonist"
  (oracle-id "c1177f22-a1cf-4da3-a68d-ff954e878403")
  (cost {R})
  (types creature)
  (subtypes goblin shaman)
  (pt 1 1)
  ; When this creature dies, you may have it deal 1 damage to any target.
  (triggered (dies _ (is this))
    (target t any-target)
    (may :by you (damage this 1 t))))

(card "Oblivion Ring"
  (oracle-id "bd9b9772-f5f9-4c6b-913e-7193bea5d0a7")
  (cost {2}{W})
  (types enchantment)
  ; When this enchantment enters, exile another target nonland permanent.
  ; When this enchantment leaves the battlefield, return the exiled card to the battlefield under its owner's control.
  (triggered (enters _ (is this)) (target t (permanents (and (not land) other))) (exile-linked t))
  (triggered (moves _ (is this) :from battlefield) (move (linked) :to battlefield)))
```

Fields, in this order, then the abilities:

| Field | Notes |
|---|---|
| `(oracle-id "…")` | The card's identity. A reprint is the same file. |
| `(layout modal-dfc)` | Only for a modal double-faced card (section 5). |
| `(cost {2}{W})` | The mana cost. Hybrid `{G/U}`, Phyrexian, `{X}` and colorless `{C}` symbols are written as printed. |
| `(supertypes legendary)` | Supertypes are their own field: never inside `types`. |
| `(types creature)` | Kindred cards: `(types kindred instant)` with creature subtypes. |
| `(subtypes goblin shaman)` | Lowercase. A subtype of two words is one hyphenated atom: `time-lord`. |
| `(colors red white)` | Only from a raw file's `color_indicator: RW` line (204): on a back face, or on a card with no colored mana cost such as Rograkh. Never guess a back face's colors. |
| `(pt 1 1)` | Printed power and toughness. |
| `(loyalty 6)` | A planeswalker's starting loyalty. |

A `;` starts a comment. Symbols are lowercase and hyphenated.

## 5. Layouts

**Double-faced cards** (712): one file per card (the raw file's `layout: transform`, both faces
listed). The front face is the card; the back face is `(back-face "Name" …)` with its own
fields and abilities. The back face has no mana cost, so give it its color indicator with
`(colors …)`. `(transform this)` turns it over; `transformed` is a predicate (back face up).
"Return it to the battlefield transformed": `(move c :to battlefield :transformed)`.

```
(card "Gatstaf Shepherd"
  (oracle-id "c05c5375-d0d7-4cf2-92e6-76f86cd0febf")
  (cost {1}{G})
  (types creature)
  (subtypes human werewolf)
  (pt 2 2)
  ; At the beginning of each upkeep, if no spells were cast last turn, transform this creature.
  (triggered (step-begins upkeep) :if (= (last-turn (casts _ any)) 0) (transform this))
  (back-face "Gatstaf Howler"
    (types creature)
    (subtypes werewolf)
    (colors green)
    (pt 3 3)
    ; Intimidate
    (keyword intimidate)
    ; At the beginning of each upkeep, if a player cast two or more spells last turn, transform
    ; this creature.
    (triggered (step-begins upkeep)
      :if (some-player q (players) (>= (last-turn (casts _ any :by q)) 2))
      (transform this))))
```

**Modal double-faced cards** (712.8): `(layout modal-dfc)` after the oracle id, and a
`(back-face "Name" …)` that may have its own cost. See Khalni Ambush.

**Split cards** (709): two `(half "Name" (cost …) (types …) …)` forms and no fields of the card's
own. See Assault // Battery.

**Rooms** (709.5): a split card with two
`(half "Name" (cost …) (types enchantment) (subtypes room) …)`; "When you unlock this door" is
`(triggered (door-unlocked _ (is this)) …)` inside that half; "the number of unlocked doors among
Rooms you control" is `(unlocked-doors (permanents (and (subtype room) (controlled-by you))))`.
See Bottomless Pool // Locker Room.

**Adventure cards** (716): the card's fields, then
`(adventure "Name" (cost …) (types sorcery) (subtypes adventure) (spell …))`. See Order of
Midnight.

**Prototype cards** (719): `(prototype {2}{R} 3 2)` gives the prototype's mana cost, power and
toughness; everything else is the card's (see Blitz Automaton).

**Preparation cards** (723): `(prepare-spell "Name" (cost …) (types sorcery) (spell …))` is the
prepare spell. "This creature enters prepared" is
`(static (replace (enters _ (is this)) (modify prepared)))`; "it becomes prepared" is
`(prepare X)`, "becomes unprepared" `(unprepare X)`; "if it's prepared" is the predicate
`prepared`. See Goblin Glasswright.

**Station cards** (722): `(keyword station)`; each station symbol is
`(static :if (>= (counters this charge) N) (affect this …))`, and a Spacecraft's P/T box is part
of its symbol: `(add-types creature) (set-base-pt P T)` (722.2b), with no `(pt …)` field. Which
abilities a symbol has: in the raw Oracle text, abilities outside the striations come before the
"Station (…)" line; an unprefixed line after an "N+ | …" line belongs to that striation. See
Atmospheric Greenhouse.

**Bestow** (702.103): the card field `(bestow (cost …))`, no `(enchant …)` and no keyword; "enchanted
creature gets …" is a static on `(enchanted)`, "if this is an Aura" `(subtype aura)`. See Boon Satyr.

**Classes** (717): `(class-level N (cost …) ABILITY…)` for each level bar, the first section's abilities
as usual; "When this Class becomes level N" is
`(triggered (performs _ (is this) :action class-level-N) …)` inside that bar. See Wizard Class.

**Gift** (702.174): `(keyword gift)`; "that player" is `(cost-opponent this gift)`, "if the gift was
promised" `(holds this (cast-via gift))` on a spell and `(was this (cast-via gift))` on a permanent. The
gift itself is written out: first in the `(spell …)`, or an enters trigger. See Dawn's Truce, Octomancer;
targets that depend on it are computed `:count`s (Galadriel's Dismissal). **Ascend** (702.131):
`(keyword ascend)` on a permanent, `(ascend)` first in the `(spell …)` of an instant or sorcery; "if you
have the city's blessing" is `(has-city-blessing you)`. **Discover N** is `(discover N)`. The top of the
library: `look-at-top`, `reveal-top`, `cast-from-top PRED`, `lands-from-top`, all on players. "Nth from the top" is
`(move X :to library :position N)`: never move the top cards off and back (400.5). "This game" counts: `(this-game PATTERN)`.
`(was X …)` has last known information only for what left the battlefield, the stack, a graveyard or exile.
Damage divided among targets is one action: `(together (for-each t ts (damage this (share ts t) t)))` (608.2f).
"Cast target instant card" judges the card: `(play-free t :as-spell any)`, so either half of a split card (709.3).
"You may …. Do this only once each turn": `(triggered PATTERN :do-once-each-turn … (may …))`. Backup: `(backup N ABILITY…)`
with the abilities printed below it. "Any number … with total mana value N or less": `:total-mana-value-at-most N` on
`choose`/`target`. Relations among the objects of one choice or one target slot (601.2c), each object read as
`it`: "with different mana values" `:distinct (mana-value it)`, "from a single graveyard" `:same (owner-of it)`, "with
equal toughness" `:same (toughness it)`, "with different names" `:different-names` (201.2b: a split card's two names
count); a search with one is a `:hidden` `choose` over `(cards-in (can-search you) library …)` (Gifts Ungiven).
Targets are rechecked against each other on resolution: two that no longer relate are both illegal.
"Can't cast more than N … spells each turn": `(cant-cast PRED :more-than N)` in an `affect` on players. A legendary
instant or sorcery needs only `(supertypes legendary)`: the kernel enforces 205.4e.
"Starting with you, each player": `(for-each p (players-from you) …)`.
**Votes** (701.38): `(as v (vote :from you :options (WORD…)))` or `(vote :from you :for SET)`, `:secret` for "secretly
votes"; read with `(votes v WORD)`, `(votes v X :by p)`, `(most-voted v)` (ties included). "If A gets more votes" is
`(> (votes v a) (votes v b))` with the tie in `:else` as the text says; "while voting, you get an additional vote" is
`(static (affect you (extra-vote 1)))` (`:optional`: "you may vote an additional time"). Not sayable yet: "whenever players
finish voting", options relative to the voter ("another player"), colors as options, "up to one". **Sneak**: `(keyword
sneak (cost …))`; "if its sneak cost was paid" `(cast-via sneak)` (`holds` on the spell, `was` on the permanent, "this turn":
`(this-turn (enters _ (and (is this) (cast-via sneak))))`); the returned creature `(paid-with this)`. **Waterbend {N}** and
**blight N** are cost parts (`(waterbend N)`, `(blight _ N)`); an optional one is `(optional-cost (cost (blight _ 1)) :as
NAME)` read by `(cast-via NAME)`. "Each opponent may …; for each who does": `(as ys (each-may p (opponents) …))`, `(count
ys)`. "Equip/ninjutsu/cycling/power-up/exhaust abilities cost {N} less": `(ability-cost-reduction PRED N :kind K)`. "Until
your next end step": `:until-your-next-end-step`. "Sacrifice X and destroy Y" is two instructions in order (608.2c), not
one `together`; "for each card drawn this way, discard a card" is one discard of that many. "You may cast a creature spell
from your graveyard this turn" (one spell): `(may-cast :from graveyard :once)`.
**Improvise**, **sunburst**, **vanishing N**, **melee** are `(keyword …)`; **multikicker** is
`(keyword multikicker {2})` with `(times-kicked)`; **converge** is `(colors-spent this)`. "Whenever/if
you put counters" is `:by you` on `counters-put` and `player-counters-put`; once per permanent with the
total: `(one-or-more (counters-put x PRED :by you) :each-object :total n)`. "Each kind of counter":
`(double-counters X any)`; "put its counters on Y": `(put-counters-of X Y)`; "remove N counters from among …" as a
cost: `(remove-counters-from SET N [:one])`; "pay A or B" in an activation cost: `(one-of (cost …) (cost …))`;
"target opponent or …": `(players-or SET (opponents))`. `(as g (proliferate you))` is what got counters.

**Sagas** (715): each chapter ability is `(chapter 1 2 BODY…)` (chapters I and II) or
`(chapter 3 BODY…)`. See The Sea Devils.

## 6. Abilities

**Every name you bind must be read** (`arch: language.compiler.unread`; the compiler refuses the card otherwise).
Where a form can't be written without a name and nothing reads it, write `_`: a pattern's object
(`(dies _ (is this))`), a cost's (`(sacrifice _ …)`), `for-each _ 3`, a pair option
(`:source (_ creature)`). Where the name is optional, leave it out: `(gains-life you)`, not
`(gains-life p you)`; no `:amount n` that nothing reads. A `let`, `as`, `target` or `choose` that
nothing reads is a mistake in the conversion: the text it stood for is missing, so find it.
"Manifest dread" is `(manifest-dread)`; `(manifest-dread-as m)` when the card reads the creature.

**Spell** (an instant or sorcery): `(spell BODY…)`.

**Triggered**: `(triggered PATTERN [:zone Z] [:if COND] BODY…)`. `:if` is an intervening "if"
(603.4): checked when the event happens and again on resolution. A condition that is judged only
when the event happens goes **in the pattern**:
- "attacks while saddled" is `(attacks _ (and (is this) saddled))`: judged as the attacker is
  declared, not again on resolution (Sunspine Lynx ruling);
- "when it enters this way" is `(enters _ (and (is this) (cast-via escape)))`.

Patterns and their options:
- **Zone changes:** `(enters _ PRED)`, `(dies _ PRED)`, `(moves _ PRED :from Z :to Z)`. "As it
  resolves" on a move pattern is `:resolves`.
- **Combat:** `(attacks _ PRED)`; "Whenever this creature attacks and isn't blocked" is
  `(triggered (not-blocked _ (is this)) …)`.
- **Damage:** `(dealt-damage :source (s PRED) :to-player (p PLAYERS) :combat :amount n)`;
  noncombat damage is `(dealt-damage … :noncombat)`.
- **Casting:** `(casts _ PRED :by P)`. "When you cast this spell":
  `(triggered (casts _ (is this)) :zone stack …)`. "Whenever you cast your second spell each
  turn" is a trigger option, `:nth 2`; `:nth` counts each player's own casts or draws ("their
  second spell").
- **Steps:** `(step-begins upkeep)`, `(step-begins end :of you)`.
- **Batches:** "Whenever you attack with three or more creatures" and "… attack, draw that many"
  bind the batch's count: `(triggered (one-or-more PATTERN :count n) :if (>= n 3) …)`, with
  `:each-player` counting the bound player's events. "… put them onto the battlefield", "for each
  opponent dealt damage" bind what the batch's events are about: `:objects cs` (the pattern's objects,
  as they last existed for a `dies`: `(new-object x)` to follow one) and `:players ps`, each once.
- **Zone sets:** "a spell from anywhere other than your hand" is `(casts _ any :by you :from (not hand))`
  (the hand is the caster's own); "from your library and/or your graveyard" on `moves` is
  `:from (or library graveyard)`. "Draws a card except the first one they draw in each of their draw
  steps": `(draws PLAYERS :except-first-in-draw-step)`, in triggers and replacements.
- **Other events:**
  - "When this is turned face up": `(turned-face-up _ (is this))`.
  - "Whenever you cycle a card" is `(cycles _ PRED)`; "cycle or discard" is
    `(discarded _ PRED)` (a cycle is a discard).
  - "Whenever you scry/surveil" is `(triggered (acts p you :action scry) …)`.
  - "When this card becomes plotted" is
    `(triggered (becomes-plotted _ (is this)) :zone exile …)`.
  - "When you unlock this door": section 5.
- **Zones:** triggered abilities may say `:zone exile`, `:zone stack`, `:zone graveyard`,
  `:zone command`.

**Delayed triggers**: `(delayed PATTERN [:once] [:this-turn] [:next-turn] [:forever] [:if COND] BODY…)`;
one of the four lifetimes is required (603.7b: "once" unless the text states a duration). "At the
beginning of the next turn's upkeep" is `(delayed (step-begins upkeep) :next-turn …)`. "At the
beginning of the next end step, if any of those cards remain exiled, …" is an intervening "if"
(603.4): `:if`, never an `if` in the body, which checks only on resolution (the ability would
trigger, and a `:once` one would end). An "if" after the effect ("… at the beginning of the next end
step if Shirei is still on the battlefield") is not 603.4's form: it is checked on resolution.

**Activated**: `(activated (cost …) [:sorcery] [:your-turn] [:once-each-turn] [:zone Z] BODY…)`.
A special action (116), resolved without the stack, is an `(activated … :special)`.

**Loyalty abilities**: `(loyalty-ability +1 BODY…)`, `(loyalty-ability -2 BODY…)`,
`(loyalty-ability 0 BODY…)`.

**Static**: `(static [:zone Z] [:if COND] RULE…)`, where a rule is
`(affect SET MOD…)`, `(replace PATTERN [:if COND] ACTION)`, `(prevent PATTERN …)`,
`(cost-reduction …)` and the like.
- A God's "isn't a creature" is
  `(static :if (< (devotion you red) 5) (affect this (set-types enchantment)))`.
- `(static :ignore (cost …) RULE…)` (116.2d): a rule a player may pay to ignore.
- `cant-search`, `(cant-gain-life)` on players ("can't gain life"),
  `(damage-cant-be-prevented)` on players ("damage can't be prevented"), `(block-additional N)`.
- "Is every creature type" / "gains all creature types": `(all-creature-types)`; "loses all
  creature types": `(no-creature-types)` (mods in an affect).

**Replacement and prevention**:
- "This creature enters with …" / "enters tapped":
  `(static (replace (enters _ (is this)) (modify tapped)))`,
  `(modify (with-counters +1/+1 3))`. "Escapes with a +1/+1 counter" is an enters replacement
  `:if (holds this (cast-via escape))`.
- `(prevent PATTERN :amount N)` inside a `:next-time` effect is a shield (615.7).
- A prevention's additional effect is `(prevent PATTERN :then BODY…)`. Inside `:then`, "for
  each 1 damage prevented this way" is `prevented`, and "that much" is the pattern's
  `:amount n`: they differ when damage can't be prevented (615.12).

**Auras**: `(enchant creature)`, `(enchant (or creature land))`, `(enchant player)`; the
enchanted object is `(enchanted)`. An Aura put onto the battlefield attached to something an
effect names: `(move X :to battlefield :attached-to Y)`.

**Additional costs** of a permanent spell: `(additional-cost (cost …))`. Optional and
alternative costs: section 10.

**Opening hand** ("you may reveal this card from your opening hand"): `(opening-hand BODY…)`.

**Hidden abilities**: `(hidden NAME ABILITY)` defines an ability the card doesn't have until an
effect grants it with `(grant-own NAME)` (Bloodlord of Vaasgoth). Use a different NAME for each:
a second ability under the same name is dropped.

## 7. Programs: targets, choices, control flow

- **Targets:** `(target t SET [:up-to N | :count N | :any-number] [:min N] [:divide Q |
  :divide-evenly Q] [:other-than EARLIER] [:one-each controller|owner|different-controllers])`.
  In every form, an unknown option or an argument too many is a compile error naming the form's
  shape (with "did you mean" for a near option): the shape is the `//:` line `lang-ref` prints.
- **`if` and "otherwise"**: `(if COND A B)` runs A *and* B when COND holds; "Otherwise, …" is
  `(if COND A :else B)` (Check for Traps had this wrong: both players lost life).
- **Repetition:** `(for-each x SET BODY…)`; `(for-each i N BODY…)` repeats N times.
- **Modes:** `(choose-one (mode …) (mode …))`; "Choose two —" is
  `(choose-one :count 2 (mode …) …)`. Targets at the start of a `(mode …)` are that mode's.
- **Optional actions:** `(may :by P BODY…)`.
- **Choices:** `(choose c SET :by P [:up-to N] [:count N] [:hidden] [:in-order])`.
- **Results:** `(as r STATEMENT)` binds what a statement did (the cards moved, the token
  created, the spell cast): `(as e (exile t))`, then `(move e :to battlefield)`. `(let n EXPR)`
  fixes a value now.
- **Durations** of an `(effect DURATION RULE…)`: `:end-of-turn`, `:until-your-next-turn`,
  `:until-end-of-your-next-turn`, `:forever`, `:next-time` (a one-shot replacement).
- **Dice:** roll a die with `(as r (roll-die you 20))`.

## 8. Expressions and predicates

**Counting events**: `(this-turn PATTERN)` and `(last-turn PATTERN)` count events;
`(cast-before SPELL)` counts spells cast before it this turn.

**About a spell or how it was cast**:
- "If you cast it from your hand" on a spell is `(cast-from hand)`.
- "If its NAME cost was paid" is `(cast-via NAME)`, on the spell or the permanent it became.
  NAME is a named alternative cost (evoke, escape, dash, plot), a named graveyard permission, or
  an optional additional cost (buyback, bargain, offspring).
- "If {R}{R} was spent to cast it" is `(>= (mana-spent this red) 2)`. `(mana-spent X)` alone is
  all mana. "Mana from a Treasure" is `(mana-spent X :from (subtype treasure))`; snow mana is
  `(mana-spent X :from (supertype snow))`; "of the spell's colors" adds the color. The source is
  judged as it was when it made the mana.

**About an object that has left**: "if the sacrificed creature was legendary" is
`(was s (supertype legendary))`. `holds` needs the object to still exist: `(holds X PRED)` reads
false once X has left its zone.

**Predicates on objects**:
- Color counts: `colorless`, `monocolored`, `multicolored`.
- "Modified" (700.9: a counter, an Equipment, or its controller's Aura) is `modified`;
  "unmodified" is `(not modified)`.
- "Unblocked" is `unblocked`. `transformed`, `prepared`, `paired`, `saddled`, `plotted`.
- "That was dealt damage this turn" is `damaged-this-turn` (by one source:
  `(dealt-damage-by S)`).
- Membership in a set: `(is SET)`, for example `(is (saddlers this))`.

**Counts and sets**:
- Devotion: `(devotion you red)`, `(devotion you black green)`.
- A party (700.8) is `(party-size P)`.
- "Differently named" / "with different names": `(names-among SET)`. Card types among a set:
  `(card-types-among (cards-in you graveyard))`; colors: `(colors-among SET)`.
- `(counter-kinds X)` counts the kinds of counters on X.
- "The number of unlocked doors": `(unlocked-doors SET)`.
- "Creatures that saddled it this turn" is `(saddlers this)`.
- What X attacked: `(attack-target x)`.
- "The excess damage dealt this way" is `(excess-damage X)` after the damage.
- A creature paired with another: `(paired-with X)` is the partner. "As long as this creature is
  paired with another creature, each of those creatures gets +1/+1" is
  `(static (affect (union (permanents (and (is this) paired)) (paired-with this)) (modify-pt 1 1)))`.
- Targeting questions: `(targets-only PRED)`, `(could-target SPELL)`.

## 9. Verbs, by family

**Moving objects**: `(move X :to ZONE …)` is every zone change. Its options:
- `:tapped`, `:attacking`: put an existing card onto the battlefield "tapped and attacking" is
  `(move c :to battlefield :tapped :attacking)`;
- `:attacks P`: onto the battlefield attacking a given player or planeswalker;
- `:transformed`; `:attached-to Y` (an Aura); `:under P` (under a player's control);
- `:with-counters +1/+1 1`: "returns with a +1/+1 counter on it";
- `:is (MOD…)`: what the text says the permanent **is or has** ("Return it to the battlefield. It's a black
  Zombie in addition to its other colors and types": `:is ((add-colors black) (add-subtypes zombie))`). It is
  so as it enters (611.2e), so what triggers on a Zombie entering sees it. What it **becomes or gains** comes
  after: `(as r (move …))`, then `(effect :forever (affect r …))`; a sentence with both ("They're black Zombies
  … and they gain decayed") needs both. "It's an enchantment" replaces its card types (`set-types`, 205.1a);
  "in addition to its other types" adds (`add-types`, `add-subtypes`); "a [type] artifact creature" adds the card
  types and replaces the creature types (`(add-types artifact creature) (set-subtypes …)`, 205.1b). "As … enters,
  it becomes" on a permanent of yours is a static `(replace (enters …) (as-enters (effect :forever …)))`; when it
  sets power and toughness the whole is copiable (613.2a): `(affect h (copy-of it :except …))` (Displaced
  Dinosaurs; lint `enters-pt-copiable`);
- `:face-down`, alone a 2/2 creature (708.2a); with `:is`, the characteristics the effect lists ("face down.
  They're 2/2 Cyberman artifact creatures": `:face-down :is ((set-types artifact creature) (set-subtypes
  cyberman) (set-base-pt 2 2))`): those and nothing else of the card. Not manifest or cloak;
- `:position top|bottom` for a library.

Also `(exile X)`, `(exile-linked X)` and `(exile-linked X :face-down)` with `(linked)` for "the
exiled card", `turn-face-up`, `(transform X)`, `(goad t)`, `(exchange-control A B)` (701.12).
A cost "return a creature you control to its owner's hand" is `(return-to-hand r SET)`.

**Tokens and copies**:
- Predefined tokens (111.10) are prelude verbs: `(create-treasures N)`, `(create-food N)`,
  `(create-mutagens N)`, `(create-blood N)`, `(create-junk N)`, `(create-clues N)` (not
  investigating). Write a token inline only if the prelude lacks it:
  `(create-tokens N (token "Name" (types …) (subtypes …) (colors …) (pt P T) ABILITY…))`.
- A token copy with exceptions:
  `(create-token-copy X :except ((set-base-pt 4 4) (set-colors black) (add-subtypes zombie)))`.
  It also takes `:tapped` and `:attacking` ("create a token that's a copy of it, tapped and
  attacking"). "Except it isn't legendary" is the exception `(remove-supertypes legendary)`.
- `:attacks P` also works on `create-tokens` and `create-token-copy`.
- `(create-emblem (emblem NAME ABILITY…))`.
- "Becomes a copy": `(copy-of X :except (…))` in an affect. Only these exceptions are applied,
  and any other is a compile error: `add-subtypes`, `add-types`, `remove-supertypes`,
  `grant-own`, `set-base-pt` with literal numbers, `add-ability` of a keyword.

**Counters**: `(put-counters X KIND N)`, `(remove-counters X KIND N)`. Moving counters (122.5):
`(move-counters FROM TO)` moves all, `(move-counters FROM TO 1)` one of a kind the controller
picks, `(move-counters FROM TO 1 :kind +1/+1)` a named kind.

**Shield and finality counters** are ordinary kinds, `shield` and `finality`: the kernel applies their
rules (122.1c, 122.1h), so write only the placing (`:with-counters finality 1` on the move). A counter
of a kind the player picks ("a flying, lifelink, or +1/+1 counter") is chosen **on resolution**:
`(choose-number k :by you :options ("a flying counter" …))`, never modes (lint `not-modes`). "Remove a
counter from it. If you do, …" without "may" tests `(holds this (and (in-zone battlefield) (counters K
>= 1)))` first: `counters` also answers for an object that has left.

**Damage and life**: `(damage SOURCE N TARGET)`, `(gain-life P N)`, `(lose-life P N)`.

**Spells on the stack**: `(counter S)`, `(copy-spell S :by P)`, `(choose-new-targets C)`,
`(retarget C OBJ)`. Cast a card now for a stated cost: `(cast-paying X (cost {R}))`; without
paying: `(play-free X)`.

**Mana**: `(add-mana P MANA)`; `(add-mana P MANA :only PRED)` is a spending restriction.

**Exert** (701.43): "{T}, Exert this creature: …" is the cost part `(exert)`. "You may exert this
creature as it attacks. When you do, …" is `(static (affect this (may-exert-as-attacks)))` and
`(triggered (performs _ (is this) :action exert) …)` (the linked "when you do", 607.2h); "If this
creature hasn't been exerted this turn, you may exert it as it attacks" puts
`:if (= (this-turn (performs _ (is this) :action exert)) 0)` on that static. "Whenever you exert a
creature" is `(triggered (performs _ (and creature (controlled-by you)) :action exert) …)`, the
exerted creature bound to `x`.

**Turn structure**: `(extra-turn you)`.

**Keyword actions in the prelude**: `(explore this)`, `(amass you orc 2)`, `(bolster N)`, and
scry, surveil, mill, fight, investigate, proliferate, regenerate. "From among the milled cards" is
`(milled-cards M PRED)` after `(as M (mill …))`, never `(objects graveyard (is M))`: a milled card is
found where it went (701.17c), exile under Rest in Peace.

**Monstrosity, the Ring**: `(monstrosity N)`, `(adapt N)`, `(the-ring-tempts-you)`; their triggers and
"is monstrous", "is your Ring-bearer" are in the prelude's comments.

**Designations**: `(prepare X)`, `(unprepare X)`; an effect that plots a card is `(plot X)` on
the exiled card.

## 10. Costs

- **A cost** is `(cost {1}{R} PART…)`: mana, then parts such as `(tap)`,
  `(sacrifice s SET)`, `(discard d SET :count 2)`, `(pay-life 4)`,
  `(exile-from e SET :count 2)`, `(return-to-hand r SET)`.
- **Computed mana:** a mana cost N times over is `(mana-times COST N)`. "This ability costs
  {N} less to activate …" is a computed generic part, `(cost {G} (mana-x (- N REDUCTION)))`.
- **Cost changes:** "this spell costs {N} less" is `(cost-reduction (is this) N)` in a static
  (a spell's own is `:zone stack`); "activated abilities of PRED cost {N} less" is
  `(static (ability-cost-reduction PRED N [:min-one]))`.
- **A named alternative cost** is `(alternative-cost PRED (cost …) :as NAME)`; unnamed:
  `(alternative-cost SPELLS (cost {0}))` (Rooftop Storm).
- **An optional additional cost** of a spell is
  `(static :zone stack (affect this (optional-cost (cost …) :as NAME)))`, read by
  `(cast-via NAME)`.
- **Casting from another zone:** `(may-cast :from graveyard)` (Skaab Ruinator); a graveyard
  permission may be named and priced: `(may-cast :from graveyard :cost (cost …) :as NAME)`.

## 11. Keywords

`(keyword NAME ARG…)`. Keywords with arguments:

| Keyword | Written |
|---|---|
| annihilator | `(keyword annihilator 2)` |
| bargain | `(keyword bargain)`; "if this spell was bargained": `(holds this (cast-via bargain))` |
| bushido | `(keyword bushido 2)` |
| buyback | `(keyword buyback (cost {3}))`; any cost: `(cost (sacrifice s (permanents (and land (controlled-by you)))))` |
| cascade | `(keyword cascade)` |
| changeling | `(keyword changeling)` (the kernel gives it every creature type of 205.3m) |
| cumulative upkeep | `(keyword cumulative-upkeep {1}{G})` (mana costs) |
| dash | `(keyword dash {R})` |
| delve | `(keyword delve)` |
| entwine | `(keyword entwine (cost {2}))` with `(spell (choose-one :entwine (mode …) (mode …)))`; "if the entwine cost was paid": `(holds this (cast-via entwine))` |
| escape | `(keyword escape (cost {R}{R} (exile-from e (cards-in you graveyard (not (is this))) :count 2)))` |
| evoke | `(keyword evoke {1}{R})` |
| fear, persist, undying, storm | `(keyword fear)`, `(keyword persist)`, `(keyword undying)`, `(keyword storm)` |
| flashback | `(keyword flashback {2}{U})` (a mana cost only) |
| madness | `(keyword madness {R})` |
| ninjutsu | `(keyword ninjutsu {1}{U})` |
| offspring | `(keyword offspring {2})` |
| plot | `(keyword plot (cost {1}{R}))`; `plotted` tests a plotted card |
| saddle | `(keyword saddle 2)` |
| soulbond, rebound | `(keyword soulbond)`, `(keyword rebound)` |
| unearth | `(keyword unearth {B})` |

From gap round 7: `(keyword renown N)`, `(keyword replicate (cost …))`, `(keyword retrace)`; "blocks if able"
with no attacker named is `(must-block)`; "assigns combat damage equal to its toughness" `(damage-by-toughness)`;
"skips their untap step" `(skip-step untap)` and "can't play lands" `(cant-play-lands [PRED])`, both on players;
`(loyalty-ability -X …)` reads X as `x`.

For every other keyword: `python3 -I scripts/lang-ref.py --family prelude-keywords` (each keyword the
prelude defines, with its shape and rule), or `hover` on its name in a card.

Keywords that are partly written on the card (gap round 2):

| Oracle | Written |
|---|---|
| Support N | the target in the ability header, then the verb: `(triggered (enters _ (is this)) (target t (permanents (and creature other)) :up-to 2) (support t))` |
| Boast — COST: EFFECT | `(keyword boast)` (a marker), then the ability itself: `(activated (cost …) :once-each-turn :if (> (this-turn (attacks _ (is this))) 0) …)` |
| endure N / recruit / suspect it | verbs: `(endure x N)` (x the creature that endures), `(recruit you)`, `(suspect this)` |
| "When this creature exploits a creature" | `(triggered (performs _ (is this) :action exploit) …)`; "trains" `:action train`, "evolves" `:action evolve` |
| "deals triple that damage" | `(static (replace (dealt-damage :source (_ (controlled-by you)) :amount n) (modify amount (* 3 n))))` |
| "Whenever … while COND" (checked only as the event happens) | `:when COND` on the event pattern, not `:if` (603.4 rechecks it) |
| "populate/proliferate/investigate X times" | `(for-each _ X …)`: a number repeats the body |

## 12. Granting abilities

See `arch: variants.grants` (`docs/architecture/variants/variants.md`).

- a keyword: `(add-ability (keyword flying))`; with arguments: `(keyword flashback {2}{U})`,
  `(add-ability (keyword flashback (mana-cost-of it)))`;
- a quoted ability, inline: `(add-ability (activated (cost (tap) (sacrifice b (permanents
  (is granter)))) …))`. Inside it `this` is the object that has it; `granter` is the object
  whose effect granted it; bindings in scope are captured by value;
- by query: `(abilities-of OBJECTS :kind activated)` (Necrotic Ooze, Experiment Kraj);
- casting from other zones and alternative costs: section 10; flashback is a keyword.

## 13. When a card is blocked

A card that can't be written exactly is not written. Name what is missing:

- **Find the gap's id** in the registry `cards/gaps.tsv`, one row per missing piece with the
  number of corpus cards waiting for it: `python3 -I scripts/gaps.py list` (open gaps, largest
  first) and `python3 -I scripts/gaps.py show ID` (its row and matching cards). Ids look like
  `keyword/suspend`, `layout/class`, `cost/energy`, `prose/copy-ability`, `quarantine/dungeons`.
  `gaps.py rank` lists open gaps by the cards each alone blocks.
- **If no row fits**, describe a new one: `NEW:` and a general construct, named after the rules
  concept, with its CR rule.
- **List every missing construct of the card**, not only the first found.
- **Is a gap really one-off? Count it, don't guess.** The registry's count is the number of
  cards in scope whose Oracle text matches the gap's pattern: 10 or more is general (build the
  construct), 2 to 9 recurring, 1 a one-off (compose it or leave it blocked).

## 14. Batch conversion with agents

A batch agent converts its list and **does not change the language**: it doesn't edit
`cards/prelude.card`, Rust code, `cards/gaps.tsv`, or files outside its list (other agents work in
parallel). For each card it either writes a `.card` file that `tcg check` reports `playable`, or leaves
no file and reports the card. It doesn't rebuild the `tcg` binary.

### The lean protocol (phase 2, from batch 2)

The compiler's checks, the gate, the 15% blind check and the escape rate (`docs/MASTER_PLAN.md`, "Two measures") guard correctness, so a
converter works from a packet, not from research (owner, 2026-12-02; batch 1's converters spent ≈8k
tokens and often hundreds of commands per card).

1. **The coordinator** imports the batch's raw files (`scripts/next-batch.py --missing-raw`, then
   `scripts/scryfall-import.py`), builds the packets, `python3 -I scripts/batch-packets.py BATCH.tsv
   target/packets/NAME` (one `<stem>.card` per card: the draft, the card's rulings, and under each
   TODO the code of the 2–3 converted cards that say that text or the nearest, with the reference
   entry of each form they use; its summary gives the TODO histogram), and gives each converter a
   share of the folder (40–50 cards).
2. **The converter** writes each card from its packet into `cards/oracle/<stem>.card`: every TODO
   written, every `;|` line deleted, the drafted lines read against the Oracle text and rulings like
   the rest. **Budget: about 3–5 tool calls per card.** No per-sentence LSP lookups, `lang-ref.py`,
   reference cards opened or per-file checks: the packet carries them.
3. **Check once or twice per share, not per card:** `python3 -I scripts/batch-check.py FILE…` (or a
   folder) runs `tcg check`, `card-lint.py` and `tcg fmt` over all the files at once and prints one
   line per card (`ok`, or `ERR` with every reason: a compile error with its line, a gap, a lint rule,
   a TODO or `;|` line left), then a summary; exit 0 only when every card is ok.
4. **A card that needs research beyond its packet** (a rules question the rulings don't settle, a form
   the packet doesn't show, a layout it can't draft) goes on the `HARD` list with a one-line reason,
   unwritten: a second pass, on Opus, takes the hard list with the full workflow of section 2.
   **Before setting a card aside because a form may not exist**, check it (two calls, allowed by the
   hook): `python3 -I scripts/lang-ref.py NAME` (its shape and options), then, if it has no doc line,
   `rg -n '"NAME"' crates/tcg-lang/src/compile/` (the form's name as the string literal it is in the
   compiler).
   **Lessons the batches paid for** (each was a wrong card; `docs/reports/2026-12-0[23]-batch*.md`):
   - "Return it / that card" after it changed zones is `(new-object x)` (400.7), never `(objects ZONE (is x))`.
   - Onto the battlefield, a bare move is under **you** (110.2a); "under its/their owner's control" is
     `:under owner`; another player who puts it there is `:under p`.
   - "Whenever one or more creatures … deal combat damage to a player" triggers once **per player**:
     `(one-or-more … :each-player)` (603.2c).
   - A named card ("Dion and other Knights you control") is the card, creature or not: don't add `creature`.
   - A permission judged before a card is cast (`flash-for`, `may-cast` on cards) takes no `controlled-by you`:
     a card in hand or exile has its owner as controller (108.4a); "you cast" is already the player.
   - "On top/bottom in any order": `(choose order SET :by P :count (count SET) :in-order)` then
     `(move order :to library :position top|bottom)` (401.4).
   - A planeswalker has `(loyalty N)`; a star creature has its printed P/T with each star as 0 (`*/*` is
     `(pt 0 0)`, `1+*/1+*` is `(pt 1 1)`) **and** its `cda-pt`: a creature that loses the ability is 0 plus the
     rest (208.2a), never "no toughness". `tcg check` refuses a printed field that doesn't match the raw file.
   - "Creatures attacking you / that player / your opponents": `(attacking P)`. Never rebuild it from
     `defending-player` and `attack-target`: a creature whose planeswalker or battle left is attacking no one
     (506.4c), and that sum counts it.
   - "When you do" after a choice or payment is a reflexive trigger (603.12): `(if paid (reflexive …))`, never
     the effect in the same resolution.
   - "Whenever a creature card is put into a graveyard from anywhere": `(moves x PRED :to graveyard)` with no
     `:from` judges the card as it is there, also one that was a permanent (603.6c; Lorcan).
   - "… If you can't, …" asks whether the action happened, not whether something was chosen: `(as r (move c …))`,
     `(if (not (exists r)) …)`. "Put that card onto the battlefield and the rest …" (no "may"): the rest never
     includes that card, even if it can't enter.
   - "Create a copy … It gains haste" is an effect after the copy (`effect :forever`); only "except it has
     haste" is a copy exception (707.9b, copiable).
   - "Another target card from your graveyard" in a dies trigger: the card in the graveyard is a new object
     (400.7): `(and other (not (is (new-object x))))`.
   - "Descended" (700.11) counts permanent **cards** put into your graveyard: a `moves` pattern from the
     battlefield judges the permanent, not the card (a land back face's sorcery card): blocked
     (`prose/moved-card-as-it-became`).
   - "As many times as you choose": no loop form yet (`prose/repeat-until-condition`): blocked, not unrolled.
   - "The greatest number of creatures you control that have a creature type in common": no form ranges over
     creature types; the max over creatures of the count sharing a type with it **overcounts** (the ruling's
     Human Soldier / Warrior Ally / Warrior / Human Warrior gives 3, the form 4): blocked
     (`prose/most-creatures-sharing-a-creature-type`).
   - Protection is a modification, not a keyword: `(lose-ability protection)` removes nothing.
   - "Whenever this is dealt damage" triggers once per simultaneous batch, with the total:
     `(one-or-more (dealt-damage :to-object (_ (is this))) :total n)` (Screaming Nemesis's ruling); "whenever a
     **source** deals damage to this" is per source.
   - "Whenever this creature deals [combat] damage, you gain that much life" triggers **once** for damage dealt to
     several things at once, with the total (Vessel of the All-Consuming's ruling, 603.2c):
     `(one-or-more (dealt-damage :source (_ (is this)) :combat) :total n)`, never a bare `dealt-damage` without a
     recipient. "Whenever a creature you control deals combat damage, … that many": once per creature,
     `(one-or-more (dealt-damage :source (s …) :combat) :each-object :total n)`.
   - "You may cast X from Z by [cost] in addition to paying its other costs": `(may-cast :from Z :additional (cost …))`
     (on players' top of library: `(cast-from-top PRED :additional (cost …))`); jump-start and retrace are keywords.
   - What was attached to a creature that died has left too (new objects, 400.7): count it from the history
     with last known information, `(this-turn (moves _ (and … (attached-to x)) :from battlefield))`, not
     `(permanents …)` on resolution.
   - "Was kicked": `(kicked)` (the game's record), never `(holds this (cast-via kicker))` in an `:if`, which
     fails once the permanent has left.
   - "You may draw … If you do, discard": `(as dr (draw …))` then `(if (exists dr) …)`.
   - "You and that player each create …": one simultaneous action, `(together …)` (101.4, 608.2e).
   - Equip (and "Equip [quality]") targets a **creature** you control (702.6a, c): `(and creature …)`.
   - A condition judged as the event happens ("a player who controls more lands than you", "during your
     turn" on a "whenever"): `:when COND` on the pattern, never `:if` (rechecked on resolution, 603.4).
   - A condition judged only as the event happens ("attacks with X and another …", "during your untap
     step"): `:when COND` on the pattern; `:if` is rechecked on resolution (603.4).
   - "Whenever **this creature or another TYPE** …": `(or (is this) TYPE)`: this one counts whatever it has
     become (lint `this-or-another`).
   - "For the first time each turn": `:nth 1`, which counts events from before the card was there (lint `first-time`).
   - An intervening "if" on this card's own status ("if this creature is untapped/suspected"): `(was this STATUS)`:
     `holds` fails once it has left, where last known information answers (603.4, 608.2h; lint `status-in-if`).
   - The mana value, power or types of what you **sacrificed, discarded or destroyed**: read the binding as it last
     existed, not the card in the graveyard (a copy, a token; lints `sacrificed-read`, `discarded-read`).
   - "Becomes an artifact creature" / "becomes a N/N … artifact creature": `add-types`: it keeps its other types
     (205.1b; lint `artifact-creature`).
   - "Nonland permanent (card)": the `or` of permanent types needs `(not land)` beside it: Dryad Arbor and the
     artifact lands match the `or`.
   - "Return / put … onto the battlefield. It **is** a black Zombie / a 1/1": the characteristic applies as it
     enters (611.2e): blocked (`prose/enters-with-characteristics`), never an effect after the move.
   - A printed keyword with a computed number ("firebending X, where X is …") is the keyword's ability written
     out (the compiler refuses the keyword).
   - Before you call a card blocked, look once more: 8 of the cards batch 9's converters set aside could be written.
   - Every sentence has its code: two cards of gap round 7 compiled without one ("Draw a card.", "you may look
     at"). Read the Oracle text against the code once more before reporting a share.
   - "This combat" is never `:end-of-turn` (there may be another combat): Boros Battleshaper's `:while`.
   - "Dealt damage this way" isn't `(dealt-damage-by this)` when the source can deal damage twice in a turn: blocked
     (`prose/permanents-dealt-damage-this-way`).
   - "Attack a player or planeswalker" triggers once for each of them: `:or-planeswalkers` under `one-or-more` merges a
     player with their planeswalkers: blocked (`prose/planeswalker-attacked-trigger`).
   - "When you lose control of this" is two triggers: `loses-control`, and `moves … :from battlefield`.
   - "You may search …. If you do, [something else]" needs `(if (exists (can-search you)) …)` around the choice:
     an impossible option can't be chosen (608.2d).
   - "Whenever one or more counters are put on …" is `(one-or-more (counters-put …))`.
   - "From your hand" in a prohibition is your hand: `(and (in-zone hand) (owned-by you))`.
   - "A [subtype] you control" is any permanent: don't add `creature`. "Nonland" needs `(not land)` even beside a
     list of permanent types (Dryad Arbor).
   - `(effect (:while COND) …)`: COND is also watched while the ability is on the stack, where a `let` isn't bound
     yet, so it must hold there.
   - "You don't control" is `(not (controlled-by you))`; `(controlled-by (opponents))` is "an opponent controls"
     (a teammate is neither you nor an opponent).
   - "You may **cast** it without paying" is `(play-free X :as-spell any)`; bare `(play-free X)` is "play", which
     may play a land face (712.9; lint `cast-not-play`).
   - "If that spell would be put into a graveyard, exile it instead": `(moves _ (is (new-object X)) :from stack :to
     graveyard)`, with no `controlled-by you`: another player may have gained control of the spell.
   - "You may cast it if it's a creature **spell**" judges the spell, not the card: `(and (is e) creature)` would
     also allow the card's Adventure. Blocked (`prose/cast-permission-spell-filter`).
   - "Put into your graveyard this way" counts what arrived: `(count (objects graveyard (is g)))` after `(as g (move
     … :to graveyard))`; `g` alone also counts cards exiled instead (614.6).
   - "Copy that spell … the copy targets X": `(retarget c X :all)` (707.10d-e).
   - "Who did it" is the owner of the card that was put in, not its controller; a land put in may already have another.
   - `(:while COND)` on a this-turn count that is 0 as it begins holds again on every later turn: end it with the
     turn too (Quicken).
   - "Enters as a copy" together with another action: the other action goes inside `(if (exists c) …)` (608.2d).
   - Heads and tails aren't win and lose (705.2): `flip-coin` for a won flip can't say "comes up tails": blocked
     (`prose/coin-flip-heads-tails`).
   - A creature compared with itself, in a set or a target ("toughness greater than its power"): `it`, as in
     `(toughness > (power it))`; X in a cost's filter ("a card with mana value X") is `x`.
   - "You may cast [kind] spells from your graveyard / from among them" judges the **spell** (601.3e: an Adventure,
     an MDFC back face, a face-down spell): `(affect (cards-in you graveyard) (may-cast :from graveyard :as-spell
     KIND))`, never the kind in the set's predicate (which judges the card). "Cast it / that card" stays a card set.
   - "You may cast the copy" (Isochron-like, *paying* its costs) has no form: `cast-paying … (mana-cost-of k)` drops
     alternative costs and X (`prose/cast-copy-paying-costs`). "Cast the copy without paying its mana cost" is
     `(as k (copy-card c))` then `(play-free k :as-spell any)`.
   - "Permanent spell" is `(not (or instant sorcery))` (110.4). "Copy target activated or triggered ability" targets
     `(abilities …)` and uses `copy-spell`; "can't have or gain X" is `(cant-have X)` alone (113.11).
   - **When you doubt a card you wrote, say so in the report**: the Opus pass reviews every doubted card, and
     more than half of them were wrong.
5. **No per-card XMage lookups:** the coordinator's batch-level `tcg xmage` run and the gate's ratchet
   cover them.
6. **Blocked cards** are reported with a gap id, or a proposed `NEW:` row, never written
   approximately. Don't edit `gaps.tsv`: the coordinator registers the lines.

Its final report:

```
CONVERTED (n): name, name, …
HARD (n): one line per card: NAME: why it needs more than the packet
BLOCKED: one TSV line per (card, missing construct), in a fenced block:
  CARD NAME<TAB>GAP_ID<TAB>CR RULES<TAB>THE ORACLE SENTENCE
  GAP_ID is a row id of cards/gaps.tsv when one fits, else NEW:kind/short-name (kind: prose,
  keyword, layout, cost), named after the rules concept. List **every** missing construct of
  the card, one line each, not only the first found. Rule numbers come from `cargo cr`.
PRELUDE PROPOSALS: (defverb/defselector/defkeyword …) written from existing constructs, with
  the cards that would use them
DOUBTS: converted cards whose reading of the rules the reviewer should check
```

The coordinator then:
- runs `python3 -I scripts/batch-check.py` over the whole batch, and `./target/release/tcg xmage` once
  (the tests naming the batch's cards; failures judged as in section 2, step 5);
- gives the `HARD` lists to the second (Opus) pass;
- **registers every blocked line**: save the BLOCKED lines to a file and run
  `python3 -I scripts/gaps.py register FILE`. Each card's oracle id joins its row's `blocked`
  column, and a `NEW:` id becomes a new row. Check the rule numbers of new rows with
  `cargo cr`. Without this step the blocked cards exist only in a report, and the ranking of
  what to build next undercounts them;
- reads the doubts: several real engine bugs were first reported as one;
- groups the blocked cards by missing construct, applies the ladder of section 1 (prelude first,
  then general IR), implements, and converts the rest; the person reviews.

## 15. After a batch

- **Scenarios:** another agent, which doesn't read the `.card` files, writes scripted games with exact
  results for the batch in `cards/scenarios/<batch>.sx` from the Oracle text, rulings and rules
  (`cards/scenarios/README.md` has the format and how a failure is judged). The gate runs them.
- **Blind check:** before a batch is accepted, another agent converts about 15% of its cards again where
  it can't see them. Draw them: `python3 -I scripts/sample-unchecked.py SEED 15% SAMPLE --batch-cards
  BATCH.txt`. Build the workspace: `python3 -I scripts/blind-workspace.py create NAME SAMPLE` (a git
  worktree at `target/blind/NAME` without the sample's card files, the scenarios, census files and record
  rows that name them; `check NAME SAMPLE` confirms, `remove NAME` ends it). The blind agent's brief: work
  with `target/blind/NAME` as the directory (every `ast-grep`, `rg`, `lang-ref.py` and
  `./target/release/tcg check` there), write only to the printed output folder, and **don't use the LSP
  tool** (its server indexes the coordinator's checkout): `./target/release/tcg-lsp --nearest` in the
  worktree answers "how is this sentence said?" from the blind corpus. (`scripts/census-blind.py BATCH
  STEMS`, a copy of `cards/oracle` alone, is the older way: step 5's three leaks were searches outside the
  copy.) Then `remove` the worktree; compare through the IR's normal form
  (`scripts/census-blind.py --compare --list DIR`, which runs `tcg ir --normal`: order-free lists sorted, bindings
  renumbered) and judge each difference by the rules. The blind agent writes from scratch, **never from a draft**: a line filled in by a draft
  in both conversions would agree with itself, and a wrong draft would go unseen. Search the pool for the pattern of each mistake found, and make it a rule of
  `scripts/card-lint.py` when it can be seen mechanically.
- `scripts/check.sh commit` (the test-loop skill): random games over the whole pool exercise
  every playable card, and the XMage ratchet checks that no passing test was lost.
- For a card of one of the five converted sets, `./target/release/tcg set <set>` rewrites
  `cards/sets/<set>.md`.
- `cargo cr check` when rules were annotated.
- `python3 -I scripts/coverage-map.py` regenerates the README's numbers and the coverage map.
- When a new form was added to the language, give it its `//:` doc line above its arm in the
  compiler (shape, then meaning with its rules) and run `python3 -I scripts/lang-ref.py`; add
  to this skill only what needs judgement (when to use it, a pitfall).

## 16. Pitfalls

- **Prelude hygiene.** A binding in a prelude definition is renamed everywhere it appears, also
  as the value of an option (`:position bottom` with a binding named `bottom`). In a prelude
  macro, never use a binding name that is also a word in the body (a subtype, a counter kind, an
  option value): the compiler refuses it.
- **`:if` is rechecked on resolution.** Put a condition that is judged once, as the event
  happens, in the pattern (section 6).
- **`holds` after the object left** reads false. Use `was` (section 8).
- **`(if COND A B)` is not if/else.** Use `:else` (section 7).
- **Back-face colors** come from the raw file's color indicator, never from a guess.
- **"Any number of targets" includes zero** (115.6): `:any-number` with no `:min` (lint `any-number-min`).
- **A search "for a card" must find one** (701.23d): `search-any`, or `search-any-of` for another player's
  library; the compiler refuses `(search … library any N)`.
- **"For each …, create …" is one action**: the creation goes in `together` (101.4, 608.2e; lint `create-apart`).
