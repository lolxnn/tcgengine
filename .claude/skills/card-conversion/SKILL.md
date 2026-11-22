---
name: card-conversion
description: CORE skill for converting Magic cards (Oracle text in cards/raw) into the card language (cards/oracle/*.card), and for deciding how to express a card the language can't yet. Its central rule is composition over IR vocabulary. Use when converting cards (alone or as a batch agent), adding prelude definitions or IR constructs for cards, or reviewing conversions.
---

# Card conversion

A card's behaviour is **data**: a `.card` file in the card language (S-expressions), compiled
with `cards/prelude.card` into IR that the kernel interprets. There is **no per-card code**:
never a card name, Oracle id or special case in Rust (see v0.5 §7, the authoring decision).

## The central rule: composition over IR vocabulary

Express a card by **composing what exists**. New vocabulary is the last resort, and when it is
needed it is **general**, never shaped after one card. Work down this ladder and stop at the
first rung that works:

1. **Existing constructs.** Almost every sentence of Oracle text is a template already used by
   a converted card. Find it (see "Finding how to say it") and compose.
2. **A prelude definition** (`defverb`, `defselector`, `defkeyword` in `cards/prelude.card`),
   built only from existing constructs, when a phrase is a named game concept or recurs
   across cards ("any target", "exile", "regenerate", "unless P pays", a keyword). Cite its CR
   rule in a comment. Prelude definitions cost nothing at runtime and keep the IR small.
3. **A new IR construct** (verb, selector, predicate, expression, modifier, event pattern) only
   when the meaning can't be composed: it needs a kernel procedure, a new kind of state or a
   rule the kernel must enforce. Then:
   - name it after the **rules concept** (the CR term), not the card; give it parameters so
     every card with that concept can use it;
   - one implementation in the kernel, cited with its CR rule and annotated with `cargo cr`;
   - a one-off verb only for an effect that is truly one of a kind (coin flip, ending the
     turn): judgement, but the default answer is "compose".
   Keyword actions (scry, surveil, mill, fight, investigate, proliferate, …) are prelude
   definitions unless they need a missing primitive: `docs/corpus/effects.md` lists the kernel
   primitives, what is composed, what is composable but unwritten, and which primitives are
   missing. Check it before proposing any verb. Dungeon cards are quarantined (venture into the dungeon, the initiative,
   completing a dungeon): block such a card with the gap id `quarantine/dungeons`, and don't
   write the rest of it. Predefined tokens (111.10) are prelude verbs too:
   `(create-treasures N)`, `(create-food N)`, `(create-mutagens N)`, `(create-blood N)`, `(create-junk N)`, `(create-clues N)` (not investigating); `(exchange-control A B)` (701.12); write one inline only if
   the prelude lacks it. Color counts are predicates: `colorless`, `monocolored`, `multicolored`. A party (700.8) is `(party-size P)`. "Whenever you cast your second spell each turn" is a trigger option, `:nth 2`. Roll a die: `(as r (roll-die you 20))`. "When you cast this spell": `(triggered (casts s (is this)) :zone stack …)`; `(keyword cascade)`. "When this is turned face up": `(turned-face-up x (is this))`. "Modified" (700.9: a counter, an Equipment, or its controller's Aura) is the predicate `modified`; "unmodified" is `(not modified)`. "Whenever you attack with three or more creatures" and "… attack, draw that many" bind the batch's count: `(triggered (one-or-more PATTERN :count n) :if (>= n 3) …)`, with `:each-player` counting the bound player's events. A token copy with exceptions: `(create-token-copy X :except ((set-base-pt 4 4) (set-colors black) (add-subtypes zombie)))`. It also takes `:tapped` and `:attacking` ("create a token that's a copy of it, tapped and attacking"). "Except it isn't legendary" is the exception `(remove-supertypes legendary)`. Put an existing card onto the battlefield "tapped and attacking": `(move c :to battlefield :tapped :attacking)`. Devotion: `(devotion you red)`, `(devotion you black green)`; a God's "isn't a creature" is `(static :if (< (devotion you red) 5) (affect this (set-types enchantment)))`. "Differently named" / "with different names": `(names-among SET)`. Changeling: `(keyword changeling)` (the kernel gives it every creature type of 205.3m). Keyword actions in the prelude: `(explore this)`, `(amass you orc 2)`; keywords `(keyword unearth {B})`, `(keyword ninjutsu {1}{U})`. "Unblocked" is the predicate `unblocked`. A cost "return a creature you control to its owner's hand" is `(return-to-hand r SET)`. Onto the battlefield attacking a given player or planeswalker: `(move c :to battlefield :attacks P)` (`(attack-target x)` is what x attacked). In a prelude macro, never use a binding name that is also a word in the body (a subtype, a counter kind): the compiler refuses it. `(goad t)`; `(extra-turn you)`; a delayed trigger "at the beginning of the next turn's upkeep" is `(delayed (step-begins upkeep) :next-turn …)`; `(keyword cumulative-upkeep {1}{G})` (mana costs); a mana cost N times over is `(mana-times COST N)`. `:attacks P` also works on `create-tokens` and `create-token-copy`. `(keyword madness {R})`. Cast a card now for a stated cost: `(cast-paying X (cost {R}))`. Triggered abilities may say `:zone exile`. Kindred cards: `(types kindred instant)` with creature subtypes. "Return it to the battlefield transformed": `(move c :to battlefield :transformed)`. Move counters (122.5): `(move-counters FROM TO)` moves all, `(move-counters FROM TO 1)` one of a kind the controller picks, `(move-counters FROM TO 1 :kind +1/+1)` a named kind; `(counter-kinds X)` counts kinds. "Is every creature type" / "gains all creature types": `(all-creature-types)`; "loses all creature types": `(no-creature-types)` (mods in an affect). A subtype of two words is one hyphenated atom: `time-lord`. A raw file's `color_indicator: RW` line (204) gives that face its colors: write `(colors red white)` (on a back face, or on a card with no colored mana cost such as Rograkh); never guess a back face's colors. Card types among a set: `(card-types-among (cards-in you graveyard))`; colors: `(colors-among SET)`. "Whenever you cycle a card" is `(cycles x PRED)`; "cycle or discard" is `(discarded x PRED)` (a cycle is a discard). Durations: `:end-of-turn`, `:until-your-next-turn`, `:until-end-of-your-next-turn`, `:forever`. "This ability costs {N} less to activate …" is a computed generic part, `(cost {G} (mana-x (- N REDUCTION)))`; "activated abilities of PRED cost {N} less" is `(static (ability-cost-reduction PRED N [:min-one]))`.
   Pitfall: a binding in a prelude definition is renamed by hygiene everywhere it appears, also
   as the value of an option (`:position bottom` with a binding named `bottom`); the compiler
   now rejects unknown option values, but name bindings unlike option values.
4. **Never approximate (P1).** If a card can't be expressed exactly, don't write it: report it
   as blocked with the missing construct.

Warning sign: a construct used by exactly one card. Each set's coverage report should keep
that share low; if it grows, the language is turning into escape hatches.

**Is a gap really one-off? Count it, don't guess.** Every line of `cards/sets/<set>-gaps.tsv`
carries a regex over Oracle text for the gap's template; `scripts/gap-frequency.py` counts the
matching cards across all of Magic in scope (`game:paper (legal:vintage OR restricted:vintage)`) and
writes the count and a class: **general** (10+ cards: build the construct), **recurring** (2-9:
build it when another set needs it), **one-off** (1: compose it or leave it blocked). Work a
set's gaps from the highest count down. When a card is blocked, add its pattern.

## Workflow for one card

1. Input `cards/raw/<slug>--<oracle_id>.txt`: Oracle text, cost, type line, P/T, loyalty.
   Rulings are in `cards/rulings/` (same file name) when there are any: read them, they settle
   interactions the text leaves implicit.
2. Output `cards/oracle/<same stem>.card`, one card per file, header first, then the Oracle text
   as comments, each followed by its code (as in the examples below). Reminder text (in
   parentheses) is ignored; rules come from the Oracle text. Vanilla cards and basic lands need
   no `.card` file (they are read from `cards/raw`).
3. Check: `./target/release/tcg check cards/oracle/<file>.card` (build first with
   `cargo build --release -p tcg-cli`). It compiles the file, checks the oracle id against the
   raw file, and reports `playable` or the capability gap (`gated: …`).
4. Rules questions: the `cr-lookup` skill (`cargo cr`). Never cite a rule number from memory.

## Finding how to say it

- **The construct inventory** (`scripts/constructs.py`): every form, option and prelude
  definition the language has, by family (`target/corpus/constructs.tsv`), and
  `scripts/constructs.py --find NAME` for the cards that use one.
- **Converted cards are the reference.** Every `.card` file carries its Oracle text as comments,
  so search by phrasing (ripgrep, `rg`, is installed and faster than grep):
  `rg -l "deals .* damage to any target" cards/oracle/`,
  `rg -B1 -A3 "When this creature dies" cards/oracle/`.
- **The prelude** (`cards/prelude.card`) holds the definitions (selectors, verbs, keywords).
- **The compiler** (`crates/tcg-lang/src/compile/`, one file per form family: `verbs.rs`,
  `exprs.rs`, `mods.rs`, `patterns.rs`, `programs.rs`, `abilities.rs`) is the authoritative list
  of forms: `rg -n '"form-name" =>' crates/tcg-lang/src/compile/`.
  `docs/architectures/ir-v2.md` describes the IR and its semantics; `docs/code-map.md` says
  where everything else is (the kernel procedure behind a verb, castability, the mana math).
  (`docs/archive/card-authoring.md` describes the old v0.3 language: don't use it.)

## Format examples

```
(card "Goblin Arsonist"
  (oracle-id "c1177f22-a1cf-4da3-a68d-ff954e878403")
  (cost {R})
  (types creature)
  (subtypes goblin shaman)
  (pt 1 1)
  ; When this creature dies, you may have it deal 1 damage to any target.
  (triggered (dies x (is this))
    (target t any-target)
    (may :by you (damage this 1 t))))

(card "Oblivion Ring"
  (oracle-id "bd9b9772-f5f9-4c6b-913e-7193bea5d0a7")
  (cost {2}{W})
  (types enchantment)
  ; When this enchantment enters, exile another target nonland permanent.
  ; When this enchantment leaves the battlefield, return the exiled card to the battlefield under its owner's control.
  (triggered (enters x (is this)) (target t (permanents (and (not land) other))) (exile-linked t))
  (triggered (moves x (is this) :from battlefield) (move (linked) :to battlefield)))
```

**Double-faced cards** (712): one file per card (the raw file's `layout: transform`, both faces
listed). The front face is the card; the back face is `(back-face "Name" …)` with its own
fields and abilities. The back face has no mana cost, so give it its color indicator with
`(colors …)`. `(transform this)` turns it over; `transformed` is a predicate (back face up).

```
(card "Gatstaf Shepherd"
  (oracle-id "c05c5375-d0d7-4cf2-92e6-76f86cd0febf")
  (cost {1}{G})
  (types creature)
  (subtypes human werewolf)
  (pt 2 2)
  ; At the beginning of each upkeep, if no spells were cast last turn, transform this creature.
  (triggered (step-begins upkeep) :if (= (last-turn (casts s any)) 0) (transform this))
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
      :if (some-player q (players) (>= (last-turn (casts s any :by q)) 2))
      (transform this))))
```

**Prototype cards** (719): `(prototype {2}{R} 3 2)` gives the prototype's mana cost, power and
toughness; everything else is the card's (see Blitz Automaton).

**Preparation cards** (723): `(prepare-spell "Name" (cost …) (types sorcery) (spell …))` is the
prepare spell. "This creature enters prepared" is
`(static (replace (enters h (is this)) (modify prepared)))`; "it becomes prepared" is
`(prepare X)`, "becomes unprepared" `(unprepare X)`; "if it's prepared" is the predicate
`prepared`. See Goblin Glasswright.

**Soulbond and rebound** are keywords: `(keyword soulbond)`, `(keyword rebound)`. "As long as
this creature is paired with another creature, each of those creatures gets +1/+1" is
`(static (affect (union (permanents (and (is this) paired)) (paired-with this)) (modify-pt 1 1)))`;
"paired" is a predicate, `(paired-with X)` the partner. "If you cast it from your hand" on a spell
is `(cast-from hand)`; "as it resolves" on a move pattern is `:resolves`. An Aura put onto the
battlefield attached to something an effect names: `(move X :to battlefield :attached-to Y)`.

**Keywords and forms added 2026-11-21**: `(keyword storm)`, `(keyword bushido 2)`,
`(keyword annihilator 2)`, `(bolster N)`; noncombat damage is `(dealt-damage … :noncombat)`;
`(for-each i N BODY…)` repeats N times; `(cast-before SPELL)` counts spells cast before it this
turn. "Choose two —" is `(choose-one :count 2 (mode …) …)`. `(keyword persist)`, `(keyword undying)`,
`(keyword fear)`; "returns with a +1/+1 counter on it" is `(move X :to battlefield :with-counters
+1/+1 1)`; "can't gain life" is `(cant-gain-life)` on players; "damage can't be prevented" is
`(damage-cant-be-prevented)` on players. "If {R}{R} was spent to cast it" is
`(>= (mana-spent this red) 2)` (`(mana-spent X)` alone: all mana; "mana from a Treasure" is `(mana-spent X :from (subtype treasure))` ; a prevention's "for each 1 damage prevented this way" is `prevented` inside `:then` ("that much" is the pattern's `:amount n`: they differ when damage can't be prevented, 615.12), snow mana `(mana-spent X :from (supertype snow))`, "of the spell's colors" adds the color: the source is judged as it was when it made the mana). "If the sacrificed creature was
legendary" (an object that has left) is `(was s (supertype legendary))`; `holds` needs the object
to still exist. `:nth` counts each player's own casts or draws ("their second spell"). "Whenever this creature attacks and isn't blocked" is `(triggered (not-blocked x (is this)) …)`.
`(keyword saddle 2)`; `(keyword escape (cost {R}{R} (exile-from e (cards-in you graveyard (not (is this))) :count 2)))`,
"escapes with a +1/+1 counter" is an enters replacement `:if (holds this (cast-via escape))`; a
graveyard permission may be named: `(may-cast :from graveyard :cost (cost …) :as NAME)`;
`(keyword delve)`; `(keyword dash {R})`, `(keyword bargain)` ("if this spell was bargained": `(holds this (cast-via bargain))`), `(keyword offspring {2})`; `(keyword plot (cost {1}{R}))` (an effect that plots a card: `(plot X)` on the exiled card; `plotted` tests it; "when this card becomes plotted" is `(triggered (becomes-plotted x (is this)) :zone exile …)`; a special action in general is an `(activated … :special)`, resolved without the stack); `(keyword buyback (cost {3}))` (any cost: `(cost (sacrifice s (permanents (and land (controlled-by you)))))`); an optional additional cost of a spell in general is `(static :zone stack (affect this (optional-cost (cost …) :as NAME)))`, read by `(cast-via NAME)`. "that was dealt damage this turn" is the predicate `damaged-this-turn` (by one source: `(dealt-damage-by S)`). "creatures that saddled it this turn" is `(saddlers this)` (as a set: `(is (saddlers this))`). "attacks while saddled" is `(attacks x (and (is this) saddled))`: judged as the attacker is declared, not again on resolution (Sunspine Lynx ruling). Likewise "when it enters this way" goes in the pattern, `(enters x (and (is this) (cast-via escape)))`. `(keyword evoke {1}{R})`; a named alternative
cost is `(alternative-cost PRED (cost …) :as NAME)` and "if its NAME cost was paid" is
`(cast-via NAME)` (on the spell or the permanent it became). "Whenever you scry/surveil" is `(triggered (acts p you :action scry) …)`; "the excess damage
dealt this way" is `(excess-damage X)` after the damage.

**`if` and "otherwise"**: `(if COND A B)` runs A *and* B when COND holds; "Otherwise, …" is
`(if COND A :else B)` (Check for Traps had this wrong: both players lost life).

**Rooms** (709.5): a split card with two `(half "Name" (cost …) (types enchantment) (subtypes room)
…)`; "When you unlock this door" is `(triggered (door-unlocked x (is this)) …)` inside that half;
"the number of unlocked doors among Rooms you control" is
`(unlocked-doors (permanents (and (subtype room) (controlled-by you))))`. See Bottomless Pool //
Locker Room.

**Granting abilities** (docs/architectures/granting-abilities.md):
- a keyword: `(add-ability (keyword flying))`; with arguments: `(keyword flashback {2}{U})`,
  `(add-ability (keyword flashback (mana-cost-of it)))`;
- a quoted ability, inline: `(add-ability (activated (cost (tap) (sacrifice b (permanents
  (is granter)))) …))`. Inside it `this` is the object that has it; `granter` is the object
  whose effect granted it; bindings in scope are captured by value;
- by query: `(abilities-of OBJECTS :kind activated)` (Necrotic Ooze, Experiment Kraj);
- casting from other zones: `(may-cast :from graveyard)` (Skaab Ruinator); alternative costs:
  `(alternative-cost SPELLS (cost {0}))` (Rooftop Storm); flashback is a keyword.

**Recently added forms** (grep the converted cards for examples): `(this-turn PATTERN)` and
`(last-turn PATTERN)` count events; `(exile-linked X :face-down)`, `turn-face-up`;
`(create-emblem (emblem NAME ABILITY…))`; `(add-mana P MANA :only PRED)` (spending
restrictions); `(block-additional N)`; `(static :ignore (cost …) RULE…)` (116.2d) and
`cant-search`; `(copy-spell S :by P)`, `(retarget C OBJ)`, `(targets-only PRED)`,
`(could-target SPELL)`; `(prevent PATTERN :amount N)` inside a `:next-time` effect is a shield
(615.7).

## Batch conversion with agents

A batch agent converts its list and **does not change the language**: it doesn't edit
`cards/prelude.card`, Rust code, or files outside its list (other agents work in parallel).
For each card it either writes a `.card` file that `tcg check` reports `playable`, or leaves
no file and reports the card. Its final report:

```
CONVERTED (n): name, name, …
BLOCKED (n):
- Card Name — "the Oracle sentence" — needs: <registry id from cards/gaps.tsv, or NEW: a
  general construct, named after the rules concept> (CR <rule>) — also needed by: <other cards
  in the batch>
  List **every** missing construct of the card, one per line, not only the first found: an
  unlock estimate needs the full set (docs/archive/plans/k8-corpus-analysis.md).
- …
PRELUDE PROPOSALS: (defverb/defselector/defkeyword …) written from existing constructs, with
  the cards that would use them
DOUBTS: converted cards whose reading of the rules the reviewer should check
```

The coordinator then groups the blocked cards by missing construct, applies the ladder above
(prelude first, then general IR), implements, and converts the rest; the person reviews.

## After a batch

- `./target/release/tcg set <set>` writes `cards/sets/<set>.md` (status of every card).
- `cargo nextest run --release --workspace` (random games over the whole pool exercise every playable card; see the test-loop skill for filters and timeouts).
- `cargo cr check` when rules were annotated.
